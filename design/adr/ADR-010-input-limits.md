---
id: ADR-010
title: Limits on Nesting, Text and Size
status: proposed
rfcs: [RFC-003]
created: 2026-12-04
---

# ADR-010: Limits on Nesting, Text and Size

## 1. Context

A frame is built by recursive descent over the syntax tree of a gram document, and some documents defeat that in ways the grammar allows. Patterns nest without bound: a bracket pattern `[ | ... ]` can hold another, and so on. The Rust library `gram-frame` handles 1,000 nested brackets in 0.1 s on an 8 MB stack, 6,000 in 2.9 s, and overflows its stack somewhere before 12,000 and aborts the process (release build, `gram-frame check`). Time grows with the square of the depth. In the Python wheel (a native extension), the same fault kills the interpreter with SIGSEGV; in the WebAssembly module it surfaces as a catchable `memory access out of bounds` error. The native ports fail differently: Python raises `RecursionError` at 2,000 levels, and the TypeScript port throws `Maximum call stack size exceeded` at 50,000. The result for the same document therefore depends on the host, and no corpus case can say what is correct, because "correct" is a crash in one language and an exception in another. A chain of N hops (`(a)-->(b)-->...`) does not nest and does not overflow, but also takes quadratic time (2.6 s at 32,000 hops).

Text has a second gap. The library takes Rust `&str`, which is always well-formed Unicode, so a lone surrogate or invalid UTF-8 cannot reach it; the language bindings decide what happens before it does. They decided differently: the TypeScript WebAssembly glue encodes with `TextEncoder`, which replaces a lone surrogate with U+FFFD and reports nothing, so an identifier in the document silently changes; Python raises `UnicodeEncodeError`; the `gram-frame` command reports `stream did not contain valid UTF-8` and exits with status 2.

Size has a third. Documents of unique identifiers lower in time linear in size, 1.5 to 1.9 s per MB for the WebAssembly core, up to 16 MB. A 64 MB document of one repeated identifier stopped the core's process with SIGSEGV and made the TypeScript port abort. A 32-bit WebAssembly module addresses at most 4 GB, and the Rust allocator aborts the process when an allocation fails, so the failure cannot be caught from the host.

JSON parsers face the same two questions and answer them in similar ranges. By the projects' documented defaults as the authors understand them (not verified against each project's current release), nesting is capped at about 1,000 in Python's `json` (its recursion limit) and in Jackson for Java, at 1,024 in `simdjson`, at 10,000 in Go's `encoding/json`, and at 128 in Rust's `serde_json`; none of them caps document size, and deployments cap it around the parser (an HTTP server body of 1 to 10 MB, for example). Real documents rarely nest beyond a few dozen levels. A JSON parser usually refuses a document that is too deep, where the frame can keep the rest of the document.

These limits belong to the frame's rules, not to each language, because a shared corpus has to be able to check them. RFC-003 asks for them as 7.17 and 7.18; ADR-008 leaves behavior beyond 1,000 nesting levels unspecified until they are decided.

## 2. Decision

### 2.1 Maximum nesting depth of 1,000

A pattern directly in the document has depth 1. A pattern that is a member of a bracket pattern, or the element an annotation applies to, has the depth of its container plus 1. A relationship chain does not nest: its hops and endpoints all have the depth of the chain itself.

A pattern at depth 1,001 or more is beyond the limit. The library reports one `nesting-too-deep` diagnostic (error) for the outermost pattern beyond the limit, spanning that pattern, and does not lower it or anything it contains. The pattern counts as dropped, so ADR-002's existing rule applies: the elements that had it as a member are dropped with it, and so on outward. Identifiers defined inside the dropped pattern resolve to nothing, as for any other dropped element.

The depth check walks the syntax tree with an explicit stack and runs before lowering, so reaching a deep document needs no recursion proportional to its depth. A document within the limit lowers as it does today. The limit is held as a single named constant in the library, so changing it is one edit.

### 2.2 The new diagnostic code

`nesting-too-deep` is added to the catalog of ADR-003 2.2: severity error, condition "A pattern is nested more than 1,000 levels deep." Its help says to flatten the document, for example by defining inner elements at the top level and referring to them by identifier. The code is added to the vocabulary of the conformance corpus (ADR-005), to the explanation of codes in the `gram-frame` agent skill (ADR-006 2.6), and to ADR-003's catalog by amendment.

### 2.3 Text must be well-formed Unicode

A binding takes text, not bytes, and refuses ill-formed text before lowering: it raises or returns an error in the host language's usual form, and never replaces characters. Ill-formed text means a lone surrogate (a `str` in Python, a string in JavaScript) or invalid UTF-8 in bytes read from a file. The error names the position of the first offending unit in the caller's own terms. No frame is produced for such text and no diagnostic is reported, because a diagnostic's span is a UTF-8 byte offset into the document, and ill-formed text has none.

For the existing artifacts:

- **Python:** a `str` with a lone surrogate raises `UnicodeEncodeError`, as it does today; `bytes` are rejected with `TypeError`.
- **TypeScript:** the glue checks the string with `String.prototype.isWellFormed()` (or a scan where that method is missing) and throws a `RangeError` naming the index of the first lone surrogate.
- **The command:** reading a file that is not valid UTF-8 stays an error with exit status 2, as it is today.

### 2.4 No maximum document size

The frame does not define a maximum size for a document. What an artifact can lower is bounded by the memory of its host, and exhausting it may end the process; no artifact promises a catchable error for it. Each artifact's documentation states the largest size it was tested on (16 MB for the artifacts of ADR-008 at the time of this decision) and says that a caller who needs a bound enforces it before calling.

### 2.5 Ports and the corpus

The limit is part of the frame's rules, so the corpus pins it with cases in a new topic `limits`: a document nested exactly 1,000 levels deep (lowers normally), and one nested 1,001 levels deep (reports `nesting-too-deep` and the dropped enclosing elements). The cases use a new feature, `deep-nesting`, in the vocabulary (ADR-005 2.1). A port whose host cannot nest 1,000 levels reports these cases as not applicable, states the greatest nesting it supports (ADR-008 2.6), and keeps its conformance class judged on the shared document set (ADR-009), whose documents nest at most 3 levels. A port that does support 1,000 levels reports `nesting-too-deep` at the same span as the library.

Cases for the text rule are not in the corpus: it concerns the call, not the document, and each binding's own tests cover it.

### 2.6 The limit is provisional

1,000 is a starting value chosen from the stack margin measured here and from the range JSON parsers use; no user has yet written a document near it. It is revisited when someone reports a legitimate document over the limit, or when the quadratic time in nesting depth is fixed and a higher value costs nothing. Raising it only widens what the library accepts, so no document that lowers today stops lowering. The corpus cases at 1,000 and 1,001 levels (2.5) move with the constant, and a port records the limit it was checked against with the corpus version it names.

### 2.7 What this leaves alone

A chain with many hops is not limited. Its quadratic time is a performance defect and not a rule, and it does not crash anything measured. The depth of nesting inside property values is already bounded by the grammar (two levels).

## 3. Alternatives Considered

- **No limit, with documentation.** Rejected: the failure is a process abort in the shared core and an exception in a port, so the same document gets host-dependent results that no case can pin; and a document within a few thousand levels already takes seconds because of the quadratic time.
- **Make the lowering iterative so any depth works.** Rejected: it removes the stack overflow but not the quadratic time, memory still bounds the depth, and a native port in a language with a recursion limit still cannot follow it, so the corpus would again be unable to say what is correct. It also changes much of the lowering for documents no one writes.
- **A lower limit, such as 128 or 256 levels.** Rejected: `serde_json` uses 128 and it would be safe, but the library handles 1,000 levels with a stack margin of more than six times in a release build, in 0.1 s, so a lower limit would reject documents that lower today for no gain in safety. If real use shows nothing near 128, it is the easiest value to defend and the constant in 2.1 allows the change. A Python port bounded by the interpreter's recursion limit sits near this level, which is why 2.5 lets a port declare its own.
- **A higher or no limit on the diagnostic path, only fixing the crash.** Rejected: the crash threshold depends on the stack size of the host thread, which differs between a main thread, a worker thread and a WebAssembly stack, so any limit above the lowest of them is not safe everywhere.
- **Reject the whole document with an error and no frame.** Rejected: ADR-003 2.3 has the library always emit a partial frame and every diagnostic; a too-deep pattern is dropped like any other bad element.
- **Replace ill-formed text with U+FFFD and report a diagnostic.** Rejected: the replaced text is not the caller's text, so a diagnostic's span would not point into it, and an identifier containing the replacement character would be a different identifier.
- **A maximum document size in the frame.** Rejected: the failure depends on host memory, and a fixed number would be arbitrary at the sizes measured; the spikes show linear time to 16 MB. A caller who needs a bound is better placed to choose it.
- **A maximum number of hops in a chain.** Not adopted: nothing crashes, and the cost is a performance defect to fix in the lowering.

## 4. Consequences

- A document nested more than 1,000 levels deep no longer lowers; its enclosing elements are dropped with the pattern beyond the limit. No document in the corpus or the repository is that deep.
- A new diagnostic code touches several places: the catalog of ADR-003, the corpus vocabulary and its lint (a code must appear in a case), the agent skill's explanations (a test fails if a code is missing), and the help text, which the corpus does not compare and so needs a review by reading.
- The limit is a guess about what users will write. 2.6 says so and says what would change it; until then a document between a legitimate depth and 1,000 is unaffected, and one beyond it loses its outer pattern.
- The library's lowering needs the explicit-stack depth pass of 2.1 and a test for 1,000 and 1,001 levels. The recursion depth for 1,000 levels is within the stack of every host measured: a main thread, a WebAssembly stack and Python's native extension. A smaller thread stack than 8 MB (a 2 MB worker thread, for example) needs checking before the limit is final, because the measured overflow is only a lower bound on the stack the code needs.
- The text rule means every binding gets a check. For JavaScript it needs a runtime with `isWellFormed` or a scan; the scan costs one pass over the document.
- The quadratic time in nesting depth and in chain length remains. At 1,000 levels it costs 0.1 s; fixing it is separate work.
- The amount of memory a very large document needs is documented, not bounded; a process that lowers untrusted input needs its own limit.
- ADR-008 2.6 ("beyond that its behavior is unspecified") is replaced by 2.1 here for shared-core artifacts; ADR-008 is amended to point here. The nested-bracket cases and any shape lists of ADR-009 are unaffected, since the shared document set stays at 3 levels of nesting.
- RFC-003 7.17 and 7.18 are settled by this decision.

## 5. Related

- RFCs: RFC-003
- ADR-002 (the drop rule for dropped members), ADR-003 (the diagnostic catalog and partial frames), ADR-005 (the corpus case format, vocabulary and features), ADR-006 (the command and the agent skill), ADR-008 (the strategy and port conformance classes), ADR-009 (the shared document set)
- SPIKE-003 and SPIKE-004 (the faults measured), under `design/spikes/`
