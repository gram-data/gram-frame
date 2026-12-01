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

Walk the syntax tree in source order. For each element, decide whether it is a definition or a reference and record it:

- A node-form pattern with labels or properties, a top-level standalone `(a)`, and any relationship, annotation, path, or `[v | ...]` pattern are **definitions**. They get a pending row and, when they have an identifier, an entry in the identifier table.
- A node-form pattern with no labels and no properties inside a relationship, or as an annotation's inline target, is a **node reference**.
- A bare identifier as a member of `[v | ...]` is a **member reference**, class-agnostic.
- A multi-hop path expands to its relationship definitions plus a path definition whose members are those relationships in walk order.
- Annotations written before one pattern, such as `@a(1) @b(2) (n)`, make one annotation row whose record merges all of them. A leading `@@id:Label` gives that row its identifier and labels. A repeated key across them is a `duplicate-key`.
- A reference is resolved only while a definition that contains it survives, so a reference inside a dropped duplicate adds no diagnostic of its own. A reference shared by two hops of a chain survives while either hop does.

When an identifier is defined a second time, report `duplicate-definition` at the second definition and discard it, including its members and any elements nested in it. A subject with a repeated property key reports `duplicate-key`, produces no row, and marks its identifier invalid. Like a dropped duplicate, it takes everything written inside it.

### 2.2 Step 2: resolve

For each reference, in source order:

1. If the identifier is marked invalid, resolve it to nothing and report nothing.
2. If a definition has the identifier, resolve to its pending row. A bare-identifier member also resolves to an implicit node created by a node reference elsewhere in the document; node references are resolved first for this reason.
3. Otherwise, a node reference creates an implicit unlabeled `node` row and reports `unresolved-reference` as a warning; a member reference reports `unresolved-member` as an error and creates no row.

A row with an unresolved member, or with a member resolved to nothing, is dropped, and so is any row that contains a dropped row. Only the original error is reported for the cascade. Dropped rows follow the invalid-identifier rule: their identifiers are marked invalid for later references.

### 2.3 Step 3: derive classes

Process rows in dependency order, members before containers. If any row is reachable from itself through members, report `containment-cycle` once per cycle, at the row on the cycle whose text starts last (so the report does not depend on where a traversal entered it), drop the rows on the cycle, and cascade as in step 2.

Derive each row's class from its member count and members' classes:

| Members | Class |
|---|---|
| none | `node` |
| exactly one | `annotation` |
| two, both `node` | `relationship` |
| two or more, all `relationship`, each sharing an endpoint with the one before it | `path` |
| anything else | `sub-graph` |

A collection of relationships that is not connected is a `sub-graph`, not an error. An arrow chain is connected by construction, since consecutive hops share a node, so only the bracket spelling can produce a disconnected collection.

A node-form pattern `(a)` asserts class `node`. When a node reference resolves to a definition of any other class, in either textual order, the reference reports `class-conflict` at the reference's span, and the relationship or annotation that contains the reference is dropped as in step 2. This also covers an arrow-form endpoint that resolves to a non-node row. When two elements are both definitions of the same identifier, `duplicate-definition` applies instead and `class-conflict` is not reported.

The cascade of drops in steps 2 and 3 runs to a fixed point: a reference to a row that is dropped later resolves silently to nothing, whatever its position in the text.

### 2.4 Step 4: number and emit

Assign handles in the order given by ADR-001 and emit the table. The result is a frame together with its diagnostics, even when the diagnostics contain errors: a document with errors yields the rows that survived.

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
