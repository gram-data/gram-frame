// Candidate A: the frame lowered natively in TypeScript from web-tree-sitter and @gram-data/value.
// A translation of SPIKE-003's Python port (see SPIKE.md, Findings: the plan's "round 0 from the ADRs alone" was not run).
import { Parser, Language, type Node } from "web-tree-sitter";
import {
  unwrap, integer, integerFromDigits, bigInteger, decimalFromText, array, map, string, boolean, range, measurement, tagged,
  type Value, type Result,
} from "@gram-data/value";
import type { Lower, Row, Diag } from "../common.ts";

// ---------------------------------------------------------------- offsets
// web-tree-sitter reports offsets in UTF-16 code units; diagnostics are in UTF-8 bytes.
let OFF: Uint32Array = new Uint32Array(1);
function buildOffsets(s: string): Uint32Array {
  const o = new Uint32Array(s.length + 1);
  let b = 0;
  for (let i = 0; i < s.length; i++) {
    o[i] = b;
    const c = s.charCodeAt(i);
    if (c < 0x80) b += 1;
    else if (c < 0x800) b += 2;
    else if (c >= 0xd800 && c < 0xdc00) { o[i + 1] = b + 2; b += 4; i++; }
    else b += 3;
  }
  o[s.length] = b;
  return o;
}
const sb = (n: Node) => OFF[n.startIndex]!;
const eb = (n: Node) => OFF[n.endIndex]!;

// ---------------------------------------------------------------- values
const ESC: Record<string, string> = { b: "\b", f: "\f", n: "\n", r: "\r", t: "\t", "/": "/", "\\": "\\" };
function unescape(s: string, quote: string): string {
  let out = "";
  for (let i = 0; i < s.length; i++) {
    const c = s[i]!;
    if (c !== "\\" || i + 1 >= s.length) { out += c; continue; }
    const n = s[i + 1]!;
    out += n in ESC ? ESC[n] : n === quote ? n : "\\" + n;
    i++;
  }
  return out;
}
const text = (n: Node) => n.text;
const field = (n: Node, f: string) => n.childForFieldName(f);
// comment and doc_comment are both grammar extras; neither is ever a member or a value
const isExtra = (c: Node) => c.type === "comment" || c.type === "doc_comment";
const children = (n: Node) => n.namedChildren.filter((c): c is Node => c !== null);
function content(n: Node): string { const c = field(n, "content"); return c ? text(c) : ""; }
function stringOf(n: Node): string { const full = text(n); return full.startsWith("```") ? content(n) : unescape(content(n), full[0]!); }

class ValueErr extends Error {
  node: Node;
  code: string;
  constructor(node: Node, message: string, code = "invalid-value") { super(message); this.node = node; this.code = code; }
}
function check<T>(r: Result<T>, node: Node): T {
  if (!r.ok) throw new ValueErr(node, r.diagnostics.map((d) => d.message).join("; "));
  return r.value;
}
const I64_MIN = -(1n << 63n), I64_MAX = (1n << 63n) - 1n;
const intOf = (n: bigint, node: Node) => (n >= I64_MIN && n <= I64_MAX ? integer(n) : check(bigInteger(n), node));

function number(n: Node): Value {
  const k = n.type, t = text(n);
  if (k === "integer") return t === "-0" ? integer(0) : check(integerFromDigits(t), n);
  if (k === "decimal") return check(decimalFromText(t), n);
  if (k === "hexadecimal") return intOf(BigInt("0x" + t.slice(2)), n);
  if (k === "octal") return intOf(BigInt("0o" + t.slice(1)), n);
  if (k === "measurement") {
    const m = /^(.*?)([A-Za-z]+)$/s.exec(t)!;
    const mag = /^-?\d+$/.test(m[1]!) ? (m[1] === "-0" ? integer(0) : check(integerFromDigits(m[1]!), n)) : check(decimalFromText(m[1]!), n);
    return check(measurement(mag, m[2]!), n);
  }
  throw new ValueErr(n, `unexpected numeric node ${k}`);
}

type Err = [string, number, number, string];

function lowerValue(n: Node, errs: Err[]): Value {
  const k = n.type;
  if (["integer", "decimal", "hexadecimal", "octal", "measurement"].includes(k)) return number(n);
  if (k === "boolean_literal") return boolean(text(n) === "true");
  if (k === "symbol") return check(string(text(n)), n);
  if (k === "string_literal") return check(string(stringOf(n)), n);
  if (k === "tagged_string") {
    const tag = text(field(n, "tag")!);
    const rest = text(n).slice(tag.length);
    const body = rest.startsWith("```") ? content(n) : unescape(content(n), rest[0]!);
    return check(tagged(tag, body), n);
  }
  if (k === "range") {
    const lo = field(n, "lower"), hi = field(n, "upper");
    return check(range(lo ? number(lo) : undefined, hi ? number(hi) : undefined), n);
  }
  if (k === "array") return array(children(n).filter((c) => !isExtra(c)).map((c) => lowerValue(c, errs)));
  if (k === "map") return lowerEntries(children(n).filter((c) => c.type === "map_entry"), errs);
  throw new ValueErr(n, `unexpected value node ${k}`);
}

function keyOf(n: Node): string {
  if (n.type === "symbol") return text(n);
  if (n.type === "quoted_name") return unescape(content(n), "`");
  return unescape(content(n), '"');
}
const dupHelp = (key: string) => `Remove or rename the repeated key \`${key}\`.`;
const valueHelp = (key: string, ex: ValueErr) => `Change the value of \`${key}\`: ${ex.message}`;

function lowerEntries(entries: Node[], errs: Err[]): Value {
  const seen = new Map<string, Value>();
  for (const e of entries) {
    const key = keyOf(field(e, "key")!);
    if (seen.has(key)) { errs.push(["duplicate-key", sb(e), eb(e), dupHelp(key)]); continue; }
    try { seen.set(key, lowerValue(field(e, "value")!, errs)); }
    catch (ex) { if (!(ex instanceof ValueErr)) throw ex; errs.push([ex.code, sb(ex.node), eb(ex.node), valueHelp(key, ex)]); }
  }
  return unwrap(map(seen));
}

type Pair = [string, Node, Node];
function lowerProps(pairs: Pair[], errs: Err[]): Map<string, Value> | null {
  const entries = new Map<string, Value>();
  const before = errs.length;
  for (const [key, vnode, enode] of pairs) {
    if (entries.has(key)) { errs.push(["duplicate-key", sb(enode), eb(enode), dupHelp(key)]); continue; }
    try { entries.set(key, lowerValue(vnode, errs)); }
    catch (ex) { if (!(ex instanceof ValueErr)) throw ex; errs.push([ex.code, sb(ex.node), eb(ex.node), valueHelp(key, ex)]); }
  }
  return errs.length > before ? null : entries;
}
const asMap = (e: Map<string, Value>) => unwrap(map(e));
const pairsOf = (recChildren: Node[]): Pair[] => recChildren.map((e) => [keyOf(field(e, "key")!), field(e, "value")!, e]);

// ---------------------------------------------------------------- model
const RANK: Record<string, number> = { path: 0, arrow: 1 };
const ARROWS = ["right_arrow", "left_arrow", "bidirectional_arrow", "undirected_arrow"];

class Item {
  members: (Item | Ref | null)[] = [];
  dropped = false;
  standsFor: Item | null = null;
  kind: string; id: string | null; labels: string[]; props: Map<string, Value> | null;
  start: number; end: number; weak: boolean; parent: Item | null; arrowKind: string;
  constructor(kind: string, id: string | null, labels: string[], props: Map<string, Value> | null, start: number, end: number,
    weak = false, parent: Item | null = null, arrowKind = "") {
    this.kind = kind; this.id = id; this.labels = labels; this.props = props; this.start = start; this.end = end;
    this.weak = weak; this.parent = parent; this.arrowKind = arrowKind;
  }
}
class Ref {
  resolved: Item | null = null;
  id: string; start: number; end: number; member: boolean; owners: Item[];
  constructor(id: string, start: number, end: number, member: boolean, owners: Item[] = []) {
    this.id = id; this.start = start; this.end = end; this.member = member; this.owners = owners;
  }
}

function identifier(n: Node): string | null {
  const f = field(n, "identifier");
  if (!f) return null;
  return f.type === "quoted_name" ? unescape(content(f), "`") : text(f);
}
function labelsOf(n: Node): string[] {
  const l = field(n, "labels");
  return l ? children(l).map((c) => (c.type === "symbol" ? text(c) : unescape(content(c), "`"))) : [];
}

type Diagx = [string, string, number, number, string];

class Lowerer {
  diags: Diagx[] = [];
  items: Item[] = [];
  weaks: Item[] = [];
  ids = new Map<string, Item>();
  invalid = new Set<string>();
  refs: Ref[] = [];
  header = new Map<string, Value>();
  implicit = new Map<string, Item>();
  restating: [Item, Item][] = [];
  implicitOrder: Item[] = [];

  diag(code: string, sev: string, a: number, b: number, help: string) { this.diags.push([code, sev, a, b, help]); }
  recordErrors(errs: Err[]) { for (const [c, a, b, h] of errs) this.diag(c, "error", a, b, h); }
  dupDef(a: number, b: number, id: string) {
    this.diag("duplicate-definition", "error", a, b, `\`${id}\` is already defined; remove this definition or give it another identifier.`);
  }

  discard(n: Node | null, report = true) {
    if (!n) return;
    const k = n.type;
    if (k === "node_pattern" || k === "subject_pattern" || ARROWS.includes(k)) {
      const ident = identifier(n);
      if (ident !== null && (labelsOf(n).length || field(n, "record") || children(n).some((c) => c.type === "subject_pattern_elements"))) this.invalid.add(ident);
    }
    if (k === "identified_annotation" && identifier(n) !== null) this.invalid.add(identifier(n)!);
    if (k === "record") {
      if (!report) return;
      const errs: Err[] = [];
      lowerProps(pairsOf(children(n).filter((c) => c.type === "record_property")), errs);
      this.recordErrors(errs);
      return;
    }
    if (k === "property_annotation") {
      if (!report) return;
      const errs: Err[] = [];
      lowerProps([[text(field(n, "key")!), field(n, "value")!, n]], errs);
      this.recordErrors(errs);
      return;
    }
    for (const c of children(n)) this.discard(c, report);
  }

  register(item: Item, a: number, b: number): boolean {
    if (item.id !== null && this.ids.has(item.id)) { this.dupDef(a, b, item.id); item.dropped = true; return false; }
    if (item.id !== null && this.invalid.has(item.id)) { item.dropped = true; return false; }
    if (item.id !== null) this.ids.set(item.id, item);
    this.items.push(item);
    return true;
  }

  propsOf(n: Node): Map<string, Value> | null {
    const rec = field(n, "record");
    if (!rec) return new Map();
    const errs: Err[] = [];
    const entries = lowerProps(pairsOf(children(rec).filter((c) => c.type === "record_property")), errs);
    this.recordErrors(errs);
    return entries;
  }

  element(n: Node, owner: Item | null): Item | Ref | null {
    const k = n.type;
    if (n.hasError) { this.discard(n, false); return null; }
    if (k === "node_pattern") return this.subject(n, "node", owner, null);
    if (k === "subject_pattern") return this.subject(n, "bracket", owner, children(n).find((c) => c.type === "subject_pattern_elements") ?? null);
    if (k === "relationship_pattern") return this.chain(n, owner);
    if (k === "annotated_pattern") return this.annotated(n, owner);
    return null;
  }

  subject(n: Node, kind: string, owner: Item | null, elements: Node | null): Item | Ref | null {
    const ident = identifier(n), labels = labelsOf(n);
    const hasRecord = field(n, "record") !== null;
    const bare = ident !== null && !labels.length && !hasRecord && elements === null;
    if (bare && owner !== null) {
      const ref = new Ref(ident!, sb(n), eb(n), false, [owner]);
      this.refs.push(ref);
      return ref;
    }
    const item = new Item(kind, ident, labels, null, sb(n), eb(n), bare, owner);
    if (bare) { item.props = new Map(); this.weaks.push(item); return item; }
    item.props = this.propsOf(n);
    if (item.props === null) {
      item.dropped = true;
      if (ident !== null && this.ids.has(ident)) this.dupDef(sb(n), eb(n), ident);
      else if (ident !== null) this.invalid.add(ident);
      this.discard(elements);
      return null;
    }
    if (!this.register(item, sb(n), eb(n))) { this.discard(elements); return null; }
    if (elements) {
      for (const c of children(elements)) {
        if (isExtra(c)) continue;
        if (c.type === "pattern_reference") {
          const r = new Ref(identifier(c)!, sb(c), eb(c), true, [item]);
          this.refs.push(r);
          item.members.push(r);
        } else item.members.push(this.element(c, item));
      }
    }
    return item;
  }

  chain(n: Node, owner: Item | null): Item | null {
    const hops: Node[] = [];
    let cur = n;
    while (cur.type === "relationship_pattern") { hops.push(cur); cur = field(cur, "right")!; }
    const nodes = [...hops.map((h) => field(h, "left")!), cur];
    let path: Item | null = null;
    if (hops.length > 1) { path = new Item("path", null, [], new Map(), sb(n), eb(n), false, owner); this.items.push(path); }
    const rels: Item[] = [], alive: boolean[] = [];
    const ends = new Map<number, Item | Ref | null>();
    const endpoint = (i: number) => {
      if (!ends.has(i)) ends.set(i, this.element(nodes[i]!, rels.length ? rels[Math.min(i, rels.length - 1)]! : owner));
    };
    hops.forEach((h, i) => {
      const kn = field(h, "kind")!;
      const ident = identifier(kn), labels = labelsOf(kn);
      const hasRecord = field(kn, "record") !== null;
      const bare = ident !== null && !labels.length && !hasRecord;
      const item = new Item("arrow", ident, labels, null, sb(nodes[i]!), eb(nodes[i + 1]!), bare, owner, kn.type);
      let ok = true;
      if (bare) { item.props = new Map(); this.weaks.push(item); }
      else {
        item.props = this.propsOf(kn);
        if (item.props === null) { item.dropped = true; ok = false; if (ident !== null) this.invalid.add(ident); }
        else if (!this.register(item, item.start, item.end)) ok = false;
      }
      rels.push(item);
      alive.push(ok);
    });
    nodes.forEach((nd, i) => {
      const adj = [i - 1, i].filter((j) => j >= 0 && j < hops.length).map((j) => alive[j]!);
      const isRef = nd.type === "node_pattern" && identifier(nd) !== null && !labelsOf(nd).length && !field(nd, "record") && !nd.hasError;
      if ((isRef && adj.some(Boolean)) || (!isRef && adj.every(Boolean))) endpoint(i);
    });
    nodes.forEach((nd, i) => { if (!ends.has(i)) this.discard(nd); });
    rels.forEach((item, i) => {
      if (!alive[i]) return;
      const l = ends.get(i) ?? null, r = ends.get(i + 1) ?? null;
      for (const m of [l, r]) if (m instanceof Ref) m.owners.push(item);
      item.members = item.arrowKind === "left_arrow" ? [r, l] : [l, r];
    });
    for (const m of ends.values()) if (m instanceof Ref) m.owners = m.owners.filter((o) => rels.includes(o));
    if (path) {
      path.members = rels.filter((_, i) => alive[i]);
      if (!alive.every(Boolean)) path.members.push(null);
      return path;
    }
    return alive[0] ? rels[0]! : null;
  }

  annotated(n: Node, owner: Item | null): Item | null {
    const ann = field(n, "annotations")!;
    let ident: string | null = null, labels: string[] = [];
    const pairs: Pair[] = [];
    for (const a of children(ann)) {
      if (a.type === "identified_annotation") { ident = identifier(a); labels = labelsOf(a); }
      else if (a.type === "property_annotation") pairs.push([text(field(a, "key")!), field(a, "value")!, a]);
    }
    const errs: Err[] = [];
    const entries = lowerProps(pairs, errs);
    this.recordErrors(errs);
    const item = new Item("annotation", ident, labels, entries, sb(n), eb(n), false, owner);
    if (entries === null) {
      item.dropped = true;
      if (ident !== null && this.ids.has(ident)) this.dupDef(sb(n), eb(n), ident);
      else if (ident !== null) this.invalid.add(ident);
      this.discard(field(n, "elements"));
      return null;
    }
    if (!this.register(item, sb(n), eb(n))) { this.discard(field(n, "elements")); return null; }
    item.members = [this.element(field(n, "elements")!, item)];
    return item;
  }

  collect(root: Node) {
    const rec = field(root, "root");
    if (rec && !rec.hasError) {
      const errs: Err[] = [];
      const entries = new Map<string, Value>();
      for (const [key, vnode, enode] of pairsOf(children(rec).filter((c) => c.type === "record_property"))) {
        if (entries.has(key)) { errs.push(["duplicate-key", sb(enode), eb(enode), dupHelp(key)]); continue; }
        const n0 = errs.length;
        try {
          const v = lowerValue(vnode, errs);
          if (errs.length === n0) entries.set(key, v);
        } catch (ex) { if (!(ex instanceof ValueErr)) throw ex; errs.push([ex.code, sb(ex.node), eb(ex.node), valueHelp(key, ex)]); }
      }
      this.recordErrors(errs);
      this.header = entries;
    }
    for (const c of children(root)) {
      if (rec && c.id === rec.id) continue;
      if (["node_pattern", "subject_pattern", "relationship_pattern", "annotated_pattern"].includes(c.type)) this.element(c, null);
    }
    this.syntaxErrors(root);
  }

  syntaxErrors(n: Node) {
    if (n.type === "ERROR") { this.diag("syntax-error", "error", sb(n), eb(n), "Fix or remove the text the parser could not read."); return; }
    if (n.isMissing) this.diag("missing-token", "error", sb(n), eb(n), `Add the missing \`${n.type}\`.`);
    for (const c of n.children) if (c) this.syntaxErrors(c);
  }

  settle() {
    for (const w of this.weaks) {
      const existing = this.ids.get(w.id!);
      if (existing === undefined && !this.invalid.has(w.id!)) { this.ids.set(w.id!, w); this.items.push(w); continue; }
      if (w.kind === "arrow" && existing !== undefined) this.restating.push([w, existing]);
      else w.dropped = true;
    }
  }

  target(m: Item | Ref | null): Item | null {
    let t: Item | null = m instanceof Ref ? m.resolved : m;
    while (t && t.standsFor) t = t.standsFor;
    return t;
  }
  drop(it: Item) { it.dropped = true; if (it.id !== null) this.invalid.add(it.id); }

  collectionCascade() {
    let changed = true;
    while (changed) {
      changed = false;
      for (const it of this.items) {
        if (!it.dropped && it.members.some((m) => m === null || (m instanceof Item && m.dropped))) { this.drop(it); changed = true; }
      }
    }
  }

  resolveRefs() {
    for (const r of this.refs) {
      if (this.invalid.has(r.id)) r.resolved = null;
      else if (this.ids.has(r.id)) r.resolved = this.ids.get(r.id)!;
      else if (!r.member) {
        if (!this.implicit.has(r.id)) this.implicit.set(r.id, new Item("implicit", r.id, [], new Map(), r.start, r.end));
        r.resolved = this.implicit.get(r.id)!;
      }
    }
    for (const r of this.refs) {
      if (r.member && !this.invalid.has(r.id) && !this.ids.has(r.id)) {
        r.resolved = this.implicit.get(r.id) ?? null;
        if (!r.resolved) this.diag("unresolved-member", "error", r.start, r.end, `Define \`${r.id}\` or remove it from the list of members.`);
      }
    }
  }

  resolveRound(): boolean {
    let changed = false;
    for (const it of this.items) {
      if (it.dropped) continue;
      for (const m of it.members) {
        const t = this.target(m);
        if (t === null || t.dropped) { this.drop(it); changed = true; break; }
      }
    }
    return changed;
  }

  resolve() {
    this.collectionCascade();
    this.resolveRefs();
    for (const [w, orig] of this.restating) {
      if ((w.parent && w.parent.dropped) || orig.dropped) { w.dropped = true; continue; }
      const a = w.members.map((m) => this.target(m)), b = orig.members.map((m) => this.target(m));
      if (a.some((x) => x === null)) w.dropped = true;
      else if (!orig.members.length || a.length !== b.length || a.some((x, i) => x !== b[i])) {
        w.dropped = true;
        this.diag("endpoint-conflict", "error", w.start, w.end, `\`${w.id}\` is already written with other endpoints; make the endpoints agree or rename it.`);
      } else w.standsFor = orig;
    }
    while (this.resolveRound());
    for (const r of this.refs) {
      if (!r.member && r.resolved && r.resolved.kind === "implicit" && !this.implicitOrder.includes(r.resolved)) {
        this.implicitOrder.push(r.resolved);
        this.diag("unresolved-reference", "warning", r.start, r.end, `Define \`${r.id}\` with a labeled or property node, or ignore this warning.`);
      }
    }
  }

  cycles() {
    for (;;) {
      const state = new Map<Item, number>();
      const stack: Item[] = [];
      let found: Item[] | null = null;
      const visit = (i: Item): boolean => {
        state.set(i, 1);
        stack.push(i);
        for (const m of i.members) {
          const t = this.target(m);
          if (t === null || t.dropped || !t.members.length) continue;
          if (state.get(t) === 1) { found = stack.slice(stack.indexOf(t)); return true; }
          if (!state.has(t) && visit(t)) return true;
        }
        stack.pop();
        state.set(i, 2);
        return false;
      };
      for (const i of this.items) if (!i.dropped && i.members.length && !state.has(i) && visit(i)) break;
      if (!found) return;
      const cyc: Item[] = found;
      const worst = cyc.reduce((a, b) => (b.start > a.start ? b : a));
      this.diag("containment-cycle", "error", worst.start, worst.end, "Remove one of the members so that no element contains itself.");
      for (const i of cyc) this.drop(i);
      while (this.resolveRound());
    }
  }

  emit(): Row[] {
    const defined = this.items.filter((i) => !i.dropped).sort((a, b) => a.start - b.start || (RANK[a.kind] ?? 2) - (RANK[b.kind] ?? 2));
    const order = [...defined, ...this.implicitOrder];
    const row = new Map(order.map((i, n) => [i, n + 1]));
    const rows: Row[] = [{ id: null, labels: [], props: asMap(this.header), members: [] }];
    for (const i of order) rows.push({ id: i.id, labels: [...i.labels], props: asMap(i.props ?? new Map()), members: i.members.map((m) => row.get(this.target(m)!)!) });
    return rows;
  }
}

function lineCol(src: Uint8Array, off: number): [number, number] {
  const bom = src[0] === 0xef && src[1] === 0xbb && src[2] === 0xbf ? 3 : 0;
  off = Math.min(off, src.length);
  let ls = off;
  while (ls > 0 && src[ls - 1] !== 0x0a) ls--;
  let line = 1;
  for (let i = 0; i < ls; i++) if (src[i] === 0x0a) line++;
  return [line, off - (line > 1 ? ls : bom) + 1];
}

export function create(parser: Parser): Lower {
  const enc = new TextEncoder();
  return (src) => {
    OFF = buildOffsets(src);
    const raw = enc.encode(src);
    const tree = parser.parse(src)!;
    const lw = new Lowerer();
    lw.collect(tree.rootNode);
    lw.settle();
    lw.resolve();
    lw.cycles();
    const rows = lw.emit();
    const diags: Diag[] = lw.diags
      .sort((a, b) => a[2] - b[2] || (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))
      .map(([c, s, a, b, h]) => [c, s, a, b, ...lineCol(raw, a), h] as Diag);
    tree.delete();
    return { rows, diags };
  };
}

export async function load(): Promise<{ lower: Lower }> {
  const { readFileSync } = await import("node:fs");
  const { createRequire } = await import("node:module");
  const require = createRequire(import.meta.url);
  await Parser.init();
  const parser = new Parser();
  parser.setLanguage(await Language.load(readFileSync(require.resolve("@gram-data/tree-sitter-gram/tree-sitter-gram.wasm"))));
  return { lower: create(parser) };
}

/** In a browser: `base` is a URL prefix serving `tree-sitter.wasm` (the runtime) and `tree-sitter-gram.wasm` (the grammar). */
export async function loadWeb(base: string): Promise<{ lower: Lower }> {
  await Parser.init({ locateFile: (f: string) => `${base}/${f}` });
  const parser = new Parser();
  parser.setLanguage(await Language.load(`${base}/tree-sitter-gram.wasm`));
  return { lower: create(parser) };
}
