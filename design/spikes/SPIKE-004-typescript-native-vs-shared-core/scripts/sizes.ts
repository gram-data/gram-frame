// M6 (size): one document of about N MB (the generator of bench.ts, or the repeated `(a)` shape), one candidate, one process.
// usage: node sizes.ts {core|native} MB {unique|repeat}
import { document } from "./bench.ts";
const [kind, mb, shape] = [process.argv[2]!, Number(process.argv[3]), process.argv[4] ?? "unique"];
const mod = kind === "core" ? await import("./producers/wasm.ts") : await import("./producers/port.ts");
const { lower } = await mod.load();
const doc = shape === "repeat" ? "(a)\n".repeat(mb * 256 * 1024) : document(mb * 1_000_000);
const t = performance.now();
try { const r = lower(doc); console.log(`${kind} ${shape} ${mb} MB: ok rows=${r.rows.length} ${(performance.now() - t).toFixed(0)} ms`); }
catch (e) { console.log(`${kind} ${shape} ${mb} MB: threw ${String(e).slice(0, 80)}`); }
