---
id: ADR-010
title: Limits on Nesting, Text and Size
status: accepted
rfcs: [RFC-003]
created: 2026-12-04
---

# ADR-010: Limits on Nesting, Text and Size

## 1. Context

A frame is built by recursive descent over the syntax tree of a gram document, and some documents defeat that in ways the grammar allows. Patterns nest without bound: a bracket pattern `[ | ... ]` can hold another, and so on. In a release build of `gram-frame check`, the Rust library handles 256 nested brackets in 0.01 s, 1,000 in 0.1 s and 6,000 in 2.9 s, and overflows its stack and aborts the process before 12,000 on an 8 MB stack. Time grows with the square of the depth. How much stack a given depth needs, measured by lowering a document on a stack of fixed size:

| Stack | 256 levels | 1,000 levels | 2,000 levels |
|---|---|---|---|
| 8 MB | passes | passes | not tested |
| 2 MB | not tested | passes | not tested |
| 1 MB | passes | passes | aborts |
| 512 KB | passes | aborts | not tested |
| 256 KB | aborts | not tested | not tested |

Hosts differ widely in stack size: a main thread usually has 8 MB, a WebAssembly module 1 MiB by default, and a thread in some Python builds (those using the musl C library) 128 KB.

The same fault looks different in each host. In the Python wheel (a platform-specific native extension) the overflow kills the interpreter with SIGSEGV, the operating system's signal for an invalid memory access; in the WebAssembly module it surfaces as a catchable `memory access out of bounds` error. The native ports fail differently again: Python raises `RecursionError` at 2,000 levels, and the TypeScript port throws `Maximum call stack size exceeded` at 50,000. The result for the same document therefore depends on the host, and no corpus case can say what is correct, because "correct" is a crash in one language and an exception in another. A chain of N hops (`(a)-->(b)-->...`) does not nest and does not overflow, but also takes quadratic time (2.6 s at 32,000 hops).

Text has a second gap. The library takes Rust `&str`, which is always well-formed Unicode, so a lone surrogate or invalid UTF-8 cannot reach it; the language bindings decide what happens before it does. They decided differently: the TypeScript WebAssembly glue encodes with `TextEncoder`, which replaces a lone surrogate with U+FFFD and reports nothing, so an identifier in the document silently changes; Python raises `UnicodeEncodeError`; the `gram-frame` command reports `stream did not contain valid UTF-8` and exits with status 2.

Size has a third. Documents of unique identifiers lower in time linear in size, 1.5 to 1.9 s per MB for the WebAssembly core, up to 16 MB. A 64 MB document of one repeated identifier stopped the core's process with SIGSEGV and made the TypeScript port abort. A 32-bit WebAssembly module addresses at most 4 GB, and the Rust allocator aborts the process when an allocation fails, so the failure cannot be caught from the host.

What users need from nesting is small. Idiomatic gram is read across, not down: a pattern's elements sit side by side, as in `[:TernaryForm | [:A], [:B], [:A]]`; a sequence is a literal list of its members; a tree is written with nodes and relationships, which do not nest however long the path. Any element can also be defined once and referred to by identifier. Deep bracket nesting is therefore a non-idiomatic way to write anything, and a document that reaches hundreds of levels was probably generated, not written. Nesting in JSON is different, because nesting is its only way to build a tree, and parsers cap it anyway, as the authors understand it (not checked against any project's current release) at limits between about a hundred and ten thousand levels. That range is an upper bound on what parsers tolerate and says little about what gram needs. A JSON parser usually refuses a document that is too deep, where the frame can keep the rest of the document.

These limits belong to the frame's rules, not to each language, because a shared corpus has to be able to check them. RFC-003 asks for them as 7.17 and 7.18, and ADR-008 leaves behavior beyond its supported nesting depth unspecified until they are decided.

## 2. Decision

### 2.1 Maximum nesting depth of 256

A pattern directly in the document has depth 1. A pattern that is a member of a bracket pattern, or the element an annotation applies to, has the depth of its container plus 1. Several annotations on one pattern are one level. A relationship chain does not nest: its hops and endpoints all have the depth of the chain itself.

A pattern at depth 257 or more is beyond the limit. For each outermost pattern beyond the limit (a bracket at depth 256 with two too-deep members has two), the library reports one `nesting-too-deep` diagnostic (error) spanning that pattern, and does not lower it or anything it contains. The pattern counts as dropped, so ADR-002's rule applies: the elements that had it as a member are dropped with it, and so on outward, and identifiers defined inside it resolve to nothing, as for any other dropped element. The diagnostic is reported wherever the pattern sits, including inside an element that is dropped for another reason, because the depth check runs on the syntax tree before lowering.

The depth check walks the syntax tree with an explicit stack, so reaching a deep document needs no recursion proportional to its depth. A document within the limit lowers as it does today. The limit is held as a single named constant in the library, so changing it is one edit.

Each shared-core artifact is built and tested to lower a document at the limit on a 1 MB stack, which is what the measurements in 1 leave a margin for (256 levels pass on 512 KB). A host with a smaller stack, such as a 128 KB thread, may fail below the limit; its artifact says so (2.4).

### 2.2 The new diagnostic code

`nesting-too-deep` is added to the catalog of ADR-003 2.2: severity error, condition "A pattern is nested more than 256 levels deep." Its help says to flatten the document: write a tree with relationships, a sequence as a literal list, or define inner elements at the top level and refer to them by identifier. The code is added to the vocabulary of the conformance corpus (ADR-005), to the explanation of codes in the `gram-frame` agent skill (ADR-006 2.6), and to ADR-003's catalog by amendment.

### 2.3 Text must be well-formed Unicode

A binding takes text, not bytes, and refuses ill-formed text before lowering: it raises or returns an error in the host language's usual form, and never replaces characters. Ill-formed text means a lone surrogate in a string or invalid UTF-8 in bytes read from a file. The error names the position of the first offending unit in the caller's own terms. No frame is produced for such text and no diagnostic is reported, because a diagnostic's span is a UTF-8 byte offset into the document, and ill-formed text has none. Each binding's tests include a document with a lone surrogate.

How the existing artifacts meet this (informative; the contract is the paragraph above):

- **Python:** a `str` with a lone surrogate raises `UnicodeEncodeError`, and `bytes` are rejected with `TypeError`, as they are today.
- **TypeScript:** the glue checks the string for lone surrogates (JavaScript's `String.prototype.isWellFormed`, a standard method since 2023, or a scan where it is missing) and throws an error naming the index of the first one.
- **The command:** reading a file that is not valid UTF-8 is an error with exit status 2, as it is today.

### 2.4 No maximum document size

The frame does not define a maximum size for a document. What an artifact can lower is bounded by the memory of its host, and exhausting it may end the process; no artifact promises a catchable error for it. Each artifact's documentation states the largest size it was tested on (16 MB for the artifacts of ADR-008 at the time of this decision), the smallest stack it was tested on, and says that a caller who needs a bound enforces it before calling.

### 2.5 Ports and the corpus

The limit is part of the frame's rules, so the corpus pins it with cases in a new topic `limits`: a document nested exactly 256 levels deep (lowers normally; its expected frame has a few hundred rows, so it is a large file), and one nested 257 levels deep (reports `nesting-too-deep` and the dropped enclosing elements). The cases use a new feature, `deep-nesting`, in the vocabulary (ADR-005 2.1). A port whose host cannot nest 256 levels reports these cases as not applicable, states the greatest nesting it supports (ADR-008 2.6), and keeps its conformance class judged on the shared document set (ADR-009), whose documents nest at most 3 levels. A port that does support 256 levels reports `nesting-too-deep` at the same span as the library.

Cases for the text rule are not in the corpus: it concerns the call, not the document, and each binding's own tests cover it.

### 2.6 The limit is provisional

256 is a starting value chosen from the stack margin measured in 1; no user has yet written a document near it, and idiomatic gram nests a few levels at most, so the value is generous. Starting low and raising is the safe direction, because raising the limit breaks nothing and lowering it later would break documents that lowered before. It is revisited when someone reports a legitimate document over the limit, or when the quadratic time in nesting depth is fixed and the lowering uses less stack per level, so that a higher value costs nothing. Raising it only widens what the library accepts, so no document that lowers today stops lowering. The corpus cases at 256 and 257 levels (2.5) move with the constant, and a port records the limit it was checked against with the corpus version it names.

### 2.7 What this leaves alone

A chain with many hops is not limited. Its quadratic time is a performance defect and not a rule, and it does not crash anything measured. The depth of nesting inside property values is already bounded by the grammar (two levels).

## 3. Alternatives Considered

- **No limit, with documentation.** Rejected: the failure is a process abort in the shared core and an exception in a port, so the same document gets host-dependent results that no case can pin; and a document within a few thousand levels already takes seconds because of the quadratic time.
- **Make the lowering iterative so any depth works.** Rejected: it removes the stack overflow but not the quadratic time, memory still bounds the depth, and a native port in a language with a recursion limit still cannot follow it, so the corpus would again be unable to say what is correct. It also changes much of the lowering for documents no one writes.
- **A limit of 1,000.** Rejected: 1,000 levels fail on a 512 KB stack and pass on 1 MB with little to spare, which is the default WebAssembly stack and larger than many worker threads allow. 256 passes on 512 KB. A higher limit costs a host with a small stack its safety in return for documents nobody has written.
- **A lower limit, such as 128 or 64.** Not adopted: it would be safe on every stack measured, and idiomatic gram is unlikely to reach it. The reason against is only that nothing yet shows where real documents stop, and 256 costs nothing on a 512 KB stack. If real use shows nothing near 128, it is the easier value to defend, and the constant in 2.1 allows the change before documents depend on 256.
- **A limit set per call.** Rejected for now: the corpus can pin only one default, every binding would carry the option and the contract in ADR-008 2.2 would grow, and the constant already makes the default easy to move. An option is added when a user needs a document the default refuses.
- **Reject the whole document with an error and no frame.** Rejected: ADR-003 2.3 has the library always emit a partial frame and every diagnostic; a too-deep pattern is dropped like any other bad element.
- **Replace ill-formed text with U+FFFD and report a diagnostic.** Rejected: the replaced text is not the caller's text, so a diagnostic's span would not point into it, and an identifier containing the replacement character would be a different identifier.
- **A maximum document size in the frame.** Rejected: the failure depends on host memory, and a fixed number would be arbitrary at the sizes measured; the spikes show linear time to 16 MB. A caller who needs a bound is better placed to choose it.
- **A maximum number of hops in a chain.** Not adopted: nothing crashes, and the cost is a performance defect to fix in the lowering.

## 4. Consequences

- A document nested more than 256 levels deep no longer lowers; its enclosing elements are dropped with the pattern beyond the limit. No document in the corpus or the repository is that deep. The limit is also a guess about what users will write: 2.6 says what would change it, and until then one beyond it loses its outer pattern.
- A new diagnostic code touches several places: the catalog of ADR-003, the corpus vocabulary and its lint (a code must appear in a case), the agent skill's explanations (a test fails if a code is missing), and the help text, which the corpus does not compare and so needs a review by reading.
- The library's lowering needs the explicit-stack depth pass of 2.1 and tests for 256 and 257 levels. A host stack smaller than about 512 KB still fails below the limit, which the artifact documents (2.4); lowering with less stack per level would remove that, and is separate work.
- The text rule means every binding gets a check. For JavaScript it needs a runtime with `isWellFormed` or a scan; the scan costs one pass over the document.
- The quadratic time in nesting depth and in chain length remains. At 256 levels it costs 0.01 s; fixing it is separate work.
- The amount of memory a very large document needs is documented, not bounded; a process that lowers untrusted input needs its own limit.
- ADR-008 2.6 is amended to point here and to say 256 levels. The nested-bracket cases and the shape lists of ADR-009 are unaffected, since the shared document set stays at 3 levels of nesting.
- RFC-003 7.17 and 7.18 are settled by this decision.
- Follow-up work, numbered so it can be cited:
  1. Implement the depth pass and `nesting-too-deep` in the library, with the corpus cases and the vocabulary and skill updates.
  2. Add the lone-surrogate check to the TypeScript glue and a test to each binding.
  3. Before release, lower a document at the limit on a 1 MB stack in each supported host (Python on its default and thread stacks, a WebAssembly host, Node). If any fails, lower the constant.

## 5. Related

- RFCs: RFC-003
- ADR-002 (the drop rule for dropped members), ADR-003 (the diagnostic catalog and partial frames), ADR-005 (the corpus case format, vocabulary and features), ADR-006 (the command and the agent skill), ADR-008 (the strategy and port conformance classes), ADR-009 (the shared document set)
- SPIKE-003 and SPIKE-004 (the faults measured), under `design/spikes/`
