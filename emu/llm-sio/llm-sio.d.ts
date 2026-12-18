
// ---- llm-sio extension (appended by scripts/build-wasm.sh from emu/llm-sio/llm-sio.d.ts) ----
declare namespace mGBA {
  /** Profile ids for `_llmSioSetProfile`. */
  export const enum LlmSioProfile {
    Off = 0,
    Rp2040 = 1,
    SlowSlave = 2,
    Noisy = 3,
    Stale = 4,
    Unplug = 5,
    HostStall = 6,
  }

  export interface mGBAEmulator {
    /** Marks the host present. Returns the byte pointer of the LlmSioShared header (docs/m2/llm-sio.md). */
    _llmSioAttach(): number;
    /** Marks the host absent: SI high, ROM receives 0xFFFFFFFF. */
    _llmSioDetach(): void;
    _llmSioSetAttached(attached: number): void;
    /** Byte pointer of the GBA->host LlmRing (cap 65536 words). */
    _llmSioTxRingPtr(): number;
    /** Byte pointer of the host->GBA LlmRing (cap 4096 words, keep depth <= 128). */
    _llmSioRxRingPtr(): number;
    /** Byte pointer of LlmSioStats (10 x u32). */
    _llmSioStatsPtr(): number;
    /** Test hook: byte pointer of GBA EWRAM (0x02000000) in the heap, 0 before loadGame. */
    _llmSioEwramPtr(): number;
    /** id: LlmSioProfile. arg: PRNG seed, or frame count for Unplug. */
    _llmSioSetProfile(id: number, arg: number): void;
    /** Shared WASM heap view (exported for the SIO pump). */
    HEAPU32: Uint32Array;
  }
}
