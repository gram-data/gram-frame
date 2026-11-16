# Layers for gram: a syntactic parser, a semantic parser, and a frame

Date: 2026-11-16. A freeform, non-binding note that records a long design conversation, so that the
decisions, the evidence and the open questions are in one place when this repository starts. It cites
spikes that live in the relate-gram repository (see 7).

## 1. Terms

- **gram** is a text notation for graph-shaped data. A file holds an optional leading record (metadata),
  then patterns: nodes `(a:Person {name: "Ada"})`, relationships `(a)-[:KNOWS]->(b)`, annotations
  `@k(v) (a)`, and subject patterns `[s | a, b]`. Comments are `//`, and doc comments are `/** ... */`.
- A **pattern** is a value plus an ordered list of member patterns; in gram the value is a **subject**
  (an optional identifier, labels, and a record of properties). `Pattern<Subject>` is the canonical data
  structure that gram's notation writes. Arrow kinds and the choice of `[a]` over `(a)` are style and are
  not part of that model.
- **tree-sitter-gram** is the grammar of gram, written for tree-sitter, and it produces a concrete syntax
  tree (CST). Its repository's own `AGENTS.md` calls `grammar.js` the authoritative grammar, so it is the
  practical authority for syntax. There is no separate `gram-spec` repository.
- **gram-value** is a library of gram's property values (eleven kinds, one canonical text), in Rust,
  TypeScript, Python, Go and Swift, checked against one shared corpus.
- **relate-gram** is a loader and exporter between gram files and the Relate graph database. It is the
  first consumer that made these questions concrete.

## 2. How the conversation started

relate-gram needs a conformance collection so that implementations in other languages can be tested
against the Rust one (RFC-005 and ADR-015 in that repository). Expected results were to be written in
gram, and read with the gram libraries that pattern-rs publishes for Rust, npm and Python. That led to
three different needs, which are easy to confuse:

1. **A test runner reading expectation files.** It needs exact values and loud failure on a malformed
   file. It does not need positions or arrow kinds.
2. **Implementations under test.** A relate-gram port must produce the right diagnostics, with
   positions, from a gram input. It needs a faithful reader.
3. **Conformance of gram's own semantics.** What a repeated key means, what a duplicate definition is,
   how a path lowers. Nothing defines these today.

The immediate need is the first. The ecosystem lacks the third, and this note is mostly about it.

## 3. Evidence

**The pattern-rs readers (relate-gram's SPIKE-006).** `relateby-gram`, `@relateby/gram` and
`relateby.gram` (0.7.2) read the shape of a conformance case file correctly: a leading doc comment, a
header record holding a map and an array, labeled nodes, typed values (integers and decimals kept apart,
tagged strings), identifiers, paths. They are not a faithful reader of gram:

- repeated keys are merged silently, and a fenced tag is dropped silently;
- arrow family and direction are lost (`-->`, `--`, `<-->`, `==>`, `~~>` read the same);
- `(a::Label)` is a syntax error although the grammar accepts it;
- an annotation's map value becomes a string whose key order varies between runs;
- integers beyond 64 bits are an error pointing at the record, not the value, and no value has a position;
- TypeScript turns `1.0` into `1` and cannot read integers above 2^53; the Python distribution declares
  `<3.14`;
- pattern-rs has its own value model, separate from gram-value.

Some of this is by design: tree-sitter-gram's docs say arrow kind is not preserved once lowered to
`Pattern<V>`, and that a consumer who needs it must keep the syntax tree from the parse phase. That
syntax-preserving layer does not exist as a library.

**A typed layer over the CST (SPIKE-007).** A Rust prototype of about 950 lines lowers the
tree-sitter-gram tree into typed elements with gram-value values, byte spans on every part, arrow family
and direction, `:` versus `::`, repeated keys, annotations and doc comments, plus a `Pattern<Subject>`
projection with a source map. It closes every SPIKE-006 gap. relate-gram's strict-subset rules, written as
a policy of about 190 lines over that typed document alone, reproduce 67 of its 71 invalid fixtures
exactly (code, line, column, byte offset). Four are out of scope: three identity rules that need a
graph-level resolver, and one invalid-UTF-8 input. Parsing and lowering a 3.1 MB file of 50,000 nodes
took 231 ms in a release build. What the first run missed taught what the layer needs: spans for tokens
and identifiers (not just patterns), the grammar node kind a value came from (octal is a spelling that
`Value` forgets), and a clear line between gram-level checks and consumer policy.

**What tree-sitter is for.** Its documentation describes an incremental parser generator for editors:
general, fast on every keystroke, robust to syntax errors, dependency-free. It advises writing trees that
show the language's structure and not copying a specification's grammar. It says nothing about validation
versus parsing, semantic constraints, or use as a canonical parser. In practice, a tree-sitter grammar is
lenient: gram files with repeated keys parse cleanly, and malformed input yields MISSING nodes, so strictness
has to be added above it (no ERROR or MISSING nodes, plus lint rules).

**What gram leaves undecided.** tree-sitter-gram's `docs/gram-reference.md` lists as open issues: the
canonical lowering of a multi-hop path, the document root representation, forward-reference mechanics,
and error handling for malformed input, duplicate definitions and self-reference. This is why several
lowerings disagree: pattern-rs reads `(a)-[:R]->(b)-[:S]->(c)` as a relationship `S` whose first element
is the relationship `R`, while the grammar's README documents the flat form `[ | [R | a, b], [S | b, c] ]`.

## 4. The design

Three layers.

1. **Syntactic authority: tree-sitter-gram.** Produces the CST. Its grammar packages stay free of value
   semantics.
2. **Semantic gram (continuing pattern-rs's `042-gram-cst-parser`).** Universal semantics, with
   restrictions that can be tightened later (eventually schema-based). It builds on the tree-sitter CST and
   produces an augmented CST: typed elements, gram-value values, positions, and diagnostics, both
   syntactic and semantic. The CST is not convenient for user-level code but is ideal for diagnostics.
3. **Direct-to-frame parsers.** Parsers that go straight to a frame, must conform with layer 2, and may
   support only part of the grammar (relate-gram's is a strict subset). Operationally, a tool can use
   layer 3 and escalate to layer 2 for linting and diagnostics.

**The frame (`gram-frame`).** A single flat table of elements. Because every element is a row keyed by
identity, the table forces identity reconciliation, and the natural subsets of element classes follow from
the arity of the member list. The recursive `Pattern` stays elegant for consumers who want it, and it hides
the semantic structures (nodes, relationships, annotations, paths, sub-graphs) that other consumers then
reverse-engineer: relate-gram's loader builds node and relationship tables, and pattern-rs classifies
patterns after parsing (`GNode`, `GRelationship`, `GWalk`, `GAnnotation`, `GOther`). A flat table is also a
better cross-language target than a recursive structure.

**Tightening it: an explicit classification column.** A generic pattern frame lets members be added
freely, so a node could become a relationship by gaining two member references, and the reverse. Checking
a row's type by counting its members and checking their types is laborious; checking that a path is a
chain of relationships whose members are nodes means enumerating everything. The frame therefore
carries a column that pins each element's class, and the class is fixed when the row is created.
Candidate classes, to be decided in the specification: node (no members), annotation (one member),
relationship (two member nodes), path (a chain of relationships), sub-graph (other collections).

**Layer 2 owns the frame.** "Layer 3 must conform with layer 2" is testable only if layer 2 defines how the
augmented CST projects to a frame, so layer 2 specifies both the diagnostics and that projection, and
layer 3 parsers are alternative producers of the same frame. The conformance corpus is then "gram text to
frame, plus diagnostics", with expected frames written in gram (a flat list of subject patterns whose
members are references).

## 5. Decisions

- tree-sitter-gram is the practical authority for syntax; there is no separate specification repository.
- pattern-rs's `042-gram-cst-parser` continues as **semantic-gram**.
- The frame is **gram-frame**, with an explicit element classification column, as defined above.
- This repository, `gram-frame`, holds the frame and the semantic parser.
- gram-value may later be collapsed into a shared monorepo with these.
- The immediate quest is the first need of section 2, the conformance runner for relate-gram, which can
  proceed with the existing libraries plus `gram lint --strict`. The semantic layer is the larger, longer
  piece.

## 6. Open questions

- **Semantic rules to decide first** (they are layer 2's specification): are duplicate definitions an
  error or a merge; how forward references resolve; whether anonymous elements get surrogate keys; whether
  members are ordered; what a single-member pattern means besides an annotation; whether a subject pattern
  with two members is a relationship by arity (relate-gram rejects it as policy).
- **The class set and the transition rules** of the classification column, including how a path is
  represented (a row listing relationship rows, or only the relationship rows).
- **Profiles**: how tightened restrictions (a schema, or relate-gram's strict subset) are expressed.
  Relate's subset is currently a policy in code; pattern-rs has a gram-native schema proposal to align with.
- **Layer 3's justification.** The tree-sitter path was fast enough in SPIKE-007, so a direct parser earns
  its place on footprint (no tree-sitter dependency, no C toolchain, browsers), not speed.
- **One implementation or one per language,** for layer 2, and where the corpus lives.
- **gram-value's place.** Layer 2 depends on it for values; the monorepo idea would merge the two.
- **Relation to pattern-rs's existing `pattern-frame` project** (a future DataFrame-like project listed in
  its architecture document), and to `proposals/gram-cst-proposal.md` and `proposals/gram-schema-proposal.md`.
  This note is narrower: a flat, classified table with a conformance specification.

## 7. Where the evidence is

In the relate-gram repository, on the local branch `adr-conformance-corpus` (not pushed when this note was
written): `design/spikes/SPIKE-006-pattern-rs-readers/` (probes in Rust, TypeScript and Python, 30 inputs and
outputs), `design/spikes/SPIKE-007-typed-syntax-prototype/` (the prototype crate and the relate-gram policy
test), `design/rfc/RFC-005-other-language-implementations.md` and `design/adr/ADR-015-conformance-collection.md`.
In pattern-rs: `specs/042-gram-cst-parser`, `proposals/`, and `crates/gram-codec/src/cst`. In
tree-sitter-gram: `docs/gram-reference.md` (section 12, open issues) and `AGENTS.md`.

Loose end in relate-gram: its `CLAUDE.md` links `github.com/gram-data/gram-spec`, which does not exist, and
should point at tree-sitter-gram.
