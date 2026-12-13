// Checks a shared fire end to end in real browsers: one page shares its fire, another
// joins by the link (through the public relays, as people would), both tend it, and
// they must stay in step. Takes screenshots of both.
//
// node scripts/share-check.mjs OUT_DIR
// Run `pnpm wasm` first so pkg/ is current. Needs the internet (the relays).
import { mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright";
import { createServer } from "vite";

const outDir = process.argv[2];
if (!outDir) {
  console.error("usage: node scripts/share-check.mjs OUT_DIR");
  process.exit(2);
}
mkdirSync(outDir, { recursive: true });
const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const server = await createServer({ root, logLevel: "warn", server: { port: 5183, strictPort: false } });
await server.listen();
const url = server.resolvedUrls.local[0];
const browser = await chromium.launch({ channel: "chromium", args: ["--enable-unsafe-webgpu"] });

async function open(name, hash = "") {
  // Separate contexts: two people, each with their own saved fire.
  const ctx = await browser.newContext({ viewport: { width: 960, height: 540 } });
  const page = await ctx.newPage();
  page.on("pageerror", (e) => console.log(`[${name} error] ${e.message}`));
  page.on("console", (m) => {
    if (m.type() === "error") console.log(`[${name}] ${m.text()}`);
  });
  await page.goto(url + hash);
  await page.waitForFunction(() => window.pyrenity !== undefined, null, { timeout: 60000 });
  return page;
}
const status = (p) => p.evaluate(() => window.pyrenity.share.status());
const cmd = (p, line) => p.evaluate((l) => window.pyrenity.cmd(l), line);
const fail = async (why) => {
  console.log(`FAIL: ${why}`);
  await browser.close();
  await server.close();
  process.exit(1);
};

const host = await open("host");
const { code, link } = await host.evaluate(() => window.pyrenity.share.start());
console.log(`host shares ${code} (${link})`);

const guest = await open("guest", `#join=${code}`);
// The guest is asked first, and joins only on saying yes.
if (!(await guest.isVisible("#share-invite"))) await fail("no invite shown");
await guest.click("#share-invite-yes");
const t0 = Date.now();
await guest.waitForFunction(() => window.pyrenity.share.status().joined, null, { timeout: 60000 });
console.log(`guest joined in ${((Date.now() - t0) / 1000).toFixed(1)} s`);

// Both tend the fire.
console.log("host:", await cmd(host, "salt copper"));
await guest.waitForTimeout(1500);
console.log("guest:", await cmd(guest, "add-log birch round 0.045 0.32 0.03 0.26 -0.21 20"));
await guest.waitForTimeout(1500);
console.log("guest:", await cmd(guest, "note Warm wishes from the other room."));
await guest.waitForTimeout(4000);
await host.screenshot({ path: join(outDir, "host.png") });
await guest.screenshot({ path: join(outDir, "guest.png") });
console.log("host:", await cmd(host, "status"));
console.log("guest:", await cmd(guest, "status"));
// Wait for a few more fingerprint checks.
await guest.waitForTimeout(6000);
const s = await status(guest);
console.log("guest status", JSON.stringify(s));
if (s.fire.apart !== 0) await fail(`guest fell apart ${s.fire.apart} times`);
if (s.fire.matched < 3) await fail(`only ${s.fire.matched} checks matched`);
const h = await status(host);
console.log("host status", JSON.stringify(h));
if (h.people !== 2) await fail(`host sees ${h.people} people`);

// The guest leaves: its own fire comes back, and the host sees them go.
await guest.evaluate(() => window.pyrenity.share.stop());
await guest.waitForTimeout(500);
const after = await status(guest);
if (after.role !== "none") await fail("guest still sharing after leaving");
await host.waitForFunction(() => window.pyrenity.share.status().people === 1, null, { timeout: 30000 });
console.log("guest left, host alone again");
await guest.screenshot({ path: join(outDir, "guest-own-fire.png") });
console.log("PASS");
await browser.close();
await server.close();
process.exit(0);
