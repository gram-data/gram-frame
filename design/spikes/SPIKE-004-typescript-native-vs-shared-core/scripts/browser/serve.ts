// A static file server for the browser runs. Serves this spike's scripts, node_modules and the repository's conformance corpus;
// strips TypeScript types from .ts files on the fly (node:module stripTypeScriptTypes), so the same source runs in Chromium.
import { createServer } from "node:http";
import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { join, extname, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const corpusDir = resolve(root, "../../../../conformance");
const TYPES: Record<string, string> = { ".js": "text/javascript", ".ts": "text/javascript", ".mjs": "text/javascript", ".html": "text/html", ".wasm": "application/wasm", ".json": "application/json" };

function corpus(): Record<string, string> {
  const out: Record<string, string> = {};
  const walk = (d: string) => {
    for (const e of readdirSync(d)) {
      const p = join(d, e);
      if (statSync(p).isDirectory()) walk(p);
      else if (e.endsWith(".gram")) out[p.slice(corpusDir.length - "conformance".length)] = readFileSync(p, "utf8");
    }
  };
  walk(corpusDir);
  const skips = join(corpusDir, "../tests/skips.gram");
  if (existsSync(skips)) out["tests/skips.gram"] = readFileSync(skips, "utf8");
  return out;
}

export function serve(port: number) {
  const server = createServer((req, res) => {
    const path = decodeURIComponent((req.url ?? "/").split("?")[0]!);
    if (path === "/corpus.json") { res.setHeader("content-type", "application/json"); res.end(JSON.stringify(corpus())); return; }
    const alias: Record<string, string> = {
      "/vendor/tree-sitter-gram.wasm": join(root, "node_modules/@gram-data/tree-sitter-gram/tree-sitter-gram.wasm"),
      "/vendor/tree-sitter.wasm": join(root, "node_modules/web-tree-sitter/tree-sitter.wasm"),
      "/vendor/gram_frame_wasm.wasm": join(root, "wasm-core/target/wasm32-wasip1/release/gram_frame_wasm.wasm"),
    };
    const file = alias[path] ?? join(root, path);
    if (!file.startsWith(root) || !existsSync(file) || statSync(file).isDirectory()) { res.statusCode = 404; res.end("not found"); return; }
    let body: Buffer | string = readFileSync(file);
    const ext = extname(file);
    if (ext === ".ts") body = stripTypeScriptTypes(body.toString("utf8"));
    res.setHeader("content-type", TYPES[ext] ?? "application/octet-stream");
    res.end(body);
  });
  return new Promise<{ close: () => void; url: string }>((ok) => server.listen(port, "127.0.0.1", () => ok({ close: () => server.close(), url: `http://127.0.0.1:${port}` })));
}
