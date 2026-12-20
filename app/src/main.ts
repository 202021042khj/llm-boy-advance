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
    readFile(p: string): Uint8Array;
    unlink(p: string): void;
  };
  setCoreSettings(s: { autoSaveStateEnable?: boolean; restoreAutoSaveStateOnLoad?: boolean }): void;
  FSInit(): Promise<void>;
  filePaths(): { gamePath: string };
  loadGame(path: string): boolean;
  toggleInput(on: boolean): void;
  screenshot(fileName?: string): boolean;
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

// M4 chat result (rom/src/ui/chat.c, docs/m4/headless.md): fixed EWRAM address, u32 fields + UTF-8 tail.
const LBAH_ADDR = 0x0203f400;
const LBAH_MAGIC = 0x4841424c; // "LBAH"
const LBAH_FIELDS = ["magic", "version", "frame", "scene", "linkState", "modelsRx", "modelSelected", "turnsSent", "accepts",
  "turnEnds", "lastReason", "stopsSent", "stoppedShown", "blocksRx", "linesRx", "appendsRx", "bytesRx", "statusRx", "lastState",
  "errorsRx", "focus", "oskLayer", "inputLen", "commitsRx", "composeRx", "histDone", "osk", "reserved",
  // M5: tool cards, approval sheet counters, agent mode
  "cardsRx", "approvalsRx", "apprSent", "apprResults", "apprCancels", "apprRejected", "apprState", "mode"] as const;
function readChatResult(emu: Emu): Record<string, unknown> | null {
  const base = emu._llmSioEwramPtr();
  if (!base) return null;
  const off = LBAH_ADDR - 0x02000000;
  const w = (i: number) => Atomics.load(emu.HEAPU32, ((base + off) >>> 2) + i) >>> 0;
  if (w(0) !== LBAH_MAGIC) return { present: false };
  const r: Record<string, unknown> = Object.fromEntries(LBAH_FIELDS.map((k, i) => [k, w(i)]));
  const bytes = new Uint8Array(emu.HEAPU32.buffer, base + off + LBAH_FIELDS.length * 4, 4 * 64);
  const take = (o: number) => { const b = bytes.slice(o, o + 128); const n = b.indexOf(0); return new TextDecoder().decode(b.slice(0, n < 0 ? 128 : n)); };
  r.lastLine = take(0); r.title = take(128);
  return r;
}

/** Reads the ROM's result struct from GBA EWRAM in the WASM heap (null if absent). */
function readRomResult(emu: Emu, gbaAddr: number): Record<string, unknown> | null {
  const base = emu._llmSioEwramPtr();
  const off = gbaAddr - 0x02000000;
  if (!base || off < 0 || off + 0x130 > 0x40000 || off & 3) return null;
  const w = (i: number) => Atomics.load(emu.HEAPU32, ((base + off) >>> 2) + i) >>> 0;
  if (w(0) === LBAL_MAGIC) {
    const lt: Record<string, unknown> = Object.fromEntries(LBAL_FIELDS.map((k, i) => [k, w(i)]));
    lt.link = Object.fromEntries(LS_FIELDS.map((k, i) => [k, w(LBAL_FIELDS.length + i)]));
    // M7+ DirectSound BGM numbers (rom/src/ui/linktest.c, after LinkStats)
    const so = LBAL_FIELDS.length + LS_FIELDS.length;
    lt.snd = { tickAvg: w(so), tickMax: w(so + 1), voicesMax: w(so + 2) & 0xffff, dsOn: w(so + 2) >>> 16, mixRate: w(so + 3), mixMax: w(so + 4) };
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
 *   keys:    "frame:KEY[*n][~hold];..."   e.g. "120:SELECT;140:DOWN*9;240:A;900:B~40" (n presses 12 frames apart)
 * Keys go through the core's buttonPress like the keyboard does; nothing is written to GBA memory.
 */
function runTestHooks(emu: Emu, rings: SioRings, pump: SioPump, profile: string, keys: string, input = "") {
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
    const m = /^(\d+):([A-Z]+)(?:\*(\d+))?(?:~(\d+))?$/.exec(part);   // M4: "~n" holds n frames
    if (!m || !KEY_NAMES.has(m[2])) { errors.push(`bad key ${part}`); continue; }
    const n = Number(m[3] ?? 1), hold = Number(m[4] ?? 4);
    for (let i = 0; i < n; i++) {
      const f = Number(m[1]) + i * 12, k = m[2][0] + m[2].slice(1).toLowerCase(); // "Select", "A", "Down"
      evs.push({ f, run: () => emu.buttonPress(k) });
      evs.push({ f: f + hold, run: () => emu.buttonUnpress(k) });
    }
  }
  // M4: "frame:text|frame:text" -> ime_commit (the PC keyboard path, spec §8.8.6)
  for (const part of input.split("|").filter(Boolean)) {
    const m = /^(\d+):([\s\S]*)$/.exec(part);
    if (!m) { errors.push(`bad input ${part}`); continue; }
    evs.push({ f: Number(m[1]), run: () => { invoke<boolean>("ime_commit", { text: m[2] }).then((ok) => profileLog.push(`input@${rings.field(H.emuFrames)}:${ok}`)); } });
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

/**
 * M7 soak driver (scripts/test-m7-soak.sh, LBA_SOAK=1): keeps agent turns going for the whole
 * run. Sends a message through the PC-input path, presses START, presses A when the approval
 * sheet is armed (AP_ARMED), and starts the next turn ~1.5 s after TURN_END. Every 60 s it
 * prints one LBA_SOAK sample (emulated frames, fps, chat counters, Rust link counters).
 * Keys go through buttonPress like the keyboard; nothing is written to GBA memory.
 */
function runSoak(emu: Emu, rings: SioRings, pump: SioPump, startFrame: number) {
  const t0 = performance.now();
  const press = (k: string) => { emu.buttonPress(k); setTimeout(() => emu.buttonUnpress(k), 70); };
  const st = { phase: "boot", t: performance.now(), turns: 0, approvals: 0, stalls: 0, lastEnds: 0, lastAppr: -1,
    sent0: 0, commitRejected: 0, recoveries: 0, shots: 0 };
  // Stall: log the ROM state + screen (first 5) as LBA_SOAK {stall}, then recover the way a user
  // would: one A press (opens the OSK / focuses the input), then type again. Never B (B-release
  // in chat opens the model screen, which is what kept run 1 stuck).
  const recover = (why: string, c: Record<string, number>, now: number) => {
    st.recoveries++;
    if (st.shots < 5) {
      st.shots++;
      void invoke("soak_sample", { sample: { stall: why, wallSecs: +((now - t0) / 1000).toFixed(1), state: c, driver: { ...st }, screenshot: screenshotPng(emu) } });
    }
    press("A"); st.phase = "idle"; st.t = now;
  };
  const msgs = ["Read hello.txt and edit it.", "hello.txt 를 읽고 고쳐 주세요.", "hello.txt を読んで直して。"];
  setInterval(() => {
    const c = readChatResult(emu) as Record<string, number> | null;
    if (!c || !c.magic) return;
    const now = performance.now();
    if (st.phase === "boot") {
      if (rings.field(H.emuFrames) < startFrame) return;
      st.phase = "idle"; st.lastEnds = c.turnEnds; st.t = now - 2000;
    }
    if (st.phase === "idle" && now - st.t > 1500) {
      // type the message, then START only once the ROM shows it in the input field
      void invoke<boolean>("ime_commit", { text: msgs[st.turns % msgs.length] }).then((ok) => { if (!ok) st.commitRejected++; });
      st.phase = "typed"; st.t = now; st.turns++; st.sent0 = c.turnsSent;
    } else if (st.phase === "typed") {
      if (c.inputLen > 0) { press("Start"); st.phase = "turn"; st.t = now; }
      else if (now - st.t > 5000) recover("input stayed empty after ime_commit", c, now);
    } else if (st.phase === "turn") {
      if (c.apprState === 3 && st.lastAppr !== c.approvalsRx) { st.lastAppr = c.approvalsRx; st.approvals++; press("A"); }
      if (c.turnEnds !== st.lastEnds) { st.lastEnds = c.turnEnds; st.phase = "idle"; st.t = now; }
      else if (c.turnsSent === st.sent0 && now - st.t > 5000) recover("START did not send the message", c, now);
      else if (now - st.t > 90_000) { st.stalls++; recover("no TURN_END in 90 s", c, now); }
    }
  }, 200);
  let f0 = rings.field(H.emuFrames), minFps = 1e9, lastF = f0, lastT = t0, slowSecs = 0;
  setInterval(() => {
    const f = rings.field(H.emuFrames), t = performance.now();
    const fps = ((f - lastF) >>> 0) / ((t - lastT) / 1000);
    lastF = f; lastT = t;
    minFps = Math.min(minFps, fps); if (fps < 55) slowSecs++;
  }, 1000);
  setInterval(() => {
    const f = rings.field(H.emuFrames), t = performance.now();
    const c = readChatResult(emu) as Record<string, unknown> | null;
    const sample = {
      wallSecs: +((t - t0) / 1000).toFixed(1), frames: (f - f0) >>> 0, minFps1s: +minFps.toFixed(2), slowSecs,
      sio: { words: rings.field(H.words), rxUnderrun: rings.field(H.rxUnderrun), noisyFlips: rings.field(H.noisyFlips), txOverrun: rings.field(H.txOverrun) },
      pump: { ...pump.counters },
      driver: { turns: st.turns, approvals: st.approvals, stalls: st.stalls, phase: st.phase, commitRejected: st.commitRejected, recoveries: st.recoveries },
      chat: c ? { scene: c.scene, focus: c.focus, osk: c.osk, inputLen: c.inputLen, accepts: c.accepts, commitsRx: c.commitsRx, apprState: c.apprState,
        busy: (c.reserved as number) & 0xff, overlay: ((c.reserved as number) >> 8) & 0xff, chipState: ((c.reserved as number) >> 16) & 0xff, lastState: c.lastState, linkState: c.linkState, turnsSent: c.turnsSent, turnEnds: c.turnEnds, appendsRx: c.appendsRx, bytesRx: c.bytesRx,
        cardsRx: c.cardsRx, approvalsRx: c.approvalsRx, apprResults: c.apprResults, errorsRx: c.errorsRx } : null,
      errors: errors.length,
    };
    minFps = 1e9;
    void invoke("soak_sample", { sample });
  }, 60_000);
}
/** PNG (data URL) of the 240x160 screen canvas for reports. */
/** PNG (data URL) of the 240x160 frame: the core's own screenshot (the WebGL canvas reads back black). */
function screenshotPng(emu: Emu): string | null {
  try {
    const name = "lba-status.png";
    if (!emu.screenshot(name)) return null;
    const bytes = emu.FS.readFile(`/data/screenshots/${name}`);
    let bin = "";
    for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return `data:image/png;base64,${btoa(bin)}`;
  } catch { return null; }
}

/**
 * PC typing mode (spec §7.1, §8.8.6): F1 toggles. While on, a hidden textarea receives the
 * keyboard and the OS IME; composition goes out as ime_compose (preedit), committed text as
 * ime_commit, Backspace as KEY BS. Enter presses START (send). Arrows stay on the joypad.
 * Rust forwards only while the ROM focus is a text field.
 */
function setupPcTyping(emu: Emu, input: Input) {
  const ta = document.createElement("textarea");
  ta.id = "ime"; ta.setAttribute("aria-label", "PC typing");
  Object.assign(ta.style, { position: "fixed", left: "-1000px", top: "0", width: "10px", height: "10px", opacity: "0" });
  document.body.appendChild(ta);
  let on = false, composing = false;
  const badge = document.getElementById("link-text")!;
  const set = (v: boolean) => { on = v; input.setTextMode(v); if (v) ta.focus(); else ta.blur(); badge.dataset.typing = v ? "1" : ""; document.body.classList.toggle("pc-typing", v); };
  window.addEventListener("keydown", (e) => { if (e.code === "F1" && e.isTrusted) { e.preventDefault(); set(!on); } }, true);
  ta.addEventListener("compositionstart", () => { composing = true; });
  ta.addEventListener("compositionupdate", (e) => { void invoke("ime_compose", { text: e.data ?? "" }); });
  ta.addEventListener("compositionend", (e) => {
    composing = false;
    void invoke("ime_compose", { text: "" });
    if (e.data) void invoke("ime_commit", { text: e.data });
    ta.value = "";
  });
  ta.addEventListener("input", (e) => {
    const ie = e as InputEvent;
    if (composing || ie.isComposing) return;
    if (ie.inputType === "insertText" && ie.data) void invoke("ime_commit", { text: ie.data });
    ta.value = "";
  });
  ta.addEventListener("keydown", (e) => {
    if (!on || composing || e.isComposing) return;
    if (e.code === "Backspace") { e.preventDefault(); void invoke("ime_key", { code: 0x08 }); }
    else if (e.code === "Enter") { e.preventDefault(); emu.buttonPress("Start"); setTimeout(() => emu.buttonUnpress("Start"), 80); }
    else if (e.code === "Escape") { e.preventDefault(); set(false); }
  });
  document.getElementById("settings-btn")?.addEventListener("click", () => { void invoke("open_settings"); });
  // M6: desktop locale → first-boot ROM UI language (CAPS_ACK ui_lang_hint)
  void invoke("set_locale_hint", { lang: navigator.language || "en" }).catch(() => {});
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
  const cfg0 = await invoke<{ sioProfile: string; keys: string; input: string; soak: boolean }>("startup_config");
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
  runTestHooks(emu, rings, pump, q0.get("profile") ?? cfg0.sioProfile, testKeys, cfg0.input);
  setupPcTyping(emu, input);
  if (cfg0.soak) runSoak(emu, rings, pump, 900);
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
        viewport: { w: window.innerWidth, h: window.innerHeight, bare: document.body.classList.contains("bare"), scale: document.getElementById("scale")?.textContent },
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
        chat: readChatResult(emu),
        screenshot: screenshotPng(emu),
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
