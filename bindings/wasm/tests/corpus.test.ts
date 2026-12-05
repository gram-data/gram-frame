import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, resolve } from "node:path";
import { init } from "../dist/index.js";
import { io, runCase, skips } from "./corpus-runner.ts";

const root = resolve(import.meta.dirname, "../../..");
io.read = (p) => readFileSync(p, "utf8");

function caseDirs(dir: string, out: string[] = []): string[] {
  for (const e of readdirSync(dir)) {
    const p = join(dir, e);
    if (statSync(p).isDirectory()) caseDirs(p, out);
    else if (e === "input.gram") out.push(dir);
  }
  return out.sort();
}

const frame = await init();
const skipped = skips(frame, join(root, "tests/skips.gram"));
const dirs = caseDirs(join(root, "conformance"));

test("the corpus is found", () => assert.ok(dirs.length > 90));

for (const dir of dirs) {
  const name = dir.split("/").pop()!;
  test(`corpus: ${name}`, (t) => {
    const [status, messages] = runCase(frame, dir);
    if (skipped.has(name)) {
      // ADR-005 2.5: a skipped case must still fail, so a fix is noticed.
      assert.notEqual(status, "pass", `${name} is listed in tests/skips.gram but passes: remove the skip`);
      return t.skip(skipped.get(name));
    }
    assert.equal(status, "pass", messages.join("\n"));
  });
}
