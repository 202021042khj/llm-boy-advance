// M2-1 spike worker: receives a shared WebAssembly.Memory, writes via Atomics, notifies.
self.onmessage = (e) => {
  const v = new Int32Array(e.data.memory.buffer);
  Atomics.store(v, 1, 1234);
  Atomics.store(v, 0, 1);
  Atomics.notify(v, 0);
  self.postMessage({ ok: true, sabType: typeof SharedArrayBuffer, coi: self.crossOriginIsolated });
};
