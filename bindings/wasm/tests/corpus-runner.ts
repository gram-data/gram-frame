// Runs the conformance corpus (ADR-005) against the package, in any host: file access is supplied by `io`.
// A case directory holds input.gram, frame.gram and diagnostics.gram. As in the Rust runner, the expected files are
// read by the producer under test: a frame file's elements are the rows, with the pattern `anon-0` appended so that
// members can refer to row 0; a diagnostics file lists (id {code, severity, span}) elements.
import { equals, type Value } from "@gram-data/value";
import type { Frame, Row } from "../dist/index.js";

export const io = { read: (_path: string): string => { throw new Error("io.read not set"); } };

export const entries = (v: Value): Map<string, any> => (v as any).entries;

function readRows(frame: Frame, path: string, problems: string[], frameRef = false): Row[] {
  const src = io.read(path);
  const { rows, diagnostics } = frame.lower(frameRef ? src + "\n(anon-0)\n" : src);
  for (const d of diagnostics) problems.push(`${path}: ${d[0]} at ${d[2]}..${d[3]}`);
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

const readFrame = (frame: Frame, path: string, problems: string[]): Row[] =>
  readRows(frame, path, problems, true).map((r, i) => {
    if (r.id === `anon-${i}`) return { ...r, id: null };
    if (r.id?.startsWith("anon-")) problems.push(`${path}: row ${i} is named ${r.id}, expected anon-${i}`);
    return r;
  });

const readDiagnostics = (frame: Frame, path: string, problems: string[]) =>
  readRows(frame, path, problems).slice(1).map((r) => {
    const p = entries(r.props);
    return [p.get("code").value, p.get("severity").value, Number(p.get("span").lower.value), Number(p.get("span").upper.value)];
  });

export function skips(frame: Frame, path: string): Map<string, string> {
  const out = new Map<string, string>();
  for (const r of readRows(frame, path, []).slice(1)) {
    const p = entries(r.props);
    out.set(p.get("case").value, p.get("reason").value);
  }
  return out;
}

const same = (a: unknown[], b: unknown[]) => a.length === b.length && a.every((x, i) => x === b[i]);
const sameRow = (g: Row, e: Row) => g.id === e.id && same(g.labels, e.labels) && same(g.members, e.members) && equals(g.props, e.props);

/** `["pass" | "fail" | "bad-case", messages]` */
export function runCase(frame: Frame, dir: string): [string, string[]] {
  const problems: string[] = [];
  const input = io.read(`${dir}/input.gram`);
  const want = readFrame(frame, `${dir}/frame.gram`, problems);
  const wantDiags = readDiagnostics(frame, `${dir}/diagnostics.gram`, problems);
  if (problems.length) return ["bad-case", problems];
  const { rows, diagnostics } = frame.lower(input);
  const messages: string[] = [];
  if (rows.length !== want.length || !rows.every((g, i) => sameRow(g, want[i]!))) {
    messages.push(`frame: got ${rows.length} rows, expected ${want.length}`);
    const k = rows.findIndex((g, i) => i < want.length && !sameRow(g, want[i]!));
    if (k >= 0) messages.push(`  first difference at row ${k}: got ${JSON.stringify([rows[k]!.id, rows[k]!.labels, rows[k]!.members])} expected ${JSON.stringify([want[k]!.id, want[k]!.labels, want[k]!.members])}`);
  }
  const got = diagnostics.map((d) => [d[0], d[1], d[2], d[3]]);
  if (JSON.stringify(got) !== JSON.stringify(wantDiags)) messages.push(`diagnostics: got ${JSON.stringify(got)}, expected ${JSON.stringify(wantDiags)}`);
  if (!diagnostics.every((d) => d[6])) messages.push("a diagnostic has no help");
  return [messages.length ? "fail" : "pass", messages];
}
