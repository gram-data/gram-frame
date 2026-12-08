# ADRs — Architecture Decision Records

ADRs capture the technical **HOW** for one architecturally-significant decision — the Develop
half of the double-diamond design process described in the project's
[AGENTS.md](../../AGENTS.md). Every ADR requires at least one existing parent
[RFC](../rfc/README.md) — usually one, but an ADR MAY serve more than one RFC when a decision is
genuinely shared infrastructure; an ADR never writes implementation code itself.

## Audience

Write for a working engineer who has just found this repository. Assume they are fluent in at least one
programming language and comfortable with the gram notation as a general idea, and assume nothing about this
project's specifics: not its sibling RFCs or ADRs, not the other gram projects it serves. Name project
artifacts on first use; one clause is enough.

The failure mode to avoid is a document addressed to its own authors: one that argues with past decisions,
defends choices nobody has questioned, and cites sibling documents before naming its subject.
`/rfc-review` and `/adr-review` criterion 8 check for this, and the `rfc-create` and `adr-create` "Voice and
audience" sections hold the rules. Section 1 in particular has to teach before it locates: strip every
`§`-reference and RFC or ADR number out of it, and what remains must still explain the topic to a newcomer.

## When to write an ADR

- A parent RFC has settled the problem/direction and a specific technical decision now needs to
  be made and recorded before implementation.
- The decision is concrete enough to implement from.
- If a decision would genuinely serve more than one RFC, list all of them as parents rather than
  picking one arbitrarily and mentioning the rest only in prose — an unlisted relationship doesn't
  show up in the index tables.

## Format

Created/updated via `/adr-create`. File: `design/adr/ADR-NNN-short-title.md`, `NNN` zero-padded.

**Front-matter** (YAML):

| Field | Description |
|---|---|
| `id` | `ADR-NNN` |
| `title` | Short descriptive title |
| `status` | `proposed` \| `accepted` \| `rejected` \| `superseded` |
| `rfcs` | Parent RFC id(s), a list — **required, at least one**, set at creation, only ever grows (never hand-remove an entry) |
| `created` | ISO date (`YYYY-MM-DD`) |

**Required sections** (numbered `##`, renumber if one is omitted) — `status` lives only in
front-matter, no matching body section:

1. Context
2. Decision — split into numbered `###` subsections (`2.1`, `2.2`, ...) when the decision has
   more than one distinct facet
3. Alternatives Considered
4. Consequences
5. Related

## Index

| ADR | Title | Status | RFCs |
|---|---|---|---|
| [ADR-001](ADR-001-frame-table-and-row-handles.md) | Frame Table Columns and Row Handles | accepted | RFC-001 |
| [ADR-002](ADR-002-resolution-and-lowering-algorithm.md) | Two-Pass Resolution and Lowering Algorithm | accepted | RFC-001 |
| [ADR-003](ADR-003-diagnostics-and-partial-frames.md) | Diagnostic Shape, Codes, and Partial-Frame Conformance | accepted | RFC-001 |
| [ADR-004](ADR-004-provenance-table.md) | Provenance Table for Syntax-Level Facts | accepted | RFC-001 |
| [ADR-005](ADR-005-conformance-case-format.md) | Conformance Case Format for Frames | accepted | RFC-001 |
| [ADR-006](ADR-006-command-line-tool.md) | A Command-Line Tool for Checking and Inspecting Frames | accepted | RFC-001 |
| [ADR-007](ADR-007-consumer-profiles.md) | Consumer Profiles and Policy Evaluation | accepted | RFC-001 |
| [ADR-008](ADR-008-implementation-strategy.md) | Strategy for Implementations in Other Languages | accepted | RFC-003 |
| [ADR-009](ADR-009-differential-set-and-corpus-growth.md) | A Shared Differential Document Set and How the Corpus Grows From It | accepted | RFC-003 |
| [ADR-010](ADR-010-input-limits.md) | Limits on Nesting, Text and Size | accepted | RFC-003 |
| [ADR-011](ADR-011-binding-location-names-and-releases.md) | Where Bindings Live, What They Are Called, and How They Are Released | accepted | RFC-003 |
| [ADR-012](ADR-012-frame-data-model-and-arity-view.md) | The Frame's Data Model: Patterns, Shared Members, and the Arity View | proposed | RFC-001 |
| [ADR-013](ADR-013-provenance-in-the-bindings.md) | Provenance and Diagnostic Detail in the Python and npm Bindings | accepted | RFC-003 |
