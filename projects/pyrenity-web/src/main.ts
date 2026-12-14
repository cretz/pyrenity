import init, { Web } from "../pkg/pyrenity_web.js";
import { codeFromLink, Sharing } from "./share";

const query = new URLSearchParams(location.search);
const debug = query.has("debug");

declare global {
  /** Which build this is, from vite.config.ts. */
  const __BUILD__: string;
  interface Window {
    pyrenity?: {
      web: Web;
      cmd: (line: string) => string;
      /** Sharing, for scripts and tests: start (as host), join a code, stop, status. */
      share: {
        start: () => { code: string; link: string };
        join: (code: string) => void;
        stop: () => void;
        status: () => { role: string; code: string; link: string; people: number; joined: boolean; fire: unknown };
      };
    };
  }
}

const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

/** Picks a starting quality: `?quality=N` wins, else a guess from the device. */
function startQuality(): number {
  const q = query.get("quality");
  if (q !== null) return Math.max(0, Math.min(3, Number(q) | 0));
  const touch = matchMedia("(pointer: coarse)").matches;
  const cores = navigator.hardwareConcurrency || 4;
  if (touch) return cores >= 6 ? 1 : 0;
  return 2;
}

/** Keeps the screen awake while the fire is showing, as people leave it on for hours. */
function keepAwake() {
  const wl = (navigator as Navigator & { wakeLock?: { request(t: string): Promise<unknown> } }).wakeLock;
  if (!wl) return;
  const ask = () => {
    if (document.visibilityState === "visible") void wl.request("screen").catch(() => {});
  };
  ask();
  document.addEventListener("visibilitychange", ask);
}

/** Reads a photo file into RGBA pixels, at most 1024 on a side. Works without
 * OffscreenCanvas or createImageBitmap, which some phones lack. */
async function readPhoto(file: File): Promise<[number, number, Uint8Array]> {
  const url = URL.createObjectURL(file);
  try {
    const img = new Image();
    img.decoding = "async";
    img.src = url;
    await img.decode();
    const scale = Math.min(1, 1024 / Math.max(img.naturalWidth, img.naturalHeight));
    const w = Math.max(1, Math.round(img.naturalWidth * scale));
    const h = Math.max(1, Math.round(img.naturalHeight * scale));
    const c = document.createElement("canvas");
    c.width = w;
    c.height = h;
    const ctx = c.getContext("2d")!;
    ctx.drawImage(img, 0, 0, w, h);
    const data = ctx.getImageData(0, 0, w, h).data;
    return [w, h, new Uint8Array(data.buffer, data.byteOffset, data.byteLength)];
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Full screen, or back. iPhones have no full screen for pages: they get a tip instead. */
function toggleFullScreen(web: Web) {
  const doc = document as Document & { webkitFullscreenElement?: Element; webkitExitFullscreen?: () => void };
  const el = document.documentElement as HTMLElement & { webkitRequestFullscreen?: () => void };
  if (doc.fullscreenElement || doc.webkitFullscreenElement) {
    if (doc.exitFullscreen) void doc.exitFullscreen();
    else doc.webkitExitFullscreen?.();
    return;
  }
  if (el.requestFullscreen) {
    void el.requestFullscreen({ navigationUI: "hide" }).catch(() => {});
  } else if (el.webkitRequestFullscreen) {
    el.webkitRequestFullscreen();
  } else {
    web.command("message For full screen: Share, then Add to Home Screen.");
  }
}

async function main() {
  const canvas = $<HTMLCanvasElement>("fire");
  if (!("gpu" in navigator)) {
    $("loading").classList.add("hidden");
    $("nogpu").classList.remove("hidden");
    return;
  }
  const size = () => {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    return [Math.max(1, Math.round(canvas.clientWidth * dpr)), Math.max(1, Math.round(canvas.clientHeight * dpr))];
  };
  [canvas.width, canvas.height] = size();
  await init();
  let web: Web;
  try {
    web = await Web.create(canvas, (Math.random() * 1e9) | 0, startQuality());
  } catch (e) {
    console.error(e);
    $("loading").classList.add("hidden");
    $("nogpu").classList.remove("hidden");
    return;
  }
  // The fire is kept in the browser between visits, and burns on while you are away.
  const FIRE_KEY = "pyrenity.fire";
  const FIRE_AT_KEY = "pyrenity.fire.at";
  const store = (() => {
    try {
      return window.localStorage;
    } catch {
      return null;
    }
  })();
  const saved = store?.getItem(FIRE_KEY);
  const savedAt = Number(store?.getItem(FIRE_AT_KEY) ?? 0);
  const away = savedAt > 0 ? (Date.now() - savedAt) / 1000 : 0;
  if (!(saved && web.load_text(saved, away))) web.command("start");
  // At someone else's shared fire, this device's own fire is kept as it was.
  let guest = false;
  let joinedAt = 0;
  const keepFire = () => {
    if (guest) return;
    try {
      store?.setItem(FIRE_KEY, web.save_text());
      store?.setItem(FIRE_AT_KEY, String(Date.now()));
    } catch {
      // Full or private: the fire is kept for this visit only.
    }
  };
  setInterval(keepFire, 30_000);
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) keepFire();
  });
  addEventListener("pagehide", keepFire);
  keepAwake();
  let last = performance.now();

  // Sharing: the fire with other devices, if the person chooses.
  const pill = $("share-pill");
  const shareDialog = $("share-dialog");
  const panes = ["share-offer", "share-hosting", "share-guest", "share-invite"];
  const showPane = (name: string | null) => {
    for (const p of panes) $(p).classList.toggle("hidden", p !== name);
    shareDialog.classList.toggle("hidden", name === null);
  };
  const say = (text: string) => web.command(`message ${text}`);
  const peopleText = (n: number) => (n <= 1 ? "No one else is here yet." : n === 2 ? "1 other here." : `${n - 1} others here.`);
  const sharing: Sharing = new Sharing(web, {
    beforeJoin: () => {
      keepFire();
      guest = true;
      joinedAt = Date.now();
    },
    afterLeave: () => {
      guest = false;
      // Kept exactly here, or (after a reload while away) as last saved.
      if (joinedAt > 0 && web.restore_own((Date.now() - joinedAt) / 1000)) return;
      const mine = store?.getItem(FIRE_KEY);
      const at = Number(store?.getItem(FIRE_AT_KEY) ?? 0);
      const gone = at > 0 ? (Date.now() - at) / 1000 : 0;
      if (!(mine && web.load_text(mine, gone))) web.command("start");
    },
    note: say,
    changed: () => refreshShare(),
  });
  const refreshShare = () => {
    const role = sharing.role;
    pill.classList.toggle("hidden", role === "none");
    if (role === "host") {
      pill.textContent = sharing.people > 1 ? `Shared · ${sharing.people} here` : "Shared";
      $("share-people").textContent = peopleText(sharing.people);
      $("share-code").textContent = sharing.code;
    } else if (role === "guest") {
      pill.textContent = sharing.joined ? `Shared fire · ${sharing.people} here` : "Joining...";
      $("share-guest-title").textContent = sharing.joined ? "At a shared fire" : "Joining a shared fire...";
      $("share-guest-people").textContent = sharing.joined ? peopleText(sharing.people) : "";
    }
  };
  const openShare = () => {
    if (sharing.role === "host") {
      $("share-qr").innerHTML = sharing.qr();
      refreshShare();
      showPane("share-hosting");
    } else if (sharing.role === "guest") {
      refreshShare();
      showPane("share-guest");
    } else {
      showPane("share-offer");
    }
  };
  web.set_can_share(true);
  pill.addEventListener("click", openShare);
  $("share-cancel").addEventListener("click", () => showPane(null));
  $("share-start").addEventListener("click", () => {
    sharing.start();
    openShare();
  });
  $("share-close").addEventListener("click", () => showPane(null));
  $("share-stop").addEventListener("click", () => {
    sharing.stop();
    showPane(null);
    say("Your fire is yours alone again.");
  });
  const sendButton = $("share-send");
  sendButton.addEventListener("click", async () => {
    const link = sharing.link;
    try {
      if (navigator.share) await navigator.share({ title: "Sit by my fire", url: link });
      else {
        await navigator.clipboard.writeText(link);
        sendButton.textContent = "Copied";
        setTimeout(() => (sendButton.textContent = "Send link"), 2000);
      }
    } catch {
      // Cancelled, or not allowed.
    }
  });
  $("share-leave").addEventListener("click", () => {
    sharing.stop();
    showPane(null);
  });
  $("share-guest-close").addEventListener("click", () => showPane(null));
  // A link to someone's fire: ask first, never join on its own. A tab that was sharing before it reloaded goes
  // on as it was.
  const invited = codeFromLink(location.hash);
  if (!invited) sharing.resume();
  if (invited) {
    history.replaceState(null, "", location.pathname + location.search);
    showPane("share-invite");
    $("share-invite-no").addEventListener("click", () => showPane(null));
    $("share-invite-yes").addEventListener("click", () => {
      showPane(null);
      sharing.join(invited);
    });
  }
  // A host out of sight keeps its fire going for the others.
  setInterval(() => {
    if (!document.hidden || sharing.role !== "host") return;
    const now = performance.now();
    web.tick(Math.min((now - last) / 1000, 1));
    last = now;
    sharing.pump();
  }, 250);
  setInterval(refreshShare, 1000);

  window.pyrenity = {
    web,
    cmd: (line) => web.command(line),
    share: {
      start: () => sharing.start(),
      join: (code) => sharing.join(code),
      stop: () => sharing.stop(),
      status: () => ({
        role: sharing.role,
        code: sharing.code,
        link: sharing.link,
        people: sharing.people,
        joined: sharing.joined,
        fire: JSON.parse(web.share_status()),
      }),
    },
  };

  if (debug) {
    const box = $("debug");
    box.classList.remove("hidden");
    const input = $<HTMLInputElement>("debug-cmd");
    const out = $("debug-out");
    input.addEventListener("keydown", (e) => {
      if (e.key !== "Enter") return;
      const line = input.value.trim();
      if (!line) return;
      out.textContent = `${line}\n${web.command(line)}\n${out.textContent ?? ""}`.slice(0, 4000);
      input.value = "";
    });
  }

  // Pointers, in device pixels to match the canvas. The page never scrolls or zooms.
  const dpr = () => Math.min(window.devicePixelRatio || 1, 2);
  web.set_ui_scale(dpr());
  const at = (e: PointerEvent): [number, number] => [e.clientX * dpr(), e.clientY * dpr()];
  // One finger (or the left mouse button) points, taps and drags. Two fingers pinch to
  // come closer and slide to move the view. The right mouse button moves the view too.
  const touches = new Map<number, [number, number]>();
  let twoFinger = false;
  let panning: [number, number] | null = null;
  const pair = () => {
    const [a, b] = [...touches.values()];
    return { mid: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2], dist: Math.hypot(a[0] - b[0], a[1] - b[1]) };
  };
  canvas.addEventListener("pointermove", (e) => {
    if (panning) {
      const [x, y] = at(e);
      web.pan_drag(x - panning[0], y - panning[1]);
      panning = [x, y];
      return;
    }
    if (touches.has(e.pointerId) && touches.size >= 2) {
      const before = pair();
      touches.set(e.pointerId, at(e));
      const now = pair();
      const zoom = before.dist > 1 ? now.dist / before.dist : 1;
      web.gesture(zoom, now.mid[0] - before.mid[0], now.mid[1] - before.mid[1]);
      return;
    }
    if (touches.has(e.pointerId)) touches.set(e.pointerId, at(e));
    if (!twoFinger) web.pointer_move(...at(e));
  });
  canvas.addEventListener("pointerdown", (e) => {
    canvas.setPointerCapture(e.pointerId);
    if (e.button === 2 || e.button === 1) {
      panning = at(e);
      return;
    }
    touches.set(e.pointerId, at(e));
    if (touches.size >= 2) {
      // A second finger: no longer a tap or drag, but a pinch.
      twoFinger = true;
      web.pointer_cancel();
      return;
    }
    twoFinger = false;
    web.pointer_move(...at(e));
    web.pointer_down(...at(e));
  });
  const lift = (e: PointerEvent) => {
    if (panning) {
      panning = null;
      return;
    }
    touches.delete(e.pointerId);
    if (twoFinger) {
      if (touches.size === 0) twoFinger = false;
      return;
    }
    web.pointer_up(...at(e));
  };
  canvas.addEventListener("pointerup", lift);
  canvas.addEventListener("pointercancel", lift);
  canvas.addEventListener("contextmenu", (e) => e.preventDefault());
  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      web.wheel(e.deltaY * (e.deltaMode === 1 ? 30 : 1));
    },
    { passive: false },
  );

  // Photos are read here, in the page, and handed over as pixels. They never leave the
  // device, unless the fire is shared: then everyone at it sees the photo burn.
  const photoInput = $<HTMLInputElement>("photo-input");
  photoInput.addEventListener("change", async () => {
    const file = photoInput.files?.[0];
    photoInput.value = "";
    if (!file) return;
    try {
      const [w, h, data] = await readPhoto(file);
      const said = web.toss_photo(w, h, data);
      if (said !== "ok") web.command(`message ${said}`);
    } catch (e) {
      console.error(e);
      web.command("message That photo couldn't be opened. Try another?");
    }
  });
  const noteDialog = $("note-dialog");
  const noteText = $<HTMLTextAreaElement>("note-text");
  $("note-cancel").addEventListener("click", () => noteDialog.classList.add("hidden"));
  $("note-burn").addEventListener("click", () => {
    const text = noteText.value.trim();
    noteDialog.classList.add("hidden");
    noteText.value = "";
    if (text) web.toss_note(text);
  });
  const answer = () => {
    const asks = web.take_requests();
    if (!asks) return;
    for (const ask of asks.split("\n")) {
      if (ask === "photo") photoInput.click();
      if (ask === "fullscreen") toggleFullScreen(web);
      if (ask === "share") openShare();
      if (ask.startsWith("open ")) window.open(ask.slice(5), "_blank", "noopener");
      if (ask === "note") {
        $("note-private").textContent =
          sharing.role === "none"
            ? "It burns away, and nothing is kept or sent anywhere."
            : "It burns away for everyone at this shared fire, and nothing is kept.";
        noteDialog.classList.remove("hidden");
        noteText.focus();
      }
    }
  };
  // A file picker only opens from a real tap, so requests are answered right in the tap.
  canvas.addEventListener("pointerup", () => queueMicrotask(answer));

  // Sound, made in Rust, played through the page. Browsers only allow it after a tap.
  const session = (navigator as Navigator & { audioSession?: { type: string } }).audioSession;
  if (session) session.type = "playback";
  const actx = new AudioContext();
  const node = actx.createScriptProcessor(2048, 0, 2);
  let sbuf = new Float32Array(0);
  node.onaudioprocess = (e) => {
    const outb = e.outputBuffer;
    const n = outb.length;
    if (sbuf.length !== n * 2) sbuf = new Float32Array(n * 2);
    web.sound_fill(sbuf, outb.sampleRate);
    const l = outb.getChannelData(0);
    const r = outb.getChannelData(1);
    for (let i = 0; i < n; i++) {
      l[i] = sbuf[i * 2];
      r[i] = sbuf[i * 2 + 1];
    }
  };
  node.connect(actx.destination);
  const wake = () => {
    if (actx.state !== "running" && !document.hidden) void actx.resume();
  };
  for (const ev of ["pointerdown", "pointerup", "touchend", "click", "keydown"]) {
    addEventListener(ev, wake, { capture: true });
  }
  document.addEventListener("visibilitychange", () => {
    if (document.hidden) void actx.suspend();
    else wake();
  });

  let first = true;
  const tick = (now: number) => {
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    const [w, h] = size();
    if (canvas.width !== w || canvas.height !== h) {
      canvas.width = w;
      canvas.height = h;
    }
    web.frame(dt, w, h);
    sharing.pump();
    answer();
    if (first) {
      first = false;
      $("loading").classList.add("fade");
      setTimeout(() => $("loading").classList.add("hidden"), 1200);
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
}

void main();
