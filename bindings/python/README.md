# gram-frame for Python

The gram frame: a flat table of elements lowered from [gram](https://github.com/gram-data/tree-sitter-gram) text, with diagnostics. This package is the Rust library [`gram-frame`](https://github.com/gram-data/gram-frame) built as a Python extension, so it follows exactly the rules the library does.

```python
import gram_frame

rows, diagnostics = gram_frame.lower("(a:A {x: 1})-[:R]->(b)")
# rows: (id, labels, props, members) tuples; row 0 is the frame row; props is a gram_value.MapValue
# diagnostics: (code, severity, start, end, line, column, help), start and end are byte offsets
```

## Provenance

`lower` returns the frame and basic diagnostics. `lower_with_provenance` lowers the same text once and also returns how it was written (ADR-013):

```python
rows, diagnostics, provenance = gram_frame.lower_with_provenance(text)
# rows: the same tuples as lower
# diagnostics: records with code, severity, start, end, line, column, help,
#              focus_span, related (label, span, line, column) and dropped
# provenance.rows: one record per row, by handle (span, spelling, id_span, arrow, label_seps,
#                  label_sep_spans, label_spans, doc_comment, record_span, mentions)
# provenance.props: one record per property (row, key, key_span, sep, sep_span, value_span,
#                   value_node_kind, tag_span, array_items, map_entries)
# provenance.string_spans: the spans of strings that contain a line break
# provenance.comment_spans: the spans of every comment
```

Records have named attributes (`types.SimpleNamespace`). A span is a `(start, end)` tuple of **UTF-8 byte offsets**, the unit the diagnostics already use, so slice the encoded text, not the `str`:

```python
data = text.encode("utf-8")
arrow = provenance.rows[handle].arrow
data[arrow.span[0]:arrow.span[1]].decode("utf-8")   # '-[:R]->'
```

Provenance is returned for documents with errors too, aligned to the partial frame. A dropped element has no provenance record; its diagnostic's `dropped` says how it was written. Use `lower` when you do not need any of this.

Property values are `gram_value` objects. Requires Python 3.10 or later. `lower` raises `UnicodeEncodeError` for a string with a lone surrogate, which has no UTF-8 encoding.

## The frame is not a tree

A row's `members` are row indexes, not nested rows. One row can be a member of several rows, and can appear twice in one row's `members` (a self-loop `(a)-[r:R]->(a)` lists `a` twice), so the frame is a directed acyclic graph of rows, never a tree. Rows are never copied: reaching a row by two paths reaches the same row.

- Walk `members` with a visited set, or memoize per row index. Treating members as children visits a shared row once per path, and the unfolded size can be exponential in the size of the table (31 elements can unfold into 2^30 leaves).
- Row order says nothing about depth: a member can come before or after its container.
- Rows do not record their parents. Build the inverse index once if you need it.
- A row is an atomic pattern (no members), one member (provisionally an annotated pattern, ADR-012 4.4) or a general pattern (two or more); the number of members is the first thing to look at.

The model is in [ADR-012](https://github.com/gram-data/gram-frame/blob/main/design/adr/ADR-012-frame-data-model-and-arity-view.md).

## Conformance declaration (ADR-008 2.7)

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `vX.Y.Z` of the release |
| Fidelity | Shared core: the frame and diagnostics are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, diagnostics and provenance) |

## Build and test

```bash
cd bindings/python
python -m venv .venv && . .venv/bin/activate
pip install maturin pytest gram-value
maturin develop --release
pytest
```
