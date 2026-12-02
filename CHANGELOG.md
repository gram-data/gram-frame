# Changelog

All notable changes to `gram-frame` are documented here.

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
