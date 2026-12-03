---
id: RFC-003
title: Implementations in Other Languages
status: draft
created: 2026-12-03
adrs: []
---

# RFC-003: Implementations in Other Languages

## 1. Summary

[gram](https://github.com/gram-data/tree-sitter-gram) is a text notation for graph-shaped data, and tools that read it are written in many languages. The `tree-sitter-gram` grammar ships bindings for C, Go, Node, Python, Rust and Swift, and TypeScript programs use the Node binding. What those bindings return is a syntax tree. A tool that wants to know what a document means has to do more: resolve identifiers into elements, merge repeated mentions of one element, lower property values, and report problems such as a repeated key or an unresolved reference. `gram-frame` does this work and produces the **frame**, a flat table with one row per element, plus diagnostics and **provenance** (where each element was written, and how). Today it exists only as a Rust library and command.

A reader of gram in Python, TypeScript, Go or Swift therefore either re-implements the semantics, with a real chance of disagreeing with the Rust version, or does not use them. The frame can be offered in those languages in two ways: native ports checked by a shared conformance corpus, or one shared core exposed to each language. A prototype in one language would decide between them. The first batch is Rust, Python and TypeScript; Go and Swift follow.

## 2. Problem / Motivation

The frame's rules are subtle, and they are written down as behavior, not as syntax. A few examples of what a second implementation has to reproduce exactly:

- `(a)-[r:R]->(b)` followed later by `(a)-[r]->(b)` is one relationship row, not two; the second mention merges into the first.
- A repeated property key drops the whole element and reports a `duplicate-key` error whose span is the repeated entry: for `(a {m: {x: 1, x: 2}})` it is the second `x: 2`, bytes 14 to 18.
- A reference to an identifier that nothing defines creates an implicit node and a warning.
- Provenance records, per row, every byte span where the row's identifier appeared (`mentions`), the span of the header record (`record_span`), and the tag span of each tagged string in an array.

Three costs follow from there being one implementation.

- **A planned consumer needs it outside Rust.** `relate-gram` (a library and command that load gram into the Relate graph database and export a database back to gram) uses the frame in Rust. Its plan for other languages, RFC-005 in that repository (in review), lists a shared reader of gram as the open dependency of its Python and TypeScript packages, and asks how those languages reach the frame. Without one, each package ports the lowering itself; that RFC cites about 950 lines of Rust for a prototype of the typed lowering alone, before any policy.
- **Independent re-implementation has nothing to be checked against.** The merging and diagnostic rules are not visible in the syntax tree, so a tool that writes its own reading has no way to learn that it disagrees with the Rust version on a repeated key or an unresolved reference.
- **A conformance corpus already exists and has one consumer.** `conformance/` holds 95 cases, each an input document, the expected frame, the expected diagnostics and, for the provenance cases, the expected provenance. It is written in gram so that any language's test code can read it, and its runner in Rust is the only consumer. The corpus is the existing check for a second implementation.

The corpus covers the table, the diagnostics and, since the provenance cases were added, the syntax-level facts a text-editing tool needs. It does not cover the command-line output, the order of diagnostics beyond their spans, or any performance or memory expectation.

## 3. Goals

1. **The same answer in every supported language.** For every case in the corpus, an implementation in a supported language produces the expected frame and diagnostics, and its provenance where it declares that capability.
2. **A first batch of Rust, Python and TypeScript, then Go and Swift.** The set follows the languages that `tree-sitter-gram` has bindings for and that the sibling library `gram-value` (the shared property-value model) already has directories for, so a consumer that has the syntax and the values can add the frame. Python and TypeScript are first because they are the two languages `relate-gram` plans next.
3. **A stated level of conformance for each release.** Each release of an implementation names the corpus version it was checked against and which layers (frame, diagnostics, provenance) pass in full.
4. **One place where the rules are defined.** A rule changes once, in the specification and corpus, and every implementation follows; a language's tests never become the definition.
5. **A written comparison of the two strategies for at least one language,** covering the measures of 7.8, as the basis for the decision.

## 4. Non-Goals

- **A new corpus format.** The existing case format and its optional provenance file are enough for this RFC.
- **Language-specific idioms of the frame API.** How each language spells a row handle, an iterator or an error is an implementation matter for each language's own design.
- **Changing the frame's rules.** Any rule change goes through its own RFC or ADR; this work reproduces the rules as they are.
- **Replacing a consumer's own parser.** Direct-to-frame parsers, such as the strict subset in `relate-gram`, stay as they are; this RFC concerns the implementations of the full semantic layer.
- **The command-line tool and agent skill in other languages.** The command is not part of the corpus. Only the library behavior is in scope.
- **Languages without a `tree-sitter-gram` binding.** C has the syntax package only; this RFC does not settle whether it gets a frame.

## 5. Proposed Approach (high-level)

### 5.1 What an implementation provides

An implementation offers three layers of surface, and not every language has to offer all of them at first:

1. **The frame:** the table, with row handles (the position of a row in the table), labels, properties and members, as lowered from a document. RFC-001 defines the model.
2. **Diagnostics:** the codes, severities and spans, with a help text that says how to fix each problem.
3. **Provenance:** the syntax-level facts, which only text-editing tools need.

Each is checked by its own part of the corpus, whose format ADR-005 defines. An implementation is conformant to the layers it declares, and a producer that records no provenance ignores those files; the corpus already treats provenance as a capability, not a feature of every producer.

### 5.2 Candidate strategies

Two strategies are on the table, and a third combines them.

**Native ports.** Each language gets its own implementation of lowering, written against that language's `tree-sitter-gram` binding and its `gram-value` package. The corpus is the specification's executable form: each port is done when it passes. Each language then reads naturally, has no foreign dependency to install and gets its own debugging and packaging story. The cost is that the rules, which are subtle, are written several times, and every rule change is made once per language.

**One shared core.** The Rust library stays the only implementation. Each language gets a thin binding that calls it, through that language's foreign-function mechanism or a portable binary form. The rules exist once; a corpus run per language checks the binding, not the logic. The cost is installation (a compiled artifact per platform, or a runtime that can load a portable binary), the size of what ships to each language, and the friction of passing documents and tables across the language boundary.

**Shared core first, native ports where they pay.** The shared core serves the first batch quickly and gives every language a reference to compare against. A language whose users cannot take the binary, or whose ecosystem expects a native package, gets a port later and proves it against the corpus.

The strategy can differ by language. A language that runs in a browser or an editor may weigh installation and size differently from one used in a server or on a laptop.

### 5.3 Cross-cutting concerns

These hold under every strategy.

- **Every implementation reads the same corpus files.** The corpus is the specification's tests, and it lives in this repository today; how other implementations obtain it is 7.2.
- **Compatible versions.** An implementation states which version of the corpus and of the grammar it was checked against. A grammar bump changes what parses; a corpus change changes what is expected.
- **Order of delivery.** Rust is the reference and is already done. Python and TypeScript follow as a first batch; Go and Swift follow once the first batch shows what the approach costs.
- **A prototype before a decision.** A time-boxed investigation of one language, for example Python, answers the questions in 7.1 and 7.3 before any strategy is committed.

## 6. Alternatives Considered

- **Call the command-line tool and read its JSON.** `gram-frame table --format json --provenance` already emits the frame, diagnostics and provenance as versioned JSON, so any language can use it today and the output is conformant by construction. Rejected for library use: it needs the tool installed and a process spawned per document, serialises the whole table on every call, and gives an editor no in-memory access. It stays available as a stopgap while a strategy is chosen.
- **Leave other languages to build their own from the syntax tree.** Rejected: each would re-derive the merging and diagnostic rules, and nothing would show whether they agree with the Rust implementation.
- **Specify the semantics in prose only and let each language implement it.** Rejected: the rules are behavioral and are already encoded in the corpus; a prose-only specification would not be checkable and would duplicate what the corpus says.
- **Generate each language's implementation from a machine-readable rule specification.** Rejected: the rules exist today as code and examples, and a rule language expressive enough for the merging and diagnostic rules would be a project of its own.
- **A network service that lowers documents on request.** Rejected for library use: a network call per lowering is too slow and too fragile for editors and embedded tools, and it adds an operational dependency to what is otherwise a pure function.

## 7. Open Questions

7.1. **What does a shared core cost in each language?** The size of the artifact, the installation steps per platform, the time to lower a typical document across the boundary, and the quality of errors and debugging all matter, and each differs per language.

7.2. **How does the corpus reach other implementations?** The choices are a copy kept in each implementation or a pinned fetch of this repository's corpus. Each affects how a rule change reaches every language.

7.3. **How much work is a native port?** The size of the lowering in Rust is known; how much carries over to another language, and how many cases fail on the first pass, is not, and a prototype would show it.

7.4. **Where does each implementation live and who owns it?** This repository, a repository per language, or the language's own organisation. The answer shapes 7.2 and 7.5.

7.5. **How are releases coordinated?** One version across languages, or independent versions with a stated compatibility. A rule change needs a way to be announced to every implementation at once.

7.6. **Which provenance capability does each language ship first?** Frame and diagnostics are needed by every consumer; provenance matters mainly to editing tools. Whether the first batch includes it changes the estimate in 7.3.

7.7. **Does TypeScript mean Node only, or also the browser?** The answer changes what a shared core must be able to ship: a native addon runs on Node, and a browser needs a portable binary form.

7.8. **How does a prototype decide?** The measures (installation steps, size, lowering time, lines of code, cases passing) and the thresholds that favour one strategy over the other need to be stated before the investigation starts, so its result is a decision and not a description.

## 8. ADRs

_(populated automatically as `/adr-create` links ADRs to this RFC)_
