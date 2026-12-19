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
- Fields: `crossOriginIsolated`, `origin`, `bootMs`, `windowSecs`, `frames`, `fps` (over the window), `installed`, `hostAttached`, `sio{words, txOverrun, rxUnderrun, aborted, extClockStall, detachedXfers, lastLatency, loadDetaches, tx/rx head/tail, ring overruns}`, `pump{pumps, txWords, rxWords, rxDropped, errors, maxBatch, lastError}`, `link{backend, pending, pumps, wordsIn, wordsOut}` (added by Rust), `romResult` (test ROM result struct from EWRAM, `LBA_ROM_RESULT_ADDR`, default 0x0203F000; see sio-test-rom.md), `mainLoop`, `errors`, `console` (last 30 console lines captured after main.ts loads).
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

## M2-5 Bezel and key mapping
Files: `app/index.html` (markup), `app/src/styles/bezel.css` (imports generated `tokens.css` from `node tools/palgen`), `app/src/layout.ts` (scaling), `app/src/input.ts` (`Input`).

**Layout** (original design, spec §7.1/§5.2): horizontal slab with 14px chamfers (`clip-path`), matte `--color-shell` with a 1px `--color-shell-edge` inset line, no gloss/gradient/glow. Grid: 132px side columns + screen. Left: grip ridges + round well with four separate D-pad nubs. Right: vertical capsule, A (amber legend) above B. Top: flat L/R tabs and the link port + LED (off / data at 15 Hz / error; approval pulse later). Below the screen: square `SELECT` / `START` text keys. Bottom-left: tone-on-tone `LLM Boy Advance` plain wordmark. No Nintendo marks, logos, product names, or device silhouette. Status strip (32px): link state, fps, scale, key legend. All colours come from tokens (`data-theme="graphite"` on `<html>`).

**Scaling**: bezel overhead is 216px wide (2×100 side columns + 2×8 surround) and 92px high (20 top row + 2×8 surround + 28 text-key row + 28 strip). `s = floor(min((W-216)/240, (H-92)/160))` clamped 2..6, re-evaluated on `resize`, so enlarging the window steps up 3x, 4x... When 2x + bezel does not fit, the bezel is hidden (screen-only, strip as top bar, scale ≥1). Canvas keeps 240×160 backing store and is shown at `240s×160s` with `image-rendering: pixelated`. Default window is 720×420 (real-handheld feel, 2x = 480×320 with compact bezel, no scrollbars); min 480×348 (2x screen-only); resizable.

**Keys** (joypad mode; keyboard + standard Gamepad + on-screen buttons merged per source):

| GBA | Keyboard | Gamepad (standard) |
|---|---|---|
| D-pad | Arrow keys | d-pad 12–15, left stick (±0.5) |
| A | X | 0 |
| B | Z, Backspace | 1 |
| L / R | A / S | 4 / 5 |
| START | Enter | 9 |
| SELECT | Right Shift | 8 |

`e.repeat` and `!isTrusted` events are ignored; mapped keys `preventDefault` (no scroll); all sources release on `blur` / `visibilitychange` hidden; gamepads are only read while the window has focus. Held keys show instantly (`.held`), pointer presses use `:active scale(.97)`.

Not yet: text mode / PC keys passthrough (IME → `INPUT_COMPOSE`/`INPUT_COMMIT`, F1, Esc=B), remapping UI, Day shell, LCD grid, `Ctrl+F`, toolbar — later milestones.
