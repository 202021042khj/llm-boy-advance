// LLM Boy Advance - LBA-Link v1 internals shared by word/packet/session.
#ifndef LBA_LINK_INTERNAL_H
#define LBA_LINK_INTERNAL_H

#include "link/link.h"

#define LW_RX_CAP   1024u   // physical RX data ring (credit window LBA_ROM_RX_WINDOW = 512)
#define LW_TX_CAP   512u
#define LW_LQ_CAP   32u     // received LINK words -> main
#define LW_LTX_CAP  32u     // LINK words to send <- main
#define LW_MARK_ABORT 0xC0000000u   // marker in the RX data ring (KIND=11 never stored otherwise)
#define LW_MARK_GAP   0xC0000001u

enum { LW_CLK_OFF = 0, LW_CLK_PROBE = 1, LW_CLK_RUN = 2 };

typedef struct LinkWordState {
    // rings (SPSC; indices free-running)
    volatile u32 rx_head, rx_tail;
    volatile u32 lq_head, lq_tail;
    volatile u32 tx_head, tx_tail;
    volatile u32 ltx_head, ltx_tail;
    u32 rx_ring[LW_RX_CAP];
    u32 lq[LW_LQ_CAP];
    u32 tx_ring[LW_TX_CAP];
    u32 ltx[LW_LTX_CAP];
    // main -> ISR
    volatile u32 status_word;     // LINK STATUS without MORE/WSEQ
    volatile u8  status_due;      // STATUS words still to send
    volatile u8  clk_mode;
    volatile u8  waiting;         // pending_rx_request
    volatile u8  probe_burst;     // forced NULL probes left (ignore SI)
    volatile u16 peer_limit;      // host credit limit (valid if peer_limit_ok)
    volatile u8  peer_limit_ok;
    u8  burst_max;
    // ISR state
    volatile u8 chain_active, xfer_active;
    u8  tx_wseq, rx_last, rx_have, peer_more, si_retries, marker_armed;
    volatile u8 valid_seen;       // NULL or valid header since cleared (NO_DEVICE exit)
    u16 words_frame;
    volatile u16 tx_data_sent;    // DATA words sent (mod 65536)
    volatile u32 frame;           // VBlank count (kick)
    volatile u32 xfer_frame, last_word_frame, last_nonnull_frame;
    volatile u32 ff_run;
    u32 prev_credit;               // body of the previous word if it was a CREDIT (0 = none)
    volatile u32 credit_lost;      // H->R DATA words lost in transit (CREDIT sync), added to the limit
    volatile u32 inval_recent;
    // counters
    volatile u32 words_total, null_rx, inval_rx, ff_total, dup_rx, gap_rx, rx_overflow, lq_overflow;
    volatile u32 si_retry_total, si_burst_end, overlap, probes_forced, rx_data_total;
    volatile u32 isr_count, isr_cycles_total, isr_cycles_max;
    volatile u32 credit_syncs;
} LinkWordState;

extern LinkWordState g_lw;

// word.iwram.c (ISR context)
LW_IWRAM_FN void lw_serial_isr(void);
LW_IWRAM_FN void lw_timer_isr(void);
LW_IWRAM_FN void lw_kick(void);
// word.iwram.c (main context)
LW_IWRAM_FN void lw_init(void);
LW_IWRAM_FN void lw_poke(void);                // start a chain now if idle (new TX data mid-frame)
LW_IWRAM_FN void lw_tx_flush(void);            // drop queued TX data words (rewind / RESYNC)
LW_IWRAM_FN void lw_watchdog(void);            // T_WORD_WD
static inline u32 lw_tx_used(void) { return g_lw.tx_head - g_lw.tx_tail; }
static inline bool lw_ltx_push(u32 w)
{
    if (g_lw.ltx_head - g_lw.ltx_tail >= LW_LTX_CAP) return false;
    g_lw.ltx[g_lw.ltx_head & (LW_LTX_CAP - 1)] = w;
    g_lw.ltx_head = g_lw.ltx_head + 1;
    return true;
}
static inline u32 lw_link_word(u32 ltype, u32 p0, u32 p1, u32 p2)
{
    return ((LBA_KIND_LINK << 6 | (ltype & 7u)) << 24) | ((p0 & 0xFF) << 16) | ((p1 & 0xFF) << 8) | (p2 & 0xFF);
}

// packet.c
void pk_init(void);
void pk_reset_session(void);       // HELLO_ACK: SEQ state reset (§8.6.2)
void pk_process_rx(void);
void pk_fill_tx(void);
void pk_timers(void);
void pk_update_status(void);
bool pk_queue_raw(u8 type, const u8 *payload, u16 len);   // unsequenced (HELLO)
int  pk_send(u8 type, const u8 *payload, u16 len);
bool pk_can_send(void);
void pk_resync_start(void);
void pk_abort_rx(void);
u32  pk_unacked(void);
extern LinkStats g_ls;

// session.c
u8   ss_state(void);
void ss_set_state(u8 st);
void ss_on_hello_ack(const u8 *p, u16 len);
void ss_dispatch(u8 type, const u8 *p, u16 len);   // in-order sequenced packets
void ss_link_lost(void);
u32  ss_rand(void);

#endif
