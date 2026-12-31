---
id: ADR-005
title: Conformance Case Format for Frames
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-005: Conformance Case Format for Frames

## 1. Context

Every parser that produces a frame, whether Layer 2 in Rust or a direct-to-frame Layer 3 parser in another language, must give the same table and diagnostics for the same text. A case therefore pairs an input document, an expected table, and expected diagnostics, written in a notation that every language's test code can already read.

Two forces constrain the format. First, many inputs are invalid gram (a syntax error, a repeated key), so the input cannot be a node inside a corpus file that itself must parse. Second, the expected table must show every row, including anonymous ones, with its class and members, yet it should not need a second notation. The sibling library `gram-value` keeps its corpus as gram files checked with `gram lint --strict` (the `tree-sitter-gram` command-line linter); the same tooling can validate everything here except the inputs.

## 2. Decision

### 2.1 One directory per case

A case is a directory `conformance/<topic>/<case-id>/`, with `<case-id>` lower-case words joined by hyphens, unique across the corpus and never reused. It holds four files, and a fifth when the case checks provenance:

| File | Content |
|---|---|
| `input.gram` | The document under test, byte for byte. May be invalid gram. Excluded from the lint. |
| `frame.gram` | The expected element table (2.2). Valid gram. |
| `diagnostics.gram` | The expected diagnostics (2.3). Valid gram. |
| `case.gram` | One node `(case:Case {name: "...", features: [...]})`. `name` describes the case for a person; `features` is an array of symbols naming the syntax the input uses, from `conformance/vocabulary.gram`: `annotation`, `path`, `subject-pattern`, `header-record`, `double-colon-label`, `left-arrow`, `undirected-arrow`, `bidirectional-arrow`, `double-arrow`, `squiggle-arrow`. May carry `notes`. Valid gram. |
| `provenance.gram` | Optional. The expected provenance (2.6). Valid gram. |

### 2.2 Expected table

`frame.gram` is a flat list of top-level subject patterns, one per row after the frame row, in row order (ADR-001). The file's own header record is the frame row's record, and the frame row is otherwise implicit. Row `n` is the pattern at position `n` counting the frame row as 0, so the first pattern is row 1.

- A node row is written `(id:Labels {props})`.
- Any other row is written `[id:Labels {props} | m1, m2]`, with members as bare identifiers.
- A row without an author identifier has the identifier `anon-<row>`, where `<row>` is its handle. Input documents in the corpus never use identifiers starting with `anon-`; a corpus lint enforces this.
- The frame row is anonymous, so a member that must point at it is written `anon-0`. No pattern defines it; the runner resolves the name to row 0.
- The class is not written. It is derived from the members by the ADR-002 rules and compared with the producer's `class` column, so a table whose rows disagree with their members cannot be written as an expected frame.

The runner parses `frame.gram` with the `tree-sitter-gram` binding for its language, and compares the producer's table row by row: `id` (with `anon-<row>` standing for null), `class`, `labels`, `props`, and `members`. Property values are compared with the equality rules of `gram-value` (its ADR on value kinds and equality), so `1.0` and `1.00` follow whatever that ADR decides. Properties are compared as maps, since `gram-value` maps have no order; labels are compared in source order.

### 2.3 Expected diagnostics

`diagnostics.gram` has one node per diagnostic, in diagnostic order (ADR-003): `(d1:Diagnostic {code: duplicate-definition, severity: error, span: 12..18})`. `span` is a range of byte offsets, half-open. An empty file means no diagnostics.

### 2.4 Pass rules

- A Layer 2 producer passes when its table and diagnostics both equal the expected ones.
- A Layer 3 producer follows ADR-003 2.3: equal for cases with no errors, first-error match for cases with errors.
- A runner declares the features its producer supports. A case that lists any other feature is reported `not-applicable`, which is distinct from a skip. A strict-subset parser such as the `relate-gram` loader therefore declares only the features inside its subset and is checked only on cases within it.

### 2.5 Result reporting and skips

Each package keeps a `skips.gram` next to its runner and writes a `conformance-results.gram` per run, in the same shapes the `gram-value` corpus uses: one node per skip or per result, with `status` of `passed`, `failed`, `skipped`, or `not-applicable`. A skipped case must still fail, and an unexpected pass fails the run. A result-matrix generator, adapted from `gram-value`'s `scripts/gen-parity-matrix.py`, is added when a second runner exists; until then the results file and the runner's summary line are the report.

### 2.6 Expected provenance

A case that checks provenance (ADR-004) adds `provenance.gram`: one node per recorded fact, in this order: every row (`Row`) by handle, then for each property in row order the property (`Prop`), its array elements (`Item`) and its map entries (`Entry`) with their own elements, then one `Strings` node, then one `Comments` node. Spans are half-open byte ranges written as gram ranges (`span: 12..18`). A field that is absent or empty is omitted.

| Node | Fields |
|---|---|
| `Row` | `row` (handle), `span`, `spelling`, then when present `id_span`, `arrow_family` (`single`, `double`, `squiggle`), `arrow_direction` (`forward`, `backward`, `both`, `undirected`), `arrow_span`, `brackets`, `label_seps` (array of `single`, `double`), `label_sep_spans`, `label_spans`, `doc_comment`, `record_span`, `mentions` (array of ranges) |
| `Prop` | `row`, `key`, `key_span`, `sep` (`single`, `double`), `sep_span`, `value_span`, `value_node_kind`, and `tag_span` when present |
| `Item` | `row`, `key`, `entry` (the map entry key, when the element is inside a map entry), `index`, `span`, `node_kind`, and `tag_span` when present |
| `Entry` | `row`, `key` (the property holding the map), `entry`, `key_span`, `value_span`, `value_node_kind`, and `tag_span` when present |
| `Strings` | `spans` (array of ranges), the multi-line strings of ADR-004 2.3a |
| `Comments` | `spans` (array of ranges), the comments of ADR-004 2.3b |

The runner renders the producer's provenance in this shape and compares each node's label and fields with the file, so field values follow the equality rules of 2.2. A case without `provenance.gram` checks no provenance. Provenance is a separate capability from features: a runner whose producer records none (a Layer 3 parser, ADR-004) ignores `provenance.gram`, and a Layer 2 producer must match it.

The expected file is written by a person. `provenance.gram` for a new case is first generated from the Rust implementation (the runner's ignored `write_provenance` test) and then read against `input.gram`, span by span, with the text each span covers, before it is kept. A generated file that has not been read says only what the implementation does.

## 3. Alternatives Considered

3.1. **The input as a string property inside a gram file.** Rejected: escapes make multi-line inputs unreadable, and byte offsets for diagnostics would no longer be visible in the file.

3.2. **One file per topic holding all cases, with inputs in quoted strings.** Rejected: invalid inputs would sit inside a file that lint must accept, and diffs of a single input would be hard to read.

3.3. **Write the class on each expected row as a label or property.** Rejected: it duplicates what the members determine and allows an expected table that contradicts itself. The derived class doubles as a check on the case author.

3.4. **Tagged JSON for the expected table.** Rejected: a second notation beside gram, and the RFC settled on gram.

3.5. **Compare tables up to row renaming.** Rejected: see ADR-001.

3.6. **Provenance as a column of `frame.gram`.** Rejected: the frame must be comparable by producers that record no provenance, and every case would then carry spans it does not exercise.

3.7. **Compare provenance by the text each span covers instead of byte offsets.** Rejected: two producers can cover the same text at different places, and byte offsets are what consumers act on (ADR-003 2.1).

## 4. Consequences

- Each language needs the `tree-sitter-gram` binding and a loader for `frame.gram` in its tests, as in the sibling corpus.
- The lint script runs over `frame.gram`, `diagnostics.gram`, and `case.gram`, and skips `input.gram`.
- Provenance is compared through the optional `provenance.gram` (2.6). The topic `conformance/provenance/` holds cases whose point is provenance. The arrow token of a relationship that restates an earlier one is not recorded, so no case expects it, and a doc comment's provenance is left out until RFC-002 settles how doc comments lower.
- The `anon-` prefix is reserved in corpus inputs only; real documents may use any identifier.
- `conformance/vocabulary.gram` lists the allowed diagnostic codes, severities and features. The runner fails on a name outside it and on a listed code or feature that no case uses.
- The Rust runner reads `frame.gram` and `diagnostics.gram` with this crate's own `lower`, so its loader shares the class rules with the producer under test. A runner in another language reads them with its own `tree-sitter-gram` binding.
- `gram lint --strict` over every file except `input.gram` is a separate check from the runner.
- Follow-up work: a result-matrix generator once a second runner exists, and a Layer 3 runner.

## 5. Related

- RFCs: RFC-001 (section 5.6).
- ADR-001 (row order), ADR-002 (class derivation), ADR-003 (diagnostics and partial frames).
