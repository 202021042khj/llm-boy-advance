// Views over the llm-sio shared header and SPSC rings in the WASM heap
// (docs/m2/llm-sio.md). All indices are u32 word indices into HEAPU32.
// INITIAL_MEMORY is fixed (no growth), so the HEAPU32 view stays valid.

export const LSIO_MAGIC = 0x4f49534c;
export const RX_MAX_DEPTH = 128; // spec 9.4 #6

// LlmSioShared word offsets
export const H = {
  magic: 0, version: 1, txRing: 2, rxRing: 3, hostAttached: 4,
  profileId: 5, profileArg: 6, profileGen: 7, installed: 8, detachedNow: 9,
  siHigh: 10, emuFrames: 11,
  words: 16, txOverrun: 17, rxUnderrun: 18, lastLatency: 19, aborted: 20,
  extClockStall: 21, detachedXfers: 22, noisyFlips: 23, staleRepeats: 24, loadDetaches: 25,
} as const;

// LlmRing word offsets
const HEAD = 0, TAIL = 1, CAP = 2, OVERRUN = 3, DATA = 4;

export class SioRings {
  readonly hdr: number; // word index of LlmSioShared
  private readonly tx: number;
  private readonly rx: number;
  private readonly txMask: number;
  private readonly rxMask: number;

  constructor(private readonly u32: Uint32Array, headerPtr: number) {
    this.hdr = headerPtr >>> 2;
    if (Atomics.load(u32, this.hdr + H.magic) !== LSIO_MAGIC) throw new Error("llm-sio: bad magic");
    this.tx = Atomics.load(u32, this.hdr + H.txRing) >>> 2;
    this.rx = Atomics.load(u32, this.hdr + H.rxRing) >>> 2;
    this.txMask = u32[this.tx + CAP] - 1;
    this.rxMask = u32[this.rx + CAP] - 1;
  }

  field(f: number): number {
    return Atomics.load(this.u32, this.hdr + f);
  }

  /** Consumer side of TX (GBA->host): load head, read data, then store tail. */
  drainTx(max: number): Uint32Array {
    const u = this.u32;
    const head = Atomics.load(u, this.tx + HEAD);
    const tail = Atomics.load(u, this.tx + TAIL);
    const n = Math.min((head - tail) >>> 0, max);
    const out = new Uint32Array(n);
    for (let i = 0; i < n; i++) out[i] = u[this.tx + DATA + ((tail + i) & this.txMask)];
    Atomics.store(u, this.tx + TAIL, (tail + n) >>> 0);
    return out;
  }

  rxDepth(): number {
    const u = this.u32;
    return (Atomics.load(u, this.rx + HEAD) - Atomics.load(u, this.rx + TAIL)) >>> 0;
  }

  /** Producer side of RX (host->GBA): write data, then store head. Returns words pushed. */
  pushRx(words: Uint32Array): number {
    const u = this.u32;
    const head = Atomics.load(u, this.rx + HEAD);
    const room = Math.max(0, RX_MAX_DEPTH - this.rxDepth());
    const n = Math.min(room, words.length);
    for (let i = 0; i < n; i++) u[this.rx + DATA + ((head + i) & this.rxMask)] = words[i];
    Atomics.store(u, this.rx + HEAD, (head + n) >>> 0);
    if (n < words.length) Atomics.add(u, this.rx + OVERRUN, words.length - n);
    return n;
  }

  ringStats() {
    const u = this.u32;
    return {
      txHead: Atomics.load(u, this.tx + HEAD), txTail: Atomics.load(u, this.tx + TAIL),
      txRingOverrun: Atomics.load(u, this.tx + OVERRUN),
      rxHead: Atomics.load(u, this.rx + HEAD), rxTail: Atomics.load(u, this.rx + TAIL),
      rxRingOverrun: Atomics.load(u, this.rx + OVERRUN),
    };
  }
}
