---
id: SPIKE-004
title: TypeScript Frame, Native Port vs Shared Rust Core
status: done
rfcs: [RFC-003]
created: 2026-12-03
---

# SPIKE-004: TypeScript Frame, Native Port vs Shared Rust Core

## 1. Question

RFC-003 7.7 asks whether TypeScript means Node only or also the browser, and what that does to a shared core; 7.1 and 7.3 ask what a shared core costs and how much a native port is; 7.8 asks that measures and thresholds be fixed before the investigation. SPIKE-003 answered these for Python. For TypeScript: which of a native port, a shared core built as WebAssembly, and a shared core built as a Node native addon meets the thresholds in 2.3, in Node and in a browser, and what does the strategy cost where it misses?

Sub-question: does a second port, written the same way as the Python one, show the same gaps between the corpus and the Rust behavior, and how much of the gap closes when SPIKE-003's list of unstated rules (its 5.3) is applied?

## 2. Method

Everything is built under `scripts/` in this directory. Nothing under `src/` changes, and no corpus case is added or changed.

### 2.1 The candidates

- **A. Native port.** TypeScript lowering written from ADR-001 to ADR-003, the grammar's `node-types.json` and a minimal value model, with the parser being `web-tree-sitter` loading the grammar's WebAssembly build, which `@gram-data/tree-sitter-gram` ships, so one code path runs in Node and the browser. The value model comes from `@gram-data/value` 0.2.0 on npm (the TypeScript package of `gram-value`, dependency-free, run against the same 154 conformance cases as the Rust and Python packages). It does not parse, so the port writes the lowering from syntax-tree literals to values itself, from section 2 of the `gram-value` specification; that code is counted apart (M2). The port is written in two rounds: round 0 from the ADRs and corpus only; round 1 adds the seven rules SPIKE-003 found. Round 0 is the like-for-like measure with the Python port. The author has seen the Python port, so effort (M2) is not comparable and is reported as such.
- **B. Shared core as WebAssembly.** The Rust library compiled to a WASI module (`wasm32-wasip1`; the grammar's C code needs wasi-libc headers, and the bare `wasm32-unknown-unknown` target does not build, which is itself a measure of M4), with a minimal exported function that takes a document and returns the frame and diagnostics as JSON. The JavaScript side loads the module with Node's WASI support, and in a browser through a small WASI shim.
- **C. Shared core as a Node native addon (stretch).** The Rust library behind a Node-API addon. Built only if A and B are finished inside the time-box; otherwise its installation and size are reported as not measured. It could never run in a browser.

### 2.2 Measures

| # | Measure | How |
|---|---|---|
| M1 | Cases passing | Corpus runner in TypeScript, frame and diagnostics layers, on all cases: A and B in Node, A and B in headless Chromium (pre-installed with Playwright) |
| M2 | Lines of code | Non-blank, non-comment lines, split into values, lowering and glue |
| M3 | Rules found only in the Rust source | Count of times `src/lower.rs` or `src/value.rs` had to be read; the Rust library as an oracle (running it, not reading it) is counted in M7 |
| M4 | Build, install and size | Build prerequisites and steps from a clean machine; `npm install` steps from an empty directory; size of every shipped artifact raw and gzipped; for A the install step of `web-tree-sitter` plus grammar |
| M5 | Lowering time | Median over 100 runs (5 for 1 MB) for generated valid documents of 1 KB, 50 KB and 1 MB, in Node for A and B, and in Chromium for A and B; for B the total time (call, JSON text, JSON parse and value construction) and the time of the call and the JSON text alone, which still includes encoding the input, copying it into the module, serializing the frame to JSON and decoding the result |
| M6 | Faults | Three seeded faults, each in a separate process: a lone surrogate in a string, a document of 50,000 nested brackets, and a document that needs more memory than the module may hold; recorded as an example per candidate |
| M7 | Differential | The 9,000 random documents of SPIKE-003 (generator output, saved to a file so both spikes use the same documents), compared by frame and by diagnostic code and span against the Rust library: the share that differ among documents the library accepts and among those it rejects, for A round 0, A round 1 and B |

### 2.3 Thresholds, fixed before the first run

- **A is viable** if it passes 100% of cases in Node and in Chromium (M1), differs on 0 documents the Rust library accepts (M7), and is within 5 times B's time at 50 KB in Node (M5).
- **B is viable** if it passes 100% of cases in Node and in Chromium (M1), the module is at most 5 MB raw and 2 MB gzipped (M4), it needs no native install step on Linux x86_64, and its total lowering time at 50 KB in Node is at most 100 ms (M5). The build prerequisites (M4) are reported, not scored.
- **C is viable** if a prebuilt addon installs without a compiler on Linux x86_64 and passes 100% of cases in Node; it is Node only by construction, so it cannot make "TypeScript means also the browser" true.
- **Decision:**
  - B viable: TypeScript can mean Node and browser from one artifact; shared core first (RFC-003 5.4), with A's lines as the price of a port.
  - B not viable and C viable: shared core is Node only; record that a browser needs a port (A) or a different core build.
  - Neither core viable: record what failed.
  - A not viable: record the cases and documents that fail.
- **Round 1 of A does not change a threshold:** M7 for round 0 is the measure of the specification as written, and round 1 only shows how much of the gap SPIKE-003's list closes.

A result at a threshold's edge is reported with its number and not rounded into either side.

### 2.4 Corpus access

The runner reads `conformance/` and `tests/skips.gram` from this repository by path, as SPIKE-003's runner did. The spike records anything the runner needed beyond what ADR-005 states.

## 3. Time-box

Three days: one for the runner, the WebAssembly build and the differential set; one and a half for the port (round 0 and round 1); half a day for the browser runs, measuring and Findings. If A is not at 80% of the frame cases by the end of day two, stop it and record where it stood. If B does not build by the end of day one, record every step tried and stop it; C then becomes the shared core measured.

## 4. Notes

2026-12-03, before the first run:

- **Correction, same day.** The first version of this plan said the value package on npm was the 2022 `gram-js` one and that the port needed its own value model. That came from looking up the wrong name (`@gram-data/gram-value`). The package is `@gram-data/value` 0.2.0, published, and the plan above now uses it. `gram-value` also states the lowering rules (its `spec/values.md` section 2) and pins them with its `ValueCase`s; its packages do not ship a lowering function, by design (its ADR-001).
- **A precedent to read before the results.** `gram-value`'s own SPIKE-002 measured a WebAssembly core against a native model for values in TypeScript and chose native: 11 to 25 times slower per value, plus `BigInt`, manual freeing and browser initialization costs. That test crossed the boundary once per value; lowering a document crosses it once per document, so it does not decide this question, but the cost categories are the ones to look for here (M4, M5).
- **Shared core builds (candidate B).** `cargo build --release --target wasm32-wasip1` of `scripts/wasm-core` (the library plus a C-style `lower` that returns JSON) took 13 s and produced a 365 KB module (not yet gzipped, not yet run). Not run in Node or a browser yet.
- **Facts that shaped the plan.** `@gram-data/tree-sitter-gram` 0.7.1 ships the grammar as `tree-sitter-gram.wasm` and as prebuilt Node addons (linux-x64, linux-arm64, darwin-x64, darwin-arm64, win32-x64, win32-arm64) that need `tree-sitter` 0.25 as a peer; `web-tree-sitter` is 0.25.1 on npm. The Rust library fails to build for `wasm32-unknown-unknown` (the grammar's C code includes `stdlib.h`) and builds for `wasm32-wasip1` once the `wasi-libc` Debian package is installed and its headers are put on the C include path.

## 5. Findings

Scripts: `scripts/runner.ts` (corpus, Node), `browser/` (corpus and timing, Chromium 158 through Playwright), `differential.ts` with `export_docs.py` (the SPIKE-003 generator's documents, 15,000 in five files), `bench.ts`, `faults.ts`, `sizes.ts`, `unicode_check.ts`.

### 5.1 Deviations from the plan

- **Round 0 of the port was not run.** The port (`producers/port.ts`) is a line-by-line translation of SPIKE-003's Python port after its fixes, so it already contains the rules of that spike's 5.3. The sub-question (does a second port show the same gaps, and how much does the list close) is therefore only partly answered: the translated port has the same gaps as the Python one, to the document (5.3 below), which says the gaps are in the specification and corpus and not in the author or the language. M2 and M3 for A measure translation, not discovery.
- **Candidate C (Node addon) was not built.** Not measured.
- **Differential generator widened** after SPIKE-003's octal finding (SPIKE-003, second correction): the documents cover every literal form of `spec/values.md` section 2.

### 5.2 Measures

| # | Candidate A, native port | Candidate B, WASM core |
|---|---|---|
| M1 corpus (96 cases, 1 skipped as listed) | 95 of 95 in Node and in Chromium | 95 of 95 in Node and in Chromium |
| M2 lines (non-blank, non-comment) | 481: 92 value lowering, 389 lowering and glue | 65 Rust + 55 TypeScript loader; 21 more for the browser's WASI functions |
| M3 reads of the Rust source | 0 (translated from the Python port, so not a discovery measure) | not applicable |
| M4 shipped size, raw / gzip | `web-tree-sitter` 204 KB wasm + 152 KB JS (80 + 31 KB gz); grammar 25 KB (8 KB gz); value package 54 KB JS (14 KB gz); the port's own code is small | one module, 365 KB (145 KB gz) |
| M4 build and install | `npm install` only | Rust, the `wasm32-wasip1` target, `wasi-libc` headers on the C include path (the bare `wasm32-unknown-unknown` target fails: the grammar's C code includes `stdlib.h`); 13 s build; at run time Node prints an experimental-WASI warning, a browser needs the 21-line shim |
| M5 50 KB, Node | 51.4 ms (1.3 times B) | 40.8 ms total; 33.8 ms for the call and JSON text |
| M5 1 KB / 1 MB, Node | 1.09 ms / 1,138 ms | 1.01 ms / 849 ms |
| M5 50 KB, Chromium | 33.8 ms | 32.5 ms (29.3 ms for the call and JSON text) |

Parsing the JSON and building values on the JavaScript side costs 15% of B's total time at 50 KB (the rest, including the module's own work, encoding and JSON serialization, is not separated); the 11 to 25 times of `gram-value` SPIKE-002 was for crossing the boundary once per value and does not carry over to once per document.

### 5.3 Differential (M7)

Over 12,000 documents (four seeds) with the core as oracle:

| Documents | Count | Differ |
|---|---|---|
| Accepted by the core with no error | 1,901 | **0** |
| With at least one error | 10,099 | 2,226 (**22.0%**) |

A fifth file of 3,000 truncated documents gave 467 valid with 0 differing and 21.3% of the 2,533 with errors (rerun after fixing the exporter, which had dropped the truncation flag, so the earlier count of 482 came from untruncated documents). These are the same counts as SPIKE-003's Python port gave on the same documents, and the Python and WebAssembly cores agree with each other. Five hand-written documents with accented letters, CJK, emoji, a byte-order mark and CRLF agree on codes, spans, lines and columns once offsets are converted: `web-tree-sitter` reports UTF-16 code units and the frame needs UTF-8 bytes, so the port keeps a table from one to the other. The only difference found is help text, which the corpus does not compare (ADR-003 2.1) and which is plainer in the port.

### 5.4 Faults and limits (M6)

- **Lone surrogate in a string:** the core replaces it (the text is encoded to UTF-8 on the way in) and reports no diagnostic; the port reports a diagnostic. A real divergence between the candidates on invalid text, in a case no corpus file covers.
- **Nesting:** 200 and 2,000 levels pass in both. At 50,000 levels the core traps with `memory access out of bounds` and the port throws `Maximum call stack size exceeded`; both are exceptions the host can catch, unlike SPIKE-003, where the Python process died. A limit of 1,000 levels, adopted for this spike, is met by both.
- **Size:** documents of unique identifiers lower in time linear in size, 1.5 to 1.9 s per MB for the core and 1.2 to 1.5 s per MB for the port, up to 16 MB (26 s and 20 s) with no failure and identical row counts. A document of one identifier repeated on every line is slower per MB and grows faster than linearly in the core (8 MB: 37.5 s core, 20.4 s port), consistent with memory growth. A 64 MB document of that shape crashed the core's process (SIGSEGV) and made the port abort; the likely cause is memory (32-bit WebAssembly addresses at most 4 GB) but was not confirmed.

## 6. Conclusion

### 6.1 Against the thresholds of 2.3

- **A (native port): viable.** 100% of cases in Node and Chromium; 0 of 1,901 valid documents differ; 1.3 times B's time at 50 KB (within 5). This holds for a port that has SPIKE-003's rules; the round 0 figure was not measured.
- **B (WebAssembly core): viable.** 100% of cases in Node and Chromium; 365 KB raw and 145 KB gzipped (limits 5 MB and 2 MB); no native install step; 40.8 ms total at 50 KB (limit 100 ms). Reported, not scored: build prerequisites (`wasi-libc` headers), Node's experimental WASI, and a 21-line shim in browsers.
- **C: not measured.**
- **Decision by 2.3:** B viable, so TypeScript can mean Node and browser from one artifact, and the shared core is first for TypeScript as for Python (RFC-003 5.4), with A's 481 lines as the price of a port.

### 6.2 For RFC-003

> A TypeScript prototype (SPIKE-004) built a native port and a WebAssembly build of the Rust library. Both passed all 95 runnable corpus cases in Node and in Chromium. The WebAssembly module is 365 KB (145 KB compressed), builds in 13 s given the `wasm32-wasip1` target and wasi-libc headers, and lowers 50 KB in 41 ms; the native port is 481 lines, 1.3 times slower at the same size, and, as in Python, matches the library on every valid random document and differs on 22% of documents with errors. Neither crashes the host on a 50,000-level nesting; each throws an exception it can catch.

Consequences to carry into RFC-003:

1. **7.7 is answered:** TypeScript can mean Node and the browser from one WebAssembly artifact. It costs a WASI module (experimental in Node, a 21-line shim in a browser) and a Rust toolchain in the build, not at install.
2. **7.1 and 7.3:** the shared core's TypeScript cost is 120 lines of glue and a 365 KB module; a native port is 481 lines plus the parser runtime (about 330 KB, plus the grammar) and inherits the error-case gap of 5.3.
3. **7.8:** the speed threshold was not the deciding measure; both candidates are within 1.3 times of each other. The deciding measures were the error-case differential and the dependency footprint. Add "grammar and parser runtime shipped" to the measures.
4. **Gap to close in the Rust library or the corpus:** the lone-surrogate divergence, a depth limit that reports a diagnostic, and a memory limit are not specified anywhere; a document large enough to exhaust 4 GB takes the core's process down.
5. **A different notation for the expected tables (7.2)** would also have saved the bootstrapping step: the runner in both languages must lower `frame.gram` and `diagnostics.gram` correctly before it can judge a case.
6. **The generator must cover every literal form of the value specification;** SPIKE-003's missed two, and a port written from the grammar alone would have shipped the bug.

Follow-ups that are not part of this spike: a depth limit in the library (the stack overflow is already a queued task), the Node addon if a Node-only artifact is wanted, and a look at why repeated references grow faster than linearly in the core.
