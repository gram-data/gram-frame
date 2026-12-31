---
id: ADR-013
title: Provenance and Diagnostic Detail in the Python and npm Bindings
status: accepted
rfcs: [RFC-003]
created: 2026-12-08
---

# ADR-013: Provenance and Diagnostic Detail in the Python and npm Bindings

## 1. Context

Lowering a gram document produces three things: the **frame** (a flat table of rows: `id`, `labels`, `props`, `members`), **diagnostics**, and **provenance**, a second table that records how each row was written: its byte span, the arrow token and direction of a relationship, the span of each label, the node kind each property value came from, and where every multi-line string sits. The Rust library `gram-frame` returns all three from `lower`. The Python wheel (`gram-frame` on PyPI) and the npm package (`@gram-data/frame`), both marshalling that same call, return only part of it:

- A row is `(id, labels, props, members)` in Python and the same four fields in npm.
- A diagnostic is the tuple `(code, severity, start, end, line, column, help)` in both.
- Nothing of provenance is returned. Three diagnostic fields are also dropped: `focus_span` (the identifier token inside `span`), `related` (secondary locations, such as where a duplicated identifier was first defined) and `dropped` (how a dropped element was written, which is the only record of it, since a dropped element has no row and no provenance).

A tool that reports problems at the arrow or the array that caused them, or that edits a file in place, cannot work from the frame alone. `relate-gram`, a tool that validates gram against the rules of the Relate database and loads it there, has a profile and a fixer that read provenance at six places and map `focus_span`, `related` and `dropped` to their error positions. A feasibility probe in `relate-gram` (SPIKE-009) installed the published 0.1.8 packages on Python 3.14 and Node 24, loaded a graph through the frame, and found the missing provenance to be the one blocker: it can check and load, but it cannot report the positions of rejections such as a relationship with no type, or fix a file. The request is gram-frame issue 21.

Three constraints shape the answer. Returning provenance on every call would make every caller pay for it: on the corpus inputs, the command-line tool's JSON output (`gram-frame table --format json`) roughly doubles, from about 46 KB to about 88 KB, when provenance is added (the figure varies with document shape), and the npm package moves results as JSON. The existing `lower` is released and its callers unpack the row and diagnostic tuples by position. And the bindings carry no semantics of their own, so whatever they return must be the library's own records, not a reinterpretation.

RFC-003 asked which provenance capability each language ships first (7.6), and ADR-008 left provenance out of the first binding as a separate decision. This ADR makes it for both bindings.

## 2. Decision

### 2.1 One new entry point; `lower` does not change

Each binding gains a second function that returns everything the library lowers, and leaves `lower` exactly as released.

- **Python:** `gram_frame.lower_with_provenance(text)`.
- **npm:** `frame.lowerWithProvenance(text)`, next to `frame.lower(text)`.

Both take the same text, apply the same input rules as `lower` (the lone-surrogate refusal of ADR-011 2.7 and the limits of ADR-010), and lower the document once. The result has three parts: `rows` (identical to the rows `lower` returns), `diagnostics` (the detailed form of 2.3) and `provenance` (2.2). Python returns them as a three-element tuple `(rows, diagnostics, provenance)`, matching the shape of `lower`'s pair; npm returns an object with those three properties.

### 2.2 Provenance mirrors the Rust types field for field

`provenance` has four members:

- `rows`: a list with one record per frame row, **indexed by row handle**, so `provenance.rows[h]` describes `rows[h]`. The library guarantees one record per row. Provenance is returned for documents with errors too, aligned to the partial frame (ADR-003).
- `props`: one record per property, ordered by row and then by source position, each carrying its row handle in `row`.
- `string_spans`: the spans of every string that contains a line break, in source order.
- `comment_spans`: the spans of every comment, in source order (ADR-004 2.3b).

A **row record** has `span`, `spelling`, `id_span`, `arrow`, `label_seps`, `label_sep_spans`, `label_spans`, `doc_comment`, `record_span` and `mentions`. `arrow`, when present, has `family`, `direction`, `span` and `brackets`. A **property record** has `row`, `key`, `key_span`, `sep`, `sep_span`, `value_span`, `value_node_kind`, `tag_span`, `array_items` (each with `span`, `node_kind` and `tag_span`) and `map_entries` (each with `key`, `key_span`, `value_span`, `value_node_kind`, `tag_span` and `array_items`). The meaning of each field is ADR-004's.

Representation rules, the same in both bindings:

| Rust | Python | npm |
|---|---|---|
| a byte span `Range<usize>` | `(start, end)` tuple | `[start, end]` array |
| `Option<T>` | `T` or `None` | `T` or `null` |
| a list | list | array |
| `Spelling`, `ArrowFamily`, `Direction` | the string ADR-004 and the corpus use (`"node"`, `"arrow"`, `"single"`, `"forward"`, and so on) | the same strings |
| `LabelSep` | `":"` or `"::"` | the same strings |
| field names | the Rust names, `snake_case` | the same names, `camelCase` |

Spans are half-open UTF-8 byte offsets into the text passed in, the same unit the diagnostics already use. A host whose strings are UTF-16 (JavaScript) does not convert them: a consumer that slices the text by a span first encodes the text to UTF-8 bytes. The binding READMEs show how.

### 2.3 Diagnostics carry the three missing fields

In `lower_with_provenance`, a diagnostic is a record with named attributes, not a tuple: `code`, `severity`, `start`, `end`, `line`, `column`, `help` (as in `lower`), plus `focus_span` (a span or null), `related` (a list of records with `label`, `span`, `line` and `column`) and `dropped` (a spelling string or null). The human-readable `message` stays out of both forms, as in `lower`. `lower`'s tuple is unchanged.

### 2.4 The WebAssembly module gains one export

The WASI module keeps `gf_lower` as is and gains `gf_lower_with_provenance`, which follows the same call protocol (allocate, write the UTF-8 text, call, read `gf_result_len()` bytes of JSON, free) and returns the JSON for 2.1. The module and the TypeScript glue ship in one package at one version, so this export is internal and not a stability promise to outside callers.

### 2.5 The corpus checks provenance in each binding

A binding's corpus runner compares provenance for every case that has a `provenance.gram` (ADR-005 2.6): it renders the binding's provenance in the corpus form (the `Row`, `Prop`, `Item`, `Entry` and `Strings` nodes) and compares it with the file, as the Rust runner does. The doc-comment field is returned but is not compared, because the corpus leaves it out until RFC-002 settles how doc comments lower. The differential run (ADR-009) adds well-formedness checks: `provenance.rows` has one record per frame row, and every span lies inside the text, starts at a UTF-8 character boundary, and ends at one.

With this in place a binding's release declaration (ADR-008 2.7) lists the provenance layer, as the library's does.

### 2.6 Release

The change is additive and ships in the next release under ADR-011 2.3 (one version, one tag for the crates, the wheel and the package). Whether that release is a patch or a minor version is the maintainers' call at release time; the crates themselves change only if the binding work finds a gap in the public API.

## 3. Alternatives Considered

3.1. **Return provenance from `lower` itself.** Rejected: it changes a released result, so callers that unpack the tuples by position break, and every caller pays for provenance it does not read. The command-line tool's JSON roughly doubles with provenance (46 KB to 88 KB on the corpus inputs; the npm module's own JSON has not been measured), and the npm package would parse it on every call.

3.2. **A flag on `lower` that adds provenance to the result.** Rejected: the return shape would depend on a boolean, which type checkers and TypeScript declarations model poorly.

3.3. **A separate `provenance(text)` function that lowers again.** Rejected: a consumer that needs both (every consumer that reports positions) lowers the document twice, and the two results are tied together only by lowering being deterministic.

3.4. **Return provenance as gram text in the corpus notation of ADR-005 2.6.** Rejected: that notation is an encoding for comparing a producer with an expected file; a consumer would parse it back into records, and it omits the doc comment and relies on conventions (property order, `anon-` names) that exist for the test, not for the caller.

3.5. **A lazy result object with query methods (`lowered.row_provenance(h)`).** Rejected for now: the WebAssembly module would have to keep the lowered result alive across calls and free it explicitly, which is new lifetime management for little gain at present document sizes. The flat records of 2.2 can be put behind such an object later without breaking them (4.1).

3.6. **Only the fields that `relate-gram` (the first consumer) reads.** Rejected: the field set is ADR-004's table, and a rule of "all of it, in the library's names" leaves no per-consumer decisions to repeat and no second list to keep in step with `Provenance`.

3.7. **Extend the diagnostic tuple to ten fields.** Rejected: three of the new fields are optional or lists, and positional access to ten fields is error-prone. Rows keep their tuple so that `rows` is identical in both calls.

3.8. **Call the command-line tool and read its JSON (`table --format json --provenance`).** Rejected for ports: it spawns a process per document, its diagnostic ranges are UTF-16 line and character positions rather than byte spans, and its JSON omits several provenance fields (`id_span`, the label and separator spans, `sep`, `doc_comment`).

## 4. Consequences

- The binding surface grows and must follow `Provenance`: a field added to the Rust type needs a matching binding change. A manifest, `bindings/provenance-fields.json`, lists every field of the Rust provenance and diagnostic types and the binding fields that carry it. A unit test in `src/provenance.rs` fails to compile or to pass when a Rust field is missing from the manifest, and each binding's tests fail when a record does not carry exactly the manifest's fields, so a new field cannot reach one side alone.
- `lower_with_provenance` costs more than `lower` in time and, for the npm package, in JSON size. Callers that only need rows and diagnostics keep `lower`.
- A `relate-gram` port in either language can be the Relate profile, the Cypher loader and the exporter without a reader of its own, and the fixer can follow, since the fixer reads arrows, tag spans, array items and string spans. Tagged-value handling in `relate-gram` is its own work and unaffected.
- Dropped elements still have no provenance record (ADR-004 2.3); `dropped` on the diagnostic remains the only record of how they were written.
- ADR-008's statement that provenance is not part of the first binding is superseded for bindings by this ADR once it is accepted; the sentence should then point here.
- Each binding's corpus runner gains a renderer for the provenance nodes of ADR-005 2.6 (new test code in Python and TypeScript); that is follow-up work.
- The READMEs of both bindings and the release declaration change, and each gains an example of reading text by a byte span.
- The CLI JSON writes `label_separators` for the field ADR-004 calls `label_seps`. The bindings follow ADR-004, so the two differ in one name (4.2).

Open questions:

4.1. **Is a lazy result object needed?** If provenance for large documents proves too big to marshal eagerly, the flat records of 2.2 can sit behind a lazy object. A measurement on large inputs in each host decides it.

4.2. **Should the CLI JSON's `label_separators` be renamed `label_seps`?** Doing so changes a released schema (ADR-006 says schema changes after the first release need a version bump); leaving it keeps one name that differs between the CLI and the bindings.

4.3. **Should a binding offer a helper that converts byte spans to UTF-16 offsets for JavaScript?** The decision leaves the conversion to the consumer.

4.4. **When are doc comments compared?** The binding returns `doc_comment`, but the corpus does not compare it until RFC-002 settles doc-comment lowering.

## 5. Related

- RFCs: RFC-003
- ADR-004 (the provenance table whose fields this returns), ADR-003 (diagnostics), ADR-005 (the corpus form of provenance), ADR-006 (the CLI JSON shape), ADR-008 (strategy and conformance declaration), ADR-009 (the differential set), ADR-011 (the bindings' packaging and 2.7 input rule).
- Request: gram-frame issue 21, with the evidence in `relate-gram`'s SPIKE-009.
