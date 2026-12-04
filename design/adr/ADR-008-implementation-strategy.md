---
id: ADR-008
title: Strategy for Implementations in Other Languages
status: accepted
rfcs: [RFC-003]
created: 2026-12-04
---

# ADR-008: Strategy for Implementations in Other Languages

## 1. Context

Turning a gram document into a **frame** (a flat table with one row per element, plus diagnostics) is subtle work: identifiers are resolved, repeated mentions merge, a dropped duplicate takes everything inside it along, and the order in which rows are dropped changes the partial table a document with errors produces. The Rust library `gram-frame` does this once. Programs in other languages want the same result, and there are two ways to give it to them: write the lowering again in each language (a native port), or call the Rust library from each language (a shared core).

Two prototypes measured both ways. In Python, a native port of 527 lines passed all 95 runnable conformance cases and matched the library on all 1,901 random valid documents, but differed on 22% of documents with errors; a shared core, a 65-line binding over the library built with PyO3 (a Rust library for writing Python extension modules), produced a 485 KB wheel (a platform-specific installable file) that was 2.3 times faster at 50 KB. In TypeScript, a native port of 481 lines (on `web-tree-sitter`, the WebAssembly build of the tree-sitter parser runtime, and `@gram-data/value`, the TypeScript package of `gram-value`, the shared property-value library that also has Rust and Python packages) behaved the same way, and the library compiled to a 365 KB WebAssembly module (145 KB compressed; WASI, the WebAssembly System Interface, is the set of system calls such a module imports) passed the same cases in Node and in a browser, lowering 50 KB in 41 ms against the port's 51 ms. The conformance cases fix what each error does alone, not how several errors interact, so a port can pass all of them and still disagree with the library on a document with several problems.

The library has faults a binding inherits and a port does not: a document with tens of thousands of nested brackets overflows its stack, which kills a Python process that called it (a WebAssembly host receives a catchable exception instead), and a lone surrogate in a string is replaced by the WebAssembly module and reported by the TypeScript port, while Python raises an encoding error in both candidates.

The decision below settles which strategy the first batch of languages uses, what a binding is allowed to contain, and what a native port must declare. It settles RFC-003 7.7 and part of 7.1, 7.3 and 7.8; 7.4, 7.5, 7.9 and 7.16 stay open (4).

## 2. Decision

### 2.1 The Rust library is the only implementation of lowering by default

Each language's first artifact wraps the Rust library. A binding contains no lowering logic: no rule about identifiers, merging, dropping, ordering or diagnostics is written in the binding's language. A rule change is made once, in the library, and reaches every language by rebuilding its artifact. Where the binding sources live is not decided here (RFC-003 7.4); a binding depends on the library by path or by version.

### 2.2 What a binding exposes

One operation, `lower(text)`, returning the frame and the diagnostics in the language's own types:

- **Rows,** in table order: `id` (text or none), `labels` (list of text), `props` (a map of `gram-value` values, built with that language's `gram-value` package), `members` (list of row numbers, 0-based, row 0 being the frame row).
- **Diagnostics,** in the order the library reports them: `code`, `severity`, `start` and `end` as UTF-8 byte offsets, `line`, `column` (1-based) and `help`.

A language that gives text as UTF-16 units (JavaScript) reports offsets in UTF-8 bytes regardless. Provenance is not part of the first binding; adding it is a separate decision (RFC-003 7.6).

### 2.3 The artifact per language

| Language | Artifact | Mechanism |
|---|---|---|
| Python | A platform wheel | A native extension built from the Rust crate with PyO3, returning `gram_value` objects (the Python package of `gram-value`) |
| TypeScript | One WebAssembly module for Node and browsers | The crate compiled to WebAssembly for the `wasm32-wasip1` target, exporting a function that takes a document and returns the frame and diagnostics; the JavaScript side builds `@gram-data/value` values from the result. Node supplies the WASI system calls the module imports; a browser supplies them through a small shim |
| Go, Swift and others | Chosen when each is started | The language's own foreign-function mechanism or a portable binary form; the language's first spike, or the first consumer, decides, and the choice is recorded in an ADR of its own or an addendum to this one |

A Node-only native addon is not part of this decision.

### 2.4 Each artifact is checked on the corpus in its own host

The runner for each language reads `conformance/` and the skip list, lowers the expected files with the artifact under test, and compares frames and diagnostics as ADR-005 specifies. A binding is accepted when it passes every runnable case in each host it ships to (Python: the supported interpreters; TypeScript: Node and a browser engine).

### 2.5 Native ports are allowed, and declare a conformance class

A native port may be written for a language whose users cannot take the artifact, or whose ecosystem expects a native package. A port passes the corpus (2.4) and declares one of two conformance classes. (These are unrelated to RFC-003's fidelity levels, which concern comments and spellings.)

- **Error-exact:** the port produces the same frame and the same diagnostics (code, span and severity, warnings included) as the library on every document of a differential run. The differential run lowers a shared set of random documents, generated to cover every literal form of the `gram-value` specification and to provoke identifier collisions, with the library as the reference (the oracle), and finds no difference. A port that parses with `tree-sitter-gram` also matches the spans of `syntax-error` and `missing-token`, which a scanner without a syntax tree cannot.
- **Valid-documents-only:** the port matches the library, frame and diagnostics, on every document the library accepts without error and, for a document with errors, reports at least the first expected error with the code and span the library gives (the lighter conformance that ADR-003 2.3 defines for direct-to-frame parsers).

A port that has not run the differential declares only that it passes the corpus. The generator and the shared document set belong in this repository so every port runs the same ones; moving them there is follow-up work (4).

### 2.6 Supported nesting depth

A shared-core artifact returns a correct frame for a document nested up to 1,000 levels. Beyond that its behavior is unspecified until a limit is defined for the frame itself (RFC-003 7.17), and the artifact's documentation says input beyond 1,000 levels may fail. A native port states the greatest nesting it supports and what it does beyond it, which must be an error the host can catch; a Python port is bounded by the interpreter's recursion limit, and the prototype's failed at 2,000 levels.

### 2.7 What each release declares

Each release of a binding or port names the corpus version it passed, the fidelity level it meets (a binding meets the library's: level 1, until the comment handling of RFC-002 is accepted), and the layers it ships. The first bindings ship frame and diagnostics; provenance is absent. A port also names its conformance class (2.5).

## 3. Alternatives Considered

- **A native port in every language.** Rejected: the rules would exist once per language, and both ports differed from the library on roughly a fifth of documents with errors; closing that gap needs corpus cases that do not exist yet (RFC-003 7.9, 7.16). Each port was 480 to 530 lines before reaching that gap.
- **Shared core only, no ports ever.** Rejected: a language may be unable to ship a compiled artifact or a WebAssembly module. Allowing ports under a declared level (2.5) keeps that open without making it the default.
- **A Node-only native addon for TypeScript.** Not built, and rejected for now: it cannot run in a browser, and the WebAssembly module covers both hosts from one artifact at 365 KB.
- **WebAssembly for Python too.** Not measured. The PyO3 wheel installs with one command and is 485 KB; a WebAssembly runtime would add a dependency without a measured gain.
- **Run the `gram-frame` command from each language.** Rejected: it starts a process per document, and its JSON output carries record values as gram text (ADR-006 2.3), so the caller would parse values a second time with `gram-value` instead of receiving them as the language's own value types.
- **One WebAssembly module as the core for every language.** Not measured outside TypeScript, and not adopted: each host would need a WebAssembly runtime as a dependency (a Python wheel does not), and the Python wheel measured 485 KB and 2.3 times faster than the port. It is the first alternative to measure when Go is started, since Go has an embeddable runtime and a native foreign-function interface with known costs.
- **Bindings generated from an interface description.** Not evaluated. A hand-written binding is 65 lines in Python and 120 in TypeScript, so a generator does not pay at two languages; revisit when a third binding is started.

## 4. Consequences

- A rule change reaches every first-batch language by rebuilding the artifact, with no per-language rule rewrite. A bug in the library reaches all of them, including faults a native port would not have (the stack overflow in 1).
- The build needs a Rust toolchain; the WebAssembly target also needs the `wasi-libc` C headers, because the grammar's C code does not build for the bare WebAssembly target. Neither is needed to install.
- Node's WASI support prints an experimental warning; a browser needs the small shim. If Node removes or changes WASI, the TypeScript glue changes and the module does not.
- The platform and interpreter matrix for the Python wheel (macOS, Windows, other CPU architectures, each Python version) is not measured; building them is follow-up work (RFC-003 7.1).
- Behavior the library leaves unspecified differs between artifacts and ports: a lone surrogate in a string, input beyond the supported depth, and a document large enough to exhaust memory (a 64 MB document stopped the WebAssembly core and the TypeScript port). Defining these is follow-up work (RFC-003 7.17, 7.18).
- Help text in a port is plainer than the library's; the corpus does not compare it (ADR-003 2.1), so a port's `help` may differ.
- The error-exact class needs a differential harness that does not exist in the repository: the generator and the exported documents live in the spike directories. Moving them into the repository, with a runner per language, is follow-up work and needs its own ADR (RFC-003 7.9, 7.16).
- Releases, ownership and where each binding lives are not settled here (RFC-003 7.4, 7.5); the corpus-reach question (7.2) and the chain run (7.12) are also open.

## 5. Related

- RFCs: RFC-003
- ADR-003 (diagnostics and the direct-to-frame conformance level), ADR-005 (conformance case format)
- SPIKE-003 (Python) and SPIKE-004 (TypeScript), under `design/spikes/`
