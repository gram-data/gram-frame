// M7: documents through both TypeScript candidates; the shared core (WASM) is the oracle.
// usage: node differential.ts docs.jsonl [docs2.jsonl ...]
import { readFileSync } from "node:fs";
import { equals } from "@gram-data/value";
import * as wasm from "./producers/wasm.ts";
import * as port from "./producers/port.ts";
import type { Lowered } from "./common.ts";

const [{ lower: core }, { lower: native }] = [await wasm.load(), await port.load()];
const same = (a: Lowered, b: Lowered) =>
  a.rows.length === b.rows.length &&
  a.rows.every((r, i) => { const o = b.rows[i]!; return r.id === o.id && r.labels.join() === o.labels.join() && r.members.join() === o.members.join() && equals(r.props, o.props); }) &&
  JSON.stringify(a.diags.map((d) => d.slice(0, 4))) === JSON.stringify(b.diags.map((d) => d.slice(0, 4)));

let total = 0, valid = 0, validBad = 0, errBad = 0, crashes = 0;
const shown: string[] = [];
for (const f of process.argv.slice(2)) {
  for (const line of readFileSync(f, "utf8").split("\n").filter(Boolean)) {
    const doc: string = JSON.parse(line);
    total++;
    const a = core(doc);
    const isValid = !a.diags.some((d) => d[1] === "error");
    if (isValid) valid++;
    let b: Lowered | null = null;
    try { b = native(doc); } catch (e) { crashes++; if (shown.length < 3) shown.push(`crash ${e}\n${doc}`); }
    // a crash is a difference, counted in the group the reference puts the document in
    if (b === null || !same(a, b)) {
      if (isValid) validBad++; else errBad++;
      if (isValid && shown.length < 5) shown.push(`VALID DIFF\n${doc}`);
    }
  }
}
console.log(`${total} documents, ${valid} valid (no error): ${validBad} differ; ${total - valid} with errors: ${errBad} differ (${((100 * errBad) / (total - valid)).toFixed(1)}%); ${crashes} crashes`);
for (const s of shown) console.log("---\n" + s);
