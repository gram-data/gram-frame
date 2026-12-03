# AGENTS.md

## Purpose

`gram-frame` defines and implements the **semantic layer** (`semantic-gram`) and **flat element table** (`gram-frame`) for the [gram](https://github.com/gram-data/tree-sitter-gram) notation. It sits above `tree-sitter-gram` (the syntactic concrete syntax tree) and depends on `gram-value` for property values, providing:

1. **Semantic parsing (Layer 2):** lowers the `tree-sitter-gram` CST into typed elements with `gram-value` values, byte spans, and syntactic/semantic diagnostics.
2. **The frame (`gram-frame`):** a flat, graph-neutral table of elements keyed by row handle (`id`, `labels`, `props`, `members`; RFC-001 and ADR-001), with extended property-graph classification (`frame`, `node`, `annotation`, `relationship`, `path`, `sub-graph`) provided as a derived view (`graph::classify`).
3. **Conformance:** a language-neutral specification and corpus (`gram` text → frame + diagnostics) that direct-to-frame parsers (Layer 3, such as `relate-gram`'s strict subset) can conform to.

It began with the kickoff note [design/notes/2026-11-16-layers-and-the-frame.md](design/notes/2026-11-16-layers-and-the-frame.md).

## Scope (initial direction)

- **Syntactic authority:** `tree-sitter-gram` (`grammar.js` and its corpus) is the practical authority for syntax; `gram-frame` does not fork or replace the grammar.
- **Values:** delegated to `gram-value`.
- **Profiles / strict subsets:** Layer 2 defines universal gram semantics; consumers like `relate-gram` define or select stricter subsets/profiles as policy on top of the frame.
- **Status:** Layer 2 core implemented in Rust (`src/`): the frame table, lowering, diagnostics, and provenance of ADR-001 to ADR-004, with row 0 as the `frame` row. The conformance corpus (`conformance/`, ADR-005, run by `tests/conformance.rs`) covers ADR-001 to ADR-003, and the `gram-frame` CLI and embedded agent skill (`cli/`, ADR-006) are implemented. RFC-002 (doc comments as annotations) is in review.

## Reference repos (local, read-mostly)

- `/Users/abk/Developer/gram-data/tree-sitter-gram`: the authoritative grammar (`grammar.js`), `docs/gram-reference.md` (section 12 open issues), and `gram` CLI.
- `/Users/abk/Developer/gram-data/gram-value`: shared property-value model, RFCs/ADRs, and conformance corpus pattern.
- `/Users/abk/Developer/relateby/pattern-rs`: `specs/042-gram-cst-parser`, `proposals/`, and `crates/gram-codec/src/cst`.
- `/Users/abk/Developer/relatedb/relate-gram` (branch `adr-conformance-corpus`): `design/spikes/SPIKE-006-pattern-rs-readers/`, `design/spikes/SPIKE-007-typed-syntax-prototype/`, `design/rfc/RFC-005-other-language-implementations.md`, and `design/adr/ADR-015-conformance-collection.md`.

## Design process: RFC → ADR → implementation (with spikes)

Skills live in `.agents/skills/` and are symlinked from `.claude/skills/`.

- **RFC** (`design/rfc/RFC-NNN-*.md`, `/rfc-create`, `/rfc-review`): the WHAT and WHY, with high-level candidate directions. No implementation detail.
- **Spike** (`design/spikes/SPIKE-NNN-*/SPIKE.md`, `/spike-create`): a time-boxed investigation of one empirical question from an RFC.
- **ADR** (`design/adr/ADR-NNN-*.md`, `/adr-create`, `/adr-review`): one technical decision, always with at least one parent RFC.
- **Notes** (`design/notes/YYYY-MM-DD-*.md`): freeform, non-binding.
- Don't hand-edit the index tables in the `design/*/README.md` files; the skills maintain them.
- Work happens on feature branches and goes through pull requests; an RFC, ADR, or spike passes its review skill before its status moves toward `review` or `accepted`.
- Write design documents for a newcomer: name project artifacts on first use.

## Build and test

`cargo test` builds the library and the `gram-frame` command (`cli/`, ADR-006) and runs their tests; `cargo run -p gram-frame-cli -- check <paths>` and `-- table --format gram <paths>` exercise the frame on any file; `cargo clippy --workspace --all-targets` should stay clean. Validate any `.gram` files with the `gram` CLI from `tree-sitter-gram` (`gram lint --strict <paths>`). For the corpus: `gram lint --strict conformance/vocabulary.gram $(find conformance -name frame.gram -o -name diagnostics.gram -o -name case.gram -o -name provenance.gram)`; `input.gram` files may be invalid gram on purpose.

When you add or change a corpus case, run `gram-frame check` on its `input.gram` and read the diagnostics it prints: improve any `help` that reads poorly or does not say how to fix the problem. The corpus compares codes and spans, not help (ADR-003 2.1), so only this habit keeps the help useful; the runner fails only a diagnostic with no help.

The `gram-frame` agent skill (`cli/skills/gram-frame/SKILL.md`, ADR-006 2.6) explains each diagnostic code and the identity rules to coding agents. When a diagnostic's meaning, a rule, or a command's output changes, update the skill too; a test fails only if a code is not mentioned.
