# M3 test report: LBA-Link v1

Date 2026-12-19, macOS arm64, mGBA nightly (tools/mgba-nightly), Rust 1.100 + nightly (fuzz only).

| # | criterion | result | evidence |
|---|---|---|---|
| 0 | CRC-16/CCITT-FALSE "123456789" = 0x29B1 in C and Rust | PASS | `rom/link-host/test_crc.c` (host cc), `bridge/src/protocol/crc.rs` tests |
| 1 | T5 fuzzer, 1 h, exactly-once + ordering | PASS | see §T5 |
| 2 | T7: six profiles through the app's LBA_STATUS route | NOT RUN (partly) | see §T7: the Mac console was locked, so the webview was throttled and the app never reported |
| 3a | throughput >= 10 KB/s at 256 kHz ECHO | PASS (thin margin) | 10,499 B/s (52,736 B / 300 f), echoBad 0 |
| 3b | RTT <= 3 frames | PASS (at the limit) | min/avg/max 3/3/3 f, n = 16 |
| 3c | 0 SIOCNT start overlaps under slow-slave | PASS (sim) / app not run | host sim `si_profiles_no_overlap`: overlap 0 over 6,093 words |
| 3d | ISR µs/word measured, BURST_MAX settled | PASS (measured) | 318 cycles = 19 µs/word avg, max 377 cycles = 22 µs (spec estimate 4 µs). BURST_MAX stays 64 (about 1.2 ms per frame) |
| 4 | 10 deadlock reproduction tests | PASS | `cargo test --features romsim --test deadlock`: 10/10 |
| 5 | M1 `./scripts/test-all.sh` + goldens | PASS | 17/17 scenes after updating the 4 settings goldens (new "Link test" row, viewed) |
| 6 | M2 pump note | no change needed | criterion 3 met without pump changes. A 4 ms extra tick was tried and reverted (no RTT gain) |

## Commands
```
cc -I rom/src -DLBA_HOST_SIM rom/link-host/test_crc.c rom/src/link/crc16.c -o test_crc && ./test_crc
cd bridge && cargo test --features romsim        # unit 11, deadlock 10, link_sim 5, fuzz regressions 1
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

The numbers above came from the ROM before the CREDIT sync and ack-restore changes. Both
changes affect only fault paths, but the E2E run has to be repeated (see §T7).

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

**Status: not completed.** Only the first run's baseline and rp2040 produced LBA_STATUS. The macOS
console was locked during the session (`IOConsoleLocked = true`), WKWebView throttles hidden
windows, and the frontend-driven test hooks and report never ran. The rp2040 result that did come
back shows the keys were not applied either (link test phase 0). These have to be run on an
unlocked desktop with `./scripts/test-t7.sh`.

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
