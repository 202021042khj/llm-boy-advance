# M2-3 llm-sio driver (NORMAL_32 serial for mGBA WASM)

Source: `emu/llm-sio/llm-sio.{c,h}` (MPL-2.0), build glue: `emu/llm-sio/inject.cmake`, TS declarations: `emu/llm-sio/llm-sio.d.ts`.
Spec: §3 link/timing contract, §9.3–9.5, T6, M2.

## How it gets into the build (submodule stays clean)
- `scripts/build-wasm.sh` passes `-DCMAKE_PROJECT_mGBA_INCLUDE=emu/llm-sio/inject.cmake`. CMake includes that file right after `project(mGBA)`.
- The file uses `cmake_language(DEFER DIRECTORY <top> CALL llm_sio_inject)`. The deferred call runs after the top-level CMakeLists has added `src/platform/wasm`. It then:
  - adds `llm-sio.c` to target `mgba.js` with `target_sources`. The target's compile flags apply, including `-pthread`.
  - adds link options `-Wl,--wrap=GBASIOReset -Wl,--wrap=GBAIODeserialize`.
  - re-states `-sEXPORTED_RUNTIME_METHODS=FS,cwrap,addFunction,removeFunction,HEAPU32`. This is the submodule's list plus `HEAPU32`. It comes later on the link line, so it wins. The result is `Module["HEAPU32"]=HEAPU32` in mgba.js.
- `main.c` keeps its renderer and core `static`, so the driver installs itself through **linker wrapping** instead of a `main.c` edit:
  - `__wrap_GBASIOReset` calls the real function. Then, if `sio->driver == NULL` and our driver is not bound elsewhere, it calls `GBASIOSetDriver(sio, &drv)`. `GBAReset` calls this on the emu thread after `mTimingClear`. It never displaces another driver, such as the lockstep `linkLocal*` drivers.
  - `__wrap_GBAIODeserialize` handles load-state. See below.
  - libmgba is a static archive of plain wasm objects. The emcc toolchain does not get `-flto` at compile time, so the cross-TU calls (gba.c→sio.c, serialize.c→io.c) go through the wrapped symbols. The driver data (`"LLM SIO SI"` event name) is present in mgba.wasm. It is only reachable through `__wrap_GBASIOReset`, so this indicates the wrap is live. A runtime check is still pending.
- mgba.d.ts is copied from the submodule (configure_file). `copy_out` then appends `emu/llm-sio/llm-sio.d.ts`, which merges into `namespace mGBA` / `interface mGBAEmulator`. `mgba.wrapper.js` is unchanged; the functions are reached as `Module._llmSio*`.
- Spec §9.1 planned a fork branch `llm-boy/wasm-sio`. This mechanism replaces that plan: no fork commit is needed. The MPL files are ours and are published with this repo.

## Exports (EMSCRIPTEN_KEEPALIVE, safe from the main thread; they only do atomic stores)
| function | effect |
|---|---|
| `_llmSioAttach(): ptr` | sets hostAttached=1 and returns a pointer to `LlmSioShared` |
| `_llmSioDetach()` / `_llmSioSetAttached(0/1)` | host absent/present |
| `_llmSioTxRingPtr()`, `_llmSioRxRingPtr()`, `_llmSioStatsPtr()` | raw pointers (also in the header) |
| `_llmSioEwramPtr(): ptr` | test hook (M2-6): heap pointer of the bound core's EWRAM (GBA 0x02000000), 0 if unbound. Used to read the sio-test ROM result |
| `_llmSioSetProfile(id, arg)` | test profile; arg = seed (or N frames for unplug). Picked up by the emu thread at its next evaluation |

Attach does **not** call `setPeripheral`. The driver is always installed from ROM reset onward. "Attach" only flips the host-present flag, so no core state is touched from the main thread. This differs from the spec §9.3 wording, which says attach calls `setPeripheral`; that version would race the emu pthread.

## Shared memory layout (all u32 LE, in the shared WASM heap)
`LlmSioShared` (word index):
| idx | field | writer |
|---|---|---|
| 0 | magic `0x4F49534C` ("LSIO") | attach |
| 1 | version = 1 | attach |
| 2 | txRing ptr | attach |
| 3 | rxRing ptr | attach |
| 4 | hostAttached | host |
| 5 | profileId | host |
| 6 | profileArg | host |
| 7 | profileGen (bump after 5,6) | host |
| 8 | installed | emu |
| 9 | detachedNow | emu |
| 10 | siHigh | emu |
| 11 | emuFrames (emulated cycles / 280896, updated every SI event) | emu |
| 12–15 | reserved | |
| 16 | stats.words | emu |
| 17 | txOverrun | emu |
| 18 | rxUnderrun | emu |
| 19 | lastLatency (cycles start→finish) | emu |
| 20 | aborted | emu |
| 21 | extClockStall | emu |
| 22 | detachedXfers | emu |
| 23 | noisyFlips | emu |
| 24 | staleRepeats | emu |
| 25 | loadDetaches | emu |

`LlmRing` (byte offsets):
| offset | field |
|---|---|
| +0 | head (producer only) |
| +4 | tail (consumer only) |
| +8 | cap |
| +12 | overrun (producer) |
| +16 | `data[cap]` |

- TX (GBA→host) has cap 65536 (256 KiB). RX (host→GBA) has cap 4096; the JS pump keeps depth ≤ 128 (§9.4 #6).
- Indices are free-running u32: `count = head - tail` and `slot = idx & (cap-1)`.
- Ordering:
  - **Producer:** write `data[slot]`, then `Atomics.store(head)` (C side: `__atomic_store_n(RELEASE)`).
  - **Consumer:** `Atomics.load(head)` (acquire), read data, then `Atomics.store(tail)`.
  - Wasm atomics are seq-cst, which is at least as strong as this.
- When TX is full, the word is dropped and `overrun++` / `txOverrun++` (§9.4 #5). When RX is full, the JS producer must not push. It may bump RX `overrun`.
- Rings are never reset by the driver or by attach, because the other side may be live. On attach, JS should resync its view: drain TX from the current tail, and treat RX head/tail as they are.
- `INITIAL_MEMORY=256mb` with no growth, so `HEAPU32` views stay valid.

## Transfer path and timing
1. ROM writes SIOCNT with Start (0→1). mGBA's `GBASIOWriteSIOCNT` calls `start()`, which only marks `justStarted` and returns `true`. `_startTransfer` then schedules `completeEvent`.
   - **Quirk:** the event is scheduled using `GBASIOTransferCycles(mode, sio->siocnt, …)` with the **old** SIOCNT, because the new value is stored only after the driver's `writeSIOCNT`.
2. mGBA then calls `writeSIOCNT(new value)`. If `justStarted`:
   - **External clock (bit0=0):** deschedule `completeEvent`. The transfer never completes and Start stays 1, as on real hardware (§9.4 #8). `extClockStall++`.
   - **Internal clock:** reschedule `completeEvent` with `GBASIOTransferCycles(NORMAL_32, new value)`. That is `32·2^24/(256·1024)` = **2048** cycles at 256 kHz and `32·2^24/(2048·1024)` = **256** at 2 MHz. This is the full time, never shortened (§9.4 #1).
   - It latches the TX word from `SIODATA32_LO/HI` and latches the RX word **now**:
     - detached → `0xFFFFFFFF`
     - RX empty → idle `0x00000000` and `rxUnderrun++`
     - otherwise → pop one word.
   - Words that arrive later are seen only by the next start (§9.4 #2).
   - Nothing is written to SIODATA32 here, so the ROM keeps reading its own TX value until the IRQ.
3. Start stays 1 while the transfer runs. `writeSIOCNT` returns the value with bit2 (SI) set: 1 if detached or reloading, otherwise 0.
4. `completeEvent` → `_sioFinish` → `finishNormal32`. If attached, it pushes the TX latch to the TX ring (dropped if detached) and returns the latched RX word. mGBA's `GBASIONormal32FinishTransfer` then writes SIODATA32, clears Start and raises IRQ if bit14 is set (§9.4 #3, #4: the driver never writes GBA memory or raises IRQs). `lastLatency` is recorded in cycles.
5. Writing Start=0 during a transfer cancels it: `completeEvent` is descheduled and `aborted++`. This is the ROM's watchdog reinit. The RX word popped for that transfer is lost (RESYNC recovers).
- NORMAL_8 is accepted with mGBA's dummy timing, and `finishNormal8` returns `0xFF`. MULTI/UART/JOY/GPIO are not handled, so mGBA uses its defaults.
- **No JS calls from the emu thread.** The C file has no `EM_ASM`/`MAIN_THREAD_EM_ASM` (`grep -n EM_ASM emu/llm-sio` is empty), and nothing blocks.

## Detached / idle behaviour
- Effective detached = `!hostAttached || now < loadDetachUntil || now < unplugUntil`. `now` is the driver's own 64-bit emulated-cycle clock (independent of JS speed).
- **Clock fix (2-4):** `mTimingGlobalTime()` only advances in `ENABLE_DEBUGGERS` builds (`gba.c` `GBAProcessEvents`), so in the WASM build it stayed ~0 and every `now`-based window (load-state detach, unplug, lastLatency) was broken. `_now()` now accumulates `u32` deltas of `mTimingCurrentTime()` (masterCycles-based) into `gDrv.clock`; the 2048-cycle SI event guarantees no u32 wrap between calls. `_clockResync()` runs in `_init`, `_reset` and after load-state, where timing is rewound. Found by the 2-4 fps meter (`emuFrames` stayed 0).
- While detached: `connectedDevices=0`, SI=1, RX=`0xFFFFFFFF`, the RX ring is not consumed and TX is not pushed (§9.4 #7).
- Attached but the host is late (RX empty): ROM gets `0x00000000` idle. The emu thread never waits.
- **SI is time-driven.** A driver timing event ("LLM SIO SI") re-evaluates SI every 2048 cycles and writes bit2 of `sio->siocnt` directly. That lets SI change while the ROM only polls SIOCNT, for example on host attach/detach or at the end of a detach window. It is also used for the delayed-SI profiles. This answers §9.12 #1: yes, a driver can change SI later through its own `mTimingSchedule` event, because SIOCNT reads return `sio->siocnt`.
- **Load-state:** `__wrap_GBAIODeserialize` resets the driver latches, detaches for **30 frames** (30×280896 cycles from the restored global time), refreshes SI and re-arms the SI event (`mTimingClear` dropped it). `loadDetaches++`. A transfer restored from a state has no latch, so its finish returns `0xFFFFFFFF`.

## Test profiles (§9.5, default OFF)
| id | name | C behaviour |
|---|---|---|
| 1 | rp2040 | after each word SI=1 for 34 cycles (2 µs) |
| 2 | slow-slave | SI=1 for rand 0..3355 cycles (0–200 µs) |
| 3 | noisy | p=1/10000 flip one random bit of the RX word |
| 4 | stale | p=1/500 resend the previous RX word; the ring word stays for next time |
| 5 | unplug | arg frames of detached (`0xFFFFFFFF` + SI high), counted from when the emu thread sees the change |
| 6 | host-stall | no-op in C; the JS pump implements it (step 2-4) |

The PRNG is xorshift32 seeded with arg (0 → fixed default), so runs are reproducible for a given ROM input sequence.

## Not verified yet (runtime tests come in 2-4 / T6)
- Nothing has been executed. Verified so far:
  - The build passes with no warnings from llm-sio.c.
  - mgba.js exposes `_llmSioAttach/_llmSioDetach/_llmSioSetAttached/_llmSioTxRingPtr/_llmSioRxRingPtr/_llmSioStatsPtr/_llmSioSetProfile` and `HEAPU32`. Wasm export names are minified (`pi`, `qi`, …); use the `Module._llmSio*` bindings.
  - The submodule working tree is clean.
- Runtime confirmation of the linker wrap is still needed: `installed` should become 1 after `loadGame`.
- T6: start→IRQ = 2048/256 cycles, Start stays 1, no RX visible before the IRQ.
- The cycle reschedule in `writeSIOCNT` when the ROM goes straight from SIOCNT=0 to `0x5081`, because the old-value quirk applies there.
- Interaction with `linkLocal*` sessions: our driver only installs on a SIO that has no driver.
- That `CMAKE_PROJECT_mGBA_INCLUDE` works in the Docker fallback (untested, like the rest of that path).
