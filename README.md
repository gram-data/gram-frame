# gram-frame

The semantic layer of the [gram](https://github.com/gram-data/tree-sitter-gram) notation: a flat, graph-neutral element table (**the frame**), a derived graph classification view, the lowering algorithm that produces the frame from a syntax tree, diagnostics with remediation help, syntax provenance, a language-neutral conformance corpus, and the `gram-frame` CLI.

## Architecture

`gram-frame` sits as **Layer 2** in a three-layer stack:

1. **Syntactic authority ([tree-sitter-gram](https://github.com/gram-data/tree-sitter-gram)):** concrete syntax tree (CST).
2. **Semantic layer (`gram-frame`):** lowers the CST with [gram-value](https://github.com/gram-data/gram-value) property values into a flat, graph-neutral table of pattern rows (`id`, `labels`, `props`, `members`), resolving document-wide identifiers, detecting conflicts and cycles, recording syntax provenance, and offering a derived graph view (`graph::classify`) for `frame`, `node`, `annotation`, `relationship`, `path`, and `sub-graph`.
3. **Direct-to-frame / profile parsers:** downstream loaders (such as property-graph subsets like `relate-gram`) that conform to the frame rules and apply consumer profiles on top.

## Library usage

```rust
use gram_frame::{lower, graph::{classify, GraphClass}};

let out = lower("(a:Person {name: \"Ada\"})-[:KNOWS]->(b:Person)");
assert!(out.diagnostics.is_empty());
assert!(out.frame.validate().is_empty());

assert_eq!(
    classify(&out.frame),
    [GraphClass::Frame, GraphClass::Relationship, GraphClass::Node, GraphClass::Node]
);
```

### The frame is not a tree

A row's `members` are row handles, not nested rows. One row can be a member of several rows, and can appear twice in one row's `members`; the only containment rule is that no row reaches itself (the other table invariants, such as in-range handles and a memberless row 0, still hold). The frame is a directed acyclic graph of rows. Walk it with a visited set or memoize per handle, because treating members as children visits a shared row once per path and the unfolded size can be exponential. Handle order says nothing about depth, and parents are not recorded. A row is an atomic pattern (no members), one member (provisionally an annotated pattern, ADR-012 4.4) or a general pattern (two or more); `graph::classify` refines that. The model is in [ADR-012](design/adr/ADR-012-frame-data-model-and-arity-view.md).

## Command-line tool (`gram-frame`)

Run from a checkout with Cargo:

```bash
# Check files, directories, stdin, or an inline expression
cargo run -p gram-frame-cli -- check file.gram
cargo run -p gram-frame-cli -- check -e '(a)-[:K]->(b)'
cargo run -p gram-frame-cli -- check --profile property-graph file.gram
cargo run -p gram-frame-cli -- check --strict --json file.gram

# Inspect the frame as a text table, JSON, or conformance corpus gram notation
cargo run -p gram-frame-cli -- table file.gram
cargo run -p gram-frame-cli -- table --graph --provenance file.gram
cargo run -p gram-frame-cli -- table --format gram file.gram

# Install, check, list, or remove the bundled agent skill
cargo run -p gram-frame-cli -- skill install
cargo run -p gram-frame-cli -- skill install --here --agent agents
```

## Conformance corpus and tests

The language-neutral conformance corpus lives under [`conformance/`](conformance/) (format in [ADR-005](design/adr/ADR-005-conformance-case-format.md)).

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings

# Optional 50k-node release benchmark
cargo test --release --test scale -- --ignored --nocapture

# Validate corpus expectation files with the gram CLI (from tree-sitter-gram)
gram lint --strict conformance/vocabulary.gram $(find conformance -name frame.gram -o -name diagnostics.gram -o -name case.gram)
```

## Design documents

- **RFCs:** [`design/rfc/README.md`](design/rfc/README.md) ([RFC-001](design/rfc/RFC-001-frame-model-and-semantics.md) accepted; [RFC-002](design/rfc/RFC-002-doc-comments-as-annotations.md) in review)
- **ADRs:** [`design/adr/README.md`](design/adr/README.md) (ADR-001 through ADR-006 accepted)
- **Notes:** [`design/notes/2026-11-16-layers-and-the-frame.md`](design/notes/2026-11-16-layers-and-the-frame.md)

## License

[MIT](LICENSE)
