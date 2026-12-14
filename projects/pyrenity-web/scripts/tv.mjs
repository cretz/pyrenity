// Puts the fire on a TV: opens it in Chrome on this computer (its own window and profile),
// and casts that tab to a Chromecast or other Cast device, all from the command line.
// Each step is its own command, so casting and sharing happen only when asked.
//
//   node scripts/tv.mjs open [URL]      open the fire in Chrome (default https://pyrenity.tv)
//   node scripts/tv.mjs fit             shape the window like a TV (16:9) before casting
//   node scripts/tv.mjs tvs             list the Cast devices Chrome can see
//   node scripts/tv.mjs cast [NAME]     cast the fire to a device (part of its name will do).
//                                       It stays running while casting, Ctrl+C stops it
//   node scripts/tv.mjs uncast          stop casting
//   node scripts/tv.mjs share           share the fire, and print the link for others
//   node scripts/tv.mjs unshare         stop sharing
//   node scripts/tv.mjs status          what is going on
//   node scripts/tv.mjs close           close that Chrome
//
// Options: --port N (Chrome's debugging port, default 9333), --chrome PATH,
// --profile DIR (default: a "pyrenity-tv" folder in your home or app data), --wait SECONDS
// (how long to look for devices, default 8), --detach (cast and exit, leaving it casting).
//
// Chrome is driven over its DevTools protocol (the experimental Cast domain). Chrome only
// allows that on a profile of its own, not your usual one, which is why it gets one.
import { spawn } from "node:child_process";
import { existsSync, mkdirSync } from "node:fs";
import { homedir } from "node:os";
import { join } from "node:path";

const args = process.argv.slice(2);
const valued = ["--port", "--chrome", "--profile", "--wait"];
const opt = (name, fallback) => {
  const i = args.indexOf(name);
  return i >= 0 ? args[i + 1] : fallback;
};
const flag = (name) => args.includes(name);
const [what, ...rest] = args.filter((a, i) => !a.startsWith("--") && !valued.includes(args[i - 1]));
const port = Number(opt("--port", "9333"));
const waitSecs = Number(opt("--wait", "8"));
const base = `http://127.0.0.1:${port}`;

function chromePath() {
  const given = opt("--chrome", process.env.CHROME_PATH);
  if (given) return given;
  const candidates =
    process.platform === "win32"
      ? [
          join(process.env["ProgramFiles"] ?? "C:\\Program Files", "Google\\Chrome\\Application\\chrome.exe"),
          join(
            process.env["ProgramFiles(x86)"] ?? "C:\\Program Files (x86)",
            "Google\\Chrome\\Application\\chrome.exe",
          ),
          join(process.env["LOCALAPPDATA"] ?? "", "Google\\Chrome\\Application\\chrome.exe"),
        ]
      : process.platform === "darwin"
        ? ["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"]
        : ["/usr/bin/google-chrome", "/usr/bin/google-chrome-stable", "/usr/bin/chromium"];
  const found = candidates.find((p) => existsSync(p));
  if (!found) die("Chrome not found. Pass --chrome PATH.");
  return found;
}

function profileDir() {
  const given = opt("--profile");
  if (given) return given;
  const root = process.platform === "win32" ? (process.env["LOCALAPPDATA"] ?? homedir()) : homedir();
  return join(root, process.platform === "win32" ? "pyrenity-tv" : ".pyrenity-tv");
}

function die(msg) {
  console.error(msg);
  process.exit(1);
}

async function running() {
  try {
    const r = await fetch(`${base}/json/version`);
    return r.ok;
  } catch {
    return false;
  }
}

/** The tab with the fire in it (or the first tab). */
async function fireTab() {
  if (!(await running())) die(`No fire open. Run: node scripts/tv.mjs open`);
  const tabs = (await (await fetch(`${base}/json/list`)).json()).filter((t) => t.type === "page");
  const tab = tabs.find((t) => /pyrenity|localhost|127\.0\.0\.1|5181|5444/.test(t.url + t.title)) ?? tabs[0];
  if (!tab) die("Chrome has no tab open.");
  return tab;
}

/** A DevTools connection to one tab: send commands, hear events. */
async function connect(tab) {
  const ws = new WebSocket(tab.webSocketDebuggerUrl);
  await new Promise((ok, no) => {
    ws.onopen = ok;
    ws.onerror = () => no(new Error("couldn't connect to Chrome"));
  });
  let id = 0;
  const waiting = new Map();
  const listeners = new Map();
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.id && waiting.has(m.id)) {
      const { ok, no } = waiting.get(m.id);
      waiting.delete(m.id);
      if (m.error) no(new Error(m.error.message));
      else ok(m.result);
    } else if (m.method) {
      for (const f of listeners.get(m.method) ?? []) f(m.params);
    }
  };
  return {
    send: (method, params = {}) =>
      new Promise((ok, no) => {
        const n = ++id;
        waiting.set(n, { ok, no });
        ws.send(JSON.stringify({ id: n, method, params }));
      }),
    on: (method, f) => listeners.set(method, [...(listeners.get(method) ?? []), f]),
    // Waits until closed: leaving while it closes upsets Node on Windows.
    close: () =>
      new Promise((done) => {
        ws.onclose = () => done();
        ws.close();
        setTimeout(done, 1000);
      }),
  };
}

/** Evaluates in the fire's page and returns the value. */
async function inPage(expr) {
  const cdp = await connect(await fireTab());
  const r = await cdp.send("Runtime.evaluate", {
    expression: expr,
    awaitPromise: true,
    returnByValue: true,
  });
  await cdp.close();
  if (r.exceptionDetails) die(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text);
  return r.result.value;
}

/**
 * Shapes the window so the fire is 16:9 like a TV, as big as the screen allows. A cast
 * sends the page as it is shown here, so a fullscreen window on a wide monitor would
 * come out as a thin strip. Best done before casting: changing it mid-cast can end it.
 */
async function fitTv() {
  const tab = await fireTab();
  const cdp = await connect(tab);
  const measure = async () =>
    (
      await cdp.send("Runtime.evaluate", {
        expression: "[innerWidth, innerHeight, outerWidth, outerHeight, screen.availWidth, screen.availHeight]",
        returnByValue: true,
      })
    ).result.value;
  const { windowId } = await cdp.send("Browser.getWindowForTarget");
  await cdp.send("Browser.setWindowBounds", {
    windowId,
    bounds: { windowState: "normal" },
  });
  await new Promise((r) => setTimeout(r, 500));
  const [iw, ih, ow, oh, sw, sh] = await measure();
  const extraW = ow - iw;
  const extraH = oh - ih;
  let h = sh - extraH;
  let w = Math.round((h * 16) / 9);
  if (w + extraW > sw) {
    w = sw - extraW;
    h = Math.round((w * 9) / 16);
  }
  await cdp.send("Browser.setWindowBounds", {
    windowId,
    bounds: { left: 0, top: 0, width: w + extraW, height: h + extraH },
  });
  await cdp.close();
}

/** Looks for Cast devices for a while. Returns the latest list (each {name, id, session}). */
async function lookForTvs(cdp, until = () => false) {
  let sinks = [];
  let issue = "";
  cdp.on("Cast.sinksUpdated", (p) => (sinks = p.sinks));
  cdp.on("Cast.issueUpdated", (p) => (issue = p.issueMessage));
  await cdp.send("Cast.enable");
  const end = Date.now() + waitSecs * 1000;
  while (Date.now() < end && !until(sinks)) await new Promise((r) => setTimeout(r, 250));
  if (issue) console.log(`Chrome says: ${issue}`);
  return sinks;
}

switch (what) {
  case "open": {
    const url = rest[0] ?? "https://pyrenity.tv";
    if (await running()) {
      const r = await fetch(`${base}/json/new?${encodeURIComponent(url)}`, {
        method: "PUT",
      });
      if (!r.ok) die(`couldn't open a tab (${r.status})`);
      console.log(`Opened ${url} in the running Chrome.`);
      break;
    }
    const dir = profileDir();
    mkdirSync(dir, { recursive: true });
    const child = spawn(
      chromePath(),
      [
        `--remote-debugging-port=${port}`,
        `--user-data-dir=${dir}`,
        "--no-first-run",
        "--no-default-browser-check",
        "--autoplay-policy=no-user-gesture-required",
        url,
      ],
      { detached: true, stdio: "ignore" },
    );
    child.unref();
    for (let i = 0; i < 60 && !(await running()); i++) await new Promise((r) => setTimeout(r, 250));
    if (!(await running())) die("Chrome didn't start.");
    await fitTv();
    console.log(`Opened ${url} in Chrome (profile ${dir}).`);
    break;
  }
  case "fit":
    await fitTv();
    console.log("The fire is now shaped like a TV.");
    break;
  case "tvs": {
    const cdp = await connect(await fireTab());
    const sinks = await lookForTvs(cdp);
    await cdp.close();
    if (!sinks.length) console.log("No Cast devices found. Is the TV on, and on the same network?");
    for (const s of sinks) console.log(`${s.name}${s.session ? `  (now showing: ${s.session})` : ""}`);
    break;
  }
  case "cast": {
    const want = rest.join(" ").toLowerCase();
    const pick = (sinks) =>
      want ? sinks.find((s) => s.name.toLowerCase().includes(want)) : sinks.length === 1 ? sinks[0] : undefined;
    const cdp = await connect(await fireTab());
    const sinks = await lookForTvs(cdp, (s) => pick(s) !== undefined);
    const sink = pick(sinks);
    if (!sink) {
      await cdp.close();
      if (!sinks.length) die("No Cast devices found. Is the TV on, and on the same network?");
      die(`Which one? ${sinks.map((s) => `"${s.name}"`).join(", ")}`);
    }
    await cdp.send("Cast.startTabMirroring", { sinkName: sink.name });
    console.log(`Casting to ${sink.name}.`);
    if (flag("--detach")) {
      await cdp.close();
      break;
    }
    console.log("Ctrl+C (or `node scripts/tv.mjs uncast`) stops it.");
    const stop = async () => {
      await cdp.send("Cast.stopCasting", { sinkName: sink.name }).catch(() => {});
      await cdp.close();
      process.exit(0);
    };
    process.on("SIGINT", stop);
    process.on("SIGTERM", stop);
    // Stay while it casts: ends when someone stops it (here, the TV, or Chrome).
    cdp.on("Cast.sinksUpdated", async (p) => {
      const s = p.sinks.find((x) => x.name === sink.name);
      if (s && !s.session) {
        console.log("Casting stopped.");
        await cdp.close();
        process.exit(0);
      }
    });
    await new Promise(() => {});
    break;
  }
  case "uncast": {
    const cdp = await connect(await fireTab());
    const sinks = await lookForTvs(cdp, (s) => s.some((x) => x.session));
    const busy = sinks.filter((s) => s.session);
    for (const s of busy) {
      await cdp.send("Cast.stopCasting", { sinkName: s.name }).catch((e) => console.log(e.message));
      console.log(`Stopped casting to ${s.name}.`);
    }
    if (!busy.length) console.log("Nothing is casting.");
    await cdp.close();
    break;
  }
  case "share": {
    const r = await inPage("window.pyrenity.share.start()");
    console.log(`Shared. Code ${r.code}\n${r.link}`);
    if (/localhost|127\.0\.0\.1/.test(r.link)) {
      console.log("(That link only works on this computer. Open the fire by its network address to share it.)");
    }
    break;
  }
  case "unshare":
    await inPage("window.pyrenity.share.stop()");
    console.log("No longer shared.");
    break;
  case "status": {
    const s = await inPage("window.pyrenity.share.status()");
    const tab = await fireTab();
    console.log(`Showing: ${tab.url}`);
    console.log(
      s.role === "none"
        ? "Not shared."
        : `${s.role === "host" ? "Shared" : "At a shared fire"}, ${s.people} here. Code ${s.code}\n${s.link}`,
    );
    const cdp = await connect(tab);
    // Devices are listed before what they are showing, so give that a few seconds.
    const since = Date.now();
    const sinks = await lookForTvs(cdp, (x) => x.some((s) => s.session) || (x.length > 0 && Date.now() - since > 4000));
    await cdp.close();
    const busy = sinks.filter((x) => x.session);
    console.log(busy.length ? `Casting to ${busy.map((x) => x.name).join(", ")}.` : "Not casting.");
    break;
  }
  case "close": {
    if (!(await running())) {
      console.log("Not open.");
      break;
    }
    const v = await (await fetch(`${base}/json/version`)).json();
    const ws = new WebSocket(v.webSocketDebuggerUrl);
    await new Promise((ok) => (ws.onopen = ok));
    await new Promise((done) => {
      ws.onclose = () => done();
      ws.send(JSON.stringify({ id: 1, method: "Browser.close" }));
      setTimeout(done, 2000);
    });
    console.log("Closed.");
    break;
  }
  default:
    console.log(
      "usage: node scripts/tv.mjs open [URL] | fit | tvs | cast [NAME] | uncast | share | unshare | status | close",
    );
    process.exitCode = what ? 2 : 0;
}
