//! The shared differential document set (ADR-009): the committed file is what the generator produces, every
//! document lowers, and every value form and shape the set promises appears in it.

use gram_frame::{lower, Severity};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::fs;

#[allow(dead_code)]
#[path = "../examples/differential_documents.rs"]
mod generator;

const SET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/differential/documents.jsonl");
const README: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/conformance/differential/README.md");

fn committed() -> Vec<String> {
    fs::read_to_string(SET)
        .expect("the committed set exists")
        .lines()
        .map(|l| serde_json::from_str::<String>(l).expect("each line is a JSON string"))
        .collect()
}

#[test]
fn the_committed_set_is_what_the_generator_produces() {
    let regenerated = generator::jsonl(&generator::generate());
    let committed = fs::read_to_string(SET).expect("the committed set exists");
    assert!(
        regenerated == committed,
        "conformance/differential/documents.jsonl is out of date: run `cargo run --example differential_documents`, \
         then update the digest in conformance/differential/README.md and tell every implementation that runs the set"
    );
}

#[test]
fn the_readme_names_the_set_by_its_digest() {
    let digest: String = Sha256::digest(fs::read(SET).expect("the committed set exists")).iter().map(|b| format!("{b:02x}")).collect();
    let readme = fs::read_to_string(README).expect("the README exists");
    assert!(readme.contains(&digest), "conformance/differential/README.md must record the SHA-256 digest {digest}");
    assert!(readme.contains(&format!("{:#x}", generator::SEED)), "the README must record the seed {:#x}", generator::SEED);
}

#[test]
fn every_document_lowers_to_a_valid_frame() {
    let docs = committed();
    assert_eq!(docs.len(), generator::DOCUMENTS);
    let mut with_error = 0;
    for doc in &docs {
        let out = lower(doc);
        assert!(out.frame.validate().is_empty(), "invalid frame for {doc:?}");
        if out.diagnostics.iter().any(|d| d.severity == Severity::Error) {
            with_error += 1;
        }
    }
    // Most documents contain an error, so that how errors combine is exercised, and many do not.
    assert!(with_error * 2 > docs.len(), "only {with_error} of {} documents have an error", docs.len());
    assert!(with_error * 10 < docs.len() * 9, "{with_error} of {} documents have an error; too few valid ones", docs.len());
}

#[test]
fn every_value_form_and_shape_appears() {
    let seen: BTreeSet<&str> = generator::generate().iter().flat_map(|d| d.tags.iter().copied()).collect();
    let required = [
        // values (ADR-009 2.2)
        "string", "boolean", "decimal", "octal", "hexadecimal", "negative", "negative-zero", "decimal-boundary", "big-integer",
        "big-decimal", "single-quoted", "backtick", "escapes", "symbol", "measurement", "range", "array", "map", "map-repeated-key",
        "tagged-string", "fenced-string", "tagged-fenced-string",
        // shapes
        "node", "anonymous-node", "bracket", "annotated", "header", "chain-1", "chain-2", "chain-3", "arrow-right", "arrow-left",
        "arrow-undirected", "arrow-bidirectional", "member-reference", "member-node", "member-relationship", "member-bracket",
        // text
        "non-ascii", "byte-order-mark", "crlf", "truncated",
    ];
    let missing: Vec<_> = required.iter().filter(|t| !seen.contains(*t)).collect();
    assert!(missing.is_empty(), "the set never uses: {missing:?}");
}

#[test]
fn the_text_properties_have_the_promised_share() {
    let docs = committed();
    let n = docs.len() as f64;
    let share = |pred: &dyn Fn(&str) -> bool| docs.iter().filter(|d| pred(d)).count() as f64 / n;
    let non_ascii = share(&|d| !d.is_ascii());
    assert!((0.05..0.20).contains(&non_ascii), "non-ASCII share {non_ascii}");
    assert!(docs.iter().any(|d| d.starts_with('\u{feff}')));
    assert!(docs.iter().any(|d| d.contains("\r\n")));
    // Most non-ASCII documents are otherwise well formed.
    let uni_valid = docs
        .iter()
        .filter(|d| !d.is_ascii())
        .filter(|d| !lower(d).diagnostics.iter().any(|x| x.severity == Severity::Error))
        .count();
    assert!(uni_valid > 0, "no non-ASCII document lowers without an error");
}
