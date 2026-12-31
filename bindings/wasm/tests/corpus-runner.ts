// Runs the conformance corpus (ADR-005) against the package, in any host: file access is supplied by `io`.
// A case directory holds input.gram, frame.gram and diagnostics.gram. As in the Rust runner, the expected files are
// read by the producer under test: a frame file's elements are the rows, with the pattern `anon-0` appended so that
// members can refer to row 0; a diagnostics file lists (id {code, severity, span}) elements.
import { equals, type Value } from "@gram-data/value";
import type { Frame, Provenance, Row } from "../dist/index.js";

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

// Provenance (ADR-005 2.6, ADR-013 2.5): the binding's provenance is rendered in the corpus form and compared with
// `provenance.gram`, which the binding itself reads. A node is `[label, fields]`; spans are `[start, end]`.
type Node = [string, Record<string, unknown>];

function norm(v: any): unknown {
  if (v.kind === "range") return [Number(v.lower.value), Number(v.upper.value)];
  if (v.kind === "array") return v.items.map(norm);
  return typeof v.value === "bigint" ? Number(v.value) : v.value;
}

function readProvenance(frame: Frame, path: string, problems: string[]): Node[] {
  return readRows(frame, path, problems).slice(1).map((r) => [r.labels[0]!, Object.fromEntries([...entries(r.props)].map(([k, v]) => [k, norm(v)]))]);
}

const SEP: Record<string, string> = { ":": "single", "::": "double" };

/** Drop absent and empty fields, as the corpus form does. */
const kept = (f: Record<string, unknown>) =>
  Object.fromEntries(Object.entries(f).filter(([, v]) => v !== null && v !== undefined && !(Array.isArray(v) && v.length === 0)));

export function renderProvenance(p: Provenance): Node[] {
  const out: Node[] = [];
  const items = (row: number, key: string, entry: string | null, xs: Provenance["props"][number]["arrayItems"]) =>
    xs.forEach((i, index) => out.push(["Item", kept({ row, key, entry, index, span: i.span, node_kind: i.nodeKind, tag_span: i.tagSpan })]));
  p.rows.forEach((r, row) =>
    out.push([
      "Row",
      kept({
        row, span: r.span, spelling: r.spelling, id_span: r.idSpan,
        arrow_family: r.arrow?.family, arrow_direction: r.arrow?.direction, arrow_span: r.arrow?.span, brackets: r.arrow?.brackets,
        label_seps: r.labelSeps.map((s) => SEP[s]), label_sep_spans: r.labelSepSpans, label_spans: r.labelSpans,
        record_span: r.recordSpan, mentions: r.mentions,
        // `docComment` is returned but the corpus leaves it out until RFC-002 settles doc comments.
      }),
    ]),
  );
  for (const q of p.props) {
    out.push(["Prop", kept({ row: q.row, key: q.key, key_span: q.keySpan, sep: SEP[q.sep], sep_span: q.sepSpan, value_span: q.valueSpan, value_node_kind: q.valueNodeKind, tag_span: q.tagSpan })]);
    items(q.row, q.key, null, q.arrayItems);
    for (const e of q.mapEntries) {
      out.push(["Entry", kept({ row: q.row, key: q.key, entry: e.key, key_span: e.keySpan, value_span: e.valueSpan, value_node_kind: e.valueNodeKind, tag_span: e.tagSpan })]);
      items(q.row, q.key, e.key, e.arrayItems);
    }
  }
  if (p.stringSpans.length) out.push(["Strings", { spans: p.stringSpans }]);
  if (p.commentSpans.length) out.push(["Comments", { spans: p.commentSpans }]);
  return out;
}

/** JSON with object keys sorted: gram maps have no order, so the expected fields come back in key order. */
const canon = (v: unknown): string =>
  JSON.stringify(v, (_, x) => (x && typeof x === "object" && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => (a < b ? -1 : 1))) : x));

function checkProvenance(frame: Frame, dir: string, input: string): string[] {
  const path = `${dir}/provenance.gram`;
  try { io.read(path); } catch { return []; }  // a case without the file checks no provenance
  const unreadable: string[] = [];
  const want = readProvenance(frame, path, unreadable);
  if (unreadable.length) return unreadable;
  const got = renderProvenance(frame.lowerWithProvenance(input).provenance);
  const k = got.findIndex((g, i) => canon(g) !== canon(want[i]));
  if (k >= 0 && k < want.length) return [`provenance: first difference at node ${k}: got ${canon(got[k])}, expected ${canon(want[k])}`];
  return got.length === want.length ? [] : [`provenance: got ${got.length} nodes, expected ${want.length}`];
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
  messages.push(...checkProvenance(frame, dir, input));
  return [messages.length ? "fail" : "pass", messages];
}
