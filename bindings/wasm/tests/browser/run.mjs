// Runs the corpus in headless Chromium against the built package (ADR-011 2.5). usage: node tests/browser/run.mjs
// Playwright is not a dependency of the package: it is found globally (CI installs it) or in node_modules.
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { execSync } from "node:child_process";
import { readFileSync, readdirSync, statSync, existsSync } from "node:fs";
import { stripTypeScriptTypes } from "node:module";
import { join, extname, resolve, dirname } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const pkg = resolve(here, "../..");
const repo = resolve(pkg, "../..");
const require = createRequire(import.meta.url);
let playwrightPath = "playwright";
try { require.resolve("playwright"); } catch { playwrightPath = join(execSync("npm root -g").toString().trim(), "playwright"); }
const { chromium } = require(playwrightPath);

const MIME = { ".js": "text/javascript", ".ts": "text/javascript", ".html": "text/html", ".wasm": "application/wasm", ".json": "application/json" };

function corpus() {
  const out = {};
  const walk = (d) => {
    for (const e of readdirSync(d)) {
      const p = join(d, e);
      if (statSync(p).isDirectory()) walk(p);
      else if (e.endsWith(".gram")) out[p.slice(repo.length + 1)] = readFileSync(p, "utf8");
    }
  };
  walk(join(repo, "conformance"));
  out["tests/skips.gram"] = readFileSync(join(repo, "tests/skips.gram"), "utf8");
  return out;
}

const server = createServer((req, res) => {
  const path = decodeURIComponent((req.url ?? "/").split("?")[0]);
  if (path === "/corpus.json") { res.setHeader("content-type", "application/json"); res.end(JSON.stringify(corpus())); return; }
  const file = join(pkg, path === "/" ? "tests/browser/page.html" : path);
  if (!file.startsWith(pkg) || !existsSync(file) || statSync(file).isDirectory()) { res.statusCode = 404; res.end("not found"); return; }
  let body = readFileSync(file);
  if (extname(file) === ".ts") body = stripTypeScriptTypes(body.toString("utf8"));
  res.setHeader("content-type", MIME[extname(file)] ?? "application/octet-stream");
  res.end(body);
});
await new Promise((ok) => server.listen(0, "127.0.0.1", ok));
const url = `http://127.0.0.1:${server.address().port}`;

const browser = await chromium.launch({ args: ["--no-sandbox"] });
const page = await browser.newPage();
page.on("pageerror", (e) => console.log("[pageerror]", e.message));
await page.goto(url);
await page.waitForFunction(() => window.__result, null, { timeout: 120000 });
const result = await page.evaluate(() => window.__result);
console.log(browser.version(), JSON.stringify(result));
await browser.close();
server.close();
const failed = result.error || (result.counts.pass ?? 0) < 90 || Object.keys(result.counts).some((k) => !["pass", "skipped"].includes(k));
if (failed) { console.log(JSON.stringify(result.fails, null, 1)); process.exit(1); }
