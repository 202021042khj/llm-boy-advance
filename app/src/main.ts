// M2-4 emulator page: mGBA WASM + llm-sio rings <-> Rust link (loopback in M2).
import { invoke } from "@tauri-apps/api/core";
import { Input } from "./input";
import { fitScreen } from "./layout";
import { SioPump } from "./link/pump";
import { H, SioRings } from "./link/sio-rings";

interface Emu {
  FS: { writeFile(p: string, d: Uint8Array): void };
  FSInit(): Promise<void>;
  filePaths(): { gamePath: string };
  loadGame(path: string): boolean;
  toggleInput(on: boolean): void;
  buttonPress(n: string): void;
  buttonUnpress(n: string): void;
  _llmSioAttach(): number;
  getMainLoopTimingMode(): number;
  getMainLoopTimingValue(): number;
  HEAPU32: Uint32Array;
}

const errors: string[] = [];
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
  const cfg = await invoke<{ reportSecs: number; reportExit: boolean }>("startup_config");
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
          lastLatency: st.lastLatency, loadDetaches: st.loadDetaches, ...rings.ringStats(),
        },
        pump: { ...pump.counters, lastError: pump.lastError },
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
