# M2-4 App: mGBA WASM in Tauri + llm-sio pump + Rust link

## Files
| file | role |
|---|---|
| `app/index.html` | canvas `#screen` (240×160, shown 3×), status line |
| `app/public/mgba-loader.js` | imports `/mgba/mgba.wrapper.js` outside Vite's module graph (Vite dev refuses `import` of `public/` files from `src/`) and sets `globalThis.__lbaCreateMGBA` |
| `app/src/main.ts` | boot: create module → `FSInit` → `invoke("load_rom")` → `FS.writeFile(/data/games/llm-boy-advance.gba)` → `toggleInput(false)` → `loadGame` → `_llmSioAttach` → pump; fps meter; status report |
| `app/src/link/sio-rings.ts` | `SioRings`: header/ring views on `HEAPU32`, `drainTx`, `pushRx` (Atomics ordering per llm-sio.md) |
| `app/src/link/pump.ts` | `SioPump`: one `link_pump` round trip in flight; rAF tick + 16 ms timer while `document.hidden` |
| `app/src/input.ts` | keyboard → `buttonPress/Unpress`; ignores `e.repeat`; releases all on `blur` / hidden |
| `app/src-tauri/src/lib.rs` | commands `link_pump`, `load_rom`, `startup_config`, `report_status` |
| `app/src-tauri/src/link/{mod,loopback}.rs` | `LinkBackend` trait, `LinkState` (Mutex + counters), raw codec, `Loopback` mock + unit tests |

Spike-only `ping`/`stream`/`report_spike` and `public/spike-worker.js` were removed (results stay in spike-coop-coep.md).

## Data flow
```
ROM ─SIO NORMAL_32─ llm-sio.c (emu pthread)
      │ TX ring (GBA→host, 65536)     ▲ RX ring (host→GBA, 4096; JS keeps depth ≤128)
      ▼                                │
 main thread SioPump.tick()  (rAF, or 16 ms timer when hidden; skipped while a round trip is in flight)
   drainTx: Atomics.load(head) → read data → Atomics.store(tail)       (≤4096 words/batch)
   room = 128 − rxDepth
   invoke("link_pump", Uint8Array [u32 room][u32 tx…])  ── raw InvokeBody, LE
      ▼
 Rust link_pump → LinkState.pump(tx, room) → Box<dyn LinkBackend> (M2: Loopback)
      ▼  raw Response [u32 rx…] (≤ room)
   pushRx: write data → Atomics.store(head); excess counted in ring `overrun` + pump.rxDropped
```
- The emu thread never calls JS and JS never blocks on or calls into the emu thread for the link; only atomic loads/stores on the shared heap. (The `_llmSio*` exports only do atomic stores.) Keys use the core's own `buttonPress` cwrap, as gbajs3 does.
- `Loopback` queues words that don't fit in `room` and hands them out on later pumps, so nothing is dropped on the Rust side.
- M3: implement `LinkBackend` for the protocol bridge (EmuHook) and swap it in `LinkState::new`. JS and the command stay the same.
- The pump sends an empty request every tick even with no TX (room report), so `link.pumps` doubles as an IPC liveness counter (~60/s).

## ROM loading
`load_rom` reads `$LBA_ROM` or `<repo>/rom/llm-boy-advance.gba` (path baked from `CARGO_MANIFEST_DIR` at compile time) and returns raw bytes. Dev-only until packaging (M4 will bundle it as a resource). Build the ROM first with `./scripts/build-rom.sh`.

## fps meter
mGBA's `videoFrameEndedCallback` goes through a synchronous `MAIN_THREAD_EM_ASM` on the emu thread, so it is **not** used. Instead llm-sio publishes `emuFrames` (header word 11 = emulated cycles / 280896) from its 2048-cycle SI event; `main.ts` logs `fps …` (emulated frames per wall second) to the console and the status line once per second.

## Status report (for the M2 test step)
- Env: `LBA_REPORT_SECS=N` (Rust `startup_config`) → after N s from boot, JS calls `report_status`, which prints one stdout line `LBA_STATUS {json}` and exits. `LBA_REPORT_EXIT=0` keeps the app running.
- Browser/dev URL alternative: `?report=N[&exit=0]`.
- Fields: `crossOriginIsolated`, `origin`, `bootMs`, `windowSecs`, `frames`, `fps` (over the window), `installed`, `hostAttached`, `sio{words, txOverrun, rxUnderrun, aborted, extClockStall, detachedXfers, lastLatency, loadDetaches, tx/rx head/tail, ring overruns}`, `pump{pumps, txWords, rxWords, rxDropped, errors, maxBatch, lastError}`, `link{backend, pending, pumps, wordsIn, wordsOut}` (added by Rust), `mainLoop`, `errors`, `console` (last 30 console lines captured after main.ts loads).
- Example: `cd app && LBA_REPORT_SECS=60 timeout 300 pnpm tauri dev | grep LBA_STATUS`

## Smoke (2026-12-19, macOS arm64, dev)
```
LBA_STATUS {"bootMs":35,"console":[],"crossOriginIsolated":true,"errors":[],"fps":59.895,"frames":599,"hostAttached":1,"installed":1,"link":{"backend":"loopback","pending":0,"pumps":601,"wordsIn":0,"wordsOut":0},"mainLoop":[1,1],"origin":"http://localhost:1420","pump":{"errors":0,"lastError":"","maxBatch":0,"pumps":601,"rxDropped":0,"rxWords":0,"txWords":0},"sio":{"aborted":0,"detachedXfers":0,"extClockStall":0,"lastLatency":0,"loadDetaches":0,"rxHead":0,"rxRingOverrun":0,"rxTail":0,"rxUnderrun":0,"txHead":0,"txOverrun":0,"txRingOverrun":0,"txTail":0,"words":0},"windowSecs":10.001}
```

## Not verified
- 60 s fps, 1-minute loopback, T6, host-stall/minimize (M2 test step).
- Loopback with real traffic: the M1 ROM does no SIO (`sio.words = 0`); a SIO-sending ROM (test ROM) is needed.
- Built binary (`tauri://`) and Windows WebView2; `host-stall` profile hook (`SioPump.stalledUntil`) is not wired to a UI yet.
- Audio, save persistence (`FSSync`), pause/fast-forward, `link_paused`.
