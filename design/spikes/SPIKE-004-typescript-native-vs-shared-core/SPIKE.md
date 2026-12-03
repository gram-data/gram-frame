---
id: SPIKE-004
title: TypeScript Frame, Native Port vs Shared Rust Core
status: in-progress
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
| M5 | Lowering time | Median over 100 runs (5 for 1 MB) for generated valid documents of 1 KB, 50 KB and 1 MB, in Node for A and B, and in Chromium for A and B; for B the time with marshalling included and the time inside the module alone |
| M6 | Faults | Three seeded faults, each in a separate process: a lone surrogate in a string, a document of 50,000 nested brackets, and a document that needs more memory than the module may hold; recorded as an example per candidate |
| M7 | Differential | The 9,000 random documents of SPIKE-003 (generator output, saved to a file so both spikes use the same documents), compared by frame and by diagnostic code and span against the Rust library: the share that differ among documents the library accepts and among those it rejects, for A round 0, A round 1 and B |

### 2.3 Thresholds, fixed before the first run

- **A is viable** if it passes 100% of cases in Node and in Chromium (M1), differs on 0 documents the Rust library accepts (M7), and is within 5 times B's time at 50 KB in Node (M5).
- **B is viable** if it passes 100% of cases in Node and in Chromium (M1), the module is at most 5 MB raw and 2 MB gzipped (M4), it needs no native install step on Linux x86_64, and its lowering time at 50 KB in Node with marshalling is at most 100 ms (M5). The build prerequisites (M4) are reported, not scored.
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

_(filled in once the spike concludes)_

## 6. Conclusion

_(filled in once the spike concludes)_
