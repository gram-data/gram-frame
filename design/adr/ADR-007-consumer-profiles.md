---
id: ADR-007
title: Consumer Profiles and Policy Evaluation
status: accepted
rfcs: [RFC-001]
created: 2026-12-02
---

# ADR-007: Consumer Profiles and Policy Evaluation

## 1. Context

A graph-neutral frame carries every element of a [gram](https://github.com/gram-data/tree-sitter-gram) document as a flat row of `(id, labels, props, members)`, together with universal diagnostics (syntax errors, duplicate definitions, duplicate keys, invalid values, endpoint conflicts, containment cycles, unresolved references) and a provenance table of syntax-level facts. That neutrality keeps Layer 2 usable for trees, poems, ontologies, and general `Pattern<Subject>` workloads, while stricter consumers need to reject subsets of gram that their storage engine or domain model cannot represent.

The first such consumer is `relate-gram` (a loader between gram files and the Relate property-graph database). Its prototype policy test (`SPIKE-007` in the `relate-gram` repository) enumerates 67 real subset rejections spanning both **semantic** rules (no annotations, no paths, no composite arrow endpoints, every relationship has a single label, header `kind` equals `"property-graph"`) and **syntactic** rules (arrow-form relationships only, single-dash directed arrows only, no `::` separators, no octal literals, no ranges/measurements/maps, homogeneous arrays, tag-specific content validation, and rule precedence such as reporting a missing relationship label only when the arrow has no other error).

Two architectural questions remain open from RFC-001 (§7.2) and ADR-003 (§2.4): how a profile is expressed and evaluated against Layer 2's output, and how profile diagnostics coexist with universal diagnostics without code collisions.

## 2. Decision

### 2.1 Profiles as composable policy hooks

A profile is a pure function (exposed via a `Profile` trait) evaluated **after** lowering, over the immutable `Lowering` result:

- **Name:** a stable lowercase identifier (e.g., `property-graph`, `relate`).
- **Evaluation:** a profile receives the source text and the immutable `Lowering` result (or a thin context wrapping both plus a line-index helper for reporting diagnostics), reads `lowering.frame`, `lowering.provenance`, `lowering.diagnostics`, and (when needed) the derived `graph::classify(&lowering.frame)` view, and returns profile diagnostics without mutating the frame or universal diagnostics.
- **Two tiers:**
  - *Frame-only profiles* read only `&Frame` (and `graph::classify`). They run identically on Layer 2 (`gram-frame`) and on any conforming Layer 3 parser.
  - *Syntax-and-frame profiles* read `&Lowering` (including `Provenance`). They run on Layer 2, where arrow family/direction, spelling (`arrow` vs. `bracket`), label/property separators, and value node kinds are preserved.

### 2.2 Profile diagnostic shape and code namespacing

Profile diagnostics carry the same fields as universal diagnostics (ADR-003 §2.1): `code`, `severity`, `span`, `line`, `column`, `message`, non-empty `help`, and `related` (secondary locations, built with `ProfileContext::related`). A profile rule that compares two places, such as a later use against its first definition, attaches the first as a related location. The built-in `property-graph` profile attaches none, since each of its rules concerns a single element. A profile has no `focus_span` or `dropped`, which describe universal identity diagnostics.

To guarantee that profile codes never collide with universal Layer 2 codes (ADR-003 §2.4):

- Universal Layer 2 codes remain plain hyphenated words (`duplicate-key`, `endpoint-conflict`, `unresolved-reference`).
- Profile diagnostic codes **must contain a dot** (`.`), formatted as `<namespace>.<rule>` (for example, `pg.non-node-endpoint`, `pg.arrow-family`, `rel.no-type`, `value.octal`).
- A profile never mutates `lowering.diagnostics`. If a profile forbids a universal warning (such as `unresolved-reference`), it emits its own profile diagnostic at the same span (or the caller runs with `--strict`).

### 2.3 Built-in `property-graph` reference profile

`gram-frame` ships one opt-in built-in profile, `property-graph`, built on `graph::classify` and `Provenance`. It validates the profile API end-to-end and gives property-graph consumers a concrete baseline:

| Code | Severity | Condition |
|---|---|---|
| `pg.unsupported-class` | error | A non-frame row has derived `GraphClass` other than `Node` or `Relationship` (rejects `Annotation`, `Path`, and `SubGraph`, including arrows whose endpoints are composite patterns). |
| `pg.bracket-relationship` | error | A `Relationship` row was written in bracket form (`Spelling::Bracket`) instead of arrow form (`Spelling::Arrow`). |
| `pg.arrow-family` | error | An arrow relationship uses `ArrowFamily::Double` (`==>`) or `ArrowFamily::Squiggle` (`~~>`). |
| `pg.arrow-direction` | error | An arrow relationship uses `Direction::Undirected` (`--`) or `Direction::Both` (`<-->`). |
| `pg.unresolved-reference` | error | An implicit node was created (`Spelling::BareReference`) rather than explicitly defined. |

Each rule reports on the offending row's provenance span (for `pg.arrow-family` and `pg.arrow-direction`, `Arrow.span`; for `pg.unresolved-reference`, the implicit row's first-reference span). A multi-hop path reports `pg.unsupported-class` on the `Path` row only, leaving its `Relationship` rows valid.

Downstream consumers like `relate-gram` may compose on top of `property-graph` or implement their own `Profile` directly over `Lowering` using their own diagnostic namespace.

### 2.4 CLI integration

`gram-frame check` and `gram-frame table` gain a repeatable `--profile <name>` flag (unknown names exit 2). Profiles are opt-in and never auto-selected from row 0's header record; a profile itself may inspect row 0's `kind` property if it requires one. When one or more profiles are given, the CLI runs universal lowering followed by each profile, merges universal and profile diagnostics sorted by `(span.start, code)`, and formats them through the same text and `gram-diagnostics` `--json` envelope.

### 2.5 Provenance refinements required by real profiles

Validating against `relate-gram`'s `SPIKE-007` policy revealed three small provenance details missing from ADR-004:

1. **Property separator (`:` vs. `::`):** `PropProvenance` gains `sep: LabelSep` and `sep_span: Range<usize>` so profiles can reject `k::v` at the exact `::` token.
2. **Arrow token span:** `Arrow` gains `span: Range<usize>` (the span of the arrow token itself, distinct from `RowProvenance.span` which covers the entire hop `(a)-[r]->(b)`), so arrow diagnostics (`pg.arrow-family`, `pg.arrow-direction`, `rel.no-type`) point at the arrow rather than the left endpoint.
3. **Label separator spans:** `RowProvenance` gains `label_sep_spans: Vec<Range<usize>>` (parallel to `label_seps`) so profiles rejecting `::` on labels can point at the `::` token rather than the label name.

## 3. Alternatives Considered

3.1. **A declarative profile schema (YAML/TOML/gram-native rules) evaluated by Layer 2.** Rejected for v1: real consumer rules (such as `relate-gram`'s homogeneous array check, tag-specific content validation, and conditional rule precedence on arrows) quickly outgrow declarative flags and require host code. A declarative schema can still compile down to a `Profile` implementation later without changing this interface.

3.2. **Passing profile callbacks into `lower()` during lowering.** Rejected: coupling lowering to consumer policy would make universal frame semantics depend on which profile was active, breaking Layer 2's single canonical frame and complicating conformance testing.

3.3. **Folding `property-graph` checks into Layer 2 behind a boolean flag on `lower()`.** Rejected: it privileges one consumer model inside the core lowering pass and does not generalize to ontologies, `relate-gram`'s extra rules, or domain-specific schemas.

3.4. **Reusing universal diagnostic codes (like `class-conflict`) for profile rules.** Rejected: violates ADR-003 §2.4 and blurs the boundary between invalid gram documents and valid gram documents that fall outside a consumer's subset.

## 4. Consequences

- **Graph neutrality is preserved:** `gram-frame`'s core `Frame` and `lower()` stay domain-neutral, while property-graph consumers get a clean, tested path to enforce strict subsets.
- **`relate-gram` is unblocked:** With `Frame`, `Provenance` (plus the two small additions in 2.5), `graph::classify`, and `Profile`, `relate-gram` can replace its custom tree-sitter walk and identity planner with a thin `Profile` implementation.
- **Provenance amendment required:** ADR-004 and `src/provenance.rs` need the three additions in 2.5 (`PropProvenance.sep`/`sep_span`, `Arrow.span`, and `RowProvenance.label_sep_spans`).
- **Profile-supplied identity (`RFC-001 §7.5`) stays out of Layer 2 resolution in v1:** Because profiles run after lowering, a profile cannot inject synthetic identifiers (such as deriving `PLAYS` from `[:PLAYS | ...]`) before Layer 2 resolves bare references. That keeps Layer 2's frame canonical and profile-independent; an ontology profile that needs label-derived lookup builds a secondary index over the finished `Frame`, and if bare-identifier references to label-derived names are needed later, that requires a dedicated extension to lowering.
- **Follow-up work:** Spike `relate-gram`'s 71 invalid fixtures directly against `gram-frame`'s `Lowering` + `Profile` to verify coverage before cutting `gram-frame 0.1.0`; consider a declarative schema frontend only if multiple consumers repeat the same boilerplate.

## 5. Related

- RFCs: RFC-001 (resolves question 7.2; explicitly defers question 7.5).
- ADR-001 (graph-neutral frame table), ADR-003 (resolves §2.4 profile diagnostic namespacing), ADR-004 (provenance additions in 2.5), ADR-006 (CLI `--profile` flag).
