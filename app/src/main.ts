// M2-1 spike: COOP/COEP + IPC check. Reports to Rust `report_spike`, which prints and exits.
import { invoke, Channel } from "@tauri-apps/api/core";

const warnings: string[] = [];
const origWarn = console.warn;
console.warn = (...args: unknown[]) => {
  warnings.push(args.map(String).join(" "));
  origWarn(...args);
};

async function run() {
  const r: Record<string, unknown> = {
    origin: location.origin,
    crossOriginIsolated: globalThis.crossOriginIsolated === true,
    sabType: typeof SharedArrayBuffer,
    isSecureContext: globalThis.isSecureContext,
    ua: navigator.userAgent,
  };
  const errors: string[] = [];
  try {
    const sab = new SharedArrayBuffer(1024);
    const v = new Int32Array(sab);
    Atomics.store(v, 0, 42);
    r.sabOk = Atomics.load(v, 0) === 42;
  } catch (e) { r.sabOk = false; errors.push("sab: " + e); }

  try {
    const mem = new WebAssembly.Memory({ initial: 1, maximum: 2, shared: true });
    r.wasmSharedMemory = true;
    r.wasmSharedBufferCtor = Object.prototype.toString.call(mem.buffer);
    const v = new Int32Array(mem.buffer);
    Atomics.store(v, 0, 7);
    r.wasmSharedAtomicsOk = Atomics.load(v, 0) === 7;
  } catch (e) { r.wasmSharedMemory = false; errors.push("wasmShared: " + e); }

  // Fallback polyfill for WKWebView on tauri:// where the global ctor is hidden.
  if (typeof SharedArrayBuffer === "undefined") {
    try {
      const ctor = new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true }).buffer.constructor;
      (globalThis as any).SharedArrayBuffer = ctor;
      const v = new Int32Array(new (globalThis as any).SharedArrayBuffer(64));
      Atomics.store(v, 0, 9);
      r.sabPolyfillOk = Atomics.load(v, 0) === 9;
    } catch (e) { r.sabPolyfillOk = false; errors.push("sabPolyfill: " + e); }
  }

  try {
    const mem = new WebAssembly.Memory({ initial: 1, maximum: 2, shared: true });
    const w = new Worker("/spike-worker.js");
    const reply = await new Promise<any>((res, rej) => {
      w.onmessage = (e) => res(e.data);
      w.onerror = (e) => rej(new Error("worker error: " + e.message));
      w.postMessage({ memory: mem });
      setTimeout(() => rej(new Error("worker timeout")), 3000);
    });
    const v = new Int32Array(mem.buffer);
    r.workerSharedOk = Atomics.load(v, 1) === 1234;
    r.workerSabType = reply.sabType;
    r.workerCoi = reply.coi;
    w.terminate();
  } catch (e) { r.workerSharedOk = false; errors.push("worker: " + e); }
  r.perfNowRes = (() => { const a = performance.now(); let b = a; while (b === a) b = performance.now(); return +(b - a).toFixed(4); })();

  try {
    const res = await fetch(location.href, { cache: "no-store" });
    r.pageCoop = res.headers.get("cross-origin-opener-policy");
    r.pageCoep = res.headers.get("cross-origin-embedder-policy");
  } catch (e) { errors.push("headerfetch: " + e); }

  try {
    r.ping = await invoke<number>("ping", { n: 41 });
    const t: number[] = [];
    for (let i = 0; i < 200; i++) {
      const s = performance.now();
      await invoke<number>("ping", { n: i });
      t.push(performance.now() - s);
    }
    t.sort((a, b) => a - b);
    r.pingP50ms = +t[100].toFixed(3);
    r.pingP99ms = +t[198].toFixed(3);
  } catch (e) { errors.push("ping: " + e); }

  try {
    const got: number[] = [];
    const done = new Promise<void>((resolve) => {
      const ch = new Channel<number>();
      ch.onmessage = (m) => { got.push(m); if (got.length === 5) resolve(); };
      invoke("stream", { onEvent: ch, count: 5 }).catch((e) => errors.push("stream: " + e));
    });
    await Promise.race([done, new Promise((res) => setTimeout(res, 3000))]);
    r.channelCount = got.length;
    r.channelData = got;
  } catch (e) { errors.push("channel: " + e); }

  r.postMessageFallback = warnings.some((w) => /postMessage/i.test(w));
  r.warnings = warnings;
  r.errors = errors;
  document.getElementById("out")!.textContent = JSON.stringify(r, null, 2);
  await invoke("report_spike", { json: JSON.stringify(r) });
}

run();
