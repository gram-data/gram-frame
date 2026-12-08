# RFCs — Requests for Comment

RFCs capture **WHAT** a problem is and **WHY** it matters, plus high-level candidate directions —
the Discover/Define half of the double-diamond design process described in the project's
[AGENTS.md](../../AGENTS.md). They deliberately exclude implementation detail; that lives in one
or more child [ADRs](../adr/README.md).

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

## When to write an RFC

- A new capability or subsystem is being considered and the problem/scope isn't settled yet.
- Multiple genuinely different high-level directions exist and the trade-off is worth recording.
- Before any `/adr-create` work — every ADR requires at least one parent
  RFC (an ADR MAY serve more than one RFC when it's genuinely shared infrastructure).

## Format

Created/updated via `/rfc-create`. File: `design/rfc/RFC-NNN-short-title.md`, `NNN` zero-padded.

**Front-matter** (YAML):

| Field | Description |
|---|---|
| `id` | `RFC-NNN` |
| `title` | Short descriptive title |
| `status` | `draft` \| `review` \| `accepted` \| `superseded` |
| `created` | ISO date (`YYYY-MM-DD`) |
| `adrs` | List of child ADR ids — maintained automatically by `/adr-create`, do not hand-edit |

**Required sections** (numbered `##`, renumber if one is omitted):

1. Summary
2. Problem / Motivation
3. Goals
4. Non-Goals
5. Proposed Approach (high-level) — split into numbered `###` subsections when more than one
   distinct axis or strategy is being explored
6. Alternatives Considered
7. Open Questions — individually numbered (`7.1.`, `7.2.`, ...)
8. ADRs — populated automatically by `/adr-create`

## Index

| RFC | Title | Status | ADRs |
|---|---|---|---|
| [RFC-001](RFC-001-frame-model-and-semantics.md) | Frame Model and Core Semantic Rules | accepted | ADR-001, ADR-002, ADR-003, ADR-004, ADR-005, ADR-006, ADR-007, ADR-012 |
| [RFC-002](RFC-002-doc-comments-as-annotations.md) | Doc Comments as Annotations | review | |
| [RFC-003](RFC-003-language-implementations.md) | Implementations in Other Languages | accepted | ADR-008, ADR-009, ADR-010, ADR-011, ADR-013 |
