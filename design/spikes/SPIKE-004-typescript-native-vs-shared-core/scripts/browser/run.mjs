// usage: node browser/run.mjs   (M1 and M5 in headless Chromium for A and B)
import { createRequire } from "node:module";
import { execSync } from "node:child_process";
// Playwright is pre-installed globally in this environment; it is not a dependency of the spike.
const { chromium } = createRequire(import.meta.url)(execSync("npm root -g").toString().trim() + "/playwright");
import { serve } from "./serve.ts";

const { url, close } = await serve(8765);
const browser = await chromium.launch({ args: ["--no-sandbox"] });
const page = await browser.newPage();
page.on("console", (m) => console.log("[console]", m.text()));
page.on("pageerror", (e) => console.log("[pageerror]", e.message));
await page.goto(`${url}/browser/page.html`);
await page.waitForFunction(() => window.__result, null, { timeout: 300000 });
console.log(browser.version());
console.log(JSON.stringify(await page.evaluate(() => window.__result), null, 1));
await browser.close();
close();
