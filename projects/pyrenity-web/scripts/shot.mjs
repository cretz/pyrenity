// Drives the real page in headless Chromium and takes screenshots, for checking the
// browser build without a person at the keyboard.
//
// node scripts/shot.mjs SCRIPT OUT_DIR [--size WxH] [--dpr N] [--touch] [--swiftshader]
//
// SCRIPT lines run in real time:
//   wait SECONDS     let time pass
//   shot NAME.png    screenshot the page
//   click X Y        real click (or tap with --touch) at page pixels
//   eval JS          evaluate in the page
//   anything else    a pyrenity command, such as `build teepee pine warm 600`
// Run `pnpm wasm` first so pkg/ is current.
import { mkdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { createServer } from "vite";

const args = process.argv.slice(2);
const flag = (name) => args.includes(name);
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const valued = ["--size", "--dpr"];
const [scriptPath, outDir] = args.filter((a, i) => !a.startsWith("--") && !valued.includes(args[i - 1]));
if (!scriptPath || !outDir) {
  console.error("usage: node scripts/shot.mjs SCRIPT OUT_DIR [--size WxH] [--dpr N] [--touch] [--swiftshader]");
  process.exit(2);
}
const [width, height] = opt("--size", "1280x720").split("x").map(Number);
mkdirSync(outDir, { recursive: true });

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const server = await createServer({ root, logLevel: "warn", server: { port: 5182, strictPort: false } });
await server.listen();
const url = server.resolvedUrls.local[0];

const browserArgs = ["--enable-unsafe-webgpu"];
if (flag("--swiftshader")) browserArgs.push("--use-webgpu-adapter=swiftshader");
// Full Chromium in new headless mode can reach the real GPU; the headless shell cannot.
const browser = await chromium.launch({ channel: "chromium", args: browserArgs });
const page = await browser.newPage({
  viewport: { width, height },
  deviceScaleFactor: Number(opt("--dpr", "1")),
  hasTouch: flag("--touch"),
  isMobile: flag("--touch"),
});
page.on("console", (m) => console.log(`[page] ${m.text()}`));
page.on("pageerror", (e) => console.log(`[page error] ${e.message}`));
await page.goto(url);
await page.waitForFunction(() => window.pyrenity !== undefined, null, { timeout: 60000 });

let failed = false;
for (const raw of readFileSync(scriptPath, "utf8").split(/\r?\n/)) {
  const line = raw.split("#")[0].trim();
  if (!line) continue;
  const [cmd, ...rest] = line.split(/\s+/);
  if (cmd === "wait") {
    await page.waitForTimeout(Number(rest[0] ?? 1) * 1000);
  } else if (cmd === "shot") {
    const file = join(outDir, rest[0] ?? "shot.png");
    await page.screenshot({ path: file });
    console.log(`shot ${file}`);
  } else if (cmd === "click") {
    const [x, y] = rest.map(Number);
    if (flag("--touch")) await page.touchscreen.tap(x, y);
    else await page.mouse.click(x, y);
  } else if (cmd === "eval") {
    console.log(await page.evaluate(rest.join(" ")));
  } else {
    const out = await page.evaluate((l) => window.pyrenity.cmd(l), line);
    if (out) console.log(out);
    if (out.startsWith("error")) failed = true;
  }
}
await browser.close();
await server.close();
process.exit(failed ? 1 : 0);
