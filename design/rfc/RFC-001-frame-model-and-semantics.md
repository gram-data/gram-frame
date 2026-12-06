---
id: RFC-001
title: Frame Model and Core Semantic Rules
status: accepted
created: 2026-11-21
adrs: [ADR-001, ADR-002, ADR-003, ADR-004, ADR-005, ADR-006, ADR-007, ADR-012]
---

# RFC-001: Frame Model and Core Semantic Rules

## 1. Summary

[gram](https://github.com/gram-data/tree-sitter-gram) is a text notation for graph-shaped data: nodes `(a:Person {name: "Ada"})`, relationships `(a)-[:KNOWS]->(b)`, annotations `@k(v) (a)`, paths `(a)-[:R]->(b)-[:S]->(c)`, and general subject patterns `[s | a, b]`. Every form is a spelling of one data structure, a pattern: a subject (optional identifier, labels, properties) plus an ordered list of member patterns. `tree-sitter-gram` defines the concrete syntax and `gram-value` defines property values, but parsed syntax alone does not say which elements exist, which identifiers refer to the same element, or which documents are invalid.

A **frame** answers those questions: a flat, domain-neutral table with one row per element, each row carrying an optional identifier, labels, properties, and an ordered member list of row references (with row 0 holding the document header). Because every element is a row, identity must be reconciled. Graph concepts (`node`, `annotation`, `relationship`, `path`, `sub-graph`) are a **derived view** over the frame, so non-graph gram documents (such as trees, ASTs, or poems) are not forced into property-graph terminology, while graph consumers and strict property-graph profiles (such as `relate-gram`) layer cleanly on top.

This RFC settles the scope of the frame and the core rules that produce it: how definitions and references resolve, what counts as an error, how paths and annotations lower, how the derived graph view classifies rows, and where universal gram semantics end and consumer-specific subsets begin. Rule details beyond these, and all storage and API choices, belong to child ADRs.

## 2. Problem / Motivation

Tools that read gram each rebuild semantic rules, because syntax leaves key questions open:

- **Lenient syntax trees.** `tree-sitter-gram` is built for incremental editor parsing. Repeated record keys parse without error, and malformed input yields `MISSING` or `ERROR` nodes rather than semantic diagnostics.
- **Divergent lowerings.** `docs/gram-reference.md` (Section 12) in `tree-sitter-gram` lists multi-hop path lowering, document root representation, forward-reference mechanics, duplicate definitions, and self-reference as open issues. The existing readers disagree: the Rust library `pattern-rs` lowers `(a)-[:R]->(b)-[:S]->(c)` as a relationship `S` whose first member is relationship `R`, while the `tree-sitter-gram` README documents the flat form `[ | [R | a, b], [S | b, c] ]`.
- **Lost distinctions.** Lowering straight to a recursive `Pattern<Subject>` discards arrow family and direction (`-->`, `--`, `<-->`, `==>`, `~~>`), collapses `:` and `::` label separators, and silently merges repeated property keys. The `relate-gram` graph loader's `SPIKE-006` probe records each of these; the kickoff note [design/notes/2026-11-16-layers-and-the-frame.md](../notes/2026-11-16-layers-and-the-frame.md) summarizes them.
- **Duplicated downstream effort.** Property-graph tools such as `relate-gram` need to tell definitions from bare references, reject duplicate definitions, and check arity. Each currently implements those rules itself.

## 3. Goals

1. **Flat, identity-keyed frame.** An element table in which every row has a stable handle, an optional user-authored identifier, and an ordered list of member references, with no stored class: a row's classification is derived from its members (5.2).
2. **Deterministic identity rules.** Definitions, references, forward references, duplicate definitions, and anonymous elements each resolve to specified rows and diagnostics.
3. **Explicit lowering rules.** The derivation of a row's graph class from its member count and member classes, member ordering, and canonical lowering of multi-hop paths and annotations.
4. **Profile separation.** A clear line between universal gram semantics (Layer 2, `gram-frame`) and stricter consumer subsets such as property-graph-only profiles.
5. **Conformance testability.** The frame and its diagnostics are expressible as language-neutral cases: gram text in, expected frame and diagnostics out.

## 4. Non-Goals

- **Changing gram syntax.** `tree-sitter-gram` (`grammar.js`) remains the practical authority for syntax.
- **Property-value semantics.** Value kinds, canonical text, and host-language mappings belong to `gram-value`.
- **Physical layout and APIs.** Row-handle naming and assignment, side-table columns, in-memory table layouts, DataFrame bindings, and language-specific packages belong in child ADRs.
- **A single database data model.** Property-graph rules (no multi-hop paths, required relationship labels) are consumer profiles, not universal gram rejections.

## 5. Proposed Approach (high-level)

### 5.1 Layered architecture

`gram-frame` is **Layer 2**, between `tree-sitter-gram` (Layer 1, concrete syntax tree) and direct-to-frame or domain-specific loaders (Layer 3, such as `relate-gram`). Layer 2 consumes the syntax tree and `gram-value` values, reports syntactic and semantic diagnostics with source positions, and projects the document into a canonical frame. Layer 3 parsers may skip the syntax tree for footprint reasons; they must produce the same frame and diagnostics for the subset they accept.

### 5.2 Patterns, derived graph classes, and annotations

The pattern is the authoritative model; other forms are spellings of it:

- `(a)-[r]->(b)` is `[r | a, b]`, and `(c)<-[r2]-(d)` is `[r2 | d, c]`.
- `@k(v) (a)` is `[{k: v} | a]`, an anonymous 1-member pattern wrapping the inline pattern that follows it.

The core frame table is **graph-neutral** and stores no `class` column: a row holds only its handle, optional identifier, labels, properties, and ordered member handles. Because a frame is immutable once lowered, a row's members never change.

For graph-oriented consumers, `gram-frame` provides a derived **graph classification view** computed purely from row positions and member lists:

- `frame`: row 0 (§5.7), the document itself.
- `node`: no members.
- `annotation`: exactly one member, whatever it is.
- `relationship`: two members, both classified as `node`.
- `path`: two or more members, all `relationship`s, forming a connected walk (§5.4).
- `sub-graph`: any other collection.

In the universal frame, a bare parenthesized reference `(a)` or bracket `[a]` resolves to `a` regardless of `a`'s member count — so connecting two composite patterns with an arrow `(c1)-[:NEXT]->(c2)` or restating `()-[r:R]->()` with `(r)` is valid in the structural frame. Restricting arrow endpoints or `(...)` references to 0-member nodes belongs to graph and property-graph profiles.

*Revision, 2026-12-02.* Earlier drafts stored `class` on every row and reported `class-conflict` when `(a)` resolved to a row with members. Because `Frame` is immutable and `gram` is also used for non-graph structures (such as `pattern-rs` trees or poems where a couplet has two members), storing property-graph classes in Layer 2 overspecified the core model. `class` is now a derived graph view (`graph::classify`), and node-only endpoint checks belong to graph/property-graph profiles.

*Revision, 2026-12-06.* Goals 1 to 3 and the alternative of storing the class were rewritten to match the revision above: they still described a stored class and a `class-conflict` diagnostic. The frame's data model (shared members, so not a tree) and the arity view under the graph classes are stated in ADR-012.

### 5.3 Definitions, references, and errors

Every row has a stable handle that members use to refer to it, including rows for anonymous elements, and a nullable identifier, the one the author wrote. An identifier names one element across the whole document, not within a top-level pattern. Layer 2 resolves identifiers in two passes over the whole document:

- **Content and restatement.** Several appearances of one identifier restate one element. An appearance *carries content* when it has labels, a record (an empty `{}` counts), or, for a bracket pattern, members. At most one appearance of an identifier may carry content. A second is an error, whether it repeats the first exactly or differs; the first is kept and the later one is dropped. An appearance with only an identifier, such as `(a)`, `[a]`, or the `[r]` of `-[r]->`, carries no content and restates the element, wherever it sits and whether it comes before or after the one that carries content.
- **References and declarations.** A bare node or bracket appearance nested inside another pattern, including an annotation's inline target, refers to the row with that identifier. If nothing defines it, a warning is reported and an unlabeled `node` is created. A bare node written as a top-level statement restates an element defined elsewhere, and when nothing else defines the identifier it declares an unlabeled `node`, without a warning, because a top-level statement is a declaration and not a typing risk.
- **Arrow restatements.** An arrow with only an identifier restates the relationship with that identifier. Its endpoints must be the same as the relationship's, compared in member order, so a reversed arrow that names the same endpoints in arrow order matches. When no appearance carries content, the first arrow defines the relationship. Different endpoints are an error, and the later appearance is dropped.
- **Unresolved bare-identifier members.** A bare identifier as a member inside `[v | ...]` that no definition resolves is an error, and no row is created for it.
- **Invalid definitions.** A subject with a repeated property key is an error and produces no row. Its identifier is marked invalid: references to it resolve silently to nothing, rows that depend on them are dropped, and only the original error is reported.

*Revision, 2026-12-01.* The definition rule was first written as "a node with labels or properties, any bracket, any arrow, or any standalone node". Comparing it with real documents showed that identifier-only restatements are common and accepted elsewhere, so a definition is now an appearance that carries content. The motivating cases are an identity fixture in `relate-gram` that restates a node and a relationship by bare identifier, and `pattern-rs` schemas that refer to a bracket pattern as `[a]`.

### 5.4 Paths

A multi-hop path such as `(a)-[r1]->(b)<-[r2]-(c)` emits each `relationship` row (`[r1 | a, b]` and `[r2 | c, b]`) plus a `path` row whose members are those relationships in walk order. A single hop is only a relationship; it has no `path` row. A walk is connected when each relationship shares an endpoint with the one before it, whatever the arrow family or direction. Each relationship's own member order follows its arrow, so a reversed arrow does not change the relationship's endpoints. All member lists preserve walk or source order, so outputs are deterministic.

### 5.5 Profiles and provenance

Consumers such as `relate-gram` accept a property-graph-friendly subset (arrow-syntax relationships only, no annotations or paths, strict duplicate-key and dangling-reference rejection). Profiles apply at two levels: frame-level rules (classes, arity) and syntax-level rules (arrow family, `:` vs `::`, bracket vs arrow spelling).

The element table carries only what the class and identity rules need, so that Layer 2 and Layer 3 producers can emit identical tables. Syntax-level facts (arrow family and direction, label separator, source spans, the grammar node a value came from) live in an optional provenance table keyed by row handle, produced by Layer 2 only. A profile that needs provenance runs on Layer 2; one that needs only the element table also runs on any conforming Layer 3 parser.

### 5.6 Conformance format

Each conformance case is a gram input, an expected frame, and expected diagnostics. Expected frames are written in gram as a flat list of subject patterns whose members are bare-identifier references. Expected diagnostics are listed beside them with a code, severity, and source span.

### 5.7 The frame row

A gram document is a single pattern whose record is the leading header record `{...}` and whose elements are the document's statements. The frame is that pattern unfolded into a table, and row 0 is the pattern itself: class `frame`, with no identifier, no labels, the header as its record, and no members. Its containment of every other row is implicit in the table, so the frame row is the same for any spelling of the same elements. Whether an element is written as a top-level statement or inside another pattern is spelling: it does not change the frame, and no map, fold, or other operation over the frame depends on it. Where it matters to a tool, it belongs to provenance.

The header is read like any other record. A repeated key or a rejected value is an error, and the frame row keeps every entry that was valid, with the first of a repeated key, so a mistake in the header never drops the rest of the document. A profile reads its declaration, such as `kind: ontology`, from this record. The frame row is never dropped and never a member of another row's derivation; it can be the target of an annotation, which is how a comment on the whole document could be written.

*Revision, 2026-12-01.* The header record was first left open as either a reserved row or metadata beside the table (question 7.1). The class of row 0 was first called `document`; it is `frame` so that `doc` always means gramdoc, the documentation-comment language.

## 6. Alternatives Considered

- **Recursive `Pattern<Subject>` as the sole canonical model.** Rejected: it erases classification, leaves identity reconciliation to every consumer, and forces them to rediscover nodes, relationships, and paths from nested patterns.
- **Class determined by written form** (arrow means `relationship`, `[x | a, b]` means `sub-graph`). Rejected: patterns with node endpoints would produce different frames depending on spelling, instead of structure alone. Spelling is recorded as provenance.
- **Graph class determined by member count alone.** Rejected: a two-member pattern may be a relationship or a collection of non-nodes, and a path is valid only if its members are connected relationships, which needs member classes. Member count remains a coarser view under the graph classes (ADR-012).
- **Storing the class on every row.** Rejected: a frame is immutable and gram also encodes non-graph structures, so a stored graph class fixes one reading of the data and gives every producer and conformance case a column whose edge cases are unsettled. The class is derived (5.2). ADR-012 records when an optional class or arity column could be added, for example by a columnar consumer.
- **A `path` row without its `relationship` rows.** Rejected: profiles that forbid paths would have to re-derive relationships from the path row.
- **Merging duplicate definitions, or last-wins on repeated keys.** Rejected: both let invalid documents yield a frame that looks valid, and neither can be recovered by a stricter consumer after the fact.
- **Encoding property-graph restrictions into universal gram semantics.** Rejected: gram supports annotations, sub-graphs, undirected and bidirectional arrows, and arbitrary subject patterns, and rejecting them universally would invalidate valid documents.

## 7. Open Questions

7.1. **Leading metadata record.** Resolved in 5.7: the header record is the record of the frame row, row 0.

7.2. **Profile declaration.** Whether profiles are expressed as a declarative schema evaluated by Layer 2 or as a structured policy hook is left to a child ADR.

7.3. **Partial frames after errors.** An invalid definition produces no row while the rest of the document still yields rows. Whether conformance requires Layer 3 parsers to reproduce that partial frame or allows them to stop at the first error is unsettled.

7.4. **Row handle and provenance layout.** Handle naming and assignment, and the provenance table's columns, are left to child ADRs. The `SPIKE-007` findings (spans on tokens and identifiers, the originating grammar node kind) are the starting inventory.

7.5. **Profile-supplied identity.** The ontology profile derives an element's identity from its type, so `[:PLAYS | ...]` is referred to as `PLAYS`. Resolving that reference needs the profile's identity before the universal rules look for a definition, so a profile cannot only check the finished table. Whether a profile may supply identities to resolution, and through what mechanism, is left to the profile-declaration decision in 7.2.

## 8. ADRs

- [ADR-001](../adr/ADR-001-frame-table-and-row-handles.md): Frame Table Columns and Row Handles
- [ADR-002](../adr/ADR-002-resolution-and-lowering-algorithm.md): Two-Pass Resolution and Lowering Algorithm
- [ADR-003](../adr/ADR-003-diagnostics-and-partial-frames.md): Diagnostic Shape, Codes, and Partial-Frame Conformance
- [ADR-004](../adr/ADR-004-provenance-table.md): Provenance Table for Syntax-Level Facts
- [ADR-005](../adr/ADR-005-conformance-case-format.md): Conformance Case Format for Frames
- [ADR-006](../adr/ADR-006-command-line-tool.md): A Command-Line Tool for Checking and Inspecting Frames
- [ADR-007](../adr/ADR-007-consumer-profiles.md): Consumer Profiles and Policy Evaluation
- [ADR-012](../adr/ADR-012-frame-data-model-and-arity-view.md): The Frame's Data Model: Patterns, Shared Members, and the Arity View
