---
id: ADR-004
title: Provenance Table for Syntax-Level Facts
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-004: Provenance Table for Syntax-Level Facts

## 1. Context

Gram text carries facts that the meaning of a document does not depend on, but that tools need. The relationship `(a)-[:KNOWS]->(b)` can be written with `-->`, `--`, `<-->`, `==>`, or `~~>`, and each spelling renders and edits differently. A label can follow `:` or `::`. An integer can be written `010`, `0x8`, or `8`. An error message needs the byte span of one key inside a record, not just of the whole element.

A prototype typed layer over the `tree-sitter-gram` tree showed what a strict-subset loader needs beyond the element table: spans on tokens and identifiers (not only on patterns), the grammar node kind a value came from (octal is a spelling that a value forgets), arrow family and direction, and `:` versus `::`. Recording these in the element table would prevent Layer 3 parsers, which skip the tree, from emitting identical tables. Dropping them would make formatters, linters, and any profile that restricts arrow families impossible.

## 2. Decision

### 2.1 A second, optional table keyed by row handle

Layer 2 can produce a **provenance table**. It is optional, produced only by Layer 2, and not part of the frame. A Layer 3 parser need not produce it, and conformance cases do not compare it.

The table has one record per element row, joined on `row` (ADR-001):

| Column | Type | Meaning |
|---|---|---|
| `row` | row handle | The element this record describes. |
| `span` | byte range | The element's text. For a hop of an arrow chain, from the hop's left node through its right node. For an implicit row, the first reference to it. |
| `spelling` | enum | How the element was written: `node`, `arrow`, `bracket`, `path`, `annotation-shorthand`, `bare-reference`, `frame`. The frame row, row 0, spans the whole text and has no identifier, labels, or arrow; the header's properties are recorded under it. |
| `id_span` | byte range or null | The identifier's text. |
| `arrow` | record or null | For relationships written in arrow form: `family`, from the arrow's body character: `single` (`-`), `double` (`=`), or `squiggle` (`~`); `direction`: `forward`, `backward`, `both`, or `none` (undirected; `Direction::Undirected` in the Rust API); `span`, the byte range of the arrow token itself (distinct from the row's hop span); and `brackets`, the optional byte range of `[...]` inside the arrow token when present. These follow the four arrow node kinds in the grammar (`undirected_arrow`, `left_arrow`, `right_arrow`, `bidirectional_arrow`). |
| `label_seps` | list of `:` or `::` | One per entry of the row's `labels`. |
| `label_sep_spans` | list of byte range | The byte range of each `:` or `::` separator token, parallel to `label_seps`. |
| `label_spans` | list of byte range | One per label name. |
| `doc_comment` | byte range or null | The doc comment (`/** ... */`) written immediately before the element, with nothing between; a plain `//` comment between them breaks the attachment. A comment before a chain belongs to its first row (the path row, or the only relationship). A comment before the header record belongs to the frame row. |
| `record_span` | byte range or null | On the frame row only: the byte range of the header record when the document wrote one, even an empty `{}`; null when it did not (the frame is the same either way). Null on every other row. |
| `mentions` | list of byte range | Every appearance of the row's identifier that resolved to the row, in source order: its definition, an identifier-only `(a)` that restated or declared it, each reference to it as a relationship endpoint or member, and a restating arrow. A node appearance spans the node, a bare member spans the identifier, any other element spans the element. Appearances dropped with a diagnostic are not listed. Empty for rows without an identifier and for the frame row. |

### 2.2 Property provenance

A second provenance table has one record per property, keyed by `(row, key)`:

| Column | Type | Meaning |
|---|---|---|
| `row`, `key` | handle, string | The property. |
| `key_span`, `value_span` | byte range | The text of the key and of the value. |
| `sep`, `sep_span` | `:` or `::`, byte range | The separator between key and value and its byte range (empty span for `@k(v)` annotations). |
| `value_node_kind` | string | The syntax-tree node kind the value was lowered from (for example `octal`). |
| `tag_span` | byte range or null | For `tagged_string` values, the byte range of the tag name. |
| `array_items` | list of `{span, node_kind, tag_span}` | For `array` values, the byte range and syntax-tree node kind of each scalar element in order (empty for non-arrays). `tag_span` is the byte range of the tag name when the element is a tagged string, as for a property value. |
| `map_entries` | list of `{key, key_span, value_span, value_node_kind, tag_span, array_items}` | For `map` values, one entry per map entry in order (empty for non-maps). An entry's value is a scalar or an array of scalars, since gram maps do not nest in maps, so an entry carries the same value facts as a property: its `tag_span` and `array_items` are filled the same way. |

The property values, the elements of array values and the entries of map values are recorded, which locates every scalar in a record, including every multi-line string. A map entry that is an array records its scalar elements in the entry's `array_items`.

### 2.3 Dropped elements have no provenance

Elements that produce no row (invalid definitions, dropped duplicates, identifier-only restatements) have no provenance record. Their location is carried by the diagnostic that reports them, and for a dropped duplicate definition or conflicting arrow that diagnostic also records how the element was written (`dropped`, ADR-003 2.1).

A dropped element can still hold text that a tool editing the document must not split, so the multi-line strings are listed separately.

### 2.3a Multi-line string spans

`Provenance` also lists the byte span of every string that contains a line break, in source order, whether the string is in an element the frame keeps, in one it drops, or in text with a syntax error. In gram these are the fenced strings (` ``` `, with or without a tag); a quoted string cannot contain a raw newline, and a comment that mentions a fence is not a string. A tool that inserts a line (a comment above a diagnostic's line, for example) takes its protected ranges from this list and does not start a line inside one. The list comes from the syntax tree, not from the rows, so the definition of a fenced string stays with the grammar. `table --provenance --format json` shows the list as `string_spans` on each file.

### 2.3b Comment spans

A tool that rewrites a document carries each comment to its output, so `Provenance` lists the byte span of every `comment` and `doc_comment` node, in source order, wherever it is written: before, inside or after the header record, between the hops of a path, and inside an element that lowering drops. A span excludes the line ending, including the `\r` of CRLF. In text with a syntax error the list holds the comments the parser recovers. Which element a comment belongs to is the consumer's decision; `doc_comment` (2.1) is unchanged. `table --provenance --format json` shows the list as `comment_spans` on each file.

### 2.4 Profiles that need provenance

A profile that checks spelling (arrow family, `:` versus `::`) must run on Layer 2. A profile that checks only the element table can run on any conforming producer, so a Layer 3 parser can implement it.

## 3. Alternatives Considered

3.1. **Provenance columns inside the element table.** Rejected: Layer 3 parsers could not populate them, so the tables would differ between producers.

3.2. **Attach source spans to each `gram-value` value.** Rejected: `gram-value` models values independent of any text, and spans in it would make equal values compare unequal.

3.3. **Keep the syntax tree and let consumers read spelling from it.** Rejected: that is the arrangement the frame replaces, and it forces every consumer to depend on the tree.

3.4. **One wide table for provenance, with property records nested.** Rejected: a row has a variable number of properties, so nesting makes the table ragged in DataFrame bindings.

## 4. Consequences

- Layer 2 emits more data than Layer 3. The Rust `lower` always builds provenance, which costs little because every fact is read while the syntax tree is walked; callers who want only the frame ignore it.
- The enum values for `arrow` mirror the grammar's arrow forms, so a grammar change to the arrow set changes this table and needs an amendment.
- No conformance cases cover provenance in the first corpus version. Layer 2's own unit tests carry that burden until a later ADR adds a case kind.
- The header record is not covered; see RFC-001 question 7.1.

## 5. Related

- RFCs: RFC-001 (resolves the provenance-layout part of question 7.4).
- ADR-001 (row handles).
