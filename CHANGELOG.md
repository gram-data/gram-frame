# Changelog

All notable changes to `gram-frame` are documented here.

## [Unreleased]

## [0.1.11] - 2026-12-31

The grammar moves to `tree-sitter-gram` 0.9.0, and `Provenance` lists every comment, so a tool that rewrites gram text can carry comments across without a tokenizer of its own.

**Some documents that 0.1.10 accepted no longer parse:** whitespace or a comment between a tag and its string (`` md `x` ``), a space between a fence and its tag (```` ``` md ````), and a comment on an opening fence line.

### Added
- **`Provenance::comment_spans()` (`ADR-004` 2.3b, issue #29):** the byte span of every `//` and doc comment, in source order, without its line ending, including comments inside elements that lowering drops. Python has `comment_spans`, npm has `commentSpans`, and `table --provenance --format json` has `comment_spans` on each file. The corpus notation adds a `Comments` node (`ADR-005` 2.6).

### Changed
- **`tree-sitter-gram` 0.9.0:** these are now a `syntax-error`: whitespace or a comment between a tag and its string (`` md `x` ``), space between a fence and its tag (```` ``` md ````), and a comment on an opening fence line. `/**/` no longer opens a doc comment that swallows the elements after it; it is a `syntax-error`. The help for these names the rule, and a syntax error's span no longer starts with whitespace. The corpus adds the features `adjacent-tag` and `empty-block-comment` with five cases, `provenance/array-item-tags` no longer uses the rejected forms, and `conformance/GRAMMAR_VERSION` is 0.9.0.

### Conformance declaration (`ADR-008` 2.7)

Each artifact of this release declares the following. The Python and npm package READMEs state the same declaration with the release tag left general.

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `v0.1.11` |
| Differential set | `conformance/differential/documents.jsonl`, SHA-256 `89be4788ac71424a936d8b5faacd7262853595d06081baba175a3daa3f215624`, at the same tag |
| Fidelity | The library crates: the reference. The Python wheel and the npm package: shared core, the frame, diagnostics and provenance are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, with diagnostics and provenance). In the Python wheel and the npm package provenance is returned by `lower_with_provenance` and `lowerWithProvenance`, and the corpus's `provenance.gram` cases pass in both |
| Hosts | Rust; Python 3.10 and 3.13 (CI) and the five release platforms; Node 22 and Chromium |

## [0.1.10] - 2026-12-24

The grammar moves to `tree-sitter-gram` 0.8.0, so every artifact now accepts a trailing comma in a record, map or array. No API changes.

### Changed
- **`tree-sitter-gram` 0.8.0:** a record (including the header record), a map or an array may now end with one trailing comma (`{a: 1,}`, `[1, 2,]`), which was a syntax error before. It lowers to the same frame as without the comma and is not reported: it is a matter of style, which `gram lint` covers with its `trailing-comma` warning. A doubled or lone comma is still a `syntax-error`. The corpus adds the feature `trailing-comma` and three cases for it, and `conformance/GRAMMAR_VERSION` is 0.8.0. A producer on an earlier grammar reports those cases as not applicable.

### Added
- **A test that keeps the bindings' provenance in step with Rust (`ADR-013` 4):** `bindings/provenance-fields.json` lists every field of the Rust provenance and diagnostic types and the binding fields that carry it. A unit test in `src/provenance.rs` fails when a Rust field is missing from the manifest, and the Python and npm tests fail when a record does not carry exactly the manifest's fields. Test code only; no change to any released API.

### Conformance declaration (`ADR-008` 2.7)

Each artifact of this release declares the following. The Python and npm package READMEs state the same declaration with the release tag left general.

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `v0.1.10` |
| Differential set | `conformance/differential/documents.jsonl`, SHA-256 `89be4788ac71424a936d8b5faacd7262853595d06081baba175a3daa3f215624`, at the same tag |
| Fidelity | The library crates: the reference. The Python wheel and the npm package: shared core, the frame, diagnostics and provenance are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, with diagnostics and provenance). In the Python wheel and the npm package provenance is returned by `lower_with_provenance` and `lowerWithProvenance`, and the corpus's `provenance.gram` cases pass in both |
| Hosts | Rust; Python 3.10 and 3.13 (CI) and the five release platforms; Node 22 and Chromium |

## [0.1.9] - 2026-12-08

Provenance and diagnostic detail in the Python wheel and the npm package, so a tool that reports problems at the arrow or the array that caused them, or edits a file in place, can be written on the bindings (`ADR-013`, gram-frame issue 21). Additive: `lower` and everything 0.1.8 returned are unchanged.

### Added
- **Python: `lower_with_provenance` (`ADR-013`):** returns `(rows, diagnostics, provenance)` from one lowering. `rows` is what `lower` returns; each diagnostic is a record that adds `focus_span`, `related` and `dropped`; `provenance` holds one record per row, one per property (with array items and map entries) and the spans of multi-line strings, mirroring the Rust `Provenance`, with UTF-8 byte spans. `lower` is unchanged. The binding's corpus runner now compares provenance for the 14 cases that have a `provenance.gram`, and the differential run checks that every span of the 10,000 documents lies inside the text on character boundaries.
- **npm: `lowerWithProvenance` (`ADR-013`):** returns `{ rows, diagnostics, provenance }` from one lowering, as the Python binding's `lower_with_provenance` does: detailed diagnostics (`focusSpan`, `related`, `dropped`) and a provenance with one record per row, one per property and the multi-line string spans, mirroring the Rust `Provenance` with the Rust names in `camelCase` and `[start, end]` UTF-8 byte spans. `lower` is unchanged. The WASI module gains the export `gf_lower_with_provenance`. The corpus runner compares provenance for the 14 cases that have a `provenance.gram`, in Node and in Chromium, and the differential run checks every span of the 10,000 documents.

### Documentation
- **`ADR-013` accepted:** the decision, its alternatives and its open questions (a lazy result object, the CLI JSON's `label_separators` name, a UTF-16 helper for JavaScript, doc-comment comparison). `RFC-003` 7.6 (which provenance capability each language ships first) is settled for the bindings.

### Conformance declaration (`ADR-008` 2.7)

Each artifact of this release declares the following. The Python and npm package READMEs state the same declaration with the release tag left general.

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `v0.1.9` |
| Differential set | `conformance/differential/documents.jsonl`, SHA-256 `89be4788ac71424a936d8b5faacd7262853595d06081baba175a3daa3f215624`, at the same tag |
| Fidelity | The library crates: the reference. The Python wheel and the npm package: shared core, the frame, diagnostics and provenance are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, with diagnostics and provenance). In the Python wheel and the npm package provenance is returned by `lower_with_provenance` and `lowerWithProvenance`, and the corpus's `provenance.gram` cases pass in both |
| Hosts | Rust; Python 3.10 and 3.13 (CI) and the five release platforms; Node 22 and Chromium |

## [0.1.8] - 2026-12-06

The first release with the Python wheel (`gram-frame` on PyPI) and the npm package (`@gram-data/frame`), built from the same tag as the two crates (`ADR-011`).

### Added
- **Python and WebAssembly bindings (`ADR-011`):** `bindings/python/` builds the library as the `gram-frame` wheel (import `gram_frame`; Python 3.10 or later; one stable-ABI wheel per platform and a source distribution), and `bindings/wasm/` builds it as the `@gram-data/frame` npm package (one WASI module for Node 22.18 or later and browsers; ES modules and type declarations). Each runs the conformance corpus in its own host (Python; Node and Chromium) and checks that the shared differential set lowers to well-formed frames. `lower` in the npm package throws a `TypeError` for text with a lone surrogate. Declaration for both: corpus at the release tag, shared-core fidelity, layer 2. CI gains the `python` and `wasm` jobs; `release.yml` checks five manifests against the tag, builds and publishes the wheels, source distribution and npm package, and creates the GitHub Release only if it does not exist.
- **Shared differential document set (`ADR-009`):** `conformance/differential/documents.jsonl` holds 10,000 random documents (85% with at least one error) that every implementation of the frame runs against the reference, named by its SHA-256 digest in `conformance/differential/README.md`. The generator is `examples/differential_documents.rs` (deterministic and seeded; it covers every value literal form, every shape, and non-ASCII, byte-order-mark, CRLF and truncated text). `tests/differential_set.rs` checks the committed file against the generator, the digest, that every document lowers to a valid frame, and that each promised form appears. Adds the development dependencies `serde_json` and `sha2`; the examples directory is not part of the published crate.
- **Corpus cases for documents with several problems (`ADR-009` 2.4):** 14 cases pin the rules that two other implementations needed and no ADR stated: property errors inside a dropped duplicate, a definition made invalid by a rejected record, restating arrows inside dropped containers, references that outlive a container dropped for an unresolved member, a header map that repeats a key, and chains with a dropped hop. `ADR-002` 2.5 states the rules.
- **Nesting limit (`ADR-010`):** a pattern nested more than `MAX_NESTING_DEPTH` (256) levels deep is reported with the new error code `nesting-too-deep` and dropped, with every element that contains it. A pattern directly in the document has depth 1, a member of a bracket or the pattern an annotation applies to is one level deeper than its container, and the hops and endpoints of a relationship chain share the chain's depth. The check is an explicit-stack walk of the syntax tree before lowering, so a document nested tens of thousands of levels deep, which overflowed the stack of a host with less than 8 MB, is now refused quickly instead. A document within the limit lowers as before.
- **Corpus topic `limits`:** `deep-nesting-at-limit` and `deep-nesting-over-limit`, with the new feature `deep-nesting` and the code `nesting-too-deep` in the vocabulary. Ports whose host cannot nest 256 levels report them as not applicable.
- `tests/limits.rs`, including a gate that a document at the limit lowers on a 1 MB stack (it runs in release mode; CI runs `cargo test --release --test limits`).

### Fixed
- **`containment-cycle` reported twice:** a row listed twice among the members of a container (`[b | a, a]`) closed the same cycle twice and reported it twice at the same span. It is now one cycle, reported once (`ADR-002` 2.3). Found by a differential run against a second implementation (SPIKE-003).
- **npm build on macOS:** `npm run build` in `bindings/wasm/` runs `scripts/build-wasm.mjs`, which on macOS finds Homebrew's `llvm` and `wasi-libc` (Apple's clang cannot target wasm) and sets the compiler variables the grammar's C code needs, unless they are already set. A missing wasm target or missing Homebrew packages produce a message naming the fix. Linux behavior is unchanged.

### Documentation
- **The frame is not a tree (`ADR-012`):** a row's `members` are row handles, a row can be a member of several rows and can be listed twice by one row, and the only structural rule is that no row contains itself. Consumers should walk members with a visited set. The statement, the arity view (atomic, annotated and general patterns) and the open questions about it are in ADR-012, the library and package READMEs, and the `gram-frame` agent skill. No API, column or corpus change.

### Conformance declaration (`ADR-008` 2.7)

Each artifact of this release declares the following. The Python and npm package READMEs state the same declaration with the release tag left general.

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `v0.1.8` |
| Differential set | `conformance/differential/documents.jsonl`, SHA-256 `89be4788ac71424a936d8b5faacd7262853595d06081baba175a3daa3f215624`, at the same tag |
| Fidelity | The library crates: the reference. The Python wheel and the npm package: shared core, the frame and diagnostics are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, with diagnostics and, in the crates, provenance) |
| Hosts | Rust; Python 3.10 and 3.13 (CI) and the five release platforms; Node 22 and Chromium |

## [0.1.7] - 2026-12-03

### Added
- **Provenance coverage test (`tests/provenance_coverage.rs`):** parses the conformance inputs and a set of extra shapes with `tree-sitter-gram`, and fails when a token a text-editing tool needs to locate (identifier, label and separator, property key, separator and value, array element, tag, arrow, header record, doc comment, multi-line string) is missing from `Provenance`. Known gap: the arrow token of a relationship that restates an earlier one is not recorded.
- **Provenance in the conformance corpus (`ADR-005` 2.6):** a case may carry `provenance.gram`, the expected rows, properties, array elements, map entries and multi-line strings of its input, and the runner compares it. `conformance/provenance/` adds 14 cases (arrow forms, paths, bracket members, tag spans, map entries, mentions, header records, quoted names, byte order mark, strings in a dropped element). A native implementation in another language can now be checked against the same provenance.

### Fixed
- **`RowProvenance.doc_comment` on the frame row:** a doc comment immediately before the header record is now recorded on row 0. It was dropped before.
- **`Provenance::string_spans()` and comments in tagged strings:** a tagged string whose only newline is inside a comment between the tag and the string (`md// c` then a line break and a quoted string) is no longer listed, since the line break is the comment's. Fenced strings are listed as before.

## [0.1.6] - 2026-12-03

### Added
- **`RowProvenance.mentions` (`ADR-004`, issue #8):** the span of every appearance of a row's identifier that resolved to the row (definition, an identifier-only `(a)` before or after it, endpoint and member references, restating arrows), so a reader can see an earlier bare mention that the frame merges into one row. Dropped duplicates are not listed.
- **`RowProvenance.record_span` (`ADR-004`, issue #9):** on the frame row, the span of the header record when one was written, even `{}`, so a reader can tell `{}` from no header. The frame does not change.
- Both are new public fields on `RowProvenance`; `table --provenance --format json` shows them as `mentions` and `record_span`.

## [0.1.5] - 2026-12-03

### Added
- **`ItemProvenance.tag_span` (`ADR-004`, issue #7):** the byte span of the tag name of a tagged string that is an element of an array value (also inside a map entry's array), as `PropProvenance.tag_span` and `EntryProvenance.tag_span` give it for a value. It excludes a comment after the tag and the space before a fence tag. Adds a public field on `ItemProvenance`; `table --provenance --format json` shows it as `tag_span` on each `array_items` element.

## [0.1.4] - 2026-12-02

### Added
- **`Provenance::string_spans()` (`ADR-004` 2.3a, issue #5):** the byte span of every multi-line (fenced) string in the document, including strings in elements that lowering drops and in text with syntax errors, so a tool that inserts lines can avoid splitting a string. `table --provenance --format json` shows it as `string_spans` on each file.

## [0.1.3] - 2026-12-02

### Added
- **`PropProvenance.map_entries` (`ADR-004`):** the key span, value span, node kind, `tag_span` and `array_items` of each entry of a map property value, so every scalar in a record, including a multi-line string inside a map, has a span. `table --provenance --format json` shows them. Adds a public struct (`EntryProvenance`) and a field on `PropProvenance`.
- **Grammar guard test:** `tests/grammar_kinds.rs` fails when the pinned `tree-sitter-gram` has a node kind the lowering has not been checked against. No runtime behavior changes.

## [0.1.2] - 2026-12-02

### Changed
- **Columns skip a leading byte order mark (`ADR-003` 2.1):** `Diagnostic.column`, `RelatedSpan.column` and the command's printed and JSON positions do not count a UTF-8 byte order mark at the start of a document. Spans and byte offsets still count it. A document with a BOM reports line 1 columns one character (three bytes) lower than in 0.1.1.

## [0.1.1] - 2026-12-02

### Added
- **Structured secondary locations on diagnostics (`ADR-003`, issue #2):** `Diagnostic.related` (`RelatedSpan {label, span, line, column}`) points at the first definition on `duplicate-definition` and `endpoint-conflict` and at the first occurrence on `duplicate-key`, including keys in nested maps. `ProfileDiagnostic.related` and `ProfileContext::related` give profiles the same.
- **`Diagnostic.focus_span`:** the identifier token inside `span` on `duplicate-definition`, `endpoint-conflict` and `containment-cycle` (and the key on `duplicate-key`).
- **`Diagnostic.dropped`:** how a dropped duplicate definition or conflicting arrow was written (`Spelling`), so a consumer can tell a node colliding with a relationship from two colliding nodes.
- **More provenance for strict consumers and fixers (`ADR-004`):** `PropProvenance.array_items` (span and node kind of each scalar element of a top-level array), `PropProvenance.tag_span` (the tag name of a tagged string), and `Arrow.brackets` (the `[...]` inside an arrow).
- **CLI:** `check` prints `related:` lines and adds `focus_range`, `related` and `dropped` to `--json`; `table --provenance` shows arrow brackets, and its `json` output adds the arrow span and brackets and a `props_provenance` list.

### Changed
- `Diagnostic`, `ProfileDiagnostic`, `Arrow` and `PropProvenance` gained public fields, which breaks code that builds them with struct literals.

## [0.1.0] - 2026-12-02

Initial release of the `gram-frame` Rust library and `gram-frame` CLI (`gram-frame-cli`).

### Added
- **Graph-neutral `Frame` and lowering (`RFC-001`, `ADR-001`, `ADR-002`):**
  - `lower(src)` lowers `tree-sitter-gram` syntax trees with `gram-value` property values into a flat, immutable `Frame` table (`id`, `labels`, `props`, `members`), with row `0` holding the leading header record.
  - Two-pass document-wide identifier resolution, first-definition-wins duplicate handling, bare restatements, implicit unresolved references, endpoint-conflict checks, and containment-cycle detection (`O(N + E)` cascade and lazy `O(log L)` line/column index).
  - `Frame::validate()` checking structural invariants and `O(1)` `Frame::handle_of()`.
- **Diagnostics with remediation help (`ADR-003`):**
  - Stable hyphenated diagnostic codes (`syntax-error`, `missing-token`, `duplicate-definition`, `duplicate-key`, `invalid-value`, `unresolved-member`, `unresolved-reference`, `endpoint-conflict`, `containment-cycle`), including nested map duplicate-key reporting on the exact repeated entry.
  - Every diagnostic carries a non-empty `help` remediation string.
- **Derived graph view (`src/graph.rs`):**
  - `graph::classify(&Frame)` and `graph::derive_class` project extended property-graph classes (`frame`, `node`, `annotation`, `relationship`, `path`, `sub-graph`) on demand without baking graph classes into `Row`.
- **Syntax provenance (`ADR-004`):**
  - `Lowering::provenance` records row spans, spellings, identifier spans, arrow family/direction/token span, label separators and separator spans, doc-comment spans, and top-level property key/separator/value spans and grammar node kinds.
- **Consumer profiles (`ADR-007`):**
  - `Profile` trait, `ProfileContext`, dot-namespaced `ProfileDiagnostic`, and the built-in `PropertyGraph` (`property-graph`) profile.
- **Conformance corpus (`ADR-005`):**
  - Language-neutral `conformance/` corpus and Layer 2 runner (`tests/conformance.rs`).
- **Command-line tool and agent skill (`ADR-006`):**
  - `gram-frame check` (text and `gram-diagnostics` `--json`, `--strict`, repeatable `--profile`), `gram-frame table` (`text`, `json`, `gram`, `--graph`, `--provenance`, `--profile`), and `gram-frame skill` (`install`, `list`, `check`, `remove`, user and `--here` project scopes including `.agents/skills`).
