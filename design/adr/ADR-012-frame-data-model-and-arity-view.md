---
id: ADR-012
title: The Frame's Data Model: Patterns, Shared Members, and the Arity View
status: proposed
rfcs: [RFC-001]
created: 2026-12-06
---

# ADR-012: The Frame's Data Model: Patterns, Shared Members, and the Arity View

## 1. Context

A frame row lists other rows in `members`, and a row's members list its members in turn. Anyone who sees a recursive structure of that shape reads it as a tree: a node, its children, their children, and a traversal that visits each child once. The frame is not that. A row holds the handles of its members, not copies, so one row can be a member of several rows, and a consumer that walks `members` as if they were children meets the same row again by another path.

The table already allows this, in three places that a reader would have to find and combine:

- The invariants forbid a cycle and an out-of-range handle, and say nothing against a row with several parents. The anonymous node in the middle of `(:A)-[:R]->(:B)<-[:S]-(:C)` is listed by both relationships.
- A reference restates an element, so `(a) [x | a] [y | a]` lowers to one row `a` that both `x` and `y` list. A walk can list one relationship in two paths (`(a)-[r:R]->(b)-[s:S]->(c) [w | r, s]`), and a self-loop `(a)-[r:R]->(a)` lists the same row twice in one relationship (`members` is `[a, a]`).
- Handle order is not a depth order. In `(a) [x | a]` the member `a` has the lower handle; in a chain, the path row has a lower handle than the relationships it lists.

Nothing tells a consumer what follows. A document of 31 elements, `(n0)` followed by `[n1 | n0, n0]`, `[n2 | n1, n1]` and so on to `n30`, unfolds as a tree into 2^30 leaves. A consumer written for trees, by recursion or by printing nested text, does exponential work on a small file.

The model the table implements is that of a *pattern*: an element with an optional identity, labels and properties, and an ordered sequence of member patterns. A consumer also needs a first, coarse way to say what kind of pattern a row is. The graph classes of `graph::classify`, the derived view in `src/graph.rs` (`node`, `annotation`, `relationship`, `path`, `sub-graph`, `frame`) are one such way, aimed at property graphs. Underneath them is a simpler one that depends on one number, the length of `members`, and that is the same for the gram that encodes a property graph and the gram that encodes a poem or a syntax tree.

Only one consumer is known (`relate-gram`, a property-graph loader), the bindings (ADR-011) are about to be published for the first time, and several edge cases of the arity view are unsettled (section 4). The decision therefore states the concept and leaves the programming surface alone.

## 2. Decision

### 2.1 A row is a pattern; the frame is a directed acyclic multigraph of rows

Each row is a pattern. Its `members` are row handles, not nested rows. A row may be a member of any number of rows, anonymous or not, and may appear more than once in one row's `members`. The only containment constraint is that no row is reachable from itself (ADR-001 2.4, which also fixes the other table invariants: in-range handles, unique identifiers and a memberless row 0); `containment-cycle` reports a violation (ADR-002 2.3). The frame is therefore a directed acyclic multigraph of rows (a container can list a row twice), and it is not a tree.

Row 0, the frame row, stores no members and contains every other row implicitly (ADR-001 2.5). It is the root of the unfolding, not a parent recorded in the table.

### 2.2 What a consumer expects

- **Identity is the handle.** Reaching a row by two paths reaches one row. Anything a consumer attaches to a row (a cached value, a visited mark, an output object) belongs to the handle and applies through every path.
- **A tree walk visits a shared row once per path.** The size of the unfolded tree is not bounded by the size of the table, and can be exponential in it. A consumer that recurses over `members` keeps a visited set or memoizes per handle, or accepts the unfolding as its own cost. The library imposes no bound on the unfolded size.
- **Handle order says nothing about depth.** A member can have a lower or a higher handle than its container. A consumer that needs members before containers computes that order; the table does not give it.
- **Parents are not recorded.** The table lists members only. A consumer that needs the containers of a row builds the inverse index once, which also shows whether the row is shared.
- **A table can have no tree form.** A row with several parents has no nested text form unless it is the shared node of a chain, so what a document printer does with such a table is undecided (RFC-003 7.10).

### 2.3 The arity view

The arity of a row is the length of its `members`. The arity view classifies every row by it:

| Arity | Pattern |
|---|---|
| 0 | atomic pattern |
| 1 | annotated pattern: the one member is what the row annotates (whether every one-member row deserves the name is open, 4.4) |
| 2 or more | general pattern |

The view is local, a function of one row, and total, defined for every row. It needs no traversal and no other row. What counts as one entry of `members` for arity, and how row 0 sits in the view, are open (4.1, 4.3); the view is fixed only as far as the table above.

The graph classes of `graph::classify` refine this view, and each lies in one bucket: `node` in arity 0, `annotation` in arity 1, and `relationship`, `path` and `sub-graph` in arity 2 or more. The refinement of arity 2 or more is not local: a `relationship` is two `node` members, and a `path` is relationships that each share an endpoint with the one before it, so it reads the classes of the members and compares endpoint handles. It is computed bottom-up, which the absence of cycles makes possible. The one row outside the correspondence is row 0, which stores no members and is classified `frame`. RFC-001 rejects member count alone as *the* class, because a path needs the classes of its members; the arity view is the coarse layer under the graph classes and does not replace them.

### 2.4 Classification is derived, not a required column; no new surface yet

A class or an arity is computed from `members`. It is not one of the frame's required columns, and the table every producer must fill and the corpus compares carries none. A required column cannot be removed without breaking every producer and consumer that learned to fill or read it, while a derived view can be added later without breaking anyone. Until the open questions of section 4 are settled:

- no `classify` or `arity` function is added to the public API of the library or to the Python and npm bindings (ADR-011);
- no class or arity column is added to the frame's required columns;
- no corpus topic for arity is added (ADR-005);
- `graph::classify` stays as it is, as a refinement of the arity view.

This restricts the interchange table, not what is built on it. A columnar store, a DataFrame or Arrow export, or an index may materialize a class or an arity from a frame, and nothing here forbids it. A materialization has no staleness problem, because a lowered frame is immutable. It has a real use at scale: the arity is `len(members)`, which a list column answers natively, but the graph class needs a bottom-up pass over member classes, and a store that filters or groups by class benefits from computing it once and keeping it as a low-cardinality column.

A later ADR may promote a materialization to a normative optional column. The shape such a column would have is already fixed: when present, its value equals what the derivation gives for that row, so a validator can check it the way `Frame::validate` checks the invariants, and a consumer that does not find it derives it. The arity is the safer first candidate, because it is the same for every reading of gram. A graph class is one interpretation, and gram is also used for non-graph structures such as syntax trees and verse (RFC-001 5.2), so a graph class suits an optional or profile-level column, or a binding's columnar export, better than the shared schema. The conditions for that ADR are the answers to 4.1 to 4.4 and a consumer that needs the column.

The decision is otherwise documentation: this ADR is the place that states the model and that the bindings' READMEs point at.

## 3. Alternatives Considered

3.1. **Describe the frame as a tree with sharing as an exception.** Rejected: sharing is not an exception. Chains need a shared endpoint, references restate an element by handle, and a self-loop lists one row twice. A tree description gives consumers a traversal that is wrong for all of these.

3.2. **Make the class or the arity a required column of the frame now.** Rejected for now: a required column is the choice that cannot be undone, the edge cases in section 4 would be fixed by whatever the first producers wrote, and RFC-001 5.2 already moved the class out of the table for the same reason (the class column was dropped on 2026-12-02). This is a timing and scope decision, not a rejection of columns: 2.4 describes the optional column that a columnar consumer may want and the conditions for adding it.

3.3. **Add `classify` and `arity` to the public API and the bindings now.** Not chosen: a function that exists in a published package is a promise, and its result for repeated members, for rows touched by the cascade and for row 0 is undecided. A function can be added later without breaking a release; a function that has to change meaning cannot.

3.4. **Forbid sharing: copy a member that more than one container lists.** Rejected: a copy is a different row, so a restated element and the two ends of a self-loop would become different elements.

3.5. **Describe only the graph classes of `graph::classify`, with no arity view.** Rejected: the graph classes are a property-graph reading, and gram is also used for non-graph structures (RFC-001 5.2). A consumer of verse or a syntax tree needs a first view that does not presuppose nodes and relationships.

3.6. **Define the arity view over distinct members rather than the entries of `members`.** Not decided; see 4.1.

## 4. Consequences

- Consumers have one statement of the model to read, and they learn from it that a walk needs a visited set. Bindings can name it in their READMEs.
- The table's invariants are unchanged, so no producer, corpus case or binding changes.
- Anything that wants the classification now calls `graph::classify` in the Rust library; the Python and npm packages expose none (ADR-011). A consumer with a columnar store can materialize a class itself.
- The READMEs of the library, the Python package and the npm package carry a short statement that the frame is not a tree, with a link to this ADR, because the packages ship the READMEs and not the ADRs. The `gram-frame` agent skill (ADR-006 2.6) states it beside its identity rules. These texts follow this ADR; a change to the model changes them too.
- RFC-001 Goal 1 and Goal 3, and its alternative "Deriving class on demand instead of storing it", described a stored class before the revision of 5.2 on 2026-12-02. They are updated to match 5.2 and this ADR.
- The exponential unfolding (2.2) is documented, not prevented. The input limits (ADR-010) bound nesting depth and not the size of the unfolded table.

The following are open and decided in a later ADR, before any arity or classification function, class column or corpus topic is added. The current behavior of the library is given for each.

4.1. **Repeated members.** Arity is today the length of `members`, so `[b | a, a]` has arity 2 and is classified `relationship`, and `[x | r, r]` over a relationship `r` is a `path`. A self-loop `(a)-[r:R]->(a)` has `members` `[a, a]` on purpose. Does the arity view count entries or distinct rows? If distinct, a self-loop and `[x | a]` both have one member, and the view no longer matches `graph::classify`, which counts entries.

4.2. **Arity after the ADR-002 cascade.** A container with an unresolved or dropped member is dropped whole, so a surviving row lists what was written. A chain is the exception: a chain with a dropped hop keeps the hops that survive, so `(a:A)-[:R]->(b:B)-[:S {k: 1, k: 2}]->(c:C)` lowers to one relationship and no path row (`paths/last-hop-invalid-keeps-earlier-hops`). The arity of a path row is that of the surviving hops, not of the hops written. Is the view defined over the frame as lowered, as it is now, or should a consumer of a partial frame be told that a row's arity is smaller than written?

4.3. **Row 0.** The frame row has arity 0 because it stores no members (ADR-001 2.4), and `graph::classify` calls it `frame`, not `node`. In the arity view, is it an atomic pattern, excluded, or a row whose implicit members (every other row) count?

4.4. **A one-member bracket and an annotated pattern.** RFC-001 5.2 writes `@k(v) (a)` as `[{k: v} | a]`, an anonymous one-member pattern. The frame holds the same shape for `[x | a]` and for `@k(1) (a)` (the first with identifier `x`, the second anonymous with the record as properties), and `graph::classify` calls both `annotation`. Telling them apart takes provenance (ADR-004), not the table. Is a one-member bracket an annotated pattern in the arity view, or is the name reserved for the annotation syntax?

4.5. **A bound on the unfolded size.** The table size is bounded (ADR-010) but the unfolded size is not (2.2). Should a limit, a diagnostic or only documentation address a document whose unfolding is exponential?

## 5. Related

- RFCs: RFC-001
- ADR-001 (the table, its invariants and shared rows), ADR-002 (cycles and the cascade), ADR-004 (provenance), ADR-010 (limits), ADR-011 (bindings); RFC-003 7.10 (printing a table with a shared row).
