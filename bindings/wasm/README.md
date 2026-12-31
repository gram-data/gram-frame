# @gram-data/frame

The gram frame: a flat table of elements lowered from [gram](https://github.com/gram-data/tree-sitter-gram) text, with diagnostics. The package is the Rust library [`gram-frame`](https://github.com/gram-data/gram-frame) compiled to WebAssembly (WASI), so it follows exactly the rules the library does. One module serves Node (22.18 or later, the range of `@gram-data/value`) and browsers. ES modules only; type declarations are included.

```ts
import { init } from "@gram-data/frame";

const frame = await init();             // load once, reuse
const { rows, diagnostics } = frame.lower("(a:A {x: 1})-[:R]->(b)");
// rows: { id, labels, props, members }; row 0 is the frame row; props is an @gram-data/value map
// diagnostics: [code, severity, start, end, line, column, help]; start and end are UTF-8 byte offsets
```

- `lower` throws a `TypeError` for text that contains a lone surrogate: a JavaScript string can hold one, gram text cannot (ADR-011 2.7).

## Provenance

`lower` returns the frame and basic diagnostics. `lowerWithProvenance` lowers the same text once and also returns how it was written (ADR-013):

```ts
const { rows, diagnostics, provenance } = frame.lowerWithProvenance(text);
// rows: the same objects as lower
// diagnostics: objects with code, severity, start, end, line, column, help,
//              focusSpan, related ({ label, span, line, column }) and dropped
// provenance.rows: one record per row, by handle (span, spelling, idSpan, arrow, labelSeps,
//                  labelSepSpans, labelSpans, docComment, recordSpan, mentions)
// provenance.props: one record per property (row, key, keySpan, sep, sepSpan, valueSpan,
//                   valueNodeKind, tagSpan, arrayItems, mapEntries)
// provenance.stringSpans: the spans of strings that contain a line break
// provenance.commentSpans: the spans of every comment
```

A span is `[start, end]` in **UTF-8 byte offsets**, the unit the diagnostics already use. A JavaScript string indexes UTF-16 code units, so slice the encoded text, not the string:

```ts
const data = new TextEncoder().encode(text);
const arrow = provenance.rows[handle].arrow!;
new TextDecoder().decode(data.slice(arrow.span[0], arrow.span[1]));   // "-[:R]->"
```

Provenance is returned for documents with errors too, aligned to the partial frame. A dropped element has no provenance record; its diagnostic's `dropped` says how it was written. Use `lower` when you do not need any of this. `lowerWithProvenance` throws the same `TypeError` for a lone surrogate.

## The frame is not a tree

A row's `members` are row indexes, not nested rows. One row can be a member of several rows, and can appear twice in one row's `members` (a self-loop `(a)-[r:R]->(a)` lists `a` twice), so the frame is a directed acyclic graph of rows, never a tree. Rows are never copied: reaching a row by two paths reaches the same row.

- Walk `members` with a visited set, or memoize per row index. Treating members as children visits a shared row once per path, and the unfolded size can be exponential in the size of the table (31 elements can unfold into 2^30 leaves).
- Row order says nothing about depth: a member can come before or after its container.
- Rows do not record their parents. Build the inverse index once if you need it.
- A row is an atomic pattern (no members), one member (provisionally an annotated pattern, ADR-012 4.4) or a general pattern (two or more); the number of members is the first thing to look at.

The model is in [ADR-012](https://github.com/gram-data/gram-frame/blob/main/design/adr/ADR-012-frame-data-model-and-arity-view.md).
- In Node the module runs on `node:wasi`, which Node prints an experimental warning for. In a browser, `init(url)` fetches the module (default: next to `index.js`) and uses a built-in shim of the eight WASI functions it imports.

## Conformance declaration (ADR-008 2.7)

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `vX.Y.Z` of the release, run in Node and in Chromium |
| Fidelity | Shared core: the frame and diagnostics are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame, diagnostics and provenance) |

## Build and test

Needs Rust with the `wasm32-wasip1` target (`rustup target add wasm32-wasip1`), a `clang` that can target wasm, and the wasi-libc headers.

- **Debian/Ubuntu:** `apt install clang wasi-libc`. `bindings/wasm/.cargo/config.toml` points at `/usr/include/wasm32-wasi`.
- **macOS:** `brew install llvm wasi-libc`. Apple's own clang cannot target wasm; `npm run build` (`scripts/build-wasm.mjs`) finds Homebrew's `llvm` and `wasi-libc` and sets the compiler variables for you.
- **Elsewhere:** export `CC_wasm32_wasip1`, `AR_wasm32_wasip1` and `CFLAGS_wasm32_wasip1` (`-I<dir with stdio.h>`) before building. Variables already set are never overwritten.

```bash
cd bindings/wasm
npm install
npm run build
npm test
npm run test:browser   # needs Playwright and Chromium
```
