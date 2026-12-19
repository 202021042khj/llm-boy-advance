# M3 LBA-Link v1: implementation notes

Spec: §8 (protocol), §9.4 (timing contract), §10.1 (Rust layout), M3 (§13).

## Layout

| side | file | role |
|---|---|---|
| shared | `rom/src/link/lba_proto.h`, `bridge/src/protocol/consts.rs` | wire constants (same values; host tests pin them) |
| ROM | `rom/src/link/crc16.c` | CRC-16/CCITT-FALSE, 256-entry table in ROM |
| ROM | `rom/src/link/spi32.h` | `spi32_raw` backend (§8.3.1 register values, `_Static_assert`ed against libtonc) |
| ROM | `rom/src/link/word.iwram.c` | serial ISR, TM3 SI-retry ISR, VBlank kick, RX/TX/LINK rings, WSEQ (ARM, IWRAM) |
| ROM | `rom/src/link/packet.c` | reassembly, CRC, SEQ/ACK Go-back-N, STATUS/credit, NAK, RTO, RESYNC |
| ROM | `rom/src/link/session.c` | state machine, HELLO, timeouts, offline queue + SRAM, epoch |
| ROM | `rom/src/core/irq.iwram.c` | own non-nested IRQ master (serial, TM3, VBlank + kick) |
| ROM | `rom/src/ui/linktest.c` | Settings › Link test (ECHO), result struct for LBA_STATUS |
| host sim | `rom/link-host/sim.{c,h}` | GBA SIO + llm-sio model; runs the ROM link C code unchanged on the desktop |
| Rust | `bridge/src/protocol/{word,packet,session,msg,crc,consts}.rs` | host endpoint `HostLink` (sans-IO) |
| Rust | `bridge/src/transport/{mod,emu_hook,mock,serial_port}.rs` | `LinkTransport` + emulator, mock, RP2040 (feature `hw`, compile-only) |
| Rust | `bridge/src/host_app.rs`, `driver.rs` | mock host app (ECHO, CHAT_SEND→CHAT_ACCEPT, STATE_SYNC), glue |
| Rust | `bridge/src/romsim.rs` (feature `romsim`) | FFI to the host sim, `Harness`, T5 fault model and exactly-once scenario |
| app | `app/src-tauri/src/link/protocol.rs` | `ProtocolBackend` replaces the M2 `Loopback` (`LBA_LINK_BACKEND=loopback` keeps it) |

`bridge` is a library crate; `app/src-tauri` depends on it by path. The C link code is compiled
for the host by `bridge/build.rs` (plain `cc` + `ar`, no `cc` crate) when feature `romsim` is on.

## ROM word layer
- RX data ring 1024 words physical, credit window 512 (HELLO `rx_window_words`). The extra half
  holds abort markers (`0xC000000x`, KIND=11 never stored otherwise) so ordering with data is kept.
- LINK words go to a separate 32-entry queue; the ISR never parses packets.
- TX: LINK queue > STATUS (`status_due`) > DATA (credit-checked) > NULL. WSEQ and MORE are
  stamped by the ISR at send time.
- Burst rule exactly as §8.3.5. A chain is also started from the main loop (`lw_poke`) when data
  is queued mid-frame and the per-frame budget is not used up.
- SI: checked before every start; High → TM3 one-shot (537 cycles ≈ 32 µs), at most 16 per word,
  then the burst ends. `spi_busy()` (Start bit) is checked before every start; a start is never
  issued while Start=1 (`overlap` counter stays 0).
- Forced probe after 60 f without a word: 8 NULL words ignoring SI in a session (so `NO_DEVICE`
  follows after exactly 8 × `0xFFFFFFFF`), 1 word in NO_DEVICE.
- Watchdog `T_WORD_WD` = 2 f: SIO reinit.
- IRQ master: tonc's nested `isr_master` was replaced (it lost serial IRQs in M2-6).

## Robustness rules added in M3 (not in the spec text)
These make every fault in the T5 model detectable deterministically, instead of relying on the
16-bit CRC alone. Both sides implement them.

1. **STATUS confirmation.** LINK words have no CRC, and a bit flip in `ack` would silently drop
   an unacknowledged packet. A STATUS is applied only when the last two STATUS words received are
   identical; every change of one's own STATUS is sent twice in a row.
2. **Strict word structure.** Every DATA word of a packet but the last carries N=3, and a packet
   must end exactly at a word boundary. A lost or inserted word is detected even when the 2-bit
   WSEQ wraps.
3. **Invalid word aborts.** Any invalid word (KIND=11, non-zero KIND=00, DATA with N=0,
   `0xFFFFFFFF`) aborts a partial packet.
4. **NAK holdoff.** A receiver NAKs the same `expect` at most once per 8 frames (ROM) / 8 ticks
   (host); a sender ignores a NAK for the same `expect` within 8 of its last rewind. Without it every
   out-of-order packet after a loss restarted Go-back-N.
5. **CREDIT sync (new LINK type 5).** Credit is "receiver consumed + window" in absolute u16 word
   counts. A DATA word lost in transit (noise flips its header, deletion, FF burst) is counted by
   the sender but never by the receiver, so credit leaked permanently and the link stalled after
   a few hundred losses (found by the T5 harness: H→R stuck at 9/49 messages). When a sender is
   credit-stalled it sends `LINK CREDIT{P0..P1 = its DATA-word count}` twice back to back; the
   receiver ISR, on two identical consecutive CREDIT words, adds `count − its own count` (if
   ≤ 1024) to its limit. Spec §8.4.4 lists 5–7 as reserved/ignored; old peers ignore it.
6. **Credit base.** The first confirmed STATUS of a session sets the sender's counter to
   `limit − window` (nothing is in flight at session start). Removes the need to share counters
   across host restarts.
7. **Session-start STATUS.** The ROM sends STATUS in HELLO_WAIT too, so the host has credit for
   HELLO_ACK.
8. **Rewind flushes the TX word ring** (IRQs off). A cut packet is dropped by the receiver at the
   next SOP.
9. **Offline queue release.** After HELLO_ACK the ROM waits for STATE_SYNC (drops
   `msg_id ≤ last_msg_id_accepted`, then sends) or 30 f, whichever is first. The host de-duplicates
   by `msg_id` (CHAT_ACCEPT status 3).

10. **Ack-regression restore.** Double STATUS confirmation is defeated if the same bit flips
   in two consecutive STATUS words (found by cargo-fuzz: host applied ack 3 while the ROM had
   ack 1, dropped packets 2..3 and stalled for good). Legitimate STATUS never moves `ack`
   backwards, so a *confirmed* STATUS whose ack is behind ours means our earlier acceptance was
   wrong. The sender keeps acked packets (host: 32-entry history; ROM: freed slots that have not
   been reused, `s_freed`), puts the ones after the reported ack back as unacked and resends
   them (receiver drops dups). Counter `ack_restored` / `ackRestored`.

## Session layer
- States DISABLED / NO_DEVICE / HELLO_WAIT / SESSION / RESYNC. NO_DEVICE → HELLO_WAIT on the first
  valid word (NULL counts). HELLO every 30 f in HELLO_WAIT.
- epoch: xorshift of (VCOUNT seed, SRAM boot counter at 0x7F00). Emulators are deterministic, so
  the boot counter is what makes it change per boot.
- RESYNC: RTO × 5, CRC × 3 on the same `expect`, ≥ 4 invalid headers in a frame, or host SYNC
  phase 0. SYNC×4, wait 60 f, 3 tries, then LINK_LOST → NO_DEVICE → re-HELLO.
- T_PING 60 f, T_SILENT 300 f as in §8.3.8.
- Offline queue: 8 × 60-byte entries in EWRAM, SRAM copy (`LBAQ`, CRC-16) on every change. SRAM
  type marker `SRAM_V113`.

## Host (Rust)
- `HostLink` is sans-IO: `on_rom_words`, `take_host_words(room)`, `send`, `recv`, `poll_event`.
  Time base = ticks (ROM STATUS words); wall time only for the 2 s LINK_LOST event.
- RTO 30 ticks, NAK holdoff 8 ticks, unacked ≤ 32, whole-packet credit check before a packet.
- HELLO: same epoch → `resume_result = 1`, same `host_session`; new epoch → new session. Link SEQ
  state is reset on every HELLO (§8.6.2); unacked host packets are counted as `abandoned`.
- `LinkTransport` gained `rx_room()` (the emulator lead-depth limit) next to the §9.6 methods.

## Not done in M3
- `spi32_linkspi` (gba-link-connection) backend and the LinkSPI cross test (§8.3.1, M3 scope):
  not implemented; only `spi32_raw`. The C/Rust cross test runs the ROM C code against Rust.
- 2 MHz clock switching, fallback toast, TX priority classes P1–P4 (single FIFO), NAK busy,
  PROTO_ERROR sheet, the link icon in the status bar (unchanged, to keep the M1 goldens).
