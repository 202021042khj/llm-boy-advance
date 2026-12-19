// LLM Boy Advance - LBA-Link v1 ROM side, public API (spec §8).
//   word.iwram.c  serial/TM3 ISRs, VBlank kick, word rings, WSEQ (ARM, IWRAM)
//   packet.c      reassembly, CRC16, SEQ/ACK, Go-back-N, credit, RESYNC
//   session.c     link state machine, HELLO, timeouts, offline queue (SRAM)
//   spi32.h       spi32_raw backend (registers of §8.3.1); host sim replaces it
#ifndef LBA_LINK_LINK_H
#define LBA_LINK_LINK_H

#include "link/link_port.h"
#include "link/lba_proto.h"

// Counters exported for the link test screen, LBA_STATUS (romResult) and the
// host simulator. All u32, frozen layout (see LinkResult in session.c).
typedef struct LinkStats {
    u32 state;            // LBA_ST_*
    u32 epoch;
    u32 host_session;
    u32 frame;
    u32 words_total;      // completed transfers
    u32 null_rx, inval_rx, ff_total, dup_rx, gap_rx;
    u32 rx_overflow, lq_overflow;
    u32 si_retry_total, si_burst_end, overlap, probes_forced, wd_resets;
    u32 pkts_rx, pkts_dup, pkts_ooo, crc_err, len_err, magic_err;
    u32 naks_tx, naks_rx, rewinds, rto, pkts_tx, pkts_retx;
    u32 status_applied, status_rejected;
    u32 resyncs, resync_ok, link_lost, nodev_enter, nodev_words, hello_tx, sessions;
    u32 state_changes;    // UI-visible link state transitions
    u32 isr_count, isr_cycles_total, isr_cycles_max; // serial ISR cost (TM2, GBA only)
    u32 pings_tx, pongs_rx;
    u32 oq_count, oq_sent, oq_accepted, last_msg_id;
    u32 ack_restored;       // M3 rule 10: packets taken back after an ack regression
} LinkStats;

void link_init(u16 epoch_seed, bool enabled);
void link_update(void);                 // main loop, once per frame
u8   link_state(void);
u16  link_epoch(void);
const LinkStats *link_stats(void);

// Sequenced send (R->H). 0 ok, -1 no session / queue full / too long.
int  link_send(u8 type, const u8 *payload, u16 len);
bool link_can_send(void);
void link_set_waiting(bool waiting);    // "pending_rx_request" of the burst rule
void link_set_enabled(bool on);

// Offline queue (§8.6.4): CHAT_SEND kept until CHAT_ACCEPT, persisted in SRAM.
#define LINK_OQ_MAX      8
#define LINK_OQ_TEXT_MAX 240   // M4: one OSK message (UTF-8 bytes); SRAM layout v2
int  link_chat_send(const u8 *utf8, u32 len);   // msg_id, or -1 if the queue is full
u32  link_oq_count(void);

// M4: display caps for HELLO / CAPS_UPDATE (font_id 0 G7, 1 G9, 2 G11; text column px).
void link_set_caps(u8 font_id, u8 ui_lang);

// Implemented by the app (GBA: ui/linktest.c; host sim: sim.c).
void link_app_on_packet(u8 type, const u8 *payload, u16 len);

#endif
