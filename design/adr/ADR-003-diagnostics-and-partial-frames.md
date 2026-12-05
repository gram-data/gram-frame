---
id: ADR-003
title: Diagnostic Shape, Codes, and Partial-Frame Conformance
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-003: Diagnostic Shape, Codes, and Partial-Frame Conformance

## 1. Context

A parser that reads a gram document reports problems to three audiences: an editor underlining text, a command-line linter failing a build, and a conformance runner comparing two implementations. Each needs the same facts: what went wrong, where, and whether the document is still usable.

The syntax tree that Layer 2 starts from is lenient. It reports malformed input as `ERROR` or `MISSING` nodes and accepts documents with repeated property keys, so every diagnostic with real meaning is added above it. Layer 3 parsers, which skip the tree, report the same conditions from their own scanners. If codes are free-form strings, or spans are measured differently, two implementations cannot be compared.

A document with an error still yields the rows that survived (ADR-002). Whether a Layer 3 parser must reproduce that partial frame, or may stop at its first error, determines how much work conformance demands of a small parser.

## 2. Decision

### 2.1 Diagnostic shape

A diagnostic has these fields:

| Field | Type | Meaning |
|---|---|---|
| `code` | string | Stable, lower-case words joined by hyphens, from the catalog in 2.2. |
| `severity` | `error` or `warning` | An `error` makes the document invalid. A `warning` does not. |
| `span` | pair of byte offsets, half-open | The text the diagnostic points at, in the original document, as UTF-8 byte offsets. |
| `focus_span` | optional pair of byte offsets | Optional narrower span inside `span` highlighting the offending identifier token (set on `duplicate-definition`, `endpoint-conflict`, and `containment-cycle` when the row is named). Not compared in conformance. |
| `line`, `column` | positive integers | Derived from `span.start`: line from 1, column from 1 counted in UTF-8 bytes from the line start. A leading byte order mark (U+FEFF, three bytes) at the start of the document is not counted: the first character after it is column 1 of line 1. `span` still counts the mark's bytes. Derived, not independent. |
| `message` | string | For people. Not compared in conformance. |
| `help` | string | For people: what the author can do about it, in a sentence or two. Every diagnostic has one, and it is never empty. It may point at related text in words, such as the line of the first definition. Not compared in conformance. |
| `related` | list of `{label, span, line, column}` | Secondary source locations (such as `"first defined here"` on `duplicate-definition` / `endpoint-conflict`, or `"first written here"` on `duplicate-key`). Not compared in conformance. |
| `dropped` | optional spelling | How the dropped element was written (`node`, `arrow`, `bracket`, `path`, or `annotation-shorthand`, as in ADR-004), set on `duplicate-definition` and `endpoint-conflict`. A dropped element has no row and no provenance, so a consumer that treats a node colliding with a relationship differently from two nodes colliding reads it here. Not compared in conformance. |

Diagnostics are ordered by `span.start`, then by `code`. Each condition is reported once, at the element that causes it.

The `message` says what is wrong and the `help` says how to fix it; a message that also holds the fix is split in two. A help names the identifier or key concerned, so a reader can act on it without the span. A Layer 3 parser that reports diagnostics supplies a help as well, but its wording is its own.

### 2.2 Code catalog

| Code | Severity | Condition |
|---|---|---|
| `syntax-error` | error | The syntax tree has an `ERROR` node. |
| `missing-token` | error | The syntax tree has a `MISSING` node. |
| `duplicate-definition` | error | An identifier is defined a second time (the later one is dropped). |
| `duplicate-key` | error | A record or map value has a repeated key (spanning the repeated entry). |
| `endpoint-conflict` | error | A bare arrow restates a pattern but names different members/endpoints. The restating arrow is dropped. |
| `unresolved-member` | error | A bare identifier member has no definition. |
| `containment-cycle` | error | A row contains itself through its members. |
| `invalid-value` | error | A property value that `gram-value` rejects, such as a tagged string whose tag is `true` or `false`. The subject produces no row, like `duplicate-key`. |
| `unresolved-reference` | warning | A node reference has no definition and an implicit node was created. |
| `nesting-too-deep` | error | A pattern is nested more than 256 levels deep (added by ADR-010 2.2). The pattern produces no row and takes every element that contains it. |

`duplicate-key` and `invalid-value` apply to the header record as to any other record. The frame row keeps the entries that were valid.

New codes are added only by a new ADR or an amendment to this one; a code is never renamed or reused.

### 2.3 Conformance of partial frames

Layer 2 always emits the partial frame and every diagnostic. A Layer 3 parser conforms in this way:

- If a case expects no errors, the parser must emit the expected frame and exactly the expected diagnostics (warnings included).
- If a case expects errors, the parser's diagnostics must include the first expected error in diagnostic order, with the same code and span. It may stop after reporting it and is not required to emit a frame. Any other diagnostics and any frame it emits are not compared.
- Spans of `syntax-error` and `missing-token` depend on tree-sitter's error recovery, which a scanner without a syntax tree cannot reproduce. For these two codes a Layer 3 parser matches the code only, and the span is not compared. Layer 2 matches spans for every code.
- Features: a case lists the features its input uses (ADR-005 2.1). A parser that does not support a feature reports the case as not applicable instead of failing it.

### 2.4 Profiles report through the same shape (provisional)

A consumer profile that rejects more than the universal rules (for example, no multi-hop paths) reports its violations as diagnostics of the same shape. Universal codes are never reused for profile rules. How a profile is declared, and how its codes are named, is left to the ADR that settles profile declaration; until then a profile's codes must not collide with the catalog in 2.2.

## 3. Alternatives Considered

3.1. **Numeric codes such as `GF0007`.** Rejected: the corpus and the logs are read by people, and a numeric code needs a lookup for every sighting. Hyphenated words are already the identifier style of the neighboring `gram-value` corpus.

3.2. **Line and column as the primary position.** Rejected: column units (bytes, code points, UTF-16 units) differ between languages. Byte offsets are unambiguous, and line and column can be derived by any consumer.

3.3. **Require full partial-frame reproduction from every Layer 3 parser.** Rejected: a parser that stops at the first error is a legitimate design for footprint-limited targets, and reproducing the cascade rules of ADR-002 after an error doubles the surface to test.

3.4. **Allow stopping at any point, with no required first-error report.** Rejected: conformance would then verify nothing about invalid documents.

3.5. **Warnings in a separate channel from errors, or no warnings at all.** Rejected: an implicit node changes the frame (it adds a row), so a consumer comparing frames needs to know it was created, and one ordered list with a severity is simpler for editors and runners to consume than two lists.

3.6. **Count a leading byte order mark in line 1's columns.** Rejected: editors and language-server clients treat the mark as encoding metadata and not as a character, so a column that counts it points one position to the right of where an editor shows the problem. Byte offsets still count the mark, so a consumer that wants the raw position has it in `span`.

## 4. Consequences

- A strict consumer treats any `error` as failure and may treat `warning` as failure too; the choice is the consumer's profile, not the frame's.
- Every diagnostic carries a remediation, so an editor, a linter and a person reading the command line all see a next step. The wording of `message` and `help` can change between releases, since neither is compared.
- Layer 3 parsers get a cheap conformance target for invalid input (one diagnostic) and a full target for valid input.
- The catalog covers the rules in RFC-001 and the cycle rule of ADR-002. Further syntactic checks in the `tree-sitter-gram` lint (`gram lint --strict`) are not mapped here.
- Closes RFC-001 question 7.3 for the first version; a later requirement to reproduce partial frames is a tightening that existing conforming parsers would fail.

## 5. Related

- RFCs: RFC-001 (resolves question 7.3).
- ADR-002 (where each code arises), ADR-005 (diagnostics in the corpus).
