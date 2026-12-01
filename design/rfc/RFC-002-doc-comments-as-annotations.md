---
id: RFC-002
title: Doc Comments as Annotations
status: draft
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

In gram, an **annotation** is a pattern whose single member is the annotated thing, written either as `@key(value) (x)` or as `[{key: value} | x]`. Gramdoc is sugar for annotation: every doc comment can be written without the comment as `[<doc> | target]`, where `<doc>` is a subject whose record carries what the comment says. The frame (a flat table with one row per element, defined by the first RFC in this repository) is built so that spelling does not change the table. A doc comment and its annotation form should therefore produce the same rows.

This RFC settles that doc comments lower to annotation rows in the frame, which comments attach to which elements, how several comments on one element combine, and what is reported when a comment cannot be read. The exact fields, labels, and diagnostic codes belong to child ADRs.

## 2. Problem / Motivation

Doc comments are comments today. The syntax tree treats a `/** ... */` block as an extra node that can appear anywhere, and the frame's provenance records at most the span of the comment nearest each element. The meaning inside the comment reaches no consumer unless that consumer parses it again.

- **Readers drop the meaning.** The `tree-sitter-gram` gramdoc proposal records that the Rust library `pattern-rs` discards comments when it lowers a document, so a description written as a doc comment does not survive into its pattern model.
- **Each consumer re-reads comments.** The `gram-ontology` profile (a convention for writing ontologies in plain gram) defines how a doc comment becomes a `[:Doc {...} | target]` pattern, and its checks include "a doc comment that has no target". That reading is specific to the profile. Another tool that wants descriptions or aliases has to repeat it, and the attachment rules are written as a proposal, not as a specification.
- **Two spellings, no guarantee.** The profile's own text rejects "meaning only in doc comments" because generic parsers drop comments, so authors may write the same meaning as `[:Doc {...} | Person]`. Nothing states that the comment and the pattern form mean the same thing, or what happens when a document holds both.
- **Open attachment questions.** The proposal leaves attachment to "an adjacency convention over the syntax tree" and lists as open how a comment before an annotation, an orphan comment, and several comments in a row behave. Implementations that choose differently produce different documentation for the same text.

## 3. Goals

1. **Equivalence of spellings.** A doc comment and its pattern form yield the same rows, in line with the frame's rule that spelling does not change the table.
2. **Deterministic attachment.** Which element each comment documents, including through annotations, chains, and bracket members, follows rules a conformance case can check.
3. **Accumulating documentation.** Several comments on one element each produce their own documentation, none overrides another, and a language variant is one more of them.
4. **Language as a field.** The `@language` tag of a comment becomes a field of its documentation, readable without inspecting anything the comment is attached to.
5. **Reportable problems.** A comment with nothing to document, and text inside a comment that gramdoc cannot parse, produce diagnostics with source positions.
6. **Conformance testability.** Cases state the expected rows and diagnostics for documented input, and a parser that skips comments is a legitimate subset.

## 4. Non-Goals

- **Changing gramdoc or the gram grammar.** Both grammars stay as they are; this RFC defines how their output is read.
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
(Person)
[:Doc {`@description`: "A human individual."} | Person]
```

An explicit `[:Doc {...} | Person]` written by hand and a comment that lowers to the same pattern are indistinguishable in the table. Provenance records which spelling each row had.

### 5.2 One `Doc` per comment

The annotation's record carries the comment's content in reserved fields whose names begin with `@`, which a user-defined property cannot share because a record key beginning with `@` is reserved for metadata:

- the description, as Markdown text;
- the language, from a `@language` tag, as a field of the same name;
- aliases and references, from `@alias` and `@reference`;
- documentation of labels, from `@label`;
- documentation of properties, from `@property`: one entry per property, keyed by the property name and holding a map of the localized term, the description, and any attributes;
- any other tag, kept under an `@`-prefixed field named for the tag.

A gram record allows a map as a property value, and a map's own entries may be scalars or arrays of scalars. A map inside a map is a syntax error. The property entries fit that limit, and structured attribute values would not.

### 5.3 Attachment

A comment documents the element that follows it, following the gramdoc proposal's adjacency rules, with the choices below fixed:

- The comment documents the next element in the same container: a top-level pattern, a member of a bracket pattern's list, or the pattern after the annotations of an annotated pattern.
- A comment before `@key(v) (x)` documents the annotation as a whole. A comment between the annotations and `(x)` documents `x`.
- Only a comment immediately before an element attaches. A plain `//` or `/* */` comment between them breaks the attachment, and the doc comment is then an orphan.
- In a chain of hops, a comment before the chain documents the chain's first row (the path, or the only relationship). A comment between hops documents nothing.
- Several doc comments in a row before one element each lower to their own `Doc`, in source order.
- A comment with no element after it in its container is an orphan and is reported.

### 5.4 Accumulation and language

Documentation accumulates: several `Doc` rows may target one element, one per language, audience, or version, and nothing overrides anything. The graph an element appears in supplies the context, and a reader chooses which `Doc` to read. A second-language description is a comment on a reference or on the element again, carrying its own `@language` field.

### 5.5 Layering and conformance

Doc comment lowering belongs to Layer 2, the semantic parser that reads the syntax tree. It is always on, so the table for a document never depends on a build option. A direct-to-frame parser (Layer 3) that skips comments is a subset; conformance cases that contain doc comments declare a `doc-comment` feature, and such a parser reports them as not applicable. Profiles run on the resulting table: they read through wrappers, place `Doc`s per graph, and add checks.

### 5.6 Diagnostics

Two conditions are reported with source positions: a doc comment with no target, and text inside a comment that gramdoc cannot parse, with the position inside the comment. Whether checks that need profile knowledge, such as a documented property that does not exist on the element, belong to the universal layer is open (7.4).

### 5.7 Existing decisions this affects

Accepted and proposed decisions in this repository assume that comments carry no meaning, and would change if this RFC is accepted:

- The provenance table (the optional table of syntax-level facts about each row) has a `doc_comment` field that becomes derivable: a row's documentation is the `Doc` rows that target it, and the span of each comment lives on those rows.
- Row numbering has to say where `Doc` rows fall. An annotation starts at its comment, before the element it documents.
- The diagnostic catalog gains the two conditions in 5.6, and the conformance vocabulary gains the `doc-comment` feature.

These are noted here only. The amendments follow once this RFC is accepted.

## 6. Alternatives Considered

- **A separate documentation layer or opt-in pass that returns docs beside the frame.** Rejected: the same text would produce different tables depending on which function was called, and a comment would mean something different from its pattern form.
- **Keep comments in provenance only.** Rejected: provenance records how text was written, not what it means, so every consumer would parse the comment again.
- **Leave the lowering to profiles.** Rejected: each profile and tool would repeat it and could attach differently, which is the situation today.
- **One annotation per tag.** Rejected: one comment would become many rows with no row for the comment itself, and a description, a language, and the properties it describes would be split apart.
- **Nest documentation in the element's own record.** Rejected: gram qualifies elements from outside, a second language would edit the definition, and one element could not carry several descriptions.
- **Language carried by the annotation wrapper around the element.** Rejected: the comment's own `@language` tag and the profile's `Doc` records both carry it as a field, and a reader would have to inspect something the comment is not part of.

## 7. Open Questions

7.1. **The label of the `Doc` annotation.** The label `Doc` can collide with a user-defined element label: a graph with its own `Doc` nodes, such as the pages of a documentation set, would have those nodes and the lowered annotation rows share a label, and a consumer filtering on the label would see both. One candidate is a reserved label such as `@Doc`, matching the `@`-prefixed reserved field names. It is not a plain symbol, since a symbol cannot start with `@`, so it would be written backticked. Other candidates are a prefixed label, or no label and recognition by the reserved fields alone. Any choice changes the explicit form that the ontology profile already asks authors to write as `[:Doc ...]`.

7.2. **Order of `@element` tags.** The nth `@element` tag documents the nth member of the documented pattern. For a reversed arrow such as `(a)<-[:R]-(b)` the frame lists the endpoints in arrow order, `[b, a]`, which differs from text order. The gramdoc proposal's wording points to member order. This needs confirming with the gramdoc authors. The field names for per-element documentation and for the first-line `name` are also open.

7.3. **Document-level doc comments.** A comment before the leading header record describes the whole document and has no `[<doc> | target]` form while the header is not a row. It depends on the header-record question in the first RFC.

7.4. **Where documentation checks live.** Whether a documented property or label that the element lacks, and a count of `@element` tags that differs from the member count, are universal diagnostics or profile and linter checks.

7.5. **Pinning the gramdoc grammar.** Lowering makes the gramdoc grammar a dependency of Layer 2, so a grammar release can change what a comment means. How versions are pinned and upgraded, as the corpus already does for the gram grammar, is open.

7.6. **Ownership of the `Doc` shape.** The ontology profile currently specifies the reading of a comment into a `Doc`. If the shape becomes universal, that profile text should point to it and keep only profile rules. The timing and editing of that profile text is open.

## 8. ADRs

_(populated automatically as `/adr-create` links ADRs to this RFC)_
