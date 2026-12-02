---
id: RFC-002
title: Doc Comments as Annotations
status: review
created: 2026-12-01
adrs: []
---

# RFC-002: Doc Comments as Annotations

## 1. Summary

[gram](https://github.com/gram-data/tree-sitter-gram) is a text notation for graph-shaped data, and its documentation comments are block comments that start with `/**`. A companion grammar, **gramdoc** (`tree-sitter-gramdoc`), gives the text inside such a comment a structure: an optional name, a description, and tags such as `@property`, `@label`, `@alias`, `@reference`, and `@language`. A comment placed before an element describes it:

```gram
/**
 * A human individual.
 *
 * @property name The full name of the person.
 */
(Person)
```

In gram, an **annotation** is a pattern whose single member is the annotated thing, written either as `@key(value) (x)` or as `[{key: value} | x]`. Gramdoc is sugar for annotation: every doc comment can be written without the comment as `[<doc> | target]`, where `<doc>` is a subject whose record carries what the comment says. The frame is a flat table with one row per element, built so that spelling does not change the table: an annotation written either way produces the same rows. A doc comment and its annotation form should therefore produce the same rows, up to handle numbering (the position of each row in the table).

Doc comments lower to annotation rows in the frame. The remaining questions are which comments attach to which elements, how several comments on one element combine, and what is reported when a comment cannot be read. The exact fields, labels, and diagnostic codes belong to child ADRs.

## 2. Problem / Motivation

Doc comments are comments today. The syntax tree treats a `/** ... */` block as an extra node that can appear anywhere, and the frame's provenance (an optional table of syntax-level facts about each row) records at most the span of the comment nearest each element. The meaning inside the comment reaches no consumer unless that consumer parses it again.

- **Readers drop the meaning.** The gramdoc proposal (`proposals/tree-sitter-gramdoc.md` in the `tree-sitter-gram` repository) reports, from reading the code and not running it, that the Rust library `pattern-rs` discards comments when it lowers a document, so a description written as a doc comment would not survive into its pattern model.
- **Each consumer re-reads comments.** The `gram-ontology` profile (a convention for writing ontologies in plain gram) defines how a doc comment becomes a `[:Doc {...} | target]` pattern, and its checks include "a doc comment that has no target". That reading is specific to the profile. Another tool that wants descriptions or aliases has to repeat it, and the attachment rules are written as a proposal, not as a specification.
- **Two spellings, no guarantee.** The profile's own text rejects "meaning only in doc comments" because generic parsers drop comments, so authors may write the same meaning as `[:Doc {...} | Person]`. Nothing states that the comment and the pattern form mean the same thing, or what happens when a document holds both.
- **Open attachment questions.** The gramdoc proposal makes attachment a consumer rule over adjacency and offers four rules, but lists the question as open. Orphan comments, comments before annotations, and stacked comments are covered only by those proposed rules, so implementations that choose differently produce different documentation for the same text.

## 3. Goals

1. **Equivalence of spellings.** A doc comment and its pattern form yield the same rows, up to handle numbering, when the pattern form is written where the comment was, in line with the frame's rule that spelling does not change the table.
2. **Deterministic attachment.** Which element each comment documents, including through annotations, chains, and bracket members, follows rules a conformance case can check.
3. **Accumulating documentation.** Several comments on one element each produce their own documentation, none overrides another, and a language variant is one more of them.
4. **Language as a field.** The `@language` tag of a comment becomes a field of its documentation, readable without inspecting anything the comment is attached to.
5. **Reportable problems.** A comment with nothing to document, and text inside a comment that gramdoc cannot parse, produce diagnostics with source positions.
6. **Conformance testability.** Cases state the expected rows and diagnostics for documented input, and a parser that skips comments is a legitimate subset.

## 4. Non-Goals

- **Changing gramdoc or the gram grammar.** Both grammars stay as they are; the work is in how their output is read.
- **Markdown semantics.** Descriptions are Markdown text. How a consumer renders or parses it is its own business.
- **Profile behavior.** Reading a comment through the annotations that wrap a definition, placing documentation inside each graph that contains a definition, and checking that a documented property exists on a particular kind of element belong to profiles such as the ontology profile.
- **Comments on properties.** A property is a field of a record, not a row, so a comment before a property documents nothing. Properties are documented by `@property` tags in the element's own comment.
- **A line-style doc comment.** Only the block form is covered.
- **Physical layout.** Field spellings, row layout, and API shapes belong to child ADRs.

## 5. Proposed Approach (high-level)

### 5.1 A doc comment is an annotation

Each doc comment lowers to one annotation row: a row with exactly one member, the element the comment documents. The `Doc` subject's record holds what the comment says, and the row's class is `annotation` like any other, so the frame needs no new class. The comment and its explicit form are the same document:

```gram
/** A human individual. */
(Person)
```

is the same document as

```gram
[:Doc {`@description`: "A human individual."} | Person]
(Person)
```

An explicit `[:Doc {...} | Person]` written by hand and a comment that lowers to the same pattern differ only in provenance, which records the spelling each row had.

### 5.2 One `Doc` per comment

The annotation's record carries what the comment says: the description, the language, aliases, references, documentation of labels, documentation of properties, and any other tag. A candidate direction is to give each of these a reserved field whose name begins with `@`, with the language as a `@language` field, and to hold the documentation of each property as an entry keyed by the property name. Within a `Doc` record the `@` prefix marks metadata, so the fields cannot collide with the names of the properties it documents; a documented property whose own name begins with `@` is an edge that child decisions have to settle. Field names and the map layout are for those decisions.

A gram record allows a map as a property value, and a map's own entries may be scalars or arrays of scalars. A map inside a map is a syntax error. The property entries fit that limit, and structured attribute values would not. Derived field values are plain strings, arrays of strings, or flat maps of those — gramdoc text is not re-parsed as typed gram property values. Because a gram record or map allows each key once, repeated single-valued or same-named tags within one comment (such as two `@language` tags or two `@property name` entries) cannot both occupy the same key (7.10).

### 5.3 Attachment

A comment documents the element that follows it. The candidate rules follow the gramdoc proposal's adjacency rules:

- The comment documents the next element in the same container: a top-level pattern, a member of a bracket pattern's list, or the pattern after the annotations of an annotated pattern.
- A comment before `@key(v) (x)` documents the annotation as a whole. A comment between the annotations and `(x)` documents `x`.
- Only a comment immediately before an element attaches. A plain `//` or `/* */` comment between them breaks the attachment, and the doc comment is then an orphan.
- In a chain of hops, a comment before the chain documents the chain's first row (the path, or the only relationship). A comment between hops documents nothing.
- Several doc comments in a row before one element each lower to their own `Doc`, in source order.
- A comment before a reference documents the row the reference resolves to, including an implicit node. A comment before a reference that resolves to no row is an orphan. A comment before a definition that is itself dropped (for example, a duplicate definition or a subject with a repeated key) drops silently with that definition under the normal cascade rule, without emitting a second diagnostic.
- A comment with no element after it in its container is an orphan and is reported.
- A comment before an explicit `[:Doc ...]` pattern documents that annotation, like any other element. Whether it should instead fill the `Doc` is open (7.7).

### 5.4 Accumulation and language

Documentation accumulates: several `Doc` rows may target one element, one per language, audience, or version, and nothing overrides anything. The graph an element appears in supplies the context, and a reader chooses which `Doc` to read. A second-language description is a comment on a reference or on the element again, carrying its own `@language` field.

### 5.5 Layering and conformance

Doc comment lowering belongs to Layer 2, the semantic parser that reads the syntax tree. It is always on, so the table for a document never depends on a build option. A direct-to-frame parser (Layer 3) that skips comments is a subset; conformance cases that contain doc comments declare a `doc-comment` feature, and such a parser reports them as not applicable. Profiles run on the resulting table: they read through wrappers, place `Doc`s per graph, and add checks.

### 5.6 Diagnostics

Three conditions are reported with source positions: a doc comment with no target, text inside a comment that gramdoc cannot parse (with the position inside the comment), and a repeated single-valued or keyed tag within one comment (if disallowed, 7.10). When a doc comment fails to lower, only its `Doc` annotation row is dropped; the target element it precedes stays in the frame. Diagnostic severities (error or warning) and exact codes belong to child ADRs (7.10). Whether checks that need profile knowledge, such as a documented property that does not exist on the element, belong to the universal layer is open (7.4).

### 5.7 Existing decisions this affects

Accepted and proposed decisions in this repository assume that comments carry no meaning. Accepting this direction would change them:

- The provenance table (the optional table of syntax-level facts about each row) has a `doc_comment` field that becomes derivable: a row's documentation is the `Doc` rows that target it, and the span of each comment lives on those rows.
- Row numbering has to say where `Doc` rows fall. An annotation starts at its comment, before the element it documents.
- The diagnostic catalog gains the two conditions in 5.6, and the conformance vocabulary gains the `doc-comment` feature.

A further effect is on existing documents. Any document with doc comments now yields additional rows, and the rows after each comment shift handle numbers, so frames produced before and after the change differ for the same text (7.9). The amendments follow once the direction is accepted.

## 6. Alternatives Considered

- **A separate documentation layer or opt-in pass that returns docs beside the frame.** Rejected: the same text would produce different tables depending on which function was called, and a comment would mean something different from its pattern form.
- **Keep comments in provenance only.** Rejected: provenance records how text was written, not what it means, so every consumer would parse the comment again.
- **Leave the lowering to profiles.** Rejected: each profile and tool would repeat it and could attach differently, which is the situation today.
- **One annotation per tag.** Rejected: one comment would become many rows with no row for the comment itself, and a description, a language, and the properties it describes would be split apart.
- **One property annotation, such as `@doc({...}) (target)`, instead of a labelled `Doc` pattern.** Rejected: the annotation's value is a map, and a map cannot hold another map, so the per-property entries (each a map of term, description, and attributes) could not sit in it. It has no label to collide with, which is the point of the label question in 7.1, but that question has to be settled for the record form.
- **Nest documentation in the element's own record.** Rejected: gram qualifies elements from outside, a second language would edit the definition, and one element could not carry several descriptions.
- **Language carried by the annotation wrapper around the element.** Rejected: the comment's own `@language` tag and the profile's `Doc` records both carry it as a field, and a reader would have to inspect something the comment is not part of.

## 7. Open Questions

7.1. **The label of the `Doc` annotation.** The label `Doc` can collide with a user-defined element label: a graph with its own `Doc` nodes, such as the pages of a documentation set, would have those nodes and the lowered annotation rows share a label, and a consumer filtering on the label would see both. One candidate is a reserved label such as `@Doc`, matching the `@`-prefixed reserved field names. It is not a plain symbol, since a symbol cannot start with `@`, so it would be written backticked. Other candidates are a prefixed label, or no label and recognition by the reserved fields alone. Any choice changes the explicit form that the ontology profile already asks authors to write as `[:Doc ...]`.

7.2. **Order of `@element` tags.** The nth `@element` tag documents the nth member of the documented pattern. For a reversed arrow such as `(a)<-[:R]-(b)` the frame lists the endpoints in arrow order, `[b, a]`, which differs from text order. The gramdoc proposal's wording points to member order. This needs confirming with the gramdoc authors. The field names for per-element documentation and for the first-line `name` are also open.

7.3. **Doc comments on the frame.** A comment before the leading header record describes the whole file. The frame row (row 0) holds the header record and is anonymous, and an anonymous element can be annotated only by writing it inline, as in `[<doc> | ()]`. The frame cannot be written inline: it is the whole file, and the header record is not a pattern, so no annotation syntax can wrap it. A leading doc comment is therefore the one attachment point, and the annotation it lowers to, a row whose member is row 0, has no explicit spelling in gram text. The reading proposed here is that a doc comment lowers to an annotation an author could write for any element that can be written inline, and that the frame is the single element that cannot. This needs no identifier for the frame and no reserved name. It also adds no containment cycle, since only lowering produces an annotation targeting row 0, and the table lists no members for the frame row. The conformance corpus spells this annotation by naming the frame row `anon-0` in an expected frame, which the corpus case `documents/frame-doc` uses (ADR-005 §2.2); that case also fixes the handle order, since the annotation starts at the comment, before the header, and takes the handle right after row 0. The case is skipped until doc-comment lowering exists, and its expected `Doc` shape is provisional until 7.1 and the field names are settled.

7.4. **Where documentation checks live.** Whether a documented property or label that the element lacks, and a count of `@element` tags that differs from the member count, are universal diagnostics or profile and linter checks.

7.5. **Pinning the gramdoc grammar.** Lowering makes the gramdoc grammar a dependency of Layer 2, so a grammar release can change what a comment means. How versions are pinned and upgraded, as the corpus already does for the gram grammar, is open.

7.6. **Ownership of the `Doc` shape.** The ontology profile currently specifies the reading of a comment into a `Doc`. If the shape becomes universal, that profile text should point to it and keep only profile rules. The timing and editing of that profile text is open.

7.7. **A comment before an explicit `Doc`.** The ontology profile writes a language variant as a comment followed by `[:Doc | Person]`, and says the comment fills that `Doc`. Under the attachment rules the comment documents the annotation `[:Doc | Person]` instead, producing a `Doc` of a `Doc` that carries the language while the `Doc` of `Person` stays empty. Whether a comment before an annotation with the `Doc` label fills it, and whether that is a universal rule or the profile's, is open.

7.8. **Parsers that skip comments.** A direct-to-frame parser that ignores comments will accept a document containing doc comments and emit a frame without their `Doc` rows. The frame rules require such a parser to match the full semantic parser on the subset it accepts. Whether a parser that does not lower doc comments must diagnose or reject documents that contain them, so the difference is not silent, is open.

7.9. **Compatibility of existing frames.** Documents with doc comments produce different frames after this change, and consumers that keep row handles across versions would see them shift. Whether the change needs a version boundary, a notice, or neither is open.

7.10. **Repeated tags, empty comments, and diagnostic severity.** Within a single comment, multi-valued tags such as `@alias` or `@reference` accumulate into arrays, whereas single-valued tags (`@language`) and keyed tags (`@property name`) map to a single key in the derived `Doc` record or map. Whether repeating such a tag inside one comment is an error (matching `duplicate-key`) or merges, whether an empty or whitespace-only doc comment (`/** */`) produces an empty `Doc` row, produces nothing, or is diagnosed, and whether orphan comments and gramdoc parse failures carry `error` or `warning` severity are left to child ADRs.

## 8. ADRs

_(populated automatically as `/adr-create` links ADRs to this RFC)_
