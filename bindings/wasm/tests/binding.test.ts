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
