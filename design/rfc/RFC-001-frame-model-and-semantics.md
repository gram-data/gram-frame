---
id: RFC-001
title: Frame Model and Core Semantic Rules
status: review
created: 2026-11-21
adrs: []
---

# RFC-001: Frame Model and Core Semantic Rules

## 1. Summary

[gram](https://github.com/gram-data/tree-sitter-gram) is a text notation for graph-shaped data: nodes `(a:Person {name: "Ada"})`, relationships `(a)-[:KNOWS]->(b)`, annotations `@k(v) (a)`, paths `(a)-[:R]->(b)-[:S]->(c)`, and general subject patterns `[s | a, b]`. While `tree-sitter-gram` defines gram's concrete syntax and `gram-value` defines its property values, nothing yet specifies how parsed syntax resolves into graph elements with reconciled identities, classified element kinds, and deterministic diagnostics.

Representing lowered gram documents as a **frame** — a flat, identity-keyed table of elements with an explicit classification column — provides a language-neutral semantic target between concrete syntax and downstream consumers. A flat classified table forces identity reconciliation, preserves structural distinctions that recursive pattern trees erase, and lets stricter consumers (such as property-graph loaders) apply subset policies without re-implementing gram's parser or semantic rules.

This RFC defines the scope, goals, and candidate semantic rules for the frame model: element classification, definitive elements vs. references, arity and path-lowering rules, and the boundary between universal gram semantics and consumer profiles.

## 2. Problem / Motivation

Downstream tools that read gram currently rebuild semantic rules independently and inconsistently, because syntax alone leaves key questions unanswered:

- **Lenient syntax trees:** `tree-sitter-gram` is designed for incremental editor parsing. Files with repeated record keys parse without syntax errors, and malformed inputs yield `MISSING` or `ERROR` nodes rather than semantic diagnostics.
- **Divergent lowerings:** `tree-sitter-gram`'s `docs/gram-reference.md` (Section 12) lists multi-hop path lowering, document root representation, forward-reference mechanics, duplicate definitions, and self-reference as open issues. As a result, existing readers disagree: the Rust library `pattern-rs` lowers `(a)-[:R]->(b)-[:S]->(c)` as a nested relationship `S` whose first member is relationship `R`, whereas `tree-sitter-gram`'s README documents the flat form `[ | [R | a, b], [S | b, c] ]`.
- **Lost syntactic distinctions:** Lowering directly to a recursive `Pattern<Subject>` tree (a value plus an ordered list of member patterns) discards arrow family and direction (`-->`, `--`, `<-->`, `==>`, `~~>`), collapses `:` vs. `::` label separators, and merges repeated property keys silently (documented in the Relate graph loader `relate-gram`'s `SPIKE-006` probe and summarized in [design/notes/2026-11-16-layers-and-the-frame.md](../notes/2026-11-16-layers-and-the-frame.md)).
- **Duplicated downstream effort:** Property-graph tools such as `relate-gram` need definitive-element vs. bare-reference resolution, duplicate-definition checks, and arity constraints. Without a shared semantic layer and frame specification, each downstream project must either duplicate those rules or wait.

## 3. Goals

1. **Flat, identity-keyed frame model:** Define an element table keyed by element identity where every element carries an explicit, fixed classification (such as `node`, `relationship`, `annotation`, `path`, or `sub-graph`) rather than inferring kind solely from member arity.
2. **Deterministic identity and reference rules:** Specify how definitive element declarations, bare references `(a)`, forward references, duplicate definitions, and anonymous elements resolve into frame rows and diagnostics.
3. **Explicit arity and lowering rules:** Specify member-list arity constraints per element class, member ordering guarantees, and canonical lowering for multi-hop paths and annotations.
4. **Profile separation:** Draw a clear line between universal gram semantics (owned by Layer 2 / `gram-frame`) and consumer-specific strict subsets (such as property-graph-only profiles that reject hyperedges, annotations, or subject patterns).
5. **Conformance testability:** Ensure the frame projection and its diagnostics are expressible as language-neutral test cases (`gram` text → expected frame + diagnostics).

## 4. Non-Goals

- **Changing gram syntax:** `tree-sitter-gram` (`grammar.js`) remains the practical authority for syntax.
- **Defining property-value semantics:** Property value kinds, canonical text formatting, and host-language mappings belong to `gram-value`.
- **Specifying physical storage or language APIs:** In-memory table layouts, DataFrame bindings, and language-specific crate/package APIs belong in child ADRs.
- **Mandating one database data model:** Property-graph rules (e.g., forbidding multi-hop paths or requiring relationship labels) are consumer profiles, not universal gram rejections.

## 5. Proposed Approach (high-level)

### 5.1 Layered architecture

`gram-frame` sits as **Layer 2** between `tree-sitter-gram` (Layer 1, concrete syntax tree) and direct-to-frame or domain-specific loaders (Layer 3, such as `relate-gram`). Layer 2 consumes the CST and `gram-value` values, produces syntactic and semantic diagnostics with source positions, and projects the document into a canonical frame. Layer 3 parsers may skip the CST for footprint reasons, but must produce a conforming frame and diagnostics for the subset they accept.

### 5.2 Authoritative pattern model and explicit classification

Pattern notation is authoritative; other gram forms desugar to patterns:

- `(a)-[r]->(b)` desugars to `[r | a, b]`, and `(c)<-[r2]-(d)` desugars to `[r2 | d, c]`.
- `@k(v) (a)` desugars to `[{k: v} | a]` (an anonymous annotation on `a`).

Rather than inferring an element's kind solely by counting its member list, each row in the frame carries an explicit **classification** assigned when the element is created, determined by arity and member classes:

- `node`: 0 members.
- `annotation`: 1 member (attaching metadata to a target element).
- `relationship`: 2 members, both of class `node`.
- `path`: 2 or more members that are `relationship`s forming a connected walk.
- `sub-graph`: any other collection of member elements.

Fixing the class at creation prevents a node from silently mutating into a relationship if referenced with members later, and avoids scanning every member's type just to determine a row's kind.

### 5.3 Definitive elements, references, and identity

The frame separates an element's structural handle from its user-authored gram identifier:

- **`row_id` (immutable, deterministic):** Assigned to every row (including anonymous elements) and used by `members` lists to reference target rows.
- **`id` (nullable, immutable):** The user-authored gram identifier when present, or absent (`null`) for anonymous elements.

Gram patterns resolve in two passes across the document:

- **Definitive elements:** An identifier may be defined at most once; duplicate definitions with labels or properties are an error. A standalone top-level bare identifier `(a)` defines an unlabeled `node` (emitting a warning if `a` is already defined).
- **References:** A bare identifier `(a)` inside a relationship or pattern is a reference, resolved document-wide. Unresolved references implicitly create an unlabeled `node` with a diagnostic warning.

### 5.4 Multi-hop paths and member ordering

A multi-hop path such as `(a)-[r1]->(b)<-[r2]-(c)` emits the individual `relationship` rows (`r1` as `[r1 | a, b]`, `r2` as `[r2 | c, b]`) **plus** a `path` row (`[anonPath | r1, r2]`) whose `members` list follows the connected walk order (traversing `r2` in reverse without flipping `r2`'s own endpoints). All `members` lists preserve syntactic/walk order for deterministic conformance outputs.

### 5.5 Consumer profiles (strict subsets)

Consumers such as `relate-gram` support a property-graph-friendly subset of gram (for example: arrow-syntax relationships only, no annotations or paths, strict duplicate-key and dangling-reference rejection). Profiles operate at **both** the syntactic (CST) and semantic (frame) levels: Layer 2 preserves enough syntactic provenance (such as arrow syntax vs. `[r | a, b]`, or diagnostic warnings) alongside the classified frame so profiles can enforce both syntactic and semantic constraints.

## 6. Alternatives Considered

- **Recursive `Pattern<Subject>` as the sole canonical model:** Rejected because it erases element classification, leaves identity reconciliation to every consumer, and forces downstream tools to reverse-engineer nodes, relationships, and paths from nested patterns.
- **Inferring element class from member arity alone:** Rejected because a 2-member subject pattern `[x | a, b]` and a binary relationship `(a)-[x]->(b)` have the same arity (2) but different syntactic forms and potentially different consumer semantics; similarly, checking whether a collection is a valid path requires inspecting member classes rather than just counting them.
- **Encoding property-graph restrictions into universal gram semantics:** Rejected because gram itself supports annotations, sub-graphs, undirected/bidirectional arrows, and arbitrary subject patterns. Rejecting them universally would break valid gram documents.

## 7. Open Questions

7.1. **Leading metadata record:** The top-level header record `{...}` belongs to the frame. Whether it is stored as a reserved document row (such as row `0`) for uniform table access or as separate document-level metadata alongside the element table is left to a child ADR backed by a spike.
7.2. **Profile declaration mechanism:** Profiles must operate at both the syntactic and semantic levels; whether they are expressed as a declarative schema/config evaluated by Layer 2 or as a structured policy hook is left to a child ADR.

## 8. ADRs

_(populated automatically as `/adr-create` links ADRs to this RFC)_
