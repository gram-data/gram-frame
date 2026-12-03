// Corpus runner for SPIKE-004 (frame and diagnostics layers; ADR-005 2.2-2.4), the counterpart of SPIKE-003's runner.py.
// usage: node runner.ts {wasm|port} [corpus-dir]
// As in the Rust runner, the expected files are themselves read with the producer under test.
import { readFileSync, readdirSync, existsSync, statSync } from "node:fs";
import { join, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { equals, type Value } from "@gram-data/value";
import type { Lower, Row } from "./common.ts";

function mapEntries(v: Value): Map<string, Value> {
  return (v as any).entries as Map<string, Value>;
}

function readRows(lower: Lower, path: string, problems: string[], frameRef = false): Row[] {
  const src = readFileSync(path, "utf8");
  const { rows, diags } = lower(frameRef ? src + "\n(anon-0)\n" : src);
  for (const d of diags) problems.push(`${path}: ${d[0]} at ${d[2]}..${d[3]}`);
  const out = [...rows];
  if (frameRef && out.length) {
    const last = out.pop()!;
    if (last.id === "anon-0") {
      const j = out.length;
      return out.map((r) => ({ ...r, members: r.members.map((m) => (m === j ? 0 : m)) }));
    }
    problems.push(`${path}: pattern named anon-0 is not allowed`);
  }
  return out;
}

function readFrame(lower: Lower, path: string, problems: string[]): Row[] {
  return readRows(lower, path, problems, true).map((r, i) => {
    if (r.id === `anon-${i}`) return { ...r, id: null };
    if (r.id?.startsWith("anon-")) problems.push(`${path}: row ${i} is named ${r.id}, expected anon-${i}`);
    return r;
  });
}

function readDiags(lower: Lower, path: string, problems: string[]) {
  return readRows(lower, path, problems).slice(1).map((r) => {
    const p = mapEntries(r.props);
    const rng: any = p.get("span");
    return [(p.get("code") as any).value, (p.get("severity") as any).value, Number(rng.lower.value), Number(rng.upper.value)] as [string, string, number, number];
  });
}

const sameList = (a: unknown[], b: unknown[]) => a.length === b.length && a.every((x, i) => x === b[i]);
const rowEq = (g: Row, e: Row) => g.id === e.id && sameList(g.labels, e.labels) && sameList(g.members, e.members) && equals(g.props, e.props);

export function runCase(lower: Lower, d: string): [string, string[]] {
  const problems: string[] = [];
  const input = readFileSync(join(d, "input.gram"), "utf8");
  const exp = readFrame(lower, join(d, "frame.gram"), problems);
  const expD = readDiags(lower, join(d, "diagnostics.gram"), problems);
  if (problems.length) return ["bad-case", problems];
  const { rows, diags } = lower(input);
  const frameOk = rows.length === exp.length && rows.every((g, i) => rowEq(g, exp[i]!));
  const gd = diags.map((x) => [x[0], x[1], x[2], x[3]] as const);
  const diagOk = JSON.stringify(gd) === JSON.stringify(expD);
  const helpOk = diags.every((x) => x[6]);
  const msg: string[] = [];
  if (!frameOk) {
    msg.push(`frame: got ${rows.length} rows, expected ${exp.length}`);
    const k = rows.findIndex((g, i) => i < exp.length && !rowEq(g, exp[i]!));
    if (k >= 0) msg.push(`  first difference at row ${k}: got ${JSON.stringify([rows[k]!.id, rows[k]!.labels, rows[k]!.members])} expected ${JSON.stringify([exp[k]!.id, exp[k]!.labels, exp[k]!.members])}`);
  }
  if (!diagOk) msg.push(`diagnostics: got ${JSON.stringify(gd)}, expected ${JSON.stringify(expD)}`);
  if (!helpOk) msg.push("diagnostic with empty help");
  return [frameOk && diagOk && helpOk ? "pass" : frameOk ? "diag-fail" : "frame-fail", msg];
}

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
