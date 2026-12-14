// Sharing the fire with other devices. The fire itself (Rust) decides everything: who
// does what at which step, and what to send to whom. This only carries the bytes, over
// WebRTC data channels found through public Nostr relays by Trystero. Once connected,
// nothing goes through the relays: devices talk directly, encrypted.
//
// Rooms are named by a short random code. The code is also the room's password, so the
// relays can't read the connection details, and only people with the link can join.
import { joinRoom } from "trystero";
import { renderSVG } from "uqr";
import type { Web } from "../pkg/pyrenity_web.js";

const APP_ID = "pyrenity.tv/fire";
const EVERYONE = 0xffffffff;
const HOST = 0xfffffffe;
/** With a peer number: everyone but that peer. */
const OTHERS = 0x80000000;
/** Messages bigger than this are squeezed first (photos, a whole fire). */
const SQUEEZE_OVER = 16 * 1024;
/** How long a guest waits to reach the host before giving up. */
const JOIN_WAIT_MS = 30_000;
/** How long a guest keeps trying to get back to a host it lost. */
const RECONNECT_WAIT_MS = 90_000;
/** A host this quiet is taken as lost (it sends many times a second). */
const QUIET_MS = 6_000;
/** This tab's sharing, kept over a reload: "host CODE" or "guest CODE". */
const SESSION_KEY = "pyrenity-sharing";

type Room = ReturnType<typeof joinRoom>;
export type Role = "none" | "host" | "guest";

export interface ShareHooks {
  /** A guest is about to take someone else's fire: keep this one. */
  beforeJoin(): void;
  /** A guest left a shared fire: bring theirs back. */
  afterLeave(): void;
  /** Something to tell the person. */
  note(text: string): void;
  /** Who is here, or the role, changed. */
  changed(): void;
}

/** A short code anyone can read out or type: 12 letters and digits that can't be mixed up. */
function makeCode(): string {
  const abc = "abcdefghjkmnpqrstuvwxyz23456789";
  const bytes = crypto.getRandomValues(new Uint8Array(12));
  const s = [...bytes].map((b) => abc[b % abc.length]).join("");
  return `${s.slice(0, 4)}-${s.slice(4, 8)}-${s.slice(8, 12)}`;
}

/** The code in a link such as `#join=abcd-efgh-jkmn`, if there is one. */
export function codeFromLink(hash: string): string | null {
  const m = /join=([a-z0-9-]{8,20})/i.exec(hash);
  return m ? m[1].toLowerCase() : null;
}

/** The most a squeezed message may open up to: a whole fire with its photos is far less. */
const MOST_UNSQUEEZED = 64 * 1024 * 1024;

async function squeeze(bytes: Uint8Array): Promise<Uint8Array> {
  const stream = new Blob([bytes as BlobPart]).stream().pipeThrough(new CompressionStream("deflate-raw"));
  return new Uint8Array(await new Response(stream).arrayBuffer());
}

/** Opens a squeezed message, or null if it is broken or opens up too big (from someone up to no good). */
async function unsqueeze(bytes: Uint8Array): Promise<Uint8Array | null> {
  const reader = new Blob([bytes as BlobPart])
    .stream()
    .pipeThrough(new DecompressionStream("deflate-raw"))
    .getReader();
  const parts: Uint8Array[] = [];
  let size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.byteLength;
      if (size > MOST_UNSQUEEZED) {
        void reader.cancel().catch(() => {});
        return null;
      }
      parts.push(value);
    }
  } catch {
    return null;
  }
  const out = new Uint8Array(size);
  let at = 0;
  for (const p of parts) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out;
}

/** One peer's incoming messages, put back in order and handled one at a time. */
interface Inbox {
  next: number;
  held: Map<number, Uint8Array>;
  chain: Promise<void>;
}

export class Sharing {
  role: Role = "none";
  code = "";
  private room: Room | null = null;
  private sendFire: ((data: Uint8Array, opts: { target: string }) => Promise<void>) | null = null;
  private sendRole: ((data: string, opts: { target: string }) => Promise<void>) | null = null;
  /** Peer ids and the numbers the fire knows them by (a guest's host is 0). */
  private numbers = new Map<string, number>();
  private ids = new Map<number, string>();
  private nextNumber = 1;
  private hostPeer: string | null = null;
  private outSeq = new Map<string, number>();
  private outChain = new Map<string, Promise<void>>();
  private inboxes = new Map<string, Inbox>();
  private waitTimer: ReturnType<typeof setTimeout> | null = null;
  /** When the host was last heard from (a guest). */
  private lastHeard = 0;

  constructor(
    private web: Web,
    private hooks: ShareHooks,
  ) {}

  get link(): string {
    if (!this.code) return "";
    // Relays set for testing go along, so whoever opens the link looks in the same place.
    const relays = new URLSearchParams(location.search).get("relays");
    const query = relays ? `?${new URLSearchParams({ relays })}` : "";
    return `${location.origin}${location.pathname}${query}#join=${this.code}`;
  }

  /** Everyone at the fire, this device included. */
  get people(): number {
    if (this.role === "none") return 1;
    if (this.role === "host") return this.numbers.size + 1;
    return this.room ? Object.keys(this.room.getPeers()).length + 1 : 1;
  }

  /** A guest has the fire and is in step. */
  get joined(): boolean {
    if (this.role === "host") return true;
    if (this.role !== "guest") return false;
    try {
      return JSON.parse(this.web.share_status()).joined === true;
    } catch {
      return false;
    }
  }

  /** The QR code for the link, as SVG. */
  qr(): string {
    return renderSVG(this.link, {
      pixelSize: 5,
      whiteColor: "#f6eedb",
      blackColor: "#2d160a",
    });
  }

  /** Starts sharing this fire (by a code already given out, if any). Returns the code and link to pass on. */
  start(code?: string): { code: string; link: string } {
    if (this.role === "host") return { code: this.code, link: this.link };
    if (this.role === "guest") this.stop();
    this.role = "host";
    this.code = code ?? makeCode();
    this.remember();
    this.web.share_host();
    this.connect();
    this.hooks.changed();
    return { code: this.code, link: this.link };
  }

  /** Joins someone's shared fire by its code. */
  join(code: string) {
    if (this.role !== "none") this.stop();
    this.hooks.beforeJoin();
    this.role = "guest";
    this.code = code;
    this.remember();
    this.web.share_guest();
    this.connect();
    this.giveUpIn(JOIN_WAIT_MS, "Couldn't reach that fire. It may have ended, or the link may be mistyped.");
    this.hooks.changed();
  }

  /** Sharing as this tab was before it reloaded: the same code, so others get back. */
  resume() {
    let saved = "";
    try {
      saved = sessionStorage.getItem(SESSION_KEY) ?? "";
    } catch {
      return;
    }
    const [role, code] = saved.split(" ");
    if (!code) return;
    if (role === "host") this.start(code);
    else if (role === "guest") this.join(code);
  }

  private remember() {
    try {
      if (this.role === "none") sessionStorage.removeItem(SESSION_KEY);
      else sessionStorage.setItem(SESSION_KEY, `${this.role} ${this.code}`);
    } catch {
      // Storage not allowed: a reload ends sharing.
    }
  }

  private giveUpIn(ms: number, why: string) {
    if (this.waitTimer) clearTimeout(this.waitTimer);
    this.waitTimer = setTimeout(() => {
      // Until the fire has come (the host may have refused us), not just the host reached.
      if (this.role === "guest" && !this.joined) {
        this.hooks.note(why);
        this.stop();
      }
    }, ms);
  }

  /** A guest lost the host (it reloaded, or this device slept): starts over in the same room, and joins again
   * when the host is back. */
  private reconnect() {
    this.hooks.note("Lost the shared fire for a moment. Reconnecting...");
    const room = this.room;
    this.room = null;
    this.sendFire = null;
    this.sendRole = null;
    if (room) void room.leave().catch(() => {});
    this.numbers.clear();
    this.ids.clear();
    this.hostPeer = null;
    this.outSeq.clear();
    this.outChain.clear();
    this.inboxes.clear();
    this.web.share_guest();
    this.hooks.changed();
    setTimeout(() => {
      if (this.role === "guest" && !this.room) this.connect();
    }, 1000);
    this.giveUpIn(RECONNECT_WAIT_MS, "The fire you joined is no longer shared. Your own fire is back.");
  }

  /** Stops sharing, or leaves someone's fire (and theirs comes back). */
  stop() {
    const was = this.role;
    if (this.waitTimer) clearTimeout(this.waitTimer);
    this.waitTimer = null;
    const room = this.room;
    // A host tells everyone it has stopped, so they don't wait for it to come back.
    const sendRole = this.sendRole;
    if (was === "host" && sendRole)
      for (const peerId of this.numbers.keys()) void sendRole("ended", { target: peerId }).catch(() => {});
    this.room = null;
    this.sendFire = null;
    this.sendRole = null;
    if (room) setTimeout(() => void room.leave().catch(() => {}), was === "host" ? 500 : 0);
    this.role = "none";
    this.code = "";
    this.remember();
    this.numbers.clear();
    this.ids.clear();
    this.nextNumber = 1;
    this.hostPeer = null;
    this.outSeq.clear();
    this.outChain.clear();
    this.inboxes.clear();
    this.web.share_stop();
    if (was === "guest") this.hooks.afterLeave();
    this.hooks.changed();
  }

  private connect() {
    const relays = new URLSearchParams(location.search).get("relays");
    const room = joinRoom(
      {
        appId: APP_ID,
        password: this.code,
        identity: "none",
        ...(relays ? { relayConfig: { urls: relays.split(",") } } : {}),
      },
      `fire-${this.code}`,
    );
    this.room = room;
    const fire = room.makeAction<Uint8Array>("fire");
    const role = room.makeAction<string>("role");
    this.sendFire = (d, o) => fire.send(d, o);
    this.sendRole = (d, o) => role.send(d, o);
    room.onPeerJoin(({ peerId }) => {
      // Anyone reaching a host's room is a guest: numbered at once, so nothing they send
      // is missed.
      if (this.role === "host") this.addGuest(peerId);
      void this.sendRole?.(this.role, { target: peerId }).catch(() => {});
    });
    room.onPeerLeave(({ peerId }) => this.left(peerId));
    role.onMessage((said, { peerId }) => this.heardRole(said, peerId));
    fire.onMessage((data, { peerId }) => this.received(data, peerId));
  }

  private addGuest(peerId: string) {
    if (this.numbers.has(peerId)) return;
    const n = this.nextNumber++;
    this.numbers.set(peerId, n);
    this.ids.set(n, peerId);
    this.hooks.changed();
  }

  private heardRole(said: string, peerId: string) {
    if (this.role === "host" && said === "guest") {
      this.addGuest(peerId);
    } else if (this.role === "guest" && said === "ended" && peerId === this.hostPeer) {
      this.hooks.note("The fire you joined is no longer shared. Your own fire is back.");
      this.stop();
    } else if (this.role === "guest" && said === "host" && !this.hostPeer) {
      this.hostPeer = peerId;
      this.lastHeard = performance.now();
      this.numbers.set(peerId, 0);
      this.ids.set(0, peerId);
      this.web.share_hello();
      this.hooks.changed();
    }
  }

  private left(peerId: string) {
    // The host gone without saying it stopped (it reloaded, or the link dropped): get back to it.
    if (this.role === "guest" && peerId === this.hostPeer) {
      this.reconnect();
      return;
    }
    const n = this.numbers.get(peerId);
    if (n !== undefined) {
      this.numbers.delete(peerId);
      this.ids.delete(n);
    }
    this.outSeq.delete(peerId);
    this.outChain.delete(peerId);
    this.inboxes.delete(peerId);
    this.hooks.changed();
  }

  /** Each message: a sequence number, whether it was squeezed, then the bytes. */
  private received(data: Uint8Array, peerId: string) {
    const from = this.numbers.get(peerId);
    if (from === undefined || data.byteLength < 5) return;
    if (this.role === "guest" && peerId !== this.hostPeer) return;
    if (this.role === "guest") this.lastHeard = performance.now();
    const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
    const seq = view.getUint32(0, true);
    let box = this.inboxes.get(peerId);
    if (!box) {
      box = { next: 0, held: new Map(), chain: Promise.resolve() };
      this.inboxes.set(peerId, box);
    }
    box.held.set(seq, data);
    while (box.held.has(box.next)) {
      const msg = box.held.get(box.next)!;
      box.held.delete(box.next);
      box.next++;
      box.chain = box.chain.then(async () => {
        const squeezed = msg[4] === 1;
        const body = msg.subarray(5);
        const bytes = squeezed ? await unsqueeze(body) : body;
        if (bytes && this.numbers.get(peerId) === from) this.web.share_receive(from, bytes);
      });
    }
  }

  private send(peerId: string, bytes: Uint8Array) {
    const seq = this.outSeq.get(peerId) ?? 0;
    this.outSeq.set(peerId, seq + 1);
    const chain = (this.outChain.get(peerId) ?? Promise.resolve()).then(async () => {
      const squeeze_ = bytes.byteLength > SQUEEZE_OVER;
      const body = squeeze_ ? await squeeze(bytes) : bytes;
      const msg = new Uint8Array(5 + body.byteLength);
      new DataView(msg.buffer).setUint32(0, seq, true);
      msg[4] = squeeze_ ? 1 : 0;
      msg.set(body, 5);
      await this.sendFire?.(msg, { target: peerId }).catch(() => {});
    });
    this.outChain.set(peerId, chain);
  }

  /** Sends what the fire has to send, and passes on what it has to say. Each frame. */
  pump() {
    if (this.role === "none") return;
    // A host gone quiet (this device slept, say) is lost, even if no one said so.
    if (this.role === "guest" && this.hostPeer && performance.now() - this.lastHeard > QUIET_MS) {
      this.reconnect();
      return;
    }
    const out = this.web.share_outbox();
    const view = new DataView(out.buffer, out.byteOffset, out.byteLength);
    let i = 0;
    while (i + 8 <= out.byteLength) {
      const to = view.getUint32(i, true);
      const len = view.getUint32(i + 4, true);
      const bytes = out.slice(i + 8, i + 8 + len);
      i += 8 + len;
      if (to === EVERYONE) {
        for (const peerId of this.numbers.keys()) if (peerId !== this.hostPeer) this.send(peerId, bytes);
      } else if (to === HOST) {
        if (this.hostPeer) this.send(this.hostPeer, bytes);
      } else if (to & OTHERS) {
        const but = this.ids.get(to & ~OTHERS);
        for (const peerId of this.numbers.keys()) {
          if (peerId !== this.hostPeer && peerId !== but) this.send(peerId, bytes);
        }
      } else {
        const peerId = this.ids.get(to);
        if (peerId) this.send(peerId, bytes);
      }
    }
    const notes = this.web.share_notes();
    if (notes) for (const n of notes.split("\n")) this.hooks.note(n);
  }
}
