// JS SIO pump (spec 9.6). Runs on the main thread, never on the emu pthread:
// it only touches the shared rings with Atomics and never calls into the core.
// One round trip in flight at a time: [u32 room][tx words] -> link_pump -> [rx words].
import { invoke } from "@tauri-apps/api/core";
import { RX_MAX_DEPTH, SioRings } from "./sio-rings";

const MAX_BATCH = 4096; // words per invoke
const HIDDEN_INTERVAL_MS = 16; // rAF stops in hidden windows; keep pumping with a timer

export class SioPump {
  inFlight = false;
  stalledUntil = 0; // host-stall profile hook (ms timestamp)
  stalls = { count: 0, totalMs: 0, maxMs: 0 };
  private stallRng = 0;
  private nextStallAt = 0;
  counters = { pumps: 0, txWords: 0, rxWords: 0, rxDropped: 0, errors: 0, maxBatch: 0 };
  lastError = "";
  private timer: number | undefined;

  constructor(private readonly rings: SioRings) {}

  start() {
    const rafLoop = () => { this.tick(); requestAnimationFrame(rafLoop); };
    requestAnimationFrame(rafLoop);
    // Backup tick: harmless when visible (inFlight guard), keeps the link alive when hidden.
    // (M3 tried an extra 4 ms tick while visible: echo RTT stayed 3 frames, so it was dropped.)
    this.timer = window.setInterval(() => { if (document.hidden) this.tick(); }, HIDDEN_INTERVAL_MS);
  }

  stop() { window.clearInterval(this.timer); }

  /** host-stall profile (spec 9.5): stop the pump for 0.5-3 s, every ~6-10 s. seed 0 = off. */
  setHostStall(seed: number) {
    this.stallRng = seed >>> 0;
    this.nextStallAt = this.stallRng ? performance.now() + 2000 : 0;
  }

  private rand() { let x = this.stallRng; x ^= x << 13; x ^= x >>> 17; x ^= x << 5; this.stallRng = x >>> 0; return this.stallRng; }

  private tick() {
    const now = performance.now();
    if (this.nextStallAt && now >= this.nextStallAt) {
      const ms = 500 + (this.rand() % 2501);
      this.stalledUntil = now + ms;
      this.nextStallAt = now + ms + 6000 + (this.rand() % 4000);
      this.stalls.count++; this.stalls.totalMs += ms; this.stalls.maxMs = Math.max(this.stalls.maxMs, ms);
    }
    if (this.inFlight || now < this.stalledUntil) return;
    const tx = this.rings.drainTx(MAX_BATCH);
    const room = Math.max(0, RX_MAX_DEPTH - this.rings.rxDepth());
    if (tx.length === 0 && room === 0) return;
    const body = new Uint8Array(4 + tx.length * 4);
    const dv = new DataView(body.buffer);
    dv.setUint32(0, room, true);
    for (let i = 0; i < tx.length; i++) dv.setUint32(4 + i * 4, tx[i], true);
    this.inFlight = true;
    this.counters.txWords += tx.length;
    this.counters.maxBatch = Math.max(this.counters.maxBatch, tx.length);
    invoke<ArrayBuffer>("link_pump", body)
      .then((buf) => {
        const rx = new Uint32Array(buf.byteLength >>> 2);
        const v = new DataView(buf);
        for (let i = 0; i < rx.length; i++) rx[i] = v.getUint32(i * 4, true);
        const n = this.rings.pushRx(rx);
        this.counters.rxWords += n;
        this.counters.rxDropped += rx.length - n;
        this.counters.pumps++;
      })
      .catch((e) => { this.counters.errors++; this.lastError = String(e); })
      .finally(() => { this.inFlight = false; });
  }
}
