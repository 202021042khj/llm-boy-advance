# M2-7 test report (spec §13 M2)

Date 2026-12-19, macOS arm64 (Apple Silicon), branch `dev` at `d5326d7`, `pnpm tauri dev` unless noted.
Rebuilt first: `build-rom.sh`, `build-sio-test.sh`, `build-wasm.sh`, `app pnpm build` (all rc=0).

## Summary

| # | criterion | result | numbers |
|---|---|---|---|
| 1 | M1 ROM at 60 fps for 60 s, COI, command round trip | **PASS** | 3600 frames / 60.001 s = **59.999 fps** (≥59.5); `crossOriginIsolated:true`; 3602 `link_pump` round trips, 0 errors; `report_status` reached Rust |
| 2 | T6 1,000 words: start→IRQ 2048 @256 kHz, 256 @2 MHz | **PASS** | A: done 1000, min=max=2048, hist[8]=1000, mismatch 0; B: done 1000, min=max=256, hist[8]=1000, mismatch 0; startLow/dataChanged/early 0 in both; `t6Pass 1`; `sio.lastLatency 2048` |
| 3 | Loopback 1 min: word loss 0, TX ring overrun 0, no sync `MAIN_THREAD_EM_ASM` on emu thread | **PASS** | 60 s: c.ok 451,323, c.lost 0, c.bad 0, c.restarts 0; sio.txOverrun 0, txRingOverrun 0, rxRingOverrun 0, pump.rxDropped 0; grep clean (below) |
| 4 | minimize/hidden + `host-stall` 3 s | **not tested** | out of scope for this step (no UI hook for `stalledUntil` yet) |

M1 regression: `./scripts/test-all.sh` → `test-all PASSED` (all 9 stages). It rewrote only the timestamp in `docs/m1/budget-report.md`, and that change was reverted.

## Evidence

### C1: M1 ROM, `LBA_ROM=<abs>/rom/llm-boy-advance.gba LBA_REPORT_SECS=60`
```
LBA_STATUS {"bootMs":42,"console":[],"crossOriginIsolated":true,"errors":[],"fps":59.999,"frames":3600,"hostAttached":1,"installed":1,"link":{"backend":"loopback","pending":0,"pumps":3602,"wordsIn":0,"wordsOut":0},"mainLoop":[1,1],"origin":"http://localhost:1420","pump":{"errors":0,"lastError":"","maxBatch":0,"pumps":3602,"rxDropped":0,"rxWords":0,"txWords":0},"romResult":{"addr":33812480,"magic":0,"present":false},"sio":{"aborted":0,"detachedXfers":0,"extClockStall":0,"lastLatency":0,"loadDetaches":1,"rxHead":0,"rxRingOverrun":0,"rxTail":0,"rxUnderrun":0,"txHead":0,"txOverrun":0,"txRingOverrun":0,"txTail":0,"words":0},"windowSecs":60.001}
```

### C2 + C3: SIO test ROM, `LBA_ROM=<abs>/rom/sio-test.gba LBA_REPORT_SECS=60`
```
LBA_STATUS {"bootMs":43,"console":[],"crossOriginIsolated":true,"errors":[],"fps":59.982,"frames":3599,"hostAttached":1,"installed":1,"link":{"backend":"loopback","pending":761,"pumps":3602,"wordsIn":454213,"wordsOut":453452},"mainLoop":[1,1],"origin":"http://localhost:1420","pump":{"errors":0,"lastError":"","maxBatch":350,"pumps":3602,"rxDropped":0,"rxWords":453452,"txWords":454213},"romResult":{"a":{"dataChanged":0,"done":1000,"early":0,"expected":2048,"hist":[0,0,0,0,0,0,0,0,1000,0,0,0,0,0,0,0],"histOver":0,"histUnder":0,"max":2048,"min":2048,"mismatch":0,"rawLast":2092,"rxLast":1509950330,"startLow":0},"addr":33812480,"b":{"dataChanged":0,"done":1000,"early":0,"expected":256,"hist":[0,0,0,0,0,0,0,0,1000,0,0,0,0,0,0,0],"histOver":0,"histUnder":0,"max":256,"min":256,"mismatch":0,"rawLast":300,"rxLast":1509949719,"startLow":0},"c":{"bad":0,"detached":0,"empty":170,"expect":451323,"lastRx":2768691962,"lost":0,"ok":451323,"restarts":0,"sent":452213,"t6Echo":720,"wdSiocnt":0},"calK":44,"calRaw":2092,"frame":3581,"phase":4,"present":true,"size":304,"t6Pass":1,"version":1},"sio":{"aborted":0,"detachedXfers":0,"extClockStall":0,"lastLatency":2048,"loadDetaches":0,"rxHead":453452,"rxRingOverrun":0,"rxTail":453324,"rxUnderrun":890,"txHead":454213,"txOverrun":0,"txRingOverrun":0,"txTail":454213,"words":454213},"windowSecs":60.001}
```
Accounting: Rust wordsIn 454,213 = wordsOut 453,452 + pending 761. JS rxWords 453,452 = Rust wordsOut, rxDropped 0. TX ring fully drained (txHead = txTail). ROM c.sent + 2,000 (A/B) = sio.words. Each word goes ROM → Rust → ROM exactly once, so word loss is 0.

### C3 grep (`MAIN_THREAD_EM_ASM` on the emu thread)
- `emu/llm-sio/*.{c,h}`: no `EM_ASM`, `EM_JS`, `MAIN_THREAD`, `emscripten_*`, `printf` or mLOG. The emu-thread code is atomics only.
- `app/src/**`: no `EM_ASM`/`MAIN_THREAD`. The core APIs used are `FSInit`, `loadGame`, `toggleInput`, `buttonPress/Unpress`, and the `_llmSio*` exports. **No** `addCoreCallbacks` and **no** `setLogCallback`.
- `third_party/mgba/src/platform/wasm/main.c`: the only `MAIN_THREAD_EM_ASM` sites are `wrapped_log` (l.150, used only when `setLogCallback` is set) and the `DEFINE_WRAPPER` core callbacks (l.178, installed only by `addCoreCallbacks`). We call neither, so these paths are not active. The other `EM_ASM` (l.546, 700, 828, 1080, 1218, 1295) run on the main thread (setup/resize/settings).
- Residual: without a log callback, `_log` does `printf` from the emu thread for messages that pass `logFilter`. Emscripten proxies stdout writes from a pthread to the main thread. `console:[]` was empty in every run, so no such log fired. It would only matter if mGBA logged a warning/error at runtime.

## Pending-queue analysis (loopback backlog)
- Dev, 60 s: `link.pending` = **761** (632 in the 8 s smoke in sio-test-rom.md). It is bounded, not growing ~80/s. The ROM sends 454,213/60 ≈ **7,570 words/s**. The pump budget is room ≤128 per tick × ~60 ticks/s ≈ 7,680 words/s, so there is only ~1.5 % headroom. The backlog appears in the first seconds (A/B echo of 2,000 words + boot) and then stays roughly flat. `c.empty` (170) and `sio.rxUnderrun` (890) are small.
- **Built binary (tauri://, debug Rust), 20 s: pending = 27,982 and growing ≈1,400 words/s; `c.empty` 27,300, `rxUnderrun` 28,133.** Average delivery fell to ~101 words/pump (120,928 / 1,193), below the ROM rate of 124 words/frame. The RX ring also runs dry inside frames, so the cause is tick timing/IPC latency in that build, not drops. Even here, loss is 0: lost 0, bad 0, rxDropped 0, all ring overruns 0.
- **No fix made.** The 128-word RX lead-depth cap is a spec requirement (§9.4 #6, spec line 2499: urgent packets must not sit behind bulk data; P1 worst-case latency ≈2 frames). Raising it is a design change, not a small, clearly correct fix. The test ROM saturates the link back to back at 256 kHz. The real LBA-Link v1 rate (M3 target ≥10 KB/s ≈ 2,560 words/s) is well under the budget.
- Follow-up for M3: (a) measure per-tick room delivery and IPC latency in the built app, (b) if needed, pump on a timer in addition to rAF or allow a second round trip per frame (keeping depth ≤128). The cap stays.

## Production-like path (`pnpm tauri build --debug --no-bundle`, then run the binary)
`LBA_ROM=<abs>/rom/sio-test.gba LBA_REPORT_SECS=20 app/src-tauri/target/debug/llm-boy-advance` (cwd `/tmp`):
```
origin "tauri://localhost", crossOriginIsolated true, fps 59.947 (1199 frames / 20.001 s), errors []
t6Pass 1; a min=max=2048 x1000; b min=max=256 x1000
c: sent 147037, ok 118904, lost 0, bad 0, empty 27300, restarts 0
sio: txOverrun 0, txRingOverrun 0, rxRingOverrun 0; pump rxDropped 0, errors 0
link: pending 27982, wordsIn 148910, wordsOut 120928
```
The SAB shim works under `tauri://`, and ROM loading via the absolute `LBA_ROM` path works in the built binary. The default ROM path is still baked from `CARGO_MANIFEST_DIR` (dev-only, M4 bundles it). The pending growth is covered above.

## Fixes made
None. No code changes in this step.

## Not tested / risks
- Criterion 4 (minimize/hidden, `host-stall` 3 s): not run. The hidden-window 16 ms timer exists but has not been exercised.
- Windows / WebView2 (incl. `build-wasm.ps1`), release (`--release`) build, bundled ROM resource.
- Real GBA hardware (T6 calibration assumption, Halt with IME=0).
- Loopback backlog growth in the built app at saturation rate (above).
- mGBA emu-thread `printf` for log messages: proxied to the main thread if mGBA ever logs at runtime. None was observed.
