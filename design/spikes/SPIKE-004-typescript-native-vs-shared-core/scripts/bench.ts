// M5: lowering time for generated valid documents of about 1 KB, 50 KB and 1 MB (the generator of SPIKE-003's bench.py).
import * as wasm from "./producers/wasm.ts";
import * as port from "./producers/port.ts";

export function document(target: number): string {
  const out: string[] = [];
  let size = 0;
  for (let i = 0; size < target; i += 2) {
    const line = `(p${i}:Person {name: "n${i}", age: ${20 + (i % 50)}, tags: ["a", "b"]})\n(p${i})-[:KNOWS {since: 2020, w: 1.5}]->(p${i + 1}:Person)\n`;
    out.push(line);
    size += line.length;
  }
  return out.join("");
}
const med = (f: (d: string) => unknown, d: string, n: number) => {
  const ts: number[] = [];
  f(d); // one warm-up run
  for (let i = 0; i < n; i++) { const t = performance.now(); f(d); ts.push(performance.now() - t); }
  return ts.sort((a, b) => a - b)[Math.floor(n / 2)]!;
};
if (process.argv[1]?.endsWith("bench.ts")) {
  const [{ lower: core, raw }, { lower: native }] = [await wasm.load(), await port.load()];
  console.log("size    rows | B total ms | B call+JSON text ms | A ms | A/B");
  for (const [target, n] of [[1_000, 100], [50_000, 100], [1_000_000, 5]] as const) {
    const d = document(target);
    const rows = core(d).rows.length;
    const b = med(core, d, n), bm = med(raw, d, n), a = med(native, d, n);
    console.log(`${String(d.length).padStart(8)} ${String(rows).padStart(7)} | ${b.toFixed(2).padStart(10)} | ${bm.toFixed(2).padStart(16)} | ${a.toFixed(2).padStart(7)} | ${(a / b).toFixed(1)}x`);
  }
}
