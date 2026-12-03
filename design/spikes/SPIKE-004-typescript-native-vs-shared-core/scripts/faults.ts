// M6: seeded faults, one process each. usage: node faults.ts   (parent) / node faults.ts child KIND CASE
import { spawnSync } from "node:child_process";
const CASES: Record<string, string> = {
  "malformed input": "(a:N)\n)\n(b",
  "lone surrogate in string": '(a {x: "\ud800"})',
  "nesting depth 200": "[ | ".repeat(200) + "()" + "]".repeat(200),
  "nesting depth 2000": "[ | ".repeat(2000) + "()" + "]".repeat(2000),
  "nesting depth 50000": "[ | ".repeat(50000) + "()" + "]".repeat(50000),
  "64 MB document": "(a)\n".repeat(16 * 1024 * 1024),
};
if (process.argv[2] === "child") {
  const [kind, name] = [process.argv[3]!, process.argv[4]!];
  const mod = kind === "core" ? await import("./producers/wasm.ts") : await import("./producers/port.ts");
  const { lower } = await mod.load();
  const r = lower(CASES[name]!);
  console.log(`ok rows=${r.rows.length} diags=${r.diags.length}`);
} else {
  for (const name of Object.keys(CASES)) {
    console.log(`== ${name}`);
    for (const kind of ["core", "native"]) {
      const r = spawnSync("node", ["--no-warnings", "faults.ts", "child", kind, name], { encoding: "utf8", timeout: 120000, maxBuffer: 1 << 26 });
      const tail = ((r.stdout.trim() || r.stderr.trim()).split("\n").filter((l) => /rror|ok |RangeError|Aborted|unreachable|memory/.test(l)).pop() ?? "").slice(0, 160);
      console.log(`  ${kind.padEnd(6)} exit=${String(r.status ?? r.signal).padEnd(8)} ${tail}`);
    }
  }
}
