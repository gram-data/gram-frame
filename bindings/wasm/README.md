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
- In Node the module runs on `node:wasi`, which Node prints an experimental warning for. In a browser, `init(url)` fetches the module (default: next to `index.js`) and uses a built-in shim of the eight WASI functions it imports.

## Conformance declaration (ADR-008 2.7)

| | |
|---|---|
| Corpus | `conformance/` of this repository at the tag `vX.Y.Z` of the release, run in Node and in Chromium |
| Fidelity | Shared core: the frame and diagnostics are produced by the Rust library itself |
| Layers | Layer 2 (semantic lowering to the frame and diagnostics) |

## Build and test

Needs Rust with the `wasm32-wasip1` target, `clang`, and the wasi-libc headers (Debian/Ubuntu: `apt install clang wasi-libc`; `bindings/wasm/.cargo/config.toml` points at `/usr/include/wasm32-wasi`).

```bash
cd bindings/wasm
npm install
npm run build
npm test
npm run test:browser   # needs Playwright and Chromium
```
