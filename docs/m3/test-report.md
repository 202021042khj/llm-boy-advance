# M3 test report: LBA-Link v1

Date 2026-12-19, macOS arm64, mGBA nightly (tools/mgba-nightly), Rust 1.100 + nightly (fuzz only).

| # | criterion | result | evidence |
|---|---|---|---|
| 0 | CRC-16/CCITT-FALSE "123456789" = 0x29B1 in C and Rust | PASS | `rom/link-host/test_crc.c` (host cc), `bridge/src/protocol/crc.rs` tests |
| 1 | T5 fuzzer, 1 h, exactly-once + ordering | PASS | see §T5 |
| 2 | T7: six profiles + baseline through the app's LBA_STATUS route | PASS | 7/7 in two back-to-back runs of `./scripts/test-t7.sh`, see §T7 |
| 3a | throughput >= 10 KB/s at 256 kHz ECHO | PASS (thin margin) | 10,499 B/s (52,736 B / 300 f), echoBad 0 |
| 3b | RTT <= 3 frames | PASS (at the limit) | min/avg/max 3/3/3 f, n = 16 |
| 3c | 0 SIOCNT start overlaps under slow-slave | PASS | host sim `si_profiles_no_overlap`: overlap 0 over 6,093 words |
| 3d | ISR µs/word measured, BURST_MAX settled | PASS (measured) | 318 cycles = 19 µs/word avg, max 377 cycles = 22 µs (spec estimate 4 µs). BURST_MAX stays 64 (about 1.2 ms per frame) |
| 4 | 10 deadlock reproduction tests | PASS | `cargo test --features romsim --test deadlock`: 10/10 |
| 5 | M1 `./scripts/test-all.sh` + goldens | PASS | 17/17 scenes after updating the 4 settings goldens (new "Link test" row, viewed) |
| 6 | M2 pump note | no change needed | criterion 3 met without pump changes. A 4 ms extra tick was tried and reverted (no RTT gain) |

## Commands
```
cc -I rom/src -DLBA_HOST_SIM rom/link-host/test_crc.c rom/src/link/crc16.c -o test_crc && ./test_crc
cd bridge && cargo test --features romsim        # unit 11, deadlock 10, link_sim 6, fuzz regressions 1
cd bridge && cargo build --features hw            # SerialPort transport: compile-only
cd bridge/fuzz && cargo +nightly fuzz run link_exactly_once -- -max_total_time=3600 -max_len=4096
./scripts/test-all.sh
./scripts/test-t7.sh [profile...]                 # app E2E (needs an unlocked, visible desktop)
```

## Criterion 3: Link test (app E2E, no profile)
Run with `LBA_KEYS="60:SELECT;90:DOWN*9;230:A" LBA_REPORT_SECS=18 pnpm tauri dev`, which goes to
Settings › Link test and starts it.

| measure | result |
|---|---|
| session | 1 |
| RTT | 16 × 16 B ECHO: 3/3/3 frames |
| throughput | 512 B ECHO, 6 in flight, 300 f: 10,499 B/s |
| echoBad | 0 |
| ISR cost | 8,753,538 cycles / 27,539 words = 318 cycles (19 µs) avg, 377 max |
| fps | 59.9 |
| overlap / errors | 0 / 0 |
| llm-sio lastLatency | 2,049 cycles |

- **ISR cost.** The ISR costs about 5× the spec estimate. With BURST_MAX 64 it uses about 1.2 ms of
  the 16.7 ms frame, which is acceptable, so BURST_MAX was not lowered.
- **Throughput.** The margin is 5%. One-way payload is limited by the echo pattern: both directions
  carry the same bytes.
- **RTT** is exactly at the limit. It is bounded by the frame-based pump: ROM frame → host tick →
  ROM frame.

Re-measured in the final T7 runs with the current ROM: 10,499 B/s, RTT 3/3/3, ISR about 19–20 µs/word.

## T5 fuzz
Final run (after fixes): 3,601 s, 1,169,788 execs (324/s), 1,110 new corpus units, 0 crashes, peak RSS 532 MB. Target `bridge/fuzz/fuzz_targets/link_exactly_once.rs`.

The scenario is `bridge/src/romsim.rs::exactly_once`. The real ROM link C code runs in the event
sim against the Rust `HostLink`, with traffic in both directions. Faults are driven by the fuzz
input:
- bit flips, word deletes, duplicates and 0xFFFFFFFF bursts of at most 7 words toward the ROM
- flips, deletes and dups toward the host

Invariants checked:
- every delivered message is intact
- message ids strictly increase in each direction
- there is no gap unless a session reset happened
- after the faults stop and the link drains, every message has been delivered

Findings, all fixed, with each finding kept as a regression test:
1. The `exactly_once_seeds` harness, run before the fuzzer, found that credit leaked permanently
   when a DATA word was lost. The fix is CREDIT sync (protocol.md rule 5).
2. The first fuzz run found a crash after 17 min and 357k execs. The same bit flipped in two
   consecutive STATUS words, which defeated the double confirmation. The fix is the ack-regression
   restore (rule 10). The input is kept in `bridge/tests/fuzz-regressions/` and replayed by
   `tests/fuzz_regressions.rs`.

## T7 (app E2E)
`scripts/test-t7.sh` runs these profiles, and `scripts/lib/t7-check.mjs` judges them:
- baseline
- rp2040
- slow-slave
- noisy
- stale
- unplug
- host-stall

The per-profile checks are in `t7-check.mjs`:
- **noisy:** no state change after SESSION, plus no RESYNC, LINK_LOST or NO_DEVICE. This is how
  "no UI change" is judged; it is not a screenshot comparison.
- **unplug:** `nodevWords == 8`, a second session that resumes the same epoch, and the offline
  message accepted exactly once.
- **slow-slave:** 0 overlaps and at least 2 KB/s.
- **host-stall:** no LINK_LOST.

**Status: PASS.** The last two consecutive runs both passed 7/7 (after the ROM rebuild and the fixes below).

| profile | key numbers (2nd run) |
|---|---|
| baseline | 10.499 KB/s, RTT 3/3/3 f, ISR 20.2 µs/word (max 398 cycles), fps 59.9, 0 errors |
| rp2040 | 10.499 KB/s, no state change |
| slow-slave | 9.58 KB/s, 70,646 SI retries, overlap 0, RTT max 4 |
| noisy | 10.30 KB/s, flips injected, crc 2 / NAK 2 recovered, no state change, no RESYNC |
| stale | 10.499 KB/s, 46 dups dropped by WSEQ, no state change |
| unplug | NO_DEVICE once after exactly 8 FF, ROM 2 sessions, host resumed the same epoch, queued chat accepted once |
| host-stall | 4 stalls (max 2.85 s), 2 RESYNC both recovered, same session, no LINK_LOST, 6.42 KB/s |

Issues found and fixed in the T7 runs:
1. **Run-to-run nondeterminism (root cause).** mGBA-wasm turns on periodic auto save states by
   default (`/autosave`, IndexedDB) and restores one on every `loadGame`. Each run therefore
   resumed the ROM from the previous run's state, mid-session with an old `host_session`,
   against a freshly started host. A ROM frame counter of 2,872 in an 18 s window showed it.
   The host also answered the ROM's SYNC outside a session. The ROM's RESYNC then "succeeded"
   (resyncOk 11), so it never re-HELLOed: host hellos 0. Fixes:
   - `app/src/main.ts` turns off `autoSaveStateEnable` and `restoreAutoSaveStateOnLoad`; the cartridge SRAM is the only persistence. Test runs (LBA_KEYS) also clear `/data/saves` and `/data/states`.
   - Protocol: the host answers SYNC only in a session (`bridge/src/protocol/session.rs`). A ROM still in a session after a host restart now goes RESYNC fail → LINK_LOST → NO_DEVICE → re-HELLO. Regression test: `link_sim::host_restart_rom_rehellos`, which fails without the fix.
2. **unplug: no HELLO_ACK after reconnect.** In HELLO_WAIT the ROM's STATUS still carried the
   old session's ack. The host had reset `peer_ack` to 0 on HELLO, so it rejected every STATUS
   (729 rejected). It got no credit and could not send HELLO_ACK: 25 HELLOs, still HELLO_WAIT.
   Fixes on both sides:
   - The ROM resets the link SEQ state when it enters HELLO_WAIT (§8.6.2).
   - The host takes the credit from a first STATUS whose ack it cannot place.
3. **unplug: nodevWords 9.** The ISR kept clocking until the main loop noticed the run of FF
   words. It now stops starting transfers in RUN mode once `ff_run` reaches 8, so detection is
   exactly 8 words.
4. **Checker corrections (expectation vs spec):**
   - unplug: a same-epoch reconnect resumes the host's existing session (§8.6), so
     `HostLink.sessions` stays 1 by design. The check is now: ROM 2 sessions, host 2 HELLOs,
     app 1 new + 1 resumed.
   - host-stall: the profile stalls the pump for 0.5–3 s. ROM T_RTO 20 f × 5 → RESYNC (§8.5.8)
     fires after about 1.7 s, so spec-correct RESYNCs are expected. The check is now: every
     RESYNC recovered, same session, no LINK_LOST, no other state change. This is the M2
     criterion 4 bar: the link does not break and resumes.

Coverage that does exist, in the host sim (`bridge/tests/link_sim.rs`, the same C code, not the
app):

| test | result |
|---|---|
| `unplug_resume_same_epoch_offline_queue` | PASS: NO_DEVICE after exactly 8 FF words, same epoch resumed, accepted once |
| `reboot_new_epoch_sram_queue` | PASS |
| `si_profiles_no_overlap` | PASS: rp2040 and slow-slave, overlap 0 |
| noise, stale and dup | covered by `exactly_once_seeds` (60 seeds) and the fuzzer |

## Not done / deviations
- No `spi32_linkspi` backend and no LinkSPI cross test; only `spi32_raw`.
- No tokio or other async crates. The protocol is sans-IO and driven by the app's existing link
  loop. Only `serialport` was added, as an optional dependency.
- `LinkTransport` gained `rx_room()`.
- Protocol additions, listed in protocol.md:
  - rules 1–10
  - LINK type 5 CREDIT
  - NAK reason 5
- The spec's credit formula (limit = consumed + window) leaks credit on word loss. This is fixed
  by CREDIT sync.
