import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { init } from "../dist/index.js";

const frame = await init();
const root = resolve(import.meta.dirname, "../../..");

test("the package version is the Cargo version", () => {
  const cargo = readFileSync(resolve(import.meta.dirname, "../Cargo.toml"), "utf8");
  const v = cargo.split("\n").find((l) => l.startsWith("version = "))!.split('"')[1];
  assert.equal(JSON.parse(readFileSync(resolve(import.meta.dirname, "../package.json"), "utf8")).version, v);
});

test("a document lowers to rows and diagnostics", () => {
  const { rows, diagnostics } = frame.lower("(a:A {x: 1})-[:R]->(b)");
  assert.deepEqual(diagnostics.map((d) => d[0]), ["unresolved-reference"]);
  assert.deepEqual(rows.map((r) => [r.id, r.labels]), [[null, []], [null, ["R"]], ["a", ["A"]], ["b", []]]);
});

test("diagnostic offsets are UTF-8 bytes, not UTF-16 code units", () => {
  const { diagnostics } = frame.lower('(a {k: "é😀"})\n[x | missing]');
  const [code, , start, end, line, column] = diagnostics[0]!;
  assert.equal(code, "unresolved-member");
  assert.deepEqual([start, end], [23, 30]); // é is 2 bytes and 😀 is 4, against 1 and 2 UTF-16 units
  assert.deepEqual([line, column], [2, 6]);
});

test("a lone surrogate is refused, not replaced", () => {
  assert.throws(() => frame.lower('(a {k: "\ud800"})'), TypeError);
  assert.throws(() => frame.lower("(a)\udc00"), TypeError);
  assert.doesNotThrow(() => frame.lower('(a {k: "😀"})')); // a surrogate pair is well formed
});

test("the shared differential set lowers to well-formed frames", () => {
  const lines = readFileSync(resolve(root, "conformance/differential/documents.jsonl"), "utf8").split("\n").filter(Boolean);
  assert.equal(lines.length, 10_000);
  for (const line of lines) {
    const text: string = JSON.parse(line);
    if (text.isWellFormed && !text.isWellFormed()) continue;
    const { rows, diagnostics } = frame.lower(text);
    const size = Buffer.byteLength(text);
    assert.ok(rows.length > 0 && rows[0]!.id === null);
    for (const r of rows) assert.ok(r.members.every((m) => m >= 0 && m < rows.length));
    for (const d of diagnostics) assert.ok(d[2] >= 0 && d[2] <= d[3] && d[3] <= size && d[6] && d[4] >= 1 && d[5] >= 1);
  }
});

test("a very deep document is refused with a diagnostic, and the module stays usable", () => {
  const deep = "[|".repeat(50_000) + "(z:Leaf)" + "]".repeat(50_000);
  assert.deepEqual(frame.lower(deep).diagnostics.map((d) => d[0]), ["nesting-too-deep"]);
  assert.equal(frame.lower("(a)").rows.length, 2);
});

test("integers beyond 64 bits keep the big_integer kind, and those within keep integer", () => {
  const { rows } = frame.lower("(a {big: 9223372036854775808, hex: 0xFFFFFFFFFFFFFFFFFF, small: 5})");
  const kinds = Object.fromEntries([...(rows[1]!.props as any).entries].map(([k, v]: [string, any]) => [k, v.kind]));
  assert.deepEqual(kinds, { big: "big_integer", hex: "big_integer", small: "integer" });
});

// ADR-013: lowerWithProvenance

const bytes = (text: string, s: [number, number] | null) => new TextDecoder().decode(new TextEncoder().encode(text).slice(...s!));

test("lowerWithProvenance returns the same rows as lower, one provenance record per row", () => {
  const text = '(a:A {x: [1, "é"]})-[:R]->(b)';
  const plain = frame.lower(text);
  const { rows, provenance } = frame.lowerWithProvenance(text);
  assert.deepEqual(rows.map((r) => [r.id, r.labels, r.members]), plain.rows.map((r) => [r.id, r.labels, r.members]));
  assert.equal(provenance.rows.length, rows.length);
});

test("a row record has byte spans, spelling and arrow", () => {
  const text = '(a:A {k: "é"})-[:R]->(b)';
  const { rows, provenance } = frame.lowerWithProvenance(text);
  const rel = provenance.rows[rows.findIndex((r) => r.labels[0] === "R")]!;
  assert.equal(rel.spelling, "arrow");
  assert.deepEqual([rel.arrow!.family, rel.arrow!.direction], ["single", "forward"]);
  assert.equal(bytes(text, rel.arrow!.span), "-[:R]->"); // byte offsets: é is two bytes, so a UTF-16 slice would be off by one
  assert.notEqual(rel.arrow!.brackets, null);
  const node = provenance.rows[rows.findIndex((r) => r.id === "a")]!;
  assert.equal(bytes(text, node.idSpan), "a");
  assert.deepEqual(node.labelSeps, [":"]);
  assert.equal(provenance.rows[0]!.spelling, "frame");
});

test("property records have key and value spans and items", () => {
  const text = '(a {k: [1, "x"], m: {z: 2}})';
  const { provenance } = frame.lowerWithProvenance(text);
  const k = provenance.props.find((p) => p.key === "k")!;
  const m = provenance.props.find((p) => p.key === "m")!;
  assert.equal(bytes(text, k.keySpan), "k");
  assert.equal(bytes(text, k.valueSpan), '[1, "x"]');
  assert.deepEqual([k.valueNodeKind, k.sep], ["array", ":"]);
  assert.deepEqual(k.arrayItems.map((i) => i.nodeKind), ["integer", "string_literal"]);
  assert.deepEqual(m.mapEntries.map((e) => e.key), ["z"]);
  assert.equal(bytes(text, m.mapEntries[0]!.valueSpan), "2");
});

test("comment spans list every comment without its line ending", () => {
  const text = '/** d */\r\n(a {s: "// no"}) // yes\r\n';
  const { provenance } = frame.lowerWithProvenance(text);
  assert.deepEqual(provenance.commentSpans.map((s) => bytes(text, s)), ["/** d */", "// yes"]);
});

test("string spans cover multi-line strings", () => {
  const text = "(a {s: ```\nx\ny\n```})";
  const { provenance } = frame.lowerWithProvenance(text);
  assert.ok(bytes(text, provenance.stringSpans[0]!).startsWith("```"));
});

test("a diagnostic carries focusSpan, related and dropped", () => {
  const text = "(a {x: 1})\n(a {x: 2})";
  const d = frame.lowerWithProvenance(text).diagnostics.find((x) => x.code === "duplicate-definition")!;
  assert.deepEqual([d.severity, d.line], ["error", 2]);
  assert.ok(d.help);
  assert.equal(bytes(text, d.focusSpan), "a");
  assert.equal(d.dropped, "node");
  assert.ok(bytes(text, d.related[0]!.span).startsWith("(a"));
  assert.deepEqual([d.related[0]!.line, d.related[0]!.column], [1, 1]);
  const plain = frame.lowerWithProvenance("[x | missing]").diagnostics[0]!;
  assert.deepEqual([plain.focusSpan, plain.related, plain.dropped], [null, [], null]);
});

test("provenance is returned for a document with errors", () => {
  const { rows, diagnostics, provenance } = frame.lowerWithProvenance("(a)\n(a {broken");
  assert.ok(diagnostics.length > 0);
  assert.equal(provenance.rows.length, rows.length);
});

test("lowerWithProvenance refuses a lone surrogate too", () => {
  assert.throws(() => frame.lowerWithProvenance('(a {k: "\ud800"})'), TypeError);
  frame.lowerWithProvenance('(a {k: "😀"})');
});

test("the differential set has well-formed provenance (ADR-013 2.5)", () => {
  const lines = readFileSync(resolve(root, "conformance/differential/documents.jsonl"), "utf8").split("\n").filter(Boolean);
  const boundary = (data: Uint8Array, i: number) => i === data.length || (data[i]! & 0xc0) !== 0x80; // not a UTF-8 continuation byte
  let n = 0;
  for (const line of lines) {
    const text = JSON.parse(line) as string;
    const data = new TextEncoder().encode(text);
    const check = (s: [number, number] | null) => {
      if (s === null) return;
      assert.ok(0 <= s[0] && s[0] <= s[1] && s[1] <= data.length && boundary(data, s[0]) && boundary(data, s[1]), `span ${s} in ${JSON.stringify(text)}`);
    };
    const { rows, diagnostics, provenance } = frame.lowerWithProvenance(text);
    assert.equal(provenance.rows.length, rows.length);
    for (const r of provenance.rows) {
      [r.span, r.idSpan, r.docComment, r.recordSpan, r.arrow?.span ?? null, r.arrow?.brackets ?? null, ...r.labelSepSpans, ...r.labelSpans, ...r.mentions].forEach(check);
    }
    for (const p of provenance.props) {
      assert.ok(p.row >= 0 && p.row < rows.length);
      [p.keySpan, p.sepSpan, p.valueSpan, p.tagSpan, ...p.arrayItems.flatMap((i) => [i.span, i.tagSpan])].forEach(check);
      for (const e of p.mapEntries) [e.keySpan, e.valueSpan, e.tagSpan, ...e.arrayItems.map((i) => i.span)].forEach(check);
    }
    provenance.stringSpans.forEach(check);
    provenance.commentSpans.forEach(check);
    for (const d of diagnostics) { check(d.focusSpan); d.related.forEach((x) => check(x.span)); }
    assert.deepEqual(
      diagnostics.map((d) => [d.code, d.severity, d.start, d.end]),
      frame.lower(text).diagnostics.map((d) => [d[0], d[1], d[2], d[3]]),
    );
    n++;
  }
  assert.equal(n, 10000);
});

test("every Rust provenance field is marshalled", () => {
  // Each record carries exactly the fields of bindings/provenance-fields.json, in camelCase (ADR-013 4). The Rust
  // side of the manifest is checked by src/provenance.rs, so a field added to a Rust type fails there until the
  // manifest lists it, and fails here until this package returns it.
  const camel = (s: string) => s.replace(/_([a-z])/g, (_, c: string) => c.toUpperCase());
  const manifest = JSON.parse(readFileSync(resolve(root, "bindings/provenance-fields.json"), "utf8")) as Record<string, Record<string, string[] | null>>;
  const expected = new Map<string, string[]>();
  for (const [name, fields] of Object.entries(manifest)) {
    if (name.startsWith("_")) continue;
    expected.set(name, Object.values(fields).flatMap((b) => (b ?? []).map(camel)).sort());
  }
  const text = '(a {x: 1, k: [1, "y"], m: {z: [2]}})-[:R]->(b)\n(a {x: 2})';
  const { diagnostics, provenance } = frame.lowerWithProvenance(text);
  const props = provenance.props;
  const entries = props.flatMap((p) => p.mapEntries);
  const items = [...props.flatMap((p) => p.arrayItems), ...entries.flatMap((e) => e.arrayItems)];
  const dup = diagnostics.find((d) => d.code === "duplicate-definition")!;
  const seen: [string, object[]][] = [
    ["Provenance", [provenance]],
    ["RowProvenance", provenance.rows],
    ["Arrow", provenance.rows.flatMap((r) => (r.arrow ? [r.arrow] : []))],
    ["ItemProvenance", items],
    ["EntryProvenance", entries],
    ["PropProvenance", props],
    ["Diagnostic", diagnostics],
    ["RelatedSpan", dup.related],
  ];
  assert.deepEqual(seen.map(([n]) => n).sort(), [...expected.keys()].sort());
  for (const [name, records] of seen) {
    assert.ok(records.length > 0, `the sample document has no ${name}`);
    for (const record of records) assert.deepEqual(Object.keys(record).sort(), expected.get(name), name);
  }
});
