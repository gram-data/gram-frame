//! Input handling, output formats, and exit codes of the command (ADR-006 2.2, 2.3).

use std::fs;
use std::io::Write;
use std::process::{Command, Output, Stdio};

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_gram-frame"))
}

fn run(args: &[&str]) -> Output {
    bin().args(args).output().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn stderr(o: &Output) -> String {
    String::from_utf8_lossy(&o.stderr).into_owned()
}

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("gram-frame-cli-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_clean_expression_exits_zero_and_prints_nothing() {
    let o = run(&["check", "-e", "(a:A)-[:R]->(b:B)"]);
    // Both endpoints are references: warnings only.
    assert_eq!(o.status.code(), Some(0));
    let o = run(&["check", "-e", "(a)"]);
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(stdout(&o), "");
}

#[test]
fn an_error_exits_one_with_a_located_line() {
    let o = run(&["check", "-e", "(a {x: 1})\n(a {x: 2})"]);
    assert_eq!(o.status.code(), Some(1));
    assert_eq!(
        stdout(&o),
        "-e:2:1: error[duplicate-definition]: \"a\" is already defined\n  help: \"a\" was first defined on line 1. To refer to it, write only the identifier; to define another element, use a different identifier.\n  related: -e:1:1: first defined here\n"
    );
}

#[test]
fn text_columns_count_characters() {
    // `é` is two bytes, so the second pattern starts at character column 14, not byte column 15.
    let o = run(&["check", "-e", "(a {s: \"é\"}) (a {s: 2})"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).starts_with("-e:1:14: error[duplicate-definition]"), "{}", stdout(&o));
}

#[test]
fn strict_makes_warnings_fail_the_exit_status() {
    let o = run(&["check", "-e", "(a)-[:K]->(b)"]);
    assert_eq!(o.status.code(), Some(0));
    assert!(stdout(&o).contains("warning[unresolved-reference]"));
    let o = run(&["check", "--strict", "-e", "(a)-[:K]->(b)"]);
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn json_uses_the_gram_lint_envelope() {
    let o = run(&["check", "--json", "-e", "(a {s: \"é\"}) (a {s: 2})"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v["schema_version"], 1);
    assert!(v["tool"].as_str().unwrap().starts_with("gram-frame/"));
    let d = &v["files"][0]["diagnostics"][0];
    assert_eq!(d["rule"], "duplicate-definition");
    assert_eq!(d["code"], "duplicate-definition");
    assert_eq!(d["severity"], "error");
    assert!(d["help"].as_str().unwrap().contains("first defined on line 1"));
    // UTF-16 units: `é` is one unit.
    assert_eq!(d["range"]["start"]["character"], 13);
}

#[test]
fn standard_input_is_reported_as_dash() {
    let mut child = bin().args(["check"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(b"(a {x: 1})(a {x: 2})").unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).starts_with("-:1:11:"));
}

#[test]
fn directories_are_searched_in_order_skipping_hidden_entries() {
    let dir = scratch("dirs");
    fs::write(dir.join("b.gram"), "(x)").unwrap();
    fs::write(dir.join("a.gram"), "(x)").unwrap();
    fs::write(dir.join("notes.txt"), "(x)(x {k: 1})").unwrap();
    fs::create_dir(dir.join(".hidden")).unwrap();
    fs::write(dir.join(".hidden/h.gram"), "(x)(x {k: 1})").unwrap();
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("sub/c.gram"), "(x)").unwrap();
    let o = run(&["table", "--format", "json", dir.to_str().unwrap()]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let paths: Vec<_> = v["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap().rsplit('/').next().unwrap().to_string()).collect();
    assert_eq!(paths, ["a.gram", "b.gram", "c.gram"]);
    assert_eq!(o.status.code(), Some(0));
}

#[test]
fn a_missing_file_exits_two_and_the_others_are_still_checked() {
    let dir = scratch("missing");
    fs::write(dir.join("a.gram"), "(x {k: 1})(x {k: 2})").unwrap();
    let o = run(&["check", dir.join("a.gram").to_str().unwrap(), dir.join("nope.gram").to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stdout(&o).contains("duplicate-definition"));
    assert!(stderr(&o).contains("nope.gram"));
}

#[test]
fn table_text_lists_the_rows_with_a_file_header() {
    let o = run(&["table", "-e", "{t: 1}\n(a:A {n: 2})-[r:R]->(b)"]);
    let out = stdout(&o);
    assert!(out.starts_with("==> -e <==\nrow  id"), "{out}");
    assert!(!out.contains("class"), "{out}");
    // The diagnostics go to standard error.
    assert!(stderr(&o).contains("unresolved-reference"));

    let og = run(&["table", "--graph", "-e", "{t: 1}\n(a:A {n: 2})-[r:R]->(b)"]);
    let outg = stdout(&og);
    assert!(outg.starts_with("==> -e <==\nrow  class"), "{outg}");
    assert!(outg.contains("relationship"));
    assert!(outg.contains("frame"));
}

#[test]
fn table_text_quotes_non_symbol_ids_and_labels() {
    let o = run(&["table", "-e", "(`-`:`L 1`)\n(:Plain)"]);
    let out = stdout(&o);
    assert!(out.contains("`-`"), "{out}");
    assert!(out.contains(":`L 1`"), "{out}");
    // Anonymous row still shows bare `-`, distinct from `` `-` ``.
    assert!(out.lines().any(|l| l.contains("  -  ") && l.contains(":Plain")), "{out}");
}

#[test]
fn table_provenance_adds_columns() {
    let o = run(&["table", "--provenance", "-e", "(a)-[:K]->(b)"]);
    let out = stdout(&o);
    assert!(out.contains("spelling"), "{out}");
    assert!(out.contains("single/forward"), "{out}");
}

#[test]
fn table_json_carries_rows_and_provenance_fields() {
    let o = run(&["table", "--format", "json", "--provenance", "-e", "(a:A {n: 1})"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let row = &v["files"][0]["rows"][1];
    assert_eq!(row["id"], "a");
    assert!(row.get("class").is_none());
    assert_eq!(row["props"], "{n: 1}");
    assert_eq!(row["spelling"], "node");
    assert_eq!(row["span"], serde_json::json!([0, 12]));

    let og = run(&["table", "--format", "json", "--graph", "-e", "(a:A {n: 1})"]);
    let vg: serde_json::Value = serde_json::from_str(&stdout(&og)).unwrap();
    assert_eq!(vg["files"][0]["rows"][0]["class"], "frame");
    assert_eq!(vg["files"][0]["rows"][1]["class"], "node");
}

#[test]
fn gram_format_quotes_names_and_names_the_frame_row() {
    let o = run(&["table", "--format", "gram", "-e", "{h: 1}\n(`a b`:`L 1`)\n[:Note | `a b`]"]);
    let out = stdout(&o);
    assert_eq!(out, "{h: 1}\n(`a b`:`L 1`)\n[anon-2:Note | `a b`]\n");
}

#[test]
fn gram_format_refuses_identifiers_it_cannot_represent() {
    let o = run(&["table", "--format", "gram", "-e", "(anon-5)"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(stderr(&o).contains("anon-"));
    assert_eq!(stdout(&o), "");
}

#[test]
fn gram_format_takes_one_document() {
    let dir = scratch("two");
    fs::write(dir.join("a.gram"), "(x)").unwrap();
    fs::write(dir.join("b.gram"), "(y)").unwrap();
    let o = run(&["table", "--format", "gram", dir.to_str().unwrap()]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn profile_flag_runs_property_graph_in_check_and_table() {
    let o = run(&["check", "--profile", "property-graph", "-e", "(a:A)-[:R]-(b:B)"]);
    assert_eq!(o.status.code(), Some(1));
    assert!(stdout(&o).contains("error[pg.arrow-direction]"), "{}", stdout(&o));

    let oj = run(&["check", "--profile", "property-graph", "--json", "-e", "(a:A)-[:R]-(b:B)"]);
    assert_eq!(oj.status.code(), Some(1));
    let v: serde_json::Value = serde_json::from_str(&stdout(&oj)).unwrap();
    assert_eq!(v["files"][0]["diagnostics"][0]["code"], "pg.arrow-direction");

    let ot = run(&["table", "--profile", "property-graph", "-e", "(a:A)-[:R]-(b:B)"]);
    assert_eq!(ot.status.code(), Some(1));
    assert!(stderr(&ot).contains("error[pg.arrow-direction]"), "{}", stderr(&ot));

    let bad = run(&["check", "--profile", "nope", "-e", "(a:A)"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(stderr(&bad).contains("unknown profile"), "{}", stderr(&bad));
}

#[test]
fn an_expression_and_paths_together_are_a_usage_error() {
    let o = run(&["check", "-e", "(a)", "file.gram"]);
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn text_output_lists_related_locations() {
    let o = run(&["check", "-e", "(a {k: 1})\n(a {k: 2})"]);
    assert!(stdout(&o).contains("\n  related: -e:1:1: first defined here\n"), "{}", stdout(&o));
    let o = run(&["check", "-e", "(a {k: 1, k: 2})"]);
    assert!(stdout(&o).contains("  related: -e:1:5: first written here"), "{}", stdout(&o));
}

#[test]
fn json_adds_focus_related_and_dropped_where_a_diagnostic_has_them() {
    let o = run(&["check", "--json", "-e", "(a {k: \"é\"})\n(b)-[a:K]->(c)"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let d = &v["files"][0]["diagnostics"][0];
    assert_eq!(d["code"], "duplicate-definition");
    assert_eq!(d["dropped"], "arrow");
    assert_eq!(d["focus_range"]["start"], serde_json::json!({"line": 1, "character": 5}));
    assert_eq!(d["related"][0]["message"], "first defined here");
    assert_eq!(d["related"][0]["range"]["start"], serde_json::json!({"line": 0, "character": 0}));
    // The shared fields keep their `gram lint --json` names and order, and a diagnostic with no extras has none.
    let o = run(&["check", "--json", "-e", "(a)-[:K]->(b)"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let d = v["files"][0]["diagnostics"][0].as_object().unwrap();
    assert!(!d.contains_key("related") && !d.contains_key("focus_range") && !d.contains_key("dropped"));
}

#[test]
fn provenance_shows_brackets_tag_spans_and_array_items() {
    let o = run(&["table", "--provenance", "-e", "(a)-[r:R]->(b)"]);
    assert!(stdout(&o).contains("brackets"), "{}", stdout(&o));
    assert!(stdout(&o).contains("4..9"), "{}", stdout(&o));

    let src = "(n {xs: [1, \"a\"], d: date`2024-01-01`})-[r:R]->(m:M)";
    let o = run(&["table", "--format", "json", "--provenance", "-e", src]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let rows = v["files"][0]["rows"].as_array().unwrap();
    let rel = rows.iter().find(|r| r["id"] == "r").unwrap();
    assert!(rel["arrow"]["brackets"].is_array());
    assert!(rel["arrow"]["span"].is_array());
    let n = rows.iter().find(|r| r["id"] == "n").unwrap();
    let props = n["props_provenance"].as_array().unwrap();
    let xs = props.iter().find(|p| p["key"] == "xs").unwrap();
    assert_eq!(xs["array_items"][1]["node_kind"], "string_literal");
    let o = run(&["table", "--format", "json", "--provenance", "-e", "(n {m: {a: 1, b: [2, \"x\"]}})"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let m = &v["files"][0]["rows"][1]["props_provenance"][0];
    assert_eq!(m["map_entries"][0]["key"], "a");
    assert_eq!(m["map_entries"][1]["array_items"][1]["node_kind"], "string_literal");
    let d = props.iter().find(|p| p["key"] == "d").unwrap();
    assert!(d["tag_span"].is_array());
    let o = run(&["table", "--format", "json", "--provenance", "-e", "(n {xs: [md`x`, 1]})"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let items = &v["files"][0]["rows"][1]["props_provenance"][0]["array_items"];
    assert_eq!(items[0]["tag_span"], serde_json::json!([9, 11]));
    assert!(items[1].get("tag_span").is_none());
}

#[test]
fn a_leading_byte_order_mark_is_not_counted_in_printed_columns() {
    let dir = scratch("bom");
    let path = dir.join("bom.gram");
    fs::write(&path, "\u{feff}(a:N)\n(a:M)").unwrap();
    let o = run(&["check", path.to_str().unwrap()]);
    assert!(stdout(&o).contains("bom.gram:2:1:"), "{}", stdout(&o));
    fs::write(&path, "\u{feff}(a {k: 1, k: 2})").unwrap();
    let o = run(&["check", path.to_str().unwrap()]);
    assert!(stdout(&o).contains("bom.gram:1:11:"), "{}", stdout(&o));
    let o = run(&["check", "--json", path.to_str().unwrap()]);
    assert!(stdout(&o).contains("\"character\": 10"), "{}", stdout(&o));
}

#[test]
fn provenance_json_lists_multiline_string_spans_even_for_dropped_elements() {
    let src = "(a {s: ```\nt\n```, k: 1, k: 2})";
    let o = run(&["table", "--format", "json", "--provenance", "-e", src]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert_eq!(v["files"][0]["string_spans"], serde_json::json!([[7, 16]]));
    let o = run(&["table", "--format", "json", "-e", src]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert!(v["files"][0].get("string_spans").is_none());
}

#[test]
fn provenance_json_shows_record_span_and_mentions() {
    let o = run(&["table", "--format", "json", "--provenance", "-e", "{}\n(a)\n(a:N)"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    let rows = v["files"][0]["rows"].as_array().unwrap();
    assert_eq!(rows[0]["record_span"], serde_json::json!([0, 2]));
    assert!(rows[0].get("mentions").is_none());
    assert!(rows[1].get("record_span").is_none());
    assert_eq!(rows[1]["mentions"], serde_json::json!([[3, 6], [7, 12]]));
    let o = run(&["table", "--format", "json", "--provenance", "-e", "(a:N)"]);
    let v: serde_json::Value = serde_json::from_str(&stdout(&o)).unwrap();
    assert!(v["files"][0]["rows"][0].get("record_span").is_none());
}
