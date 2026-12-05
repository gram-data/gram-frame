---
id: ADR-002
title: Two-Pass Resolution and Lowering Algorithm
status: accepted
rfcs: [RFC-001]
created: 2026-12-01
---

# ADR-002: Two-Pass Resolution and Lowering Algorithm

## 1. Context

Turning a gram document into a frame requires answers that depend on the whole text. In `(a)-[:KNOWS]->(b)` followed later by `(b:Person {name: "Bo"})`, the `(b)` in the first line is a reference to a definition that has not been read yet. Whether `[p | r1, r2]` is valid depends on the classes of `r1` and `r2`, which may be defined after `p`. A row's class (node, annotation, relationship, path, or sub-graph) is fixed at creation, so it can only be computed once every member is resolved.

A one-pass walk over the syntax tree cannot do this. Different implementations that improvise the order of resolution produce different rows and different diagnostics for the same invalid document, for example when one identifier is both a duplicate and a class conflict. The rules from the parent RFC (what is a definition, what is a reference, which cases are errors) need an order of application so that the outputs are deterministic.

## 2. Decision

Lowering runs in four steps over the whole document. Steps are logical; an implementation may fuse them if it produces the same rows and diagnostics.

### 2.1 Step 1: collect

Create the frame row first, from the header record at the root of the syntax tree: every valid entry is kept, a repeated key keeps its first value and reports `duplicate-key`, and a rejected value reports `invalid-value` and is left out. A header with a syntax error gives an empty record. The frame row is never dropped and has no members.

Then walk the syntax tree in source order. For each element, decide whether it is a definition or a reference and record it:

- An appearance **carries content** when it has labels, a record (`{}` counts), or members. Anonymous elements, annotations, paths, and `[v | ...]` patterns with members always do. Such an appearance is a **definition**: it gets a pending row and, when it has an identifier, an entry in the identifier table.
- An appearance with only an identifier carries no content and is **weak**. Nested inside another pattern (a relationship, a bracket list, or an annotation's inline target), a bare node `(a)` or bracket `[a]` is a **node reference**. As a top-level statement it is a weak definition, and an arrow subject `[r]` with only an identifier is a weak definition at any position. Weak definitions are settled after the definitions that carry content (2.2).
- A bare identifier as a member of `[v | ...]` is a **member reference**, class-agnostic.
- A multi-hop path expands to its relationship definitions plus a path definition whose members are those relationships in walk order.
- Annotations written before one pattern, such as `@a(1) @b(2) (n)`, make one annotation row whose record merges all of them. A leading `@@id:Label` gives that row its identifier and labels. A repeated key across them is a `duplicate-key`.
- A reference is resolved only while a definition that contains it survives, so a reference inside a dropped duplicate adds no diagnostic of its own. A reference shared by two hops of a chain survives while either hop does.

When an identifier is defined a second time by an appearance that carries content, report `duplicate-definition` at the second one and discard it, including its members and any elements nested in it. A subject with a repeated property key reports `duplicate-key`, produces no row, and marks its identifier invalid. Like a dropped duplicate, it takes everything written inside it.

### 2.2 Step 2: settle weak definitions, then resolve

Weak definitions are settled once every definition that carries content has been entered:

- When an identifier already has a definition, a weak definition restates it. A bare node or bracket restatement adds nothing and takes no row, regardless of the target's member count. A bare arrow restatement is compared once its endpoints are resolved: if its member targets equal those of the pattern it restates, in member order, it stands for that pattern (a path that contains it takes the original as its member). Otherwise it reports `endpoint-conflict` and is dropped. An arrow that restates a 0-member pattern also reports `endpoint-conflict`.
- When an identifier has no definition, the first weak definition becomes the definition, at its own position and with no warning, and later ones restate it.

Then, for each reference, in source order:

1. If the identifier is marked invalid, resolve it to nothing and report nothing.
2. If a definition has the identifier, resolve to its pending row. A bare-identifier member also resolves to an implicit node created by a node reference elsewhere in the document; node references are resolved first for this reason.
3. Otherwise, a nested node reference creates an implicit unlabeled `node` row and reports `unresolved-reference` as a warning; a member reference reports `unresolved-member` as an error and creates no row.

A row with an unresolved member, or with a member resolved to nothing, is dropped, and so is any row that contains a dropped row. Only the original error is reported for the cascade. Dropped rows follow the invalid-identifier rule: their identifiers are marked invalid for later references.

### 2.3 Step 3: break containment cycles

Process surviving rows in dependency order, members before containers. If any row is reachable from itself through members, report `containment-cycle` once per cycle, at the row on the cycle whose text starts last (so the report does not depend on where a traversal entered it), drop the rows on the cycle, and cascade as in step 2.

The cascade of drops in steps 2 and 3 runs to a fixed point: a reference to a row that is dropped later resolves silently to nothing, whatever its position in the text.

Graph classification (`frame`, `node`, `annotation`, `relationship`, `path`, `sub-graph`) is not part of lowering; it is computed on demand from the resulting `Frame` via the derived graph view (`graph::classify`):

| Members | GraphClass |
|---|---|
| row 0 | `frame` |
| none | `node` |
| exactly one | `annotation` |
| two, both `node` | `relationship` |
| two or more, all `relationship`, each sharing an endpoint with the one before it | `path` |
| anything else | `sub-graph` |

Restricting `(...)` references or arrow endpoints to 0-member `node` rows is a profile rule (for graph / property-graph consumers), not a Layer 2 error.

### 2.4 Step 4: number and emit

Assign handles in the order given by ADR-001 and emit the table. The result is a frame together with its diagnostics, even when the diagnostics contain errors: a document with errors yields the rows that survived.

### 2.5 Rules the corpus pins for documents with several problems

These rules say how the steps above combine when one document has several problems. They were found by comparing two other implementations with this library on random documents (SPIKE-003, SPIKE-004) and are pinned by corpus cases (`conflicts/`, `identity/`, `paths/`, `references/`, `syntax/`).

- **Property errors are found while collecting.** A repeated key or a rejected value is reported even inside an element that is dropped as a duplicate (`conflicts/repeated-key-in-dropped-duplicate`). A pattern with a syntax error is skipped as a whole before collection, so a repeated key inside it is not reported (`syntax/repeated-key-inside-syntax-error`).
- **A rejected record makes its identifier invalid.** A later definition of that identifier is dropped with no diagnostic (`conflicts/definition-after-rejected-record`). A header entry whose map value repeats a key is rejected whole, and the other header entries stay (`conflicts/header-map-repeated-key`).
- **Two kinds of drop, in this order.** Drops that happen while collecting (a duplicate, a rejected record) come before the comparison of a restating arrow, so such an arrow inside them adds no `endpoint-conflict` (`identity/bare-arrow-conflict-in-dropped-duplicate`, `identity/bare-arrow-conflict-in-rejected-record`). Drops caused by an unresolved member come after it, so an arrow inside such a container is still compared and reported, and the elements written in it stay in the frame (`identity/bare-arrow-conflict-in-unresolved-container`).
- **A reference outlives a container dropped later.** A node reference collected from a definition that survives collection resolves, and warns when it has no definition, even if its container is later dropped for an unresolved member; the implicit row stays (`references/unresolved-member-keeps-reference-warning`).
- **Chains.** The first two endpoints of a chain are written in its first hop and each later endpoint in the hop that ends at it. A hop dropped while collecting takes the node definitions written in it, and a hop that has one of them as a member is dropped by the cascade (`paths/first-hop-invalid-takes-its-endpoints`, `paths/last-hop-invalid-keeps-earlier-hops`). A node reference shared by two hops survives, and warns, while either hop does, and adds nothing when both are dropped (`paths/shared-reference-survives-one-hop`, `paths/shared-reference-silent-when-both-hops-drop`). Each hop that repeats a defined identifier reports its own `duplicate-definition` (`paths/duplicate-hops-each-reported`).
- **A cycle is reported once.** A row listed twice among the members of a container closes one cycle, not two (`conflicts/containment-member-listed-twice`); an earlier version of the library reported it twice.

## 3. Alternatives Considered

3.1. **Single pass with deferred patching of forward references.** Rejected: class and cycle checks need resolved members, so patching becomes a second pass anyway, and handle numbering would depend on when each patch happened.

3.2. **Stop at the first error and emit no frame.** Rejected: editor tooling and linters need every diagnostic, and a document-wide error list is the contract that consumers such as `relate-gram` already rely on.

3.3. **Resolve references by name inside each class table separately.** Rejected: a bare identifier inside `[v | ...]` is class-agnostic, so the lookup cannot be scoped by class before the class is known.

3.4. **Allow containment cycles.** Rejected: a row that contains itself has no finite class derivation, and consumers walking `members` would loop.

3.5. **Treat a disconnected collection of relationships as an error.** Rejected: `[g | r1, r2]` with unrelated relationships is a valid collection and becomes a `sub-graph`.

## 4. Consequences

- Three rules go beyond the parent RFC's text. The cycle rule (`containment-cycle`) covers self-reference, which the `tree-sitter-gram` reference lists as an open issue. A row with an unresolved bare-identifier member is dropped, where the RFC says only that no row is created for the member. Elements nested inside a dropped duplicate definition are discarded with it, which can drop a uniquely defined element that other rows reference, and those rows then cascade.
- Cascading drops keep the diagnostic list short but mean a frame from an invalid document is a subset of what the author intended; consumers must not treat it as authoritative while errors exist.
- Implicit rows are created only for node references, so an unresolved name inside brackets never invents a row of unknown class.
- Whether Layer 3 parsers must reproduce the partial frame is settled in ADR-003.

## 5. Related

- RFCs: RFC-001 (sections 5.2 to 5.4).
- ADR-001 (row handles and invariants), ADR-003 (diagnostic codes and partial frames).
