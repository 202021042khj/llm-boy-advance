// M2-4 emulator page: mGBA WASM + llm-sio rings <-> Rust link (loopback in M2).
import { invoke } from "@tauri-apps/api/core";
import { Input } from "./input";
import { fitScreen } from "./layout";
import { SioPump } from "./link/pump";
import { H, SioRings } from "./link/sio-rings";

interface Emu {
  FS: {
    writeFile(p: string, d: Uint8Array): void;
    readdir(p: string): string[];
    unlink(p: string): void;
  };
  setCoreSettings(s: { autoSaveStateEnable?: boolean; restoreAutoSaveStateOnLoad?: boolean }): void;
  FSInit(): Promise<void>;
  filePaths(): { gamePath: string };
  loadGame(path: string): boolean;
  toggleInput(on: boolean): void;
  buttonPress(n: string): void;
  buttonUnpress(n: string): void;
  _llmSioAttach(): number;
  _llmSioEwramPtr(): number;
  _llmSioSetProfile(id: number, arg: number): void;
  getMainLoopTimingMode(): number;
  getMainLoopTimingValue(): number;
  HEAPU32: Uint32Array;
}

// Test ROM result struct (rom/sio-test, docs/m2/sio-test-rom.md): fixed EWRAM address.
const SIOT_MAGIC = 0x544f4953; // "SIOT"
const SIOT_DEFAULT_ADDR = 0x0203f000;
const T6_FIELDS = ["expected", "done", "mismatch", "min", "max", "startLow", "dataChanged", "early",
  "histUnder", "histOver", "rawLast", "rxLast"] as const;
const C_FIELDS = ["sent", "ok", "empty", "detached", "lost", "bad", "expect", "lastRx", "restarts", "t6Echo", "wdSiocnt"] as const;

// Main ROM link test result (rom/src/ui/linktest.c, docs/m3/link-test.md), same address.
const LBAL_MAGIC = 0x4c41424c; // "LBAL"
const LBAL_FIELDS = ["magic", "version", "size", "phase", "rttN", "rttMin", "rttMax", "rttSum", "rttTimeouts",
  "tputBytes", "tputFrames", "tputBps", "tputTxBytes", "echoBad", "runs", "chatQueued", "frame", "reserved"] as const;
const LS_FIELDS = ["state", "epoch", "hostSession", "frame", "wordsTotal", "nullRx", "invalRx", "ffTotal", "dupRx", "gapRx",
  "rxOverflow", "lqOverflow", "siRetryTotal", "siBurstEnd", "overlap", "probesForced", "wdResets",
  "pktsRx", "pktsDup", "pktsOoo", "crcErr", "lenErr", "magicErr", "naksTx", "naksRx", "rewinds", "rto", "pktsTx", "pktsRetx",
  "statusApplied", "statusRejected", "resyncs", "resyncOk", "linkLost", "nodevEnter", "nodevWords", "helloTx", "sessions",
  "stateChanges", "isrCount", "isrCyclesTotal", "isrCyclesMax", "pingsTx", "pongsRx", "oqCount", "oqSent", "oqAccepted", "lastMsgId", "ackRestored"] as const;

/** Reads the ROM's result struct from GBA EWRAM in the WASM heap (null if absent). */
function readRomResult(emu: Emu, gbaAddr: number): Record<string, unknown> | null {
  const base = emu._llmSioEwramPtr();
  const off = gbaAddr - 0x02000000;
  if (!base || off < 0 || off + 0x130 > 0x40000 || off & 3) return null;
  const w = (i: number) => Atomics.load(emu.HEAPU32, ((base + off) >>> 2) + i) >>> 0;
  if (w(0) === LBAL_MAGIC) {
    const lt: Record<string, unknown> = Object.fromEntries(LBAL_FIELDS.map((k, i) => [k, w(i)]));
    lt.link = Object.fromEntries(LS_FIELDS.map((k, i) => [k, w(LBAL_FIELDS.length + i)]));
    return { addr: gbaAddr, present: true, kind: "linktest", ...lt };
  }
  if (w(0) !== SIOT_MAGIC) return { addr: gbaAddr, magic: w(0), present: false };
  const t6 = (o: number) => ({
    ...Object.fromEntries(T6_FIELDS.map((k, i) => [k, w(o + i)])),
    hist: Array.from({ length: 16 }, (_, i) => w(o + 12 + i)), // hist[i] = count of (cal - expected) == i-8
  });
  return {
    addr: gbaAddr, present: true, version: w(1), size: w(2), phase: w(3), frame: w(4),
    calRaw: w(5), calK: w(6), t6Pass: w(7),
    a: t6(0x20 / 4), b: t6(0x90 / 4),
    c: Object.fromEntries(C_FIELDS.map((k, i) => [k, w(0x100 / 4 + i)])),
  };
}

const errors: string[] = [];
const profileLog: string[] = [];
const PROFILE_IDS: Record<string, number> = { off: 0, rp2040: 1, "slow-slave": 2, noisy: 3, stale: 4, unplug: 5, "host-stall": 6 };
const KEY_NAMES = new Set(["A", "B", "SELECT", "START", "RIGHT", "LEFT", "UP", "DOWN", "R", "L"]);

/**
 * M3 test hooks (docs/m3/t7.md). Timed by emulated frames (llm-sio emuFrames).
 *   profile: "name:arg@frame;..."  e.g. "slow-slave:7@0" or "unplug:180@1500"
 *   keys:    "frame:KEY[*n];..."   e.g. "120:SELECT;140:DOWN*9;240:A" (n presses 12 frames apart)
 * Keys go through the core's buttonPress like the keyboard does; nothing is written to GBA memory.
 */
function runTestHooks(emu: Emu, rings: SioRings, pump: SioPump, profile: string, keys: string) {
  type Ev = { f: number; run: () => void };
  const evs: Ev[] = [];
  for (const part of profile.split(";").map((x) => x.trim()).filter(Boolean)) {
    const m = /^([a-z0-9-]+)(?::(\d+))?(?:@(\d+))?$/.exec(part);
    if (!m || !(m[1] in PROFILE_IDS)) { errors.push(`bad profile ${part}`); continue; }
    const id = PROFILE_IDS[m[1]], arg = Number(m[2] ?? 1), f = Number(m[3] ?? 0);
    evs.push({ f, run: () => {
      profileLog.push(`${m[1]}:${arg}@${rings.field(H.emuFrames)}`);
      if (id === 6) pump.setHostStall(arg || 1); else { pump.setHostStall(0); emu._llmSioSetProfile(id, arg); }
    } });
  }
  for (const part of keys.split(";").map((x) => x.trim()).filter(Boolean)) {
    const m = /^(\d+):([A-Z]+)(?:\*(\d+))?$/.exec(part);
    if (!m || !KEY_NAMES.has(m[2])) { errors.push(`bad key ${part}`); continue; }
    const n = Number(m[3] ?? 1);
    for (let i = 0; i < n; i++) {
      const f = Number(m[1]) + i * 12, k = m[2][0] + m[2].slice(1).toLowerCase(); // "Select", "A", "Down"
      evs.push({ f, run: () => emu.buttonPress(k) });
      evs.push({ f: f + 4, run: () => emu.buttonUnpress(k) });
    }
  }
  evs.sort((a, b) => a.f - b.f);
  const f0 = rings.field(H.emuFrames);
  const tick = () => {
    const f = (rings.field(H.emuFrames) - f0) >>> 0;
    while (evs.length && evs[0].f <= f) evs.shift()!.run();
    if (evs.length) setTimeout(tick, 4);
  };
  tick();
}
// Keep the last console lines (mGBA/Emscripten print there) for the status report.
const consoleTail: string[] = [];
for (const k of ["log", "warn", "error"] as const) {
  const orig = console[k].bind(console);
  console[k] = (...a: unknown[]) => {
    const line = `${k}: ${a.map(String).join(" ")}`;
    if (!line.startsWith("log: fps ")) { consoleTail.push(line); if (consoleTail.length > 30) consoleTail.shift(); }
    orig(...a);
  };
}
const log = (m: string) => { console.log(m); document.getElementById("status")!.textContent = m; };
const $ = (id: string) => document.getElementById(id)!;
fitScreen();
window.addEventListener("resize", fitScreen);
window.addEventListener("error", (e) => errors.push(String(e.message)));
window.addEventListener("unhandledrejection", (e) => errors.push(String(e.reason)));

async function boot() {
  const t0 = performance.now();
  // public/mgba-loader.js imports the mGBA module (kept out of Vite's graph).
  const g = globalThis as any;
  if (!g.__lbaCreateMGBA) await new Promise((r) => window.addEventListener("lba-mgba-loaded", r, { once: true }));
  const createMGBA = g.__lbaCreateMGBA as (o: { canvas: HTMLCanvasElement }) => Promise<Emu>;
  const canvas = document.getElementById("screen") as HTMLCanvasElement;
  const emu: Emu = await createMGBA({ canvas });
  await emu.FSInit();
  const rom = new Uint8Array(await invoke<ArrayBuffer>("load_rom"));
  const romPath = `${emu.filePaths().gamePath}/llm-boy-advance.gba`;
  emu.FS.writeFile(romPath, rom);
  // mGBA-wasm defaults to periodic auto save states (IndexedDB, /autosave) restored on every
  // loadGame. That silently resumed the ROM mid-session from the previous run (old epoch,
  // old host_session, queued chat) against a freshly started host. The cartridge's own SRAM
  // is the only persistence the device has (spec: offline queue, epoch boot counter).
  emu.setCoreSettings({ autoSaveStateEnable: false, restoreAutoSaveStateOnLoad: false });
  const cfg0 = await invoke<{ sioProfile: string; keys: string }>("startup_config");
  const q0 = new URLSearchParams(location.search);
  const testKeys = q0.get("keys") ?? cfg0.keys;
  // Test runs (LBA_KEYS / ?keys) start from a defined state: no save state, no SRAM (.sav).
  const clearDir = (dir: string) => {
    try {
      for (const f of emu.FS.readdir(dir)) if (f !== "." && f !== "..") try { emu.FS.unlink(`${dir}/${f}`); } catch { /* dir */ }
    } catch { /* missing */ }
  };
  clearDir("/autosave");
  if (testKeys) { clearDir("/data/states"); clearDir("/data/saves"); }
  emu.toggleInput(false); // keyboard handled here (input.ts), not by SDL
  if (!emu.loadGame(romPath)) throw new Error("loadGame failed");
  const input = new Input(emu);
  input.bindButtons($("device"));
  input.onChange = (held) => {
    document.querySelectorAll<HTMLElement>("[data-key]").forEach((el) => el.classList.toggle("held", held.has(el.dataset.key as never)));
  };


  const rings = new SioRings(emu.HEAPU32, emu._llmSioAttach());
  const pump = new SioPump(rings);
  pump.start();
  runTestHooks(emu, rings, pump, q0.get("profile") ?? cfg0.sioProfile, testKeys);
  const bootMs = Math.round(performance.now() - t0);

  // Link LED (spec §7.1): error > data (rx/tx moved since last check, 15 Hz throttle) > off.
  // TODO(M3+): blink only on non-idle packets, approval pulse; M2 loopback has no packet layer.
  let lastWords = rings.field(H.words);
  setInterval(() => {
    const w = rings.field(H.words);
    const st = pump.counters.errors > 0 ? "error" : w !== lastWords ? "data" : "off";
    lastWords = w;
    const led = $("led");
    led.dataset.state = led.dataset.state === "data" && st === "data" ? "off" : st;
    $("link-text").textContent = st === "error" ? `Link: error (${pump.lastError})` : `Link: Emulator · ${pump.counters.rxWords} rx`;
  }, 1000 / 15);

  // fps meter: emulated frames (llm-sio emuFrames, emu-thread clock) per wall second.
  let lastF = rings.field(H.emuFrames), lastT = performance.now();
  setInterval(() => {
    const f = rings.field(H.emuFrames), t = performance.now();
    const fps = ((f - lastF) >>> 0) / ((t - lastT) / 1000);
    lastF = f; lastT = t;
    $("fps").textContent = `${fps.toFixed(1)} fps`;
    log(`fps ${fps.toFixed(2)} | sio words ${rings.field(H.words)} rxUnderrun ${rings.field(H.rxUnderrun)} | pumps ${pump.counters.pumps}`);
  }, 1000);

  // Self-report: LBA_REPORT_SECS env (via Rust) or ?report=N[&exit=0].
  const cfg = await invoke<{ reportSecs: number; reportExit: boolean; romResultAddr: number | null }>("startup_config");
  const q = new URLSearchParams(location.search);
  const secs = Number(q.get("report") ?? cfg.reportSecs) || 0;
  const exit = q.has("exit") ? q.get("exit") !== "0" : cfg.reportExit;
  if (secs > 0) {
    const f0 = rings.field(H.emuFrames), w0 = performance.now();
    setTimeout(async () => {
      const frames = (rings.field(H.emuFrames) - f0) >>> 0;
      const wall = (performance.now() - w0) / 1000;
      const st = Object.fromEntries(Object.entries(H).map(([k, i]) => [k, rings.field(i)]));
      const status = {
        crossOriginIsolated: globalThis.crossOriginIsolated === true,
        origin: location.origin,
        bootMs,
        windowSecs: +wall.toFixed(3),
        frames,
        fps: +(frames / wall).toFixed(3),
        installed: st.installed,
        hostAttached: st.hostAttached,
        sio: {
          words: st.words, txOverrun: st.txOverrun, rxUnderrun: st.rxUnderrun,
          aborted: st.aborted, extClockStall: st.extClockStall, detachedXfers: st.detachedXfers,
          lastLatency: st.lastLatency, loadDetaches: st.loadDetaches, noisyFlips: st.noisyFlips, staleRepeats: st.staleRepeats, ...rings.ringStats(),
        },
        pump: { ...pump.counters, lastError: pump.lastError, stalls: pump.stalls },
        profiles: profileLog,
        romResult: readRomResult(emu, cfg.romResultAddr ?? SIOT_DEFAULT_ADDR),
        mainLoop: [emu.getMainLoopTimingMode(), emu.getMainLoopTimingValue()],
        errors,
        console: consoleTail,
      };
      await invoke("report_status", { status, exit });
    }, secs * 1000);
  }
}

boot().catch(async (e) => {
  errors.push(String(e));
  log("boot failed: " + e);
  const cfg = await invoke<{ reportSecs: number; reportExit: boolean }>("startup_config").catch(() => null);
  if (cfg?.reportSecs) await invoke("report_status", { status: { bootFailed: true, errors, console: consoleTail }, exit: cfg.reportExit });
});
