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
  counters = { pumps: 0, txWords: 0, rxWords: 0, rxDropped: 0, errors: 0, maxBatch: 0 };
  lastError = "";
  private timer: number | undefined;

  constructor(private readonly rings: SioRings) {}

  start() {
    const rafLoop = () => { this.tick(); requestAnimationFrame(rafLoop); };
    requestAnimationFrame(rafLoop);
    // Backup tick: harmless when visible (inFlight guard), keeps the link alive when hidden.
    this.timer = window.setInterval(() => { if (document.hidden) this.tick(); }, HIDDEN_INTERVAL_MS);
  }

  stop() { window.clearInterval(this.timer); }

  private tick() {
    if (this.inFlight || performance.now() < this.stalledUntil) return;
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
