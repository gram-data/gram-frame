//! The command run over the conformance corpus (ADR-006 2.5): the printed corpus notation must read back as the
//! case's expected frame, and the JSON diagnostics must match the expected ones.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use gram_frame::{lower, Row};
use gram_value::Value;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_gram-frame"))
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..")
}

/// Rows of an expected-frame text, with `anon-0` standing for the frame row, as the conformance runner reads it.
fn rows(text: &str) -> Vec<Row> {
    let out = lower(&format!("{text}\n(anon-0)\n"));
    let mut rows = out.frame.rows().to_vec();
    let last = rows.pop().expect("the appended row");
    assert_eq!(last.id.as_deref(), Some("anon-0"));
    let j = rows.len() as u32;
    for m in rows.iter_mut().flat_map(|r| r.members.iter_mut()) {
        if *m == j {
            *m = 0;
        }
    }
    rows
}

fn cases() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    for topic in fs::read_dir(root().join("conformance")).unwrap().flatten() {
        if !topic.path().is_dir() {
            continue;
        }
        for case in fs::read_dir(topic.path()).unwrap().flatten() {
            if case.path().join("input.gram").exists() {
                out.push((case.file_name().to_string_lossy().into_owned(), case.path()));
            }
        }
    }
    out.sort();
    out
}

fn skipped() -> Vec<String> {
    let text = fs::read_to_string(root().join("tests/skips.gram")).unwrap();
    text.lines()
        .filter_map(|l| l.split("case: ").nth(1))
        .filter_map(|r| r.split([',', '}']).next())
        .map(|s| s.trim().to_string())
        .collect()
}

/// Line and UTF-16 character of a byte offset, found by a different method than the command's.
fn line_and_utf16(text: &str, offset: usize) -> (u64, u64) {
    let before = &text[..offset];
    let line = before.matches('\n').count() as u64;
    let start = before.rfind('\n').map_or(0, |i| i + 1);
    (line, before[start..].chars().map(|c| c.len_utf16() as u64).sum())
}

/// The expected diagnostics: (code, severity, start, end) with byte offsets.
fn expected_diagnostics(dir: &Path) -> Vec<(String, String, usize, usize)> {
    let text = fs::read_to_string(dir.join("diagnostics.gram")).unwrap();
    let mut out = Vec::new();
    for row in lower(&text).frame.rows().iter().skip(1) {
        let s = |k: &str| match row.props.get(k) {
            Some(Value::String(s)) => s.clone(),
            _ => panic!("diagnostic without {k}"),
        };
        let (a, b) = match row.props.get("span") {
            Some(Value::Range(r)) => match (r.lower(), r.upper()) {
                (Some(Value::Integer(a)), Some(Value::Integer(b))) => (*a as usize, *b as usize),
                _ => panic!("span bounds"),
            },
            _ => panic!("diagnostic without span"),
        };
        out.push((s("code"), s("severity"), a, b));
    }
    out
}

#[test]
fn printed_notation_reads_back_as_the_expected_frame() {
    let skipped = skipped();
    let mut checked = 0;
    for (id, dir) in cases() {
        if skipped.contains(&id) {
            continue;
        }
        let out = bin().args(["table", "--format", "gram"]).arg(dir.join("input.gram")).output().unwrap();
        assert_ne!(out.status.code(), Some(3), "{id}: the frame was malformed");
        assert_ne!(out.status.code(), Some(2), "{id}: {}", String::from_utf8_lossy(&out.stderr));
        let printed = String::from_utf8(out.stdout).unwrap();
        let expected = fs::read_to_string(dir.join("frame.gram")).unwrap();
        assert_eq!(rows(&printed), rows(&expected), "{id}: printed\n{printed}\nexpected\n{expected}");
        checked += 1;
    }
    assert!(checked > 50, "only {checked} cases were checked");
}

#[test]
fn json_diagnostics_match_the_expected_ones() {
    let skipped = skipped();
    for (id, dir) in cases() {
        if skipped.contains(&id) {
            continue;
        }
        let input = fs::read_to_string(dir.join("input.gram")).unwrap();
        let out = bin().args(["check", "--json"]).arg(dir.join("input.gram")).output().unwrap();
        assert_ne!(out.status.code(), Some(3), "{id}: the frame was malformed");
        let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(json["schema_version"], 1);
        let got: Vec<_> = json["files"][0]["diagnostics"]
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let pos = |p: &serde_json::Value| (p["line"].as_u64().unwrap(), p["character"].as_u64().unwrap());
                (
                    d["code"].as_str().unwrap().to_string(),
                    d["rule"].as_str().unwrap().to_string(),
                    d["severity"].as_str().unwrap().to_string(),
                    pos(&d["range"]["start"]),
                    pos(&d["range"]["end"]),
                )
            })
            .collect();
        let want: Vec<_> = expected_diagnostics(&dir)
            .into_iter()
            .map(|(code, sev, a, b)| (code.clone(), code, sev, line_and_utf16(&input, a), line_and_utf16(&input, b)))
            .collect();
        assert_eq!(got, want, "{id}");
        let has_error = want.iter().any(|d| d.2 == "error");
        assert_eq!(out.status.code(), Some(if has_error { 1 } else { 0 }), "{id}: exit status");
    }
}
