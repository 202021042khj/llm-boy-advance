// LLM Boy Advance: SharedArrayBuffer shim (see docs/m2/wasm-build.md).
// Tauri tauri:// on macOS WebKit hides the global SharedArrayBuffer constructor
// even when cross-origin isolated. Emscripten pthread code references it by name.
// Injected with --pre-js, so it runs in the main module AND in every pthread
// worker (workers re-import the same mgba.js).
if (typeof SharedArrayBuffer === "undefined" && typeof WebAssembly !== "undefined") {
  try {
    globalThis.SharedArrayBuffer = new WebAssembly.Memory({ initial: 1, maximum: 1, shared: true }).buffer.constructor;
  } catch (e) { /* not isolated: leave undefined, pthread init will report */ }
}
