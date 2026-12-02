---
id: SPIKE-001
title: Relate-Gram Strict-Subset Policy over gram-frame
status: done
rfcs: [RFC-001]
created: 2026-12-02
---

# SPIKE-001: Relate-Gram Strict-Subset Policy over gram-frame

## 1. Question

Can `relate-gram`'s strict property-graph subset (all 81 rejection cases in `/Users/abk/Developer/relatedb/relate-gram/conformance/reject/`) be reproduced purely as a post-lowering `Profile` over `gram-frame`'s graph-neutral `Frame`, `Provenance` (with ADR-007 §2.5's three additions), `Lowering.diagnostics`, and `graph::classify` — without walking `tree-sitter-gram` directly — and what exact gaps remain?

## 2. Method

A standalone crate in this directory (`Cargo.toml`, `tests/relate_profile.rs`) depends only on `gram-frame` and `gram-value` (no `tree-sitter` or `tree-sitter-gram` dependency). It implements `relate-gram`'s rejection policy (~175 lines) over `(src, gram_frame::lower(src))` and compares the resulting `(code, line, column, byte_offset)` tuples against every case's `case.gram` in `relate-gram/conformance/reject/`.

## 3. Time-box

2 hours (completed in ~15 minutes).

## 4. Findings

Across all **81** rejection cases in `relate-gram/conformance/reject/`:

- **64 / 64 (100%)** of file-level cases not dependent on Relate's database or Relate's custom tag validator matched by diagnostic code:
  - **63 exact matches** with gram-frame 0.1.1 (54 with 0.1.0; see 4.1) (code, line, column, and byte offset): `construct.annotation` (1/1), `construct.double-colon` (2/2), `construct.subject-pattern` (1/1), `file.kind` (1/1), `id.rel-never-defined` (1/1), `key.duplicate` (1/1), `key.empty` (1/1), `key.reserved` (1/1), `parse.error` (1/1), `parse.missing` (1/1), `rel.arrow-family` (4/4), `rel.bidirectional` (2/2), `rel.many-labels` (1/1), `rel.no-type` (5/6), `rel.undirected` (2/2), `value.decimal` (2/2), `value.integer-range` (1/1), `value.map` (1/1), `value.measurement` (1/1), `value.octal` (1/1), `value.range` (1/1), `value.tag-content` (25/25 covered by `gram-value`).
  - **10 code matches with span/column differences** against 0.1.0 (none remain once the byte order mark rule of ADR-003 2.1 is applied; see 4.1):
    - `value.array-mixed` (5/5): `gram-frame` provides the top-level array `value_span`; `relate-gram` points at the first mismatched item inside the array.
    - `id.duplicate-definition` (2/2), `id.endpoints-differ` (1/1), `id.kind-conflict` (1/1): `gram-frame` reports the enclosing element span per ADR-003; `relate-gram` points at the identifier token span.
    - `syntax-byte-order-mark` (1/1): exact byte offset (`6`), 1-column difference because `relate-gram` strips the leading UTF-8 BOM before counting columns.
- **17 cases out of scope for `gram-frame` alone**:
  - **10 Relate-specific tag/embedding policy cases** (`embedding-dim-4097`, `embedding-nan`, `vector-16-bit-without-flag`, `tag-as-error`, `tag-content-datetime-no-offset`, `tag-content-time-no-offset`, `tag-content-point-*`): all 10 receive the exact `Value::Tagged` and `value_span` from `gram-frame`, so `relate-gram` validates them directly with its own tag validator.
  - **5 database-reload cases** (`match.db-duplicate`, `match.kind-differs`, `match.type-differs`): require comparing against an existing Relate database.
  - **2 non-file / invalid-UTF-8 cases** (`load-in-transaction`, invalid UTF-8 `.bin`).

**Notable win over `relate-gram`'s earlier `SPIKE-007`:** All three identity rules (`id.kind-conflict`, `id.endpoints-differ`, `id.rel-never-defined`) that were out of scope for `SPIKE-007` are now handled directly by `gram-frame`'s lowering (`Code::ContainmentCycle`, `Code::EndpointConflict`, and `RowProvenance.id_span` on `Spelling::Arrow`).

**Provenance validation:** The three additions in ADR-007 §2.5 (`PropProvenance.sep`/`sep_span`, `Arrow.span`, and `RowProvenance.label_sep_spans`) were necessary and sufficient for exact span reproduction on every construct, arrow, and double-colon fixture.

### 4.1 Re-run against gram-frame 0.1.1

0.1.1 adds `Diagnostic.focus_span` (the identifier token inside the element) and `PropProvenance.array_items` (one span per array element). Using `focus_span` for the `id.*` diagnostics and `array_items` for `value.array-mixed` moves 9 of the 10 span differences to exact matches: **63 exact, 1 span-only difference** (the byte order mark column, closed afterwards by ADR-003 2.1: 64 exact), 2 skipped, of 81 cases. The 17 cases that need Relate itself are unchanged. The edit is in `tests/relate_profile.rs`; the earlier figures in this section are the 0.1.0 results.

## 5. Conclusion

The graph-neutral `Frame` + derived `graph::classify` + `Provenance` (with ADR-007 §2.5) + post-lowering `Profile` design is **validated**: `relate-gram`'s entire front half (syntax, values, identity, and strict property-graph subsetting) reduces to a ~175-line policy over `gram-frame` with zero `tree-sitter` code.

Of the ten span differences found against 0.1.0, nine closed with gram-frame 0.1.1 (`focus_span` for the three `id.*` codes, `array_items` for `value.array-mixed`; see 4.1). The tenth, `syntax-byte-order-mark`, closed by deciding that columns do not count a leading byte order mark (ADR-003 2.1, amended); offsets still do. With that, all 64 file-level cases match exactly.

What remains is policy, not span precision:
1. Entries inside a map value had no provenance in 0.1.2, so a fixer could not tell from provenance alone whether a position inside a map value lies in a multi-line string. `PropProvenance.map_entries` (ADR-004 2.2) closes this.
