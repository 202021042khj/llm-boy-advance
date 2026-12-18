# M2-6 SIO test ROM (T6 timing + loopback)

Test-only ROM for spec §11.6 T6 and M2 criteria 2/3 (§13). It has no M1 code and uses C + libtonc (TTE for the on-screen summary).

## Files
| file | role |
|---|---|
| `rom/sio-test/Makefile` | standalone devkitARM makefile → `rom/sio-test.gba` (+ `.elf`, `.map`; objects in `rom/sio-test/build/`) |
| `rom/sio-test/src/sio_test.h` | result struct `SiotResult` (offsets frozen by `_Static_assert`), constants |
| `rom/sio-test/src/main.c` | phases CAL → A → B → C, on-screen summary, watchdog |
| `rom/sio-test/src/t6.iwram.c` | `t6_measure()`: one timed transfer (ARM, IWRAM) |
| `rom/sio-test/src/isr.iwram.c` | own IRQ master (ARM, IWRAM): VBlank count + Phase C loopback handler |
| `scripts/build-sio-test.sh` | build (local `/opt/devkitpro` first, Docker fallback, same as `build-rom.sh`) |
| `emu/llm-sio/llm-sio.c` | new export `_llmSioEwramPtr()` (heap pointer of GBA EWRAM) for reading the struct |
| `app/src/main.ts`, `app/src-tauri/src/lib.rs` | `LBA_STATUS.romResult`, env `LBA_ROM_RESULT_ADDR` |

Build: `./scripts/build-sio-test.sh` (then `./scripts/build-wasm.sh` once, for the new export).
Run: `cd app && LBA_ROM=$PWD/../rom/sio-test.gba LBA_REPORT_SECS=8 pnpm tauri dev | grep LBA_STATUS`.
`LBA_ROM` must be an **absolute** path (the Rust process runs from `app/src-tauri`).

## Phases
After boot the ROM waits 30 frames so the host can attach. It then runs:

| phase (`phase`) | what |
|---|---|
| 1 CAL | 8 timer-calibration runs (below) → `cal_raw`, `cal_k` |
| 2 A | 1,000 NORMAL_32 transfers, internal clock, 256 kHz. Expected start→IRQ = 2048 |
| 3 B | the same at 2 MHz. Expected 256 |
| 4 C | loopback, 256 kHz, IRQ driven. Runs until the app stops |

A and B run back to back, about 2.3 M cycles (≈8 frames). The screen is not updated during that time.

## T6 measurement method
`t6_measure(reg, val, irq, tx, …)` runs from IWRAM in ARM state, with IME=0 and IE = only the measured IRQ:
1. Stop TM0/TM1 and set reload to 0. Start TM1 as cascade. Write `SIODATA32 = tx`.
2. Start TM0 at prescaler 1 (1 cycle/tick). TM0+TM1 make a 32-bit cycle counter.
3. Do the 16-bit store that starts the event. For A/B this is `SIOCNT = 0x5081` (or `0x5083`): NORMAL_32 | internal | IRQ | Start.
4. Poll 3 times (`SIOT_POLLS`). Each poll reads SIOCNT and SIODATA32 and stops if IF already has the bit. A poll counts `start_low` if Start is 0 before the IRQ, and `data_changed` if SIODATA32 ≠ tx before the IRQ. This catches immediate RX injection.
5. If IF is already set before the halt, `early = 1` and the measurement is invalid.
6. BIOS `Halt` (SWI 2). With IME=0 the CPU wakes on IE&IF and no ISR runs, so there is no handler-entry jitter. Read TM0, TM1 and TM0 again (wrap-safe). That is `raw`.

**Calibration (fixed overhead K).** `raw` includes the cycles between the TM0 enable store and the event store, plus the poll/halt/wake/read path. K is measured once with the same function and the same instruction path: the event store is `TM2CNT = ENABLE|IRQ`, with TM2 reload `0x10000-2048` at prescaler 1. That overflows exactly 2048 cycles after the store, and the IRQ is TIMER2. The poll compares also run unconditionally there, so the path is identical. Then `K = cal_raw − 2048`, and every A/B sample is reported as `raw − K`.
- Assumption: an mGBA timer started at prescaler 1 overflows exactly `0x10000 − reload` cycles after the TMCNT_H store. If that is off by d, all A/B values shift by d, and the 2048 and 256 samples shift together.
- Cross-check: llm-sio `sio.lastLatency` (emulator-side start→finish) is 2048 after phase C, and the ROM's calibrated A value is also 2048.
- K depends on the code layout (IWRAM wait states, instruction count). It is re-measured on every boot, so rebuilding is safe.
- The Phase A/B TX words are `0x5A000000 | i`.

## Phase C loopback check
- TX word n = `0xA5000000 | (n & 0xFFFFFF)`. The SIO IRQ handler reads SIODATA32, checks it, writes the next word and sets Start (256 kHz).
- With the Rust `Loopback` mock, the RX for transfer n is a TX word from an earlier transfer. There is a pipeline delay through the TX ring, the pump, Rust and the RX ring. When the RX ring is empty the driver returns 0.
- Classification of each received word `rx`:
  - `0x00000000` → `c_empty` (RX underrun, no data)
  - `0xFFFFFFFF` → `c_detached`
  - tag `0x5A` → `c_t6_echo` (backlog of the A/B words, drained at the start of C)
  - tag `0xA5`, `seq == c_expect` → `c_ok`, then `c_expect++`
  - tag `0xA5`, seq ahead of `c_expect` by `d` (24-bit, `d < 2^23`) → `c_lost += d`, `c_ok++`, resync `c_expect = seq+1`
  - anything else (seq behind, i.e. duplicate/reorder, or a foreign tag) → `c_bad`
- Criterion 3 then reads: `c_lost == 0 && c_bad == 0 && sio.txOverrun == 0` (and ring overruns 0) over 1 minute.
- **Watchdog:** if `c_sent` does not move for 3 frames, the main loop writes SIOCNT without Start (abort), counts `c_restarts`, saves `c_wd_siocnt` and restarts. Expected 0.
- The 256 kHz word rate (~6,900/s with the ISR) is above what the 60 Hz pump returns (128 room/tick ≈ 7,680/s, often less). The Rust Loopback queue (`link.pending`) therefore grows slowly, by a few hundred words in 8 s. Nothing is dropped; the echo just lags.

## Result struct (`SiotResult`, fixed address `0x0203F000`, u32 LE)
It sits at a fixed EWRAM address (top 4 KiB; the ROM's heap starts at `0x02000000` and stays small). That way the app needs no `.map`. `LBA_ROM_RESULT_ADDR` (hex `0x…` or decimal) overrides where the app looks.

| off | field | | off | field |
|---|---|---|---|---|
| 0x00 | magic `0x544F4953` "SIOT" (written last) | | 0x100 | c_sent |
| 0x04 | version = 1 | | 0x104 | c_ok |
| 0x08 | size = 0x130 | | 0x108 | c_empty |
| 0x0C | phase (0 init, 1 cal, 2 A, 3 B, 4 C) | | 0x10C | c_detached |
| 0x10 | frame (VBlank count) | | 0x110 | c_lost |
| 0x14 | cal_raw | | 0x114 | c_bad |
| 0x18 | cal_k | | 0x118 | c_expect (next expected seq) |
| 0x1C | t6_pass (A and B: done=1000, mismatch/start_low/data_changed/early all 0) | | 0x11C | c_last_rx |
| 0x20 | T6Res a (256 kHz) | | 0x120 | c_restarts |
| 0x90 | T6Res b (2 MHz) | | 0x124 | c_t6_echo |
| | | | 0x128 | c_wd_siocnt |
| | | | 0x12C | reserved |

`T6Res` (0x70 bytes), offsets relative to the start of the block:

| off | field |
|---|---|
| +0x00 | expected |
| +0x04 | done |
| +0x08 | mismatch |
| +0x0C | min |
| +0x10 | max |
| +0x14 | start_low |
| +0x18 | data_changed |
| +0x1C | early |
| +0x20 | hist_under |
| +0x24 | hist_over |
| +0x28 | raw_last |
| +0x2C | rx_last |
| +0x30 | hist[16] |

`hist[i]` counts samples with `(raw−K) − expected == i−8`. min, max and hist all use calibrated values.

## Reading it from the app
- mGBA WASM has no memory-read API in `mgba.d.ts`. llm-sio adds `_llmSioEwramPtr()`, which returns `gba->memory.wram` (the heap pointer) of the bound core, or 0.
- `main.ts` `readRomResult()` reads it with `Atomics.load` on `HEAPU32` at `ptr + (addr − 0x02000000)` and decodes the struct into `LBA_STATUS.romResult` (camelCase field names, `a`/`b`/`c` groups).
- If the magic does not match (e.g. the M1 ROM), the result is `{addr, magic, present:false}`.
- The read is not atomic across fields. Counters may be one transfer apart, which is fine for reporting.

## On-screen summary
TTE on BG0 (SBB 31). Text is formatted every 16 frames outside VBlank and written right after `VBlankIntrWait` on the next 16-frame tick, so VRAM writes happen in VBlank only. It shows the phase, frame, K, A/B done/mismatch/min..max/start_low/data_changed/early, T6 PASS, and C sent/ok/empty/lost/bad/detached/restarts.

## Smoke (2026-12-19, macOS arm64, `LBA_REPORT_SECS=8`)
```
fps 59.87; link pending 632, wordsIn 56987, wordsOut 56355
calRaw 2092, calK 44, t6Pass 1
a: done 1000, min=max=2048, mismatch 0, startLow 0, dataChanged 0, early 0, hist[8]=1000, rawLast 2092
b: done 1000, min=max=256,  mismatch 0, startLow 0, dataChanged 0, early 0, hist[8]=1000, rawLast 300
c: sent 55025, ok 54264, empty 41, lost 0, bad 0, detached 0, restarts 0, t6Echo 720
sio: words 57025, txOverrun 0, rxUnderrun 761, aborted 0, lastLatency 2048, ring overruns 0
```
- Phase A/B raw is 2092 and 300, i.e. exactly cal_raw and cal_raw − 1792.
- The first version used tonc `isr_master` (nested). It lost about one SIO IRQ per second: IF was cleared but the restart never ran, which showed as `c_restarts` = `c_lost` ≈ 6–8 in 8 s. The own non-nested IRQ master in `isr.iwram.c` fixed it (0/0). The root cause inside tonc's master was not investigated.

## Not verified
- The M2 runs themselves: 1-minute loopback, 60 s fps, T6 judged as a test (next step).
- The calibration assumption: TM2 overflow is exactly 2048 cycles after the store. The match with `lastLatency` = 2048 supports it but does not prove it independently.
- Host-late/idle behaviour beyond `c_empty` counting. The "emu thread never blocks" check of T6 is not part of this ROM.
- Docker fallback build, and real hardware (Halt with IME=0 is standard, but the timing was not tried on hardware).
