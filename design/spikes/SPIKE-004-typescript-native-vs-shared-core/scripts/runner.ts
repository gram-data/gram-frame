// Corpus runner for SPIKE-004 in Node. usage: node runner.ts {wasm|port} [corpus-dir]
import { readFileSync, readdirSync, existsSync, statSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import type { Lower } from "./common.ts";
import { io, runCase, readRows, mapEntries } from "./runner-core.ts";

io.read = (p) => readFileSync(p, "utf8");

function findInputs(dir: string, out: string[] = []): string[] {
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) findInputs(p, out);
    else if (e === "input.gram") out.push(dir);
  }
  return out;
}

export async function main(lower: Lower, kind: string, corpus: string) {
  const cases = findInputs(corpus).sort((a, b) => (a.split("/").pop()! < b.split("/").pop()! ? -1 : 1));
  const skips = new Map<string, string>();
  const sk = join(dirname(corpus), "tests", "skips.gram");
  if (existsSync(sk)) for (const r of readRows(lower, sk, []).slice(1)) {
    const p = mapEntries(r.props);
    skips.set((p.get("case") as any).value, (p.get("reason") as any).value);
  }
  const counts: Record<string, number> = {};
  const fails: [string, string, string[]][] = [];
  const t0 = performance.now();
  for (const d of cases) {
    let status: string, msg: string[];
    try {
      [status, msg] = runCase(lower, d);
    } catch (e) {
      status = "crash";
      msg = [String(e)];
    }
    const name = d.split("/").pop()!;
    if (skips.has(name)) status = status !== "pass" ? "skipped" : "unexpected-pass";
    counts[status] = (counts[status] ?? 0) + 1;
    if (status !== "pass" && status !== "skipped") fails.push([name, status, msg]);
  }
  console.log(`${kind}: ${cases.length} cases, ${JSON.stringify(counts)}, ${((performance.now() - t0) / 1000).toFixed(2)}s`);
  for (const [n, s, m] of fails) {
    console.log(`  ${s}: ${n}`);
    for (const line of m.slice(0, 4)) console.log("     ", line.slice(0, 300));
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const kind = process.argv[2]!;
  const corpus = resolve(process.argv[3] ?? join(dirname(fileURLToPath(import.meta.url)), "../../../../conformance"));
  const mod = kind === "wasm" ? await import("./producers/wasm.ts") : await import("./producers/port.ts");
  const { lower } = await mod.load();
  await main(lower, kind, corpus);
}
