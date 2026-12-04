---
id: RFC-003
title: Implementations in Other Languages
status: accepted
created: 2026-12-03
adrs: [ADR-008, ADR-009, ADR-010]
---

# RFC-003: Implementations in Other Languages

## 1. Summary

[gram](https://github.com/gram-data/tree-sitter-gram) is a text notation for graph-shaped data, and tools that read it are written in many languages. The `tree-sitter-gram` grammar ships bindings for C, Go, Node, Python, Rust and Swift, and TypeScript programs use the Node binding. What those bindings return is a syntax tree. A tool that wants to know what a document means has to do more: resolve identifiers into elements, merge repeated mentions of one element, lower property values, and report problems such as a repeated key or an unresolved reference. `gram-frame` does this work and produces the **frame**, a flat table with one row per element, plus diagnostics and **provenance** (where each element was written, and how). Today it exists only as a Rust library and command.

A reader of gram in Python, TypeScript, Go or Swift therefore either re-implements the semantics, with a real chance of disagreeing with the Rust version, or does without them. The frame can be offered in those languages in two ways: native ports checked by a shared conformance corpus, or one shared core exposed to each language. Prototypes inform the choice, and one has been built for each of Python (5.6) and TypeScript (5.7): in both, the two strategies pass the whole corpus and agree on every valid document tried; they differ in speed, in what a library fault does to the calling process, and in how a document with interacting errors is reported. The shared core is also the only candidate that gives TypeScript one artifact for Node and the browser. The first batch is Rust, Python and TypeScript; Go and Swift follow.

The aim is that gram written in one language reads in another with no loss of fidelity or intent. That has levels. The lowest is that the two readers produce equivalent frames. Above it are comments, and above those the spelling choices that the tool's profile (the named rule set it selects for its kind of gram) treats as meaningful. This RFC defines the levels, how equivalence is checked across languages, and what a conformant implementation declares.

## 2. Problem / Motivation

The frame's rules are subtle, and they are written down as behavior, not as syntax. A few examples of what a second implementation has to reproduce exactly:

- `(a)-[r:R]->(b)` followed later by `(a)-[r]->(b)` is one relationship row, not two; the second mention merges into the first.
- A repeated property key drops the whole element and reports a `duplicate-key` error whose span is the repeated entry: for `(a {m: {x: 1, x: 2}})` it is the second `x: 2`, bytes 14 to 18.
- A reference to an identifier that nothing defines creates an implicit node and a warning.
- Provenance records, per row, every byte span where the row's identifier appeared (`mentions`), the span of the header record (`record_span`), and the tag span of each tagged string in an array.

Three costs follow from there being one implementation.

- **A planned consumer needs it outside Rust.** `relate-gram` (a library and command that load gram into the Relate graph database and export a database back to gram) uses the frame in Rust. Its plan for other languages, RFC-005 in that repository (in review), lists a shared reader of gram as the open dependency of its Python and TypeScript packages, and asks how those languages reach the frame. Without one, each package ports the lowering itself; that RFC cites about 950 lines of Rust for a prototype of the typed lowering alone, before any policy.
- **Independent re-implementation has nothing to be checked against.** The merging and diagnostic rules are not visible in the syntax tree, so a tool that writes its own reading has no way to learn that it disagrees with the Rust version on a repeated key or an unresolved reference.
- **A conformance corpus already exists and has one consumer.** `conformance/` holds 95 cases, each an input document, the expected frame, the expected diagnostics and, for the provenance cases, the expected provenance. It is written in gram so that any language's test code can read it, and its runner in Rust is the only consumer. The corpus is the existing check for a second implementation. A Python port written from the specification passed all of it, yet still differed from the Rust implementation on documents with several interacting errors (5.6), so the corpus is a strong check on valid documents and a weak one on how errors combine.

The corpus covers the table, the diagnostics and, since the provenance cases were added, the syntax-level facts a text-editing tool needs. It does not cover the command-line output, the order of diagnostics beyond their spans, or any performance or memory expectation.

## 3. Goals

1. **The same answer in every supported language.** For every case in the corpus, an implementation in a supported language produces the expected frame and diagnostics, and its provenance where it declares that capability.
2. **Complete fidelity as the destination, reached in levels.** Gram written in one language reads in another with no loss of fidelity or intent. Level 1 is equivalent frames, level 2 adds comments, and level 3 adds the spelling facts the active profile treats as meaningful (5.2). Each implementation declares the highest level it meets.
3. **Equivalence that is checked three ways.** A corpus with measurable coverage, a round trip within each language, and a chain of conversions across languages that returns to the source language (5.3).
4. **A first batch of Rust, Python and TypeScript, then Go and Swift.** The set follows the languages that `tree-sitter-gram` has bindings for and that the sibling library `gram-value` (the shared property-value model) already has directories for, so a consumer that has the syntax and the values can add the frame. Python and TypeScript are first because they are the two languages `relate-gram` plans next. The first batch meets level 1 of 5.2; levels 2 and 3 follow the RFCs that settle them (4, 7.13, 7.14).
5. **A stated level of conformance for each release.** Each release of an implementation names the corpus version it was checked against, the fidelity level it meets, and which layers (frame, diagnostics, provenance) pass in full.
6. **One place where the rules are defined.** A rule changes once, in the specification and corpus, and every implementation follows; a language's tests never become the definition.
7. **A written comparison of the two strategies for at least one language,** covering the measures of 7.8, as the basis for the decision. Python is done (5.6); the other first-batch language is not.

## 4. Non-Goals

- **A new corpus format.** Level 1 uses the existing case format and its optional provenance file. Levels 2 and 3 may need further optional files, which are designed with the RFCs that settle those levels.
- **Language-specific idioms of the frame API.** How each language spells a row handle, an iterator or an error is an implementation matter for each language's own design.
- **Byte-identical text.** Fidelity means that text reparses to the same frame, the same comment attachments and the same significant spellings. Reproducing layout byte for byte needs a formatting policy, which is a separate project. A tool that edits text in place keeps every byte by leaving it alone.
- **The design of comment attachment and of profile-declared fidelity.** This RFC defines what levels 2 and 3 mean and how they are checked; the rules for attaching a comment to an element, and for a profile to declare its meaningful spellings, belong to later RFCs.
- **Changing the frame's rules.** Any rule change goes through its own RFC or ADR; this work reproduces the rules as they are.
- **Replacing a consumer's own parser.** Direct-to-frame parsers, such as the strict subset in `relate-gram`, stay as they are; this RFC concerns the implementations of the full semantic layer.
- **The command-line tool and agent skill in other languages.** The command is not part of the corpus. Only the library behavior is in scope.
- **Languages without a `tree-sitter-gram` binding.** C has the syntax package only; this RFC does not settle whether it gets a frame.

## 5. Proposed Approach (high-level)

### 5.1 What an implementation provides

An implementation offers four layers of surface, and not every language has to offer all of them at first:

1. **The frame:** the table, with row handles (the position of a row in the table), labels, properties and members, as lowered from a document. RFC-001 defines the model.
2. **Diagnostics:** the codes, severities and spans, with a help text that says how to fix each problem.
3. **Provenance:** the syntax-level facts, which only text-editing tools need.
4. **Printing:** writing gram text from a frame. The round trip and the cross-language chain of 5.3 require it; an implementation that does not print cannot take part in those two checks.

The first three are checked by their own parts of the corpus, whose format ADR-005 defines. An implementation is conformant to the layers it declares, and a producer that records no provenance ignores those files; the corpus already treats provenance as a capability, not a feature of every producer.

Rust's printer today (`table --format gram`) writes the notation of the conformance corpus, not a document: it names every row, giving an anonymous row a placeholder such as `anon-1`, so reading its output back gives named rows where the original had none. A document printer is a different thing, and a spike (SPIKE-002, a time-boxed test over the corpus and 60,000 random documents) found it works. It writes a row without an identifier inline where its parent lists it, writes a two-node relationship as an arrow and an anonymous path as a chain, and mentions a named row by name when its handle is not the next one the text would assign (handles follow the order in which elements start in the text), writing it later. It fails with a reason on a table no document could produce. Bracket patterns alone are not enough: an anonymous node shared by two hops of a chain can be written only once, and a bracket cannot do that.

### 5.2 Fidelity levels

Each level is a stricter notion of "the same". A level is defined by what a printer that writes gram from a frame must preserve, because that is where a lower level stops being enough.

1. **Level 1, pattern equivalence.** The printed document lowers to a table equal to the original, row for row, and the diagnostics agree on code, severity and span. Provenance is outside the comparison: it records spelling and byte spans, which change when text is printed again. Documentation comments (`/** ... */`) become annotation rows under RFC-002, so once it is accepted they belong to this level.
2. **Level 2, comments.** Plain comments (`//`) and the layout around them survive a round trip, and each comment keeps its attachment: the element it belongs to, whether it leads or trails, or whether it stands alone. Today the frame records only documentation comments, so this level needs facts that no layer records yet.
3. **Level 3, profile-guided fidelity.** A profile (a named set of rules layered on the frame, such as the built-in `property-graph` profile, which today produces diagnostics) also declares which spelling facts carry meaning for its users: for example whether `::` and `:` differ, or the family of an arrow. Those facts survive as well, and the equivalence relation is parameterised by the active profile.

Row-for-row equality is the position-by-position comparison the corpus already makes; row order is normative (ADR-001 2.2). SPIKE-002 found it held for every table tried: all 95 corpus tables, including the partial tables of documents with errors, and 60,000 random documents. One class of exceptions is known: a few tables containing a restating arrow came back equivalent but renumbered (7.11). A comparison up to renumbering covers those and any table built another way, such as by hand or by another producer. It is cheap, because a named row is identified by its identifier and an anonymous row by where it sits (a node shared by two hops of a chain is numbered by first visit), so no general isomorphism search is needed. The diagnostics for a document with errors are compared case by case in the corpus.

The levels matter when a tool regenerates text from a frame, as when Python writes gram that Node reads. A tool that edits text in place, using the byte spans in provenance, preserves everything without them.

### 5.3 Verifying equivalence across languages

Three checks apply at every level and cover different risks.

- **A corpus with measurable coverage.** The corpus lint already requires every diagnostic code and every syntax feature named in the corpus vocabulary to appear in at least one case (ADR-005). One gap is the grammar's syntax-tree node kinds, which no check requires a case to exercise. Another is shape: no case has an anonymous node shared by two hops of a chain, though it is common in written documents and is what separates a printer that writes chains from one that writes only brackets. The corpus only pins down behavior that someone wrote a case for, so it is the first check and not the last.
- **A round trip within each language.** Writing a frame as gram and reading it back gives an equivalent frame at the declared level. Generated frames extend this past the written cases: print a random frame, read it back, compare. This tests the printer and the parser together on shapes that no case anticipated.
- **A chain across languages.** A document passes through several languages, for example Python to Node to Go and back to Python, and the final frame is equivalent to the first. Equivalence is transitive, so a chain adds nothing over pairwise round trips if every hop is truly equivalent; its value is catching the hops that are not, such as a printer whose output another language's reader interprets differently. It needs every implementation runnable in one place, so it fits a periodic job better than each implementation's own tests.

All three assume the same grammar version in every implementation. A binding that lags the grammar parses differently, and no later check would show why.

### 5.4 Candidate strategies

Two strategies are on the table, and a third combines them.

**Native ports.** Each language gets its own implementation of lowering, written against that language's `tree-sitter-gram` binding and its `gram-value` package. The corpus is the specification's executable form: each port is done when it passes. Each language then reads naturally, has no foreign dependency to install and gets its own debugging and packaging story. The cost is that the rules, which are subtle, are written several times, and every rule change is made once per language.

**One shared core.** The Rust library stays the only implementation. Each language gets a thin binding that calls it, through that language's foreign-function mechanism or a portable binary form. The rules exist once; a corpus run per language checks the binding, not the logic. The cost is installation (a compiled artifact per platform, or a runtime that can load a portable binary), the size of what ships to each language, and the friction of passing documents and tables across the language boundary. A binding can be written by hand or generated from the library's interface by a tool; the strategy is the same either way, and which to use is an implementation matter for each language.

**Shared core first, native ports where they pay.** The shared core serves the first batch quickly and gives every language a reference to compare against. A language whose users cannot take the binary, or whose ecosystem expects a native package, gets a port later and proves it against the corpus.

The strategy can differ by language. A language that runs in a browser or an editor may weigh installation and size differently from one used in a server or on a laptop. For Python the prototype favors the shared core first (5.6), because it has no behavior to keep in step; a native port follows where a language needs one, proved against a larger corpus. A port that does not reproduce the partial frame under errors may declare the lighter conformance that ADR-003 2.3 gives a direct-to-frame parser (the first expected error only) for those documents (7.16). For TypeScript the same shared-core-first order holds, and the portable binary form (WebAssembly) serves Node and the browser from one artifact (5.7); a native Node addon was not built, and would serve Node only.

### 5.5 Cross-cutting concerns

These hold under every strategy.

- **Every implementation reads the same corpus files.** The corpus is the specification's tests, and it lives in this repository today; how other implementations obtain it is 7.2.
- **Compatible versions.** An implementation states which version of the corpus and of the grammar it was checked against. A grammar bump changes what parses; a corpus change changes what is expected.
- **Order of delivery.** Rust is the reference and is already done. Python and TypeScript follow as a first batch; Go and Swift follow once the first batch shows what the approach costs.
- **A prototype before a decision.** A time-boxed investigation of one language answers the questions in 7.1 and 7.3 before any strategy is committed. SPIKE-003 and SPIKE-004, time-boxed prototypes of both strategies in Python and TypeScript, did this; Go and Swift have not been tried.

### 5.6 What the Python prototype showed

SPIKE-003 (a time-boxed Python prototype of both strategies) built both and ran them against the corpus, against random documents, and on size, speed and failure behavior. The thresholds were written down before the first run (7.8).

- **Both strategies pass the whole corpus.** A native port written from the ADRs that define the table, the lowering algorithm and the diagnostics, and from the grammar, without reading the Rust lowering, passed all 95 runnable cases in 527 lines. A shared core, a thin binding over the Rust library, is 65 lines, a 485 KB wheel, and about 2.3 times faster at 50 KB (21 ms against 47 ms).
- **They agree on every valid document.** Over 1,901 random documents that the Rust library accepts without error (generated with every literal form in the value specification), the port's frame matched row for row in every case. The first, narrower generator missed an octal-literal bug in the port, so coverage of the generator matters as much as the count. Level 1 for valid documents is within reach of a port in one working session.
- **They disagree on documents with errors.** The corpus fixes what each error does alone, not the partial frame and the list of diagnostics when several interact. On a generator built to provoke collisions (8 identifiers, so about 85% of documents contain an error), the port differed on 35% of documents at first and, after a round of fixes that used the Rust library as a reference, on 18% of those containing an error; the rest is a long tail. The rate for documents written by people is not measured. Seven rules are in neither the ADRs nor the corpus, such as which references still resolve inside a row dropped for another reason, and the order in which drops happen; the port reproduces six of them. They are a first list of cases for the corpus (7.9).
- **A shared core inherits the library's faults.** A document with tens of thousands of nested brackets overflows the Rust library's stack, which kills the process that called it; a Python port raises a catchable error instead, though at a lower depth. The fault is in the library, not the binding, and is independent of the strategy.

### 5.7 What the TypeScript prototype showed

SPIKE-004 built a native port and a WebAssembly build of the Rust library, ran both against the corpus in Node and in a headless browser (Chromium), and compared them on 12,000 random documents, size, speed and failure behavior. Thresholds were fixed before the first run (7.8).

- **Both pass the whole corpus in Node and in the browser.** The WebAssembly module is 365 KB (145 KB compressed). It builds in 13 seconds given a `wasm32-wasip1` target and the wasi-libc C headers, because the grammar's C code does not build for the bare WebAssembly target. It needs no native install step; Node prints an experimental-WASI warning, and a browser needs a 21-line shim for the eight system calls the module imports. The glue is about 120 lines. The native port is 481 lines on top of `web-tree-sitter` (about 330 KB of runtime plus a 25 KB grammar) and `@gram-data/value`.
- **Speed does not separate them.** At 50 KB the module takes 41 ms with the JSON handoff included (34 ms inside the module) and the port 51 ms, in Node; about 33 ms each in the browser. The 11 to 25 times that `gram-value` measured for WebAssembly values crossed the boundary once per value; lowering crosses it once per document.
- **The port matches the library on every valid document and differs on documents with errors, as in Python.** The port was translated from the Python one, not written from the ADRs, so this shows the gaps are in the specification and corpus and not in the author or the language. On 12,000 documents it matched all 1,901 valid ones and differed on 22.0% of the rest. A value-literal bug that the first Python differential missed (octal `010` read as 0) led to widening the generator to every literal form in the value specification; the figures in 5.6 are from the widened run.
- **A syntax-tree offset detail matters in TypeScript.** `web-tree-sitter` counts UTF-16 code units, and the frame's diagnostics are UTF-8 byte offsets; a port needs a conversion table, and one was checked on accented, CJK, emoji, byte-order-mark and CRLF text.
- **Limits.** Neither candidate crashes the host at 50,000 nested brackets; each throws an exception it can catch. Both handle 2,000 levels. Documents lower in time linear in size, about 1.5 to 1.9 seconds per MB for the core and 1.2 to 1.5 for the port, to 16 MB; a 64 MB document stopped the core's process and the port, most likely at the 4 GB limit of 32-bit WebAssembly memory. A lone surrogate in a string is replaced by the core (no diagnostic) and reported by the port: a divergence on invalid text that no corpus case covers (7.18).

## 6. Alternatives Considered

- **Call the command-line tool and read its JSON.** `gram-frame table --format json --provenance` already emits the frame, diagnostics and provenance as versioned JSON, so any language can use it today and the output is conformant by construction. Rejected for library use: it needs the tool installed and a process spawned per document, serialises the whole table on every call, and gives an editor no in-memory access. It stays available as a stopgap while a strategy is chosen.
- **Stop at pattern equivalence.** Level 1 is the cheapest to verify and is enough for tools that only read graphs. Rejected as the destination: a document's comments and profile-significant spellings are part of what its author wrote, and a tool that rewrites a file would lose them.
- **Carry the source text with the frame.** Gives fidelity for free whenever text moves between tools, since nothing is re-printed. Rejected as the only route: it does not help a tool that constructs gram from a frame, and it ties the frame to one particular text.
- **A separate RFC for fidelity levels.** The levels define what "conformant" means for every implementation, so they sit with the conformance goals here. The attachment rules and the profile declarations, which are large design problems, move to their own RFCs.
- **Leave other languages to build their own from the syntax tree.** Rejected: each would re-derive the merging and diagnostic rules, and nothing would show whether they agree with the Rust implementation.
- **Specify the semantics in prose only and let each language implement it.** Rejected: the rules are behavioral and are already encoded in the corpus; a prose-only specification would not be checkable and would duplicate what the corpus says.
- **Generate each language's implementation from a machine-readable rule specification.** Rejected: the rules exist today as code and examples, and a rule language expressive enough for the merging and diagnostic rules would be a project of its own.
- **A network service that lowers documents on request.** Rejected for library use: a network call per lowering is too slow and too fragile for editors and embedded tools, and it adds an operational dependency to what is otherwise a pure function.

## 7. Open Questions

7.1. **What does a shared core cost in each language?** The size of the artifact, the installation steps per platform, the time to lower a typical document across the boundary, and the quality of errors and debugging all matter, and each differs per language. The Python results on one platform are in 5.6 and the TypeScript results in 5.7 (one 365 KB WebAssembly module, 120 lines of glue); other platforms, the number of artifacts per Python version, a Node-only native addon, and Go and Swift are open.

7.2. **How does the corpus reach other implementations?** The choices are a copy kept in each implementation or a pinned fetch of this repository's corpus. Each affects how a rule change reaches every language. The prototype found two frictions: a runner needs a list of skipped cases, which for the Rust runner lives outside the corpus, and the expected tables are written in gram, so a runner has to lower them correctly before it can judge anything.

7.3. **How much work is a native port?** The Python port is reported in 5.6 (527 lines) and a TypeScript port in 5.7 (481 lines, translated from the Python one, so its first-pass failures were not measured); how they carry to Go and Swift is open, as is the work to match the partial frame under errors, which neither time-box finished.

7.4. **Where does each implementation live and who owns it?** This repository, a repository per language, or the language's own organisation. The answer shapes 7.2 and 7.5.

7.5. **How are releases coordinated?** One version across languages, or independent versions with a stated compatibility. A rule change needs a way to be announced to every implementation at once.

7.6. **Which provenance capability does each language ship first?** Frame and diagnostics are needed by every consumer; provenance matters mainly to editing tools. Whether the first batch includes it changes the estimate in 7.3.

7.7. **Does TypeScript mean Node only, or also the browser?** The answer changes what a shared core must be able to ship: a native addon runs on Node, and a browser needs a portable binary form. The prototype shows the portable form (WebAssembly) works in both from one artifact (5.7). What remains is whether to adopt it: Node's WASI support is experimental, a browser needs a small shim, and the build needs the wasi-libc headers; a Node-only native addon was not measured.

7.8. **How does a prototype decide?** The measures (installation steps, size, lowering time, lines of code, cases passing) and the thresholds that favour one strategy over the other need to be stated before the investigation starts, so its result is a decision and not a description. SPIKE-003 did so, and both strategies met their thresholds; the thresholds did not cover errors, which is where they differ. SPIKE-004 added the share of random documents, with and without errors, on which a candidate differs from the reference, and the footprint of the parser runtime and grammar a port must ship; both decided more than speed did, since the candidates were within 1.3 times of each other. The generator must cover every literal form in the value specification, or a port can pass with a lowering bug (5.7).

7.9. **How are corpus gaps found and enforced?** Codes and features are covered by the corpus lint. Syntax-tree node kinds, and shapes such as a chain with an anonymous shared node, need a way to be computed over the corpus and a threshold below which a release is blocked. Compositions of errors are a further gap: the disagreements found by SPIKE-003 (5.6) are cases to add, and a differential run over random documents is a way to find more.

7.10. **Where does the document printer live, and what does it report for a table no document could produce?** A table can be well formed and still unprintable, for example when an anonymous row has several parents that are not the shared node of a chain; the table invariants do not forbid it. Whether the printer belongs to the library or to each implementation, and whether the invariants should name this case, are open.

7.11. **Do restating arrows round-trip row for row?** A bare arrow that repeats an earlier relationship merges into it. In SPIKE-002 a few tables containing one came back renumbered, and the document generator did not produce them, so the extent is unknown.

7.12. **Where does the cross-language chain run?** It needs every implementation in one environment, and that interacts with where each implementation lives (7.4) and how releases are coordinated (7.5).

The next three questions are settled by RFC-002 or by the later RFCs named in the Non-Goals. They are listed because levels 2 and 3 depend on them, not because they block this RFC.

7.13. **What are the attachment rules for plain comments?** Leading, trailing and standalone comments need a rule that a case can check. The question is the plain-comment counterpart of the one RFC-002 settles for documentation comments.

7.14. **How does a profile declare which spellings are meaningful?** Profiles produce diagnostics today. Whether a declaration is a list of provenance facts, a predicate, or something else determines how level 3 is checked.

7.15. **Does level 1 wait for RFC-002?** The level's definition includes documentation comments only once RFC-002, now in review, is accepted; until then they sit between levels 1 and 2.


7.16. **Must a conformant implementation reproduce the partial frame for a document with errors?** ADR-003 2.3 requires it of a full implementation and only the first expected error of a direct-to-frame parser. A native port in Python is a full implementation by that rule, yet matching the Rust library on how errors combine needs corpus cases that do not exist (7.9). Either the corpus grows until a port can meet the full rule, or a port declares the lighter level for documents with errors and the full level for valid ones.

7.17. **Does the frame define a limit on pattern nesting, and a diagnostic for a document that exceeds it?** The Rust library overflows its stack on a document with tens of thousands of nested brackets (5.6), and an implementation in another language would fail at a different depth, so without a stated limit the corpus cannot say what is correct. A limit is a rule of the frame, so it would go through its own ADR (4). Settled by ADR-010: the frame limits nesting to 256 levels and reports `nesting-too-deep` beyond it. The value is provisional (ADR-010 2.6); the stack measurements behind it showed 1,000 levels failing on a 512 KB stack.

7.18. **What does the frame say about input a library cannot hold?** A lone surrogate in a string was replaced by the WebAssembly core and reported by the TypeScript port (5.7); a 64 MB document stopped the core's process. Whether invalid text is an error, whether there is a size bound, and what each implementation must report instead of failing are rules of the frame, and until they are stated the corpus cannot check them. Settled by ADR-010: ill-formed text is an error before lowering and never replaced, and the frame defines no size limit.

## 8. ADRs

- ADR-008: Strategy for Implementations in Other Languages
- ADR-009: A Shared Differential Document Set and How the Corpus Grows From It
- ADR-010: Limits on Nesting, Text and Size
