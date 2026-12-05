// Offsets: web-tree-sitter counts UTF-16 code units; diagnostics are UTF-8 bytes. Compare the port with the core on non-ASCII text.
import * as wasm from "./producers/wasm.ts";
import * as port from "./producers/port.ts";
const [{ lower: core }, { lower: native }] = [await wasm.load(), await port.load()];
const docs = [
  `(é {k: "héllo 😀"}) (é {k: 1, k: 2})`,
  `(a {n: "日本語"})\n(a)\n(😀`,
  `﻿(a)-[r]->(b)\r\n(a {x: 1, x: 2})\r\n(c`,
  `["x" | y]\n(z {w: 😀})`,
  `(a {s: "😀😀"}) [p | q, p]`,
];
let bad = 0;
for (const d of docs) {
  const a = JSON.stringify(core(d).diags.map((x) => x.slice(0, 6))), b = JSON.stringify(native(d).diags.map((x) => x.slice(0, 6)));
  const ok = a === b;
  if (!ok) bad++;
  console.log(ok ? "same" : "DIFF", JSON.stringify(d).slice(0, 60), ok ? "" : `\n core:   ${a}\n native: ${b}`);
}
console.log(bad ? `${bad} differ` : "all agree");
