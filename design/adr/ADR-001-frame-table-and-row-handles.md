---
id: ADR-001
title: Frame Table Columns and Row Handles
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-001: Frame Table Columns and Row Handles

## 1. Context

A frame is a flat table with one row per element of a [gram](https://github.com/gram-data/tree-sitter-gram) document: nodes, relationships, annotations, paths, and sub-graphs. Two kinds of producer must emit the same table. `semantic-gram` (Layer 2) lowers the `tree-sitter-gram` syntax tree; direct-to-frame parsers (Layer 3, such as the strict-subset loader in `relate-gram`) skip the tree. If they differ in column set, in how rows refer to each other, or in row order, a conformance case cannot compare their output and a consumer cannot switch producers.

Three properties of gram make the layout non-obvious:

- Many elements have no author-written identifier (`(a)-[:KNOWS]->(b)` has an anonymous relationship), yet members must be able to refer to them.
- The same identifier can appear many times in the text, and forward references are legal, so the order in which rows are created is not the order in which their text is read.
- A subject's properties are `gram-value` values (the shared property-value library), and the syntax-only facts about them (the key's byte span, whether `010` was written as octal) are not part of the element's meaning.

The parent RFC fixes the logical content of a row (identifier, ordered member references, a class settled at creation) and leaves the physical layout to this decision.

## 2. Decision

### 2.1 Columns

The element table has these columns, in this order:

| Column | Type | Meaning |
|---|---|---|
| `row` | unsigned 32-bit integer | The row's handle. Equal to the row's position in the table (0-based), so it is implicit in an in-memory table and explicit when serialized. |
| `id` | string or null | The identifier the author wrote, or null for an anonymous element. |
| `labels` | list of string | Labels in source order. Whether `:` or `::` introduced a label is not recorded here. |
| `props` | `gram-value` map, or empty | The subject's record. Keys are unique; a record with a repeated key produces no row. Entries iterate in key order, as for every `gram-value` map; the order the author wrote them in is recorded in the provenance table. |
| `members` | list of `row` | Member rows in order. Empty for atomic patterns and for row `0`. |

`labels`, `props`, and `id` describe the subject; `members` describes structure. The table stores no `class` column: graph classification (`frame`, `node`, `annotation`, `relationship`, `path`, `sub-graph`) is a derived view (`graph::classify(&Frame)`) computed from `members`. Syntax-level facts go in the provenance table.

### 2.2 Handle assignment

Handles are dense, start at 0, and are never reused or skipped. Rows are numbered in this order:

0. The frame row (2.5) is row 0.
1. Rows for elements defined in the text, ordered by the byte offset where the element's text starts. When elements start at the same offset, a path comes first, then a relationship, then a node: a path precedes its first relationship, and a relationship precedes the source node written at its start.
2. Then the implicit rows: the unlabeled `node` rows created for references that no definition resolves, in order of first reference.

Ordering uses where each element's text starts, not its member order, so a reversed arrow `(c)<-[r2]-(d)` is numbered by its position in the text even though its `members` are `[d, c]`.

A multi-hop path takes one row for the path and one per relationship, all numbered by the same rule. In `(a:A)-[r1:R]->(b:B)<-[r2:S]-(c:C)` the path is row 0, `r1` row 1, `a` row 2, `r2` row 3 (it starts where `b` starts, and a relationship precedes a node), `b` row 4, and `c` row 5. An element that produces no row (an invalid definition, a dropped duplicate, an identifier-only restatement of an element defined elsewhere) does not consume a handle. An identifier-only appearance that declares an element because nothing else defines it takes its row at that appearance.

The order is normative. A Layer 3 parser that emits rows in a different order does not conform, even when the sets of rows are isomorphic. This costs a single-pass parser a buffer for implicit rows, and buys conformance cases that compare tables position by position.

### 2.3 Row references

A member is stored as the handle of the row it refers to. Identifiers are never used as member references inside the table. Resolution from identifier to handle happens once, when the table is built (ADR-002).

### 2.4 Table invariants

A table is well-formed when all of these hold. A check for them is part of `gram-frame`'s public surface so that any producer's output can be validated.

1. Every non-null `id` is unique across the table.
2. Every member handle is smaller than the table's row count.
3. No row is reachable from itself through `members`.
4. Row 0 exists and has no members.

Nothing here limits how many rows list the same handle as a member, anonymous or not. A chain such as `(:A)-[:R]->(:B)<-[:S]-(:C)` has one anonymous node, `(:B)`, that both relationships list, so an anonymous row can have several parents. The conformance case `paths/multi-hop-anonymous-shared-node` records it. The consequence falls on writing text from a table: such a row has no identifier to mention it by, so it can be written only once, as the shared node of a chain, and a table that needs it written twice elsewhere has no document form (RFC-003 7.10).

### 2.5 The frame row

Every table starts with the frame row. Its `id` is null, its `labels` are empty, its `props` are the leading header record, and its `members` are empty: it contains every other row implicitly, so the table does not record which elements were written as top-level statements. That is spelling and belongs in provenance. A document with no header has an empty record, and an empty document is a table of one row. The row is named for the frame because it is the outermost pattern that the table unfolds; "doc" is reserved for gramdoc, the documentation-comment language.

## 3. Alternatives Considered

3.1. **Identifier as the row key.** Rejected: anonymous elements have no identifier, and synthetic identifiers could collide with author-written ones.

3.2. **Handles assigned in post-order or by completion time.** Rejected: members would precede their containers, so a path's relationships would come before the path and the order would depend on parser internals rather than on the text.

3.3. **Rows ordered by identifier, or sorted by class.** Rejected: neither is stable under inserting an unrelated element earlier in the file, and neither can be computed in one forward read.

3.4. **Members as a separate join table of `(parent, position, child)`.** Rejected: it splits one element across two tables and makes the ordered-list invariant implicit. A list column keeps the row self-contained, and DataFrame bindings can still explode it.

3.5. **Handle comparison up to renaming.** Rejected: matching anonymous rows across two tables up to isomorphism is graph isomorphism in general, and a fixed order avoids it.

3.6. **Storing the label separator, spans, or arrow kind in the element table.** Rejected: Layer 3 parsers that skip the syntax tree could not populate them, so they could not emit identical tables.

## 4. Consequences

- Conformance cases can compare tables row by row (ADR-005), and `row` doubles as the key for the provenance table (ADR-004).
- The 32-bit handle caps a document at about four billion elements, far beyond a single text file.
- Implicit rows trail the defined ones, so inserting a forward reference changes only the tail of the table.
- Handle order is a rule every Layer 3 parser must implement. If that proves too costly, relaxing it to comparison up to renaming is a compatible change to the conformance format and does not change the table.
- Every frame has at least one row, and consumers that filter rows by class skip row 0, which is `frame`. Every other handle is one higher than it would be without it.

## 5. Related

- RFCs: RFC-001 (resolves the table-layout part of question 7.4, and question 7.1).
- ADR-002 (class derivation and resolution), ADR-004 (provenance table, keyed by `row`), ADR-005 (comparison of tables in conformance).
