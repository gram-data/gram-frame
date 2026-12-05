//! Generates `conformance/differential/documents.jsonl`, the shared set of random documents that every
//! implementation of the frame runs against the reference (ADR-009).
//!
//! ```text
//! cargo run --example differential_documents            # rewrite the committed set
//! cargo run --example differential_documents -- out.jsonl
//! ```
//!
//! The set is deterministic: the same seed gives the same bytes, and `tests/differential_set.rs` fails when the
//! committed file and this generator disagree. Changing the generator therefore means regenerating the file, updating
//! its digest in `conformance/differential/README.md`, and telling every implementation that runs the set.
//!
//! Documents are small and most of them contain at least one error, so that how errors combine is exercised.
//! The generator also reports, per document, the features it used (`Doc::tags`), which the test uses to check that
//! every value form and shape of ADR-009 2.2 appears in the set.

use std::collections::BTreeSet;
use std::io::Write as _;

/// The number of documents in the set (ADR-009 2.1).
pub const DOCUMENTS: usize = 10_000;
/// The seed of the set, recorded in `conformance/differential/README.md`.
pub const SEED: u64 = 0x6772_616d_0001;

/// Identifiers come from a pool of 8, so duplicates, restating arrows and unresolved references are common.
const IDS: [&str; 8] = ["a", "b", "c", "d", "r", "s", "p", "q"];
/// The pool used by documents with non-ASCII text: accented Latin, Cyrillic and CJK identifiers beside ASCII ones.
const IDS_UNI: [&str; 8] = ["é", "ñ", "日本", "ж", "a", "b", "r", "s"];
const LABELS: [&str; 3] = ["A", "B", "R"];
const LABELS_UNI: [&str; 3] = ["É", "語", "R"];

/// One literal value, the tag that records it, and whether it is only used in documents with non-ASCII text.
/// Every literal form of section 2 of `gram-value`'s `spec/values.md` appears here.
const VALUES: &[(&str, &str)] = &[
    ("string", "\"s\""),
    ("boolean", "true"),
    ("decimal", "1"),
    ("decimal", "2.5"),
    ("octal", "010"),
    ("octal", "042"),
    ("hexadecimal", "0x1F"),
    ("negative", "-5"),
    ("negative", "-1.5"),
    ("negative-zero", "-0"),
    ("decimal-boundary", "1.50"),
    ("big-integer", "9223372036854775808"),
    ("big-integer", "0xFFFFFFFFFFFFFFFFFF"),
    ("big-decimal", "0.10000000000000000001"),
    ("single-quoted", "'q'"),
    ("backtick", "`b`"),
    ("escapes", "\"a\\nb\\t\\\"c\\\"\""),
    ("symbol", "sym"),
    ("measurement", "5kg"),
    ("measurement", "5.5kg"),
    ("measurement", "-3kg"),
    ("range", "1..3"),
    ("range", "1..2km"),
    ("array", "[1, 2]"),
    ("array", "[1, \"x\", true]"),
    ("map", "{k: 1}"),
    ("map", "{a: 1, b: \"x\"}"),
    ("map-repeated-key", "{k: 1, k: 2}"),
    ("tagged-string", "date`2024-01-15`"),
    ("fenced-string", "```\nbody\n```"),
    ("tagged-fenced-string", "md```\nbody\n```"),
];
/// Values with non-ASCII text, used only by the documents that have it.
const VALUES_UNI: &[&str] = &["\"日本語\"", "\"café\"", "\"😀\"", "'ж'"];

/// A deterministic generator (splitmix64): the set must not depend on a library's version of a random sequence.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
    fn chance(&mut self, p: f64) -> bool {
        ((self.next() >> 11) as f64 / (1u64 << 53) as f64) < p
    }
    fn pick<'a, T: ?Sized>(&mut self, xs: &[&'a T]) -> &'a T {
        xs[self.below(xs.len())]
    }
}

/// One generated document and the features it used.
pub struct Doc {
    /// The document text.
    pub text: String,
    /// Features used, before any truncation: value forms, shapes and text properties (ADR-009 2.2).
    pub tags: BTreeSet<&'static str>,
}

struct Gen<'r> {
    rng: &'r mut Rng,
    uni: bool,
    tags: BTreeSet<&'static str>,
}

impl Gen<'_> {
    fn ids(&self) -> &'static [&'static str; 8] {
        if self.uni {
            &IDS_UNI
        } else {
            &IDS
        }
    }
    fn id(&mut self) -> &'static str {
        let ids = self.ids();
        ids[self.rng.below(ids.len())]
    }
    fn maybe_id(&mut self, p: f64) -> &'static str {
        if self.rng.chance(p) {
            self.id()
        } else {
            ""
        }
    }
    fn label(&mut self) -> &'static str {
        let labels = if self.uni { &LABELS_UNI } else { &LABELS };
        labels[self.rng.below(labels.len())]
    }

    fn value(&mut self) -> String {
        if self.uni && self.rng.chance(0.3) {
            self.tags.insert("non-ascii");
            return VALUES_UNI[self.rng.below(VALUES_UNI.len())].to_string();
        }
        let (tag, text) = VALUES[self.rng.below(VALUES.len())];
        self.tags.insert(tag);
        text.to_string()
    }

    fn record(&mut self) -> String {
        if self.rng.chance(0.5) {
            return String::new();
        }
        let n = [0, 1, 1, 2, 3][self.rng.below(5)];
        let mut entries = Vec::new();
        for _ in 0..n {
            let key = ["x", "y", "z"][self.rng.below(3)];
            entries.push(format!("{key}: {}", self.value()));
        }
        format!(" {{{}}}", entries.join(", "))
    }

    fn labels(&mut self) -> String {
        let n = [0, 0, 1, 2][self.rng.below(4)];
        (0..n).map(|_| format!(":{}", self.label())).collect()
    }

    fn node(&mut self) -> String {
        self.tags.insert("node");
        let id = self.maybe_id(0.7);
        if id.is_empty() {
            self.tags.insert("anonymous-node");
        }
        format!("({id}{}{})", self.labels(), self.record())
    }

    fn arrow(&mut self) -> String {
        let id = self.maybe_id(0.5);
        let inner = format!("{id}{}{}", self.labels(), self.record());
        let (forms, bare): (&[&str], &[&str]) = (&["-[%]->", "<-[%]-", "-[%]-", "<-[%]->", "-[%]->"], &["-->", "<--", "--", "<-->"]);
        let form = if inner.is_empty() { self.rng.pick(bare) } else { self.rng.pick(forms) };
        let tag = match form {
            "-[%]->" | "-->" => "arrow-right",
            "<-[%]-" | "<--" => "arrow-left",
            "-[%]-" | "--" => "arrow-undirected",
            _ => "arrow-bidirectional",
        };
        self.tags.insert(tag);
        form.replace('%', &inner)
    }

    fn rel(&mut self) -> String {
        let hops = [1, 1, 1, 2, 3][self.rng.below(5)];
        self.tags.insert(["chain-1", "chain-2", "chain-3"][hops - 1]);
        let mut s = self.node();
        for _ in 0..hops {
            s.push_str(&self.arrow());
            s.push_str(&self.node());
        }
        s
    }

    /// Brackets nest at most 3 levels, so the set stays far below the depth limit (ADR-010).
    fn bracket(&mut self, depth: usize) -> String {
        self.tags.insert("bracket");
        let mut members = Vec::new();
        for _ in 0..[0, 1, 2, 3][self.rng.below(4)] {
            let t = self.rng.below(100);
            members.push(if t < 40 {
                self.tags.insert("member-reference");
                self.id().to_string()
            } else if t < 60 || depth > 1 {
                self.tags.insert("member-node");
                self.node()
            } else if t < 80 {
                self.tags.insert("member-bracket");
                self.bracket(depth + 1)
            } else {
                self.tags.insert("member-relationship");
                self.rel()
            });
        }
        let body = format!("{}{}{}", self.maybe_id(0.7), self.labels(), self.record());
        if members.is_empty() {
            format!("[{body}]")
        } else {
            format!("[{body} | {}]", members.join(", "))
        }
    }

    fn annotated(&mut self) -> String {
        self.tags.insert("annotated");
        let mut s = String::new();
        if self.rng.chance(0.4) {
            s.push_str(&format!("@@{}:{} ", self.id(), self.label()));
        }
        for _ in 0..[1, 2][self.rng.below(2)] {
            let v = ["1", "\"v\"", "true"][self.rng.below(3)];
            s.push_str(&format!("@{}({v}) ", ["k", "l"][self.rng.below(2)]));
        }
        s.push_str(&if self.rng.chance(0.5) { self.node() } else { self.rel() });
        s
    }

    fn document(&mut self) -> String {
        let mut out = Vec::new();
        if self.rng.chance(0.3) {
            self.tags.insert("header");
            out.push(format!("{{h: 1{}}}", ["", ", h: 2", ", g: {k: 1, k: 2}"][self.rng.below(3)]));
        }
        for _ in 0..[1, 2, 3, 4, 6][self.rng.below(5)] {
            let t = self.rng.below(100);
            out.push(if t < 30 {
                self.node()
            } else if t < 60 {
                self.rel()
            } else if t < 85 {
                self.bracket(0)
            } else {
                self.annotated()
            });
        }
        let crlf = self.rng.chance(0.02);
        if crlf {
            self.tags.insert("crlf");
        }
        out.join(if crlf { "\r\n" } else { "\n" })
    }
}

/// Generate the set: `DOCUMENTS` documents, in order, from `SEED`.
pub fn generate() -> Vec<Doc> {
    let mut rng = Rng(SEED);
    (0..DOCUMENTS)
        .map(|_| {
            let uni = rng.chance(0.10);
            let mut g = Gen { rng: &mut rng, uni, tags: BTreeSet::new() };
            if uni {
                g.tags.insert("non-ascii");
            }
            let mut text = g.document();
            let mut tags = std::mem::take(&mut g.tags);
            if rng.chance(0.01) {
                tags.insert("byte-order-mark");
                text.insert(0, '\u{feff}');
            }
            if rng.chance(0.05) && !text.is_empty() {
                // Truncated at a random character: syntax errors.
                let cut = text.char_indices().nth(rng.below(text.chars().count())).map_or(0, |(i, _)| i);
                text.truncate(cut);
                tags.insert("truncated");
            }
            Doc { text, tags }
        })
        .collect()
}

/// The set as JSON Lines: one JSON string per line, with a final newline.
pub fn jsonl(docs: &[Doc]) -> String {
    let mut out = String::new();
    for d in docs {
        out.push_str(&serde_json::to_string(&d.text).expect("a string serializes"));
        out.push('\n');
    }
    out
}

#[allow(dead_code)] // `tests/differential_set.rs` includes this file as a module and does not run `main`.
fn main() {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| format!("{}/conformance/differential/documents.jsonl", env!("CARGO_MANIFEST_DIR")));
    let text = jsonl(&generate());
    if let Some(dir) = std::path::Path::new(&path).parent() {
        std::fs::create_dir_all(dir).expect("create the output directory");
    }
    std::fs::File::create(&path).and_then(|mut f| f.write_all(text.as_bytes())).expect("write the set");
    eprintln!("wrote {DOCUMENTS} documents ({} bytes) to {path}", text.len());
}
