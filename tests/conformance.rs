//! Runs the language-neutral conformance corpus (ADR-005) against this crate, which is a Layer 2 producer.
//!
//! A case is a directory `conformance/<topic>/<case-id>/` holding `input.gram`, `frame.gram`,
//! `diagnostics.gram` and `case.gram`. The expected frame and diagnostics are gram, read here with this
//! crate's own `lower` (so the loader shares the class rules with the producer under test); the input is
//! given to `lower` byte for byte. An expected frame's own header record is the frame row's record.

use gram_frame::{lower, ArrowFamily, Direction, EntryProvenance, ItemProvenance, LabelSep, Provenance, Row};
use gram_value::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

const GRAMMAR_VERSION: &str = "0.9.0";

/// Features this producer does not support. A Layer 2 producer supports every feature.
const UNSUPPORTED_FEATURES: &[&str] = &[];

/// Whether this producer records provenance (ADR-004), so that a case's `provenance.gram` is compared.
const PRODUCES_PROVENANCE: bool = true;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

#[derive(Debug, PartialEq)]
struct Diag {
    code: String,
    severity: String,
    start: usize,
    end: usize,
}

struct Case {
    id: String,
    dir: PathBuf,
    features: Vec<String>,
    input: String,
    frame: Vec<Row>,
    diagnostics: Vec<Diag>,
    /// The expected provenance (`provenance.gram`, ADR-005 2.6), when the case has one.
    provenance: Option<Vec<Row>>,
}

/// The elements of a gram file that must itself lower without diagnostics, without the frame row.
fn read_nodes(path: &Path, problems: &mut Vec<String>) -> Vec<Row> {
    read_rows(path, problems).into_iter().skip(1).collect()
}

/// Every row of a gram file that must itself lower without diagnostics, the frame row first.
fn read_rows(path: &Path, problems: &mut Vec<String>) -> Vec<Row> {
    read_rows_with(path, problems, false)
}

/// As `read_rows`. With `frame_ref`, the expected frame may name the frame row as `anon-0`, which no pattern can be
/// written to define: a bare `(anon-0)` is appended so the name resolves, and that row is then removed and the
/// members that pointed at it are pointed at row 0.
fn read_rows_with(path: &Path, problems: &mut Vec<String>, frame_ref: bool) -> Vec<Row> {
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            problems.push(format!("{}: {e}", path.display()));
            return Vec::new();
        }
    };
    let out = lower(&if frame_ref { format!("{src}\n(anon-0)\n") } else { src });
    for d in &out.diagnostics {
        problems.push(format!("{}: {d}", path.display()));
    }
    let mut rows = out.frame.rows().to_vec();
    if frame_ref {
        match rows.pop() {
            Some(last) if last.id.as_deref() == Some("anon-0") => {
                let j = rows.len() as u32;
                for m in rows.iter_mut().flat_map(|r| r.members.iter_mut()) {
                    if *m == j {
                        *m = 0;
                    }
                }
            }
            _ => problems.push(format!("{}: pattern named anon-0 is not allowed", path.display())),
        }
    }
    rows
}

fn string_prop(row: &Row, key: &str) -> Option<String> {
    match row.props.get(key) {
        Some(Value::String(s)) => Some(s.clone()),
        _ => None,
    }
}

fn valid_id(id: &str) -> bool {
    let mut parts = id.split('-');
    parts.all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
        && id.chars().next().is_some_and(|c| c.is_ascii_lowercase())
}

/// The expected frame: one top-level pattern per row, in row order, with `anon-<row>` naming anonymous rows.
fn read_frame(path: &Path, problems: &mut Vec<String>) -> Vec<Row> {
    let src = fs::read_to_string(path).unwrap_or_default();
    let mut rows = read_rows_with(path, problems, true);

    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&tree_sitter_gram::LANGUAGE.into()).unwrap();
    let tree = parser.parse(&src, None).unwrap();
    let mut c = tree.root_node().walk();
    let top = tree
        .root_node()
        .named_children(&mut c)
        .filter(|n| matches!(n.kind(), "node_pattern" | "subject_pattern" | "relationship_pattern" | "annotated_pattern"))
        .count();
    // Row 0 is the document, whose record is the file's own header; the patterns are rows 1 onward.
    if top + 1 != rows.len() {
        problems.push(format!(
            "{}: {top} top-level patterns produce {} rows besides the document; an expected frame holds one flat pattern per row",
            path.display(),
            rows.len().saturating_sub(1)
        ));
    }

    for (i, row) in rows.iter_mut().enumerate() {
        match row.id.as_deref() {
            Some(id) if id == format!("anon-{i}") => row.id = None,
            Some(id) if id.starts_with("anon-") => {
                problems.push(format!("{}: row {i} is named {id}, expected anon-{i}", path.display()));
            }
            _ => {}
        }
    }
    rows
}

fn read_diagnostics(path: &Path, problems: &mut Vec<String>) -> Vec<Diag> {
    let mut out = Vec::new();
    for (i, row) in read_nodes(path, problems).iter().enumerate() {
        let span = match row.props.get("span") {
            Some(Value::Range(r)) => match (r.lower(), r.upper()) {
                (Some(Value::Integer(a)), Some(Value::Integer(b))) if *a >= 0 && b >= a => Some((*a as usize, *b as usize)),
                _ => None,
            },
            _ => None,
        };
        let (code, severity) = (string_prop(row, "code"), string_prop(row, "severity"));
        match (code, severity, span) {
            (Some(code), Some(severity), Some((start, end))) if row.labels == ["Diagnostic"] => {
                out.push(Diag { code, severity, start, end });
            }
            _ => problems.push(format!("{}: diagnostic {} needs label Diagnostic, code, severity and span", path.display(), i + 1)),
        }
    }
    out
}

/// The expected provenance: one node per row (`Row`), property (`Prop`), array element (`Item`), map entry
/// (`Entry`), one `Strings` node and one `Comments` node, each with the fields of `render_provenance`. The nodes are checked to
/// carry only those labels; they are compared as written.
fn read_provenance(path: &Path, problems: &mut Vec<String>) -> Vec<Row> {
    let rows = read_nodes(path, problems);
    for r in &rows {
        if !(r.labels.len() == 1 && ["Row", "Prop", "Item", "Entry", "Strings", "Comments"].contains(&r.labels[0].as_str())) {
            problems.push(format!("{}: a provenance node has one label from Row, Prop, Item, Entry, Strings, Comments, found {:?}", path.display(), r.labels));
        }
    }
    rows
}

fn range(r: &std::ops::Range<usize>) -> String {
    format!("{}..{}", r.start, r.end)
}

fn ranges(rs: &[std::ops::Range<usize>]) -> String {
    format!("[{}]", rs.iter().map(range).collect::<Vec<_>>().join(", "))
}

fn sep(s: LabelSep) -> &'static str {
    match s {
        LabelSep::Single => "single",
        LabelSep::Double => "double",
    }
}

/// A node `(id:Label {fields})` from the fields that are present; an absent field means none.
fn node(out: &mut String, n: &mut usize, label: &str, fields: Vec<(&str, Option<String>)>) {
    *n += 1;
    let body: Vec<String> = fields.into_iter().filter_map(|(k, v)| v.map(|v| format!("{k}: {v}"))).collect();
    let _ = writeln!(out, "(p{n}:{label} {{{}}})", body.join(", "));
}

fn items(out: &mut String, n: &mut usize, row: u32, key: &str, entry: Option<&str>, items: &[ItemProvenance]) {
    for (i, it) in items.iter().enumerate() {
        node(
            out,
            n,
            "Item",
            vec![
                ("row", Some(row.to_string())),
                ("key", Some(quote(key))),
                ("entry", entry.map(quote)),
                ("index", Some(i.to_string())),
                ("span", Some(range(&it.span))),
                ("node_kind", Some(it.node_kind.clone())),
                ("tag_span", it.tag_span.as_ref().map(range)),
            ],
        );
    }
}

/// Provenance as the gram text of ADR-005 2.6: what a case's `provenance.gram` holds.
fn render_provenance(p: &Provenance) -> String {
    let mut out = String::new();
    let mut n = 0;
    for (i, r) in p.rows().iter().enumerate() {
        let (family, direction) = match &r.arrow {
            Some(a) => (
                Some(match a.family {
                    ArrowFamily::Single => "single",
                    ArrowFamily::Double => "double",
                    ArrowFamily::Squiggle => "squiggle",
                }),
                Some(match a.direction {
                    Direction::Forward => "forward",
                    Direction::Backward => "backward",
                    Direction::Both => "both",
                    Direction::Undirected => "undirected",
                }),
            ),
            None => (None, None),
        };
        let some = |v: &[std::ops::Range<usize>]| (!v.is_empty()).then(|| ranges(v));
        node(
            &mut out,
            &mut n,
            "Row",
            vec![
                ("row", Some(i.to_string())),
                ("span", Some(range(&r.span))),
                ("spelling", Some(r.spelling.as_str().to_string())),
                ("id_span", r.id_span.as_ref().map(range)),
                ("arrow_family", family.map(String::from)),
                ("arrow_direction", direction.map(String::from)),
                ("arrow_span", r.arrow.as_ref().map(|a| range(&a.span))),
                ("brackets", r.arrow.as_ref().and_then(|a| a.brackets.as_ref()).map(range)),
                ("label_seps", (!r.label_seps.is_empty()).then(|| format!("[{}]", r.label_seps.iter().map(|s| sep(*s)).collect::<Vec<_>>().join(", ")))),
                ("label_sep_spans", some(&r.label_sep_spans)),
                ("label_spans", some(&r.label_spans)),
                ("doc_comment", r.doc_comment.as_ref().map(range)),
                ("record_span", r.record_span.as_ref().map(range)),
                ("mentions", some(&r.mentions)),
            ],
        );
    }
    for pp in p.props() {
        node(
            &mut out,
            &mut n,
            "Prop",
            vec![
                ("row", Some(pp.row.to_string())),
                ("key", Some(quote(&pp.key))),
                ("key_span", Some(range(&pp.key_span))),
                ("sep", Some(sep(pp.sep).to_string())),
                ("sep_span", Some(range(&pp.sep_span))),
                ("value_span", Some(range(&pp.value_span))),
                ("value_node_kind", Some(pp.value_node_kind.clone())),
                ("tag_span", pp.tag_span.as_ref().map(range)),
            ],
        );
        items(&mut out, &mut n, pp.row, &pp.key, None, &pp.array_items);
        for e in &pp.map_entries {
            entry(&mut out, &mut n, pp.row, &pp.key, e);
        }
    }
    if !p.string_spans().is_empty() {
        node(&mut out, &mut n, "Strings", vec![("spans", Some(ranges(p.string_spans())))]);
    }
    if !p.comment_spans().is_empty() {
        node(&mut out, &mut n, "Comments", vec![("spans", Some(ranges(p.comment_spans())))]);
    }
    out
}

fn entry(out: &mut String, n: &mut usize, row: u32, key: &str, e: &EntryProvenance) {
    node(
        out,
        n,
        "Entry",
        vec![
            ("row", Some(row.to_string())),
            ("key", Some(quote(key))),
            ("entry", Some(quote(&e.key))),
            ("key_span", Some(range(&e.key_span))),
            ("value_span", Some(range(&e.value_span))),
            ("value_node_kind", Some(e.value_node_kind.clone())),
            ("tag_span", e.tag_span.as_ref().map(range)),
        ],
    );
    items(out, n, row, key, Some(&e.key), &e.array_items);
}

/// Authoring aid: `CASE=conformance/<topic>/<case-id> cargo test --test conformance write_provenance -- --ignored`
/// writes the provenance this crate produces for a case's input to its `provenance.gram`. Read the result against
/// the input before keeping it: the file is the expectation, and it only means something once a person has checked it.
#[test]
#[ignore]
fn write_provenance() {
    let dir = PathBuf::from(std::env::var("CASE").expect("set CASE to a case directory"));
    let input = fs::read_to_string(dir.join("input.gram")).unwrap();
    let text = render_provenance(&lower(&input).provenance);
    fs::write(dir.join("provenance.gram"), text).unwrap();
}

fn vocabulary(problems: &mut Vec<String>) -> BTreeMap<String, BTreeSet<String>> {
    let mut v = BTreeMap::new();
    for row in read_nodes(&root().join("conformance/vocabulary.gram"), problems) {
        let names = match row.props.get("names") {
            Some(Value::Array(items)) => items
                .iter()
                .filter_map(|i| if let Value::String(s) = i { Some(s.clone()) } else { None })
                .collect(),
            _ => BTreeSet::new(),
        };
        v.insert(row.id.unwrap_or_default(), names);
    }
    for group in ["codes", "severities", "features"] {
        if !v.contains_key(group) {
            problems.push(format!("vocabulary.gram has no `{group}`"));
        }
    }
    v
}

fn load_cases(problems: &mut Vec<String>) -> Vec<Case> {
    let vocab = vocabulary(problems);
    let empty = BTreeSet::new();
    let (codes, severities, features) = (
        vocab.get("codes").unwrap_or(&empty),
        vocab.get("severities").unwrap_or(&empty),
        vocab.get("features").unwrap_or(&empty),
    );

    let corpus = root().join("conformance");
    let version = fs::read_to_string(corpus.join("GRAMMAR_VERSION")).unwrap_or_default();
    if version.trim() != GRAMMAR_VERSION {
        problems.push(format!("conformance/GRAMMAR_VERSION is {:?}, the runner pins {GRAMMAR_VERSION}", version.trim()));
    }

    // `differential/` holds the shared document set (ADR-009), not cases.
    let mut topics: Vec<PathBuf> =
        fs::read_dir(&corpus).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.file_name().is_some_and(|n| n != "differential")).collect();
    topics.sort();

    let mut cases = Vec::new();
    let mut seen = BTreeSet::new();
    let mut used_codes = BTreeSet::new();
    let mut used_features = BTreeSet::new();
    for topic in topics {
        let mut dirs: Vec<PathBuf> = fs::read_dir(&topic).unwrap().flatten().map(|e| e.path()).collect();
        dirs.sort();
        for dir in dirs {
            let dir_name = dir.file_name().unwrap().to_string_lossy().to_string();
            if !dir.is_dir() {
                problems.push(format!("{}: only case directories belong in a topic", dir.display()));
                continue;
            }
            let mut files: Vec<String> = fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
            files.sort();
            let required = ["case.gram", "diagnostics.gram", "frame.gram", "input.gram"];
            let has_provenance = files.iter().any(|f| f == "provenance.gram");
            files.retain(|f| f != "provenance.gram");
            if files != required {
                problems.push(format!(
                    "{}: expected case.gram, diagnostics.gram, frame.gram and input.gram, and optionally provenance.gram, found {files:?}",
                    dir.display()
                ));
                continue;
            }
            if !valid_id(&dir_name) {
                problems.push(format!("{}: case ids are lower-case words joined by hyphens", dir.display()));
            }
            if !seen.insert(dir_name.clone()) {
                problems.push(format!("{}: case id {dir_name} is used twice", dir.display()));
            }

            let case_rows = read_nodes(&dir.join("case.gram"), problems);
            let mut case_features = Vec::new();
            match case_rows.as_slice() {
                [row] if row.id.as_deref() == Some("case") && row.labels == ["Case"] => {
                    if !string_prop(row, "name").is_some_and(|n| !n.is_empty()) {
                        problems.push(format!("{}: case.gram needs a name", dir.display()));
                    }
                    match row.props.get("features") {
                        Some(Value::Array(items)) => {
                            for i in items {
                                if let Value::String(f) = i {
                                    if !features.contains(f) {
                                        problems.push(format!("{}: feature {f} is not in the vocabulary", dir.display()));
                                    }
                                    used_features.insert(f.clone());
                                    case_features.push(f.clone());
                                }
                            }
                        }
                        _ => problems.push(format!("{}: case.gram needs a features array", dir.display())),
                    }
                }
                _ => problems.push(format!("{}: case.gram holds one node (case:Case {{...}})", dir.display())),
            }

            let input = fs::read_to_string(dir.join("input.gram")).unwrap_or_else(|e| {
                problems.push(format!("{}: {e}", dir.display()));
                String::new()
            });
            if input.contains("anon-") {
                problems.push(format!("{}: inputs do not use identifiers starting with anon-", dir.display()));
            }

            let frame = read_frame(&dir.join("frame.gram"), problems);
            let diagnostics = read_diagnostics(&dir.join("diagnostics.gram"), problems);
            for d in &diagnostics {
                if !codes.contains(&d.code) {
                    problems.push(format!("{}: code {} is not in the vocabulary", dir.display(), d.code));
                }
                if !severities.contains(&d.severity) {
                    problems.push(format!("{}: severity {} is not in the vocabulary", dir.display(), d.severity));
                }
                used_codes.insert(d.code.clone());
            }
            let provenance = has_provenance.then(|| read_provenance(&dir.join("provenance.gram"), problems));
            cases.push(Case { id: dir_name, dir, features: case_features, input, frame, diagnostics, provenance });
        }
    }

    for c in codes.difference(&used_codes) {
        problems.push(format!("no case expects the code {c}"));
    }
    for f in features.difference(&used_features) {
        problems.push(format!("no case uses the feature {f}"));
    }
    cases
}

/// One line per row and per diagnostic, so a failure shows what differed.
fn describe(rows: &[Row], diags: &[Diag]) -> String {
    let mut s = String::new();
    for (i, r) in rows.iter().enumerate() {
        let members: Vec<String> = r.members.iter().map(|m| m.to_string()).collect();
        let props = if r.props.is_empty() { String::new() } else { format!(" {:?}", Value::Map(r.props.clone()).to_text()) };
        let _ = writeln!(s, "  row {i}: id={:?} labels={:?}{props} members=[{}]", r.id, r.labels, members.join(","));
    }
    for d in diags {
        let _ = writeln!(s, "  {} {} {}..{}", d.severity, d.code, d.start, d.end);
    }
    s
}

/// Run one case; `Err` holds what differed.
fn run_case(case: &Case) -> Result<(), String> {
    let out = lower(&case.input);
    let actual_diags: Vec<Diag> = out
        .diagnostics
        .iter()
        .map(|d| Diag {
            code: d.code.as_str().to_string(),
            severity: match d.severity {
                gram_frame::Severity::Error => "error".into(),
                gram_frame::Severity::Warning => "warning".into(),
            },
            start: d.span.start,
            end: d.span.end,
        })
        .collect();
    if let Some(d) = out.diagnostics.iter().find(|d| d.help.trim().is_empty()) {
        return Err(format!("the {} diagnostic at {}..{} has no help text", d.code, d.span.start, d.span.end));
    }
    let violations = out.frame.validate();
    if !violations.is_empty() {
        return Err(format!("the frame violates its invariants: {violations:?}"));
    }
    if out.frame.rows() == case.frame.as_slice() && actual_diags == case.diagnostics {
        if let (true, Some(expected)) = (PRODUCES_PROVENANCE, &case.provenance) {
            let text = render_provenance(&out.provenance);
            let actual = lower(&text);
            let mismatch = actual.frame.rows().len() != expected.len() + 1
                || actual.frame.rows().iter().skip(1).zip(expected).any(|(a, e)| a.labels != e.labels || a.props != e.props);
            if mismatch {
                let want = fs::read_to_string(case.dir.join("provenance.gram")).unwrap_or_default();
                return Err(format!("provenance differs\nexpected:\n{want}actual:\n{text}"));
            }
        }
        Ok(())
    } else {
        Err(format!(
            "expected:\n{}actual:\n{}",
            describe(&case.frame, &case.diagnostics),
            describe(out.frame.rows(), &actual_diags)
        ))
    }
}

fn load_skips(problems: &mut Vec<String>) -> BTreeMap<String, String> {
    let mut skips = BTreeMap::new();
    for row in read_nodes(&root().join("tests/skips.gram"), problems) {
        match (string_prop(&row, "case"), string_prop(&row, "reason")) {
            (Some(c), Some(r)) if row.labels == ["Skip"] => {
                skips.insert(c, r);
            }
            _ => problems.push("tests/skips.gram: each skip is (id:Skip {case: ..., reason: \"...\"})".into()),
        }
    }
    skips
}

fn quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[test]
fn corpus() {
    let mut problems = Vec::new();
    let cases = load_cases(&mut problems);
    let skips = load_skips(&mut problems);
    let ids: BTreeSet<&str> = cases.iter().map(|c| c.id.as_str()).collect();
    for c in skips.keys() {
        if !ids.contains(c.as_str()) {
            problems.push(format!("tests/skips.gram skips {c}, which is not a case"));
        }
    }
    assert!(problems.is_empty(), "the corpus is malformed:\n{}", problems.join("\n"));

    let mut results = String::from("// Written by tests/conformance.rs (ADR-005).\n");
    let (mut passed, mut failed, mut skipped, mut na) = (0, 0, 0, 0);
    let mut report = String::new();
    for case in &cases {
        let status;
        if case.features.iter().any(|f| UNSUPPORTED_FEATURES.contains(&f.as_str())) {
            na += 1;
            let _ = writeln!(results, "({}:Result {{language: rust, status: not-applicable}})", case.id);
            continue;
        }
        let outcome = run_case(case);
        match (&outcome, skips.get(&case.id)) {
            (Ok(()), None) => {
                passed += 1;
                status = "passed";
            }
            (Err(e), None) => {
                failed += 1;
                status = "failed";
                let _ = writeln!(report, "FAILED {} ({})\n{e}", case.id, case.dir.display());
            }
            (Err(_), Some(reason)) => {
                skipped += 1;
                let _ = writeln!(results, "({}:Result {{language: rust, status: skipped, reason: {}}})", case.id, quote(reason));
                continue;
            }
            (Ok(()), Some(_)) => {
                failed += 1;
                status = "failed";
                let _ = writeln!(report, "UNEXPECTED PASS {}: remove it from tests/skips.gram", case.id);
            }
        }
        let _ = writeln!(results, "({}:Result {{language: rust, status: {status}}})", case.id);
    }

    let target = root().join("target");
    let _ = fs::create_dir_all(&target);
    let _ = fs::write(target.join("conformance-results.gram"), results);
    println!("conformance: {passed} passed, {failed} failed, {skipped} skipped, {na} not applicable");
    assert!(failed == 0, "{report}");
}
