// LLM Boy Advance - LBA-Link v1 packet layer, ROM side (spec §8.5).
// Main loop only. Reassembly (with strict word structure), CRC16, SEQ/ACK
// (Go-back-N), credit/limit via STATUS, NAK, RTO, RESYNC.
//
// M3 robustness rules shared with the Rust host (docs/m3/protocol.md):
//  - STATUS is applied only when the last two STATUS words received are equal;
//    every change of our own STATUS is sent twice.
//  - every DATA word but a packet's last carries N=3 and a packet must end at a
//    word boundary; an invalid word or WSEQ gap aborts the partial packet.
//  - NAK holdoff: same expect at most once per LBA_NAK_HOLDOFF frames; a NAK for the
//    same expect within that window after a rewind is ignored.
#include "link/link_internal.h"
#include "link/crc16.h"
#ifdef LBA_DEBUG_SIM
#include <stdio.h>
#endif

LinkStats g_ls;

#define SLOT_BYTES (LBA_ROM_MAX_TX_PAYLOAD + LBA_PKT_OVERHEAD)
#define TX_FILL_WORDS 128u        // keep at most ~2 bursts of DATA queued in the TX word ring
#define REASM_BYTES (LBA_ROM_MAX_RX_PAYLOAD + LBA_PKT_OVERHEAD)

typedef struct TxSlot { u16 len; u8 seq; u8 sent; u8 b[SLOT_BYTES + 1]; } TxSlot;

static TxSlot s_slot[LBA_MAX_UNACKED] LW_EWRAM_BSS;
static u8  s_una;           // index of the oldest unacked slot
static u8  s_cnt;           // slots in use
static u8  s_send;          // next slot (relative to s_una) to pack
static u8  s_freed;         // acked slots before s_una still intact (ack-regression restore)
static u8  s_next_seq;
static u8  s_peer_ack;
static u32 s_last_status;   // body of the last STATUS received
static u8  s_have_status;
static u32 s_progress_frame;
static u8  s_rto_count;
static u8  s_rewind_exp; static u32 s_rewind_frame; static u8 s_rewind_valid;

static u8  s_rbuf[REASM_BYTES + 3] LW_EWRAM_BSS;
static u16 s_rhave, s_rneed;
static u8  s_ractive;
static u8  s_expect, s_ack;
static u16 s_consumed;
static u8  s_nak_exp; static u32 s_nak_frame; static u8 s_nak_valid;
static u8  s_crc_exp, s_crc_cnt;
static u8  s_st_ack; static u16 s_st_limit; static u8 s_st_valid;
// RESYNC
static u16 s_sync_nonce; static u32 s_sync_frame; static u8 s_sync_tries;

static inline u8 seq_next(u8 s) { return s == 255 ? 1 : (u8)(s + 1); }
static inline u8 seq_dist(u8 a, u8 b)   // forward distance a->b in the 1..255 ring
{
    int x = (int)(a ? a : 1) - 1, y = (int)(b ? b : 1) - 1;
    int d = (y - x) % 255;
    if (d < 0) d += 255;
    return (u8)d;
}
static inline TxSlot *slot(u32 i) { return &s_slot[(s_una + i) % LBA_MAX_UNACKED]; }

void pk_init(void)
{
    s_una = s_cnt = s_send = s_freed = 0;
    s_next_seq = 1;
    s_peer_ack = 0;
    s_have_status = 0;
    s_rto_count = 0;
    s_rewind_valid = 0;
    s_ractive = 0;
    s_expect = 1; s_ack = 0;
    s_consumed = 0;
    s_nak_valid = 0;
    s_crc_cnt = 0;
    s_st_valid = 0;
    s_sync_tries = 0;
}

void pk_reset_session(void)
{
    s_una = s_cnt = s_send = s_freed = 0;
    s_next_seq = 1;
    s_peer_ack = 0;
    s_have_status = 0;
    g_lw.peer_limit_ok = 0;
    s_rto_count = 0;
    s_rewind_valid = 0;
    s_ractive = 0;
    s_expect = 1; s_ack = 0;
    s_nak_valid = 0;
    s_crc_cnt = 0;
    s_sync_tries = 0;
    s_st_valid = 0;          // force a STATUS update
}

u32 pk_unacked(void) { return s_cnt; }
bool pk_can_send(void) { return s_cnt < LBA_MAX_UNACKED; }

// ---------------------------------------------------------------- TX
static bool pack_words(const u8 *b, u32 len)
{
    u32 n = (len + 2) / 3;
    if (LW_TX_CAP - lw_tx_used() < n) return false;
    u32 head = g_lw.tx_head;
    for (u32 i = 0, o = 0; i < n; i++, o += 3) {
        u32 k = len - o; if (k > 3) k = 3;
        u32 h = (LBA_KIND_DATA << 6) | (i == 0 ? LBA_H_SOP : 0) | k;
        u32 w = h << 24 | (u32)b[o] << 16;
        if (k > 1) w |= (u32)b[o + 1] << 8;
        if (k > 2) w |= b[o + 2];
        g_lw.tx_ring[head & (LW_TX_CAP - 1)] = w;
        head++;
    }
    g_lw.tx_head = head;           // publish after the words are written
    return true;
}

static u16 build(u8 *b, u8 type, u8 seq, const u8 *payload, u16 len)
{
    b[0] = LBA_MAGIC; b[1] = type; b[2] = seq; b[3] = (u8)len; b[4] = (u8)(len >> 8);
    for (u32 i = 0; i < len; i++) b[5 + i] = payload[i];
    u16 c = lba_crc16(b + 1, 4u + len);
    b[5 + len] = (u8)c; b[6 + len] = (u8)(c >> 8);
    return (u16)(len + LBA_PKT_OVERHEAD);
}

bool pk_queue_raw(u8 type, const u8 *payload, u16 len)
{
    static u8 tmp[96];
    if (len + LBA_PKT_OVERHEAD > sizeof tmp) return false;
    u16 n = build(tmp, type, 0, payload, len);
    return pack_words(tmp, n);
}

int pk_send(u8 type, const u8 *payload, u16 len)
{
    if (len > LBA_ROM_MAX_TX_PAYLOAD || s_cnt >= LBA_MAX_UNACKED) return -1;
    if (s_cnt + s_freed >= LBA_MAX_UNACKED) s_freed--;   // the oldest freed slot is reused
    TxSlot *t = slot(s_cnt);
    t->seq = s_next_seq;
    s_next_seq = seq_next(s_next_seq);
    t->sent = 0;
    t->len = build(t->b, type, t->seq, payload, len);
    s_cnt++;
    return 0;
}

void pk_fill_tx(void)
{
    u8 st = ss_state();
    if (st != LBA_ST_SESSION) return;
    bool any = false;
    while (s_send < s_cnt && lw_tx_used() < TX_FILL_WORDS) {
        TxSlot *t = slot(s_send);
        if (!pack_words(t->b, t->len)) break;
        if (t->sent) g_ls.pkts_retx++; else g_ls.pkts_tx++;
        if (s_send == 0) s_progress_frame = g_lw.frame;   // RTO clock for the oldest packet
        t->sent = 1;
        s_send++;
        any = true;
    }
    if (any) lw_poke();
}

static void tx_rewind(u8 expect)
{
    if (!s_cnt) return;
    g_ls.rewinds++;
    s_rewind_exp = expect; s_rewind_frame = g_lw.frame; s_rewind_valid = 1;
    lw_tx_flush();
    s_send = 0;
}

// ---------------------------------------------------------------- STATUS / LINK RX
static void apply_status(u8 ack, u16 limit)
{
    // ack must be in [peer_ack, highest seq sent] (serial compare)
    u8 hi = s_peer_ack;
    for (u32 i = 0; i < s_cnt; i++) { TxSlot *t = slot(i); if (t->sent) hi = t->seq; }
    bool ok_ack = ack == s_peer_ack;
    if (!ok_ack && ack != 0 && s_cnt) {
        u8 base = s_peer_ack ? s_peer_ack : 0;
        if (base == 0) ok_ack = seq_dist(1, ack) <= seq_dist(1, hi) && ack >= 1;
        else { u8 da = seq_dist(base, ack), dh = seq_dist(base, hi); ok_ack = da >= 1 && da <= dh; }
    }
    bool ok_lim = true;
    if (g_lw.peer_limit_ok) {
        s16 up = (s16)(u16)(limit - g_lw.peer_limit);
        s16 ahead = (s16)(u16)(limit - g_lw.tx_data_sent);
        ok_lim = up >= 0 && ahead <= (s16)LBA_HOST_RX_WINDOW;
    }
    if (!ok_ack && ok_lim && ack != s_peer_ack) {
        // A confirmed STATUS whose ack is *behind* ours: an earlier ack was corrupted in the
        // same way twice (M3 robustness rule 10). Take the packets back from the freed
        // slots and resend them; the receiver drops any it already has as duplicates.
        u8 d = seq_dist(ack ? ack : 0, s_peer_ack);
        if (ack != 0 && d >= 1 && d <= s_freed && s_cnt + d <= LBA_MAX_UNACKED) {
            s_una = (u8)((s_una + LBA_MAX_UNACKED - d) % LBA_MAX_UNACKED);
            s_cnt = (u8)(s_cnt + d); s_freed = (u8)(s_freed - d);
            for (u32 i = 0; i < d; i++) slot(i)->sent = 1;
            s_peer_ack = ack;
            g_ls.ack_restored++;
            lw_tx_flush();
            s_send = 0;
            s_progress_frame = g_lw.frame;
            return;
        }
    }
    if (!ok_ack || !ok_lim) { g_ls.status_rejected++; return; }
    g_ls.status_applied++;
    if (!g_lw.peer_limit_ok) {
        // first STATUS of the session: align our counter (nothing of ours in flight)
        g_lw.tx_data_sent = (u16)(limit - LBA_HOST_RX_WINDOW);
        g_lw.peer_limit = limit;
        g_lw.peer_limit_ok = 1;
    } else {
        g_lw.peer_limit = limit;
    }
    if (ack != s_peer_ack) {
        s_peer_ack = ack;
        s_progress_frame = g_lw.frame;
        s_rto_count = 0;
        while (s_cnt && slot(0)->sent) {
            u8 s = slot(0)->seq;
            s_una = (u8)((s_una + 1) % LBA_MAX_UNACKED);
            s_cnt--;
            if (s_freed < LBA_MAX_UNACKED) s_freed++;
            if (s_send) s_send--;
            if (s == ack) break;
        }
    }
}

static void process_link(u32 w)
{
    u32 lt = (w >> 24) & 7u;
    u8 a = (u8)(w >> 16), b = (u8)(w >> 8), c = (u8)w;
    switch (lt) {
    case LBA_LT_STATUS: {
        u32 body = w & 0x00FFFFFFu;
        bool confirmed = s_have_status && s_last_status == body;
        s_last_status = body; s_have_status = 1;
        if (confirmed && (ss_state() == LBA_ST_SESSION || ss_state() == LBA_ST_RESYNC))
            apply_status(a, (u16)(b | c << 8));
        break;
    }
    case LBA_LT_NAK:
        g_ls.naks_rx++;
        if (ss_state() != LBA_ST_SESSION) break;
        if (s_rewind_valid && s_rewind_exp == a && g_lw.frame - s_rewind_frame < LBA_NAK_HOLDOFF) break;
        tx_rewind(a);
        break;
    case LBA_LT_PONG:
        g_ls.pongs_rx++;
        break;
    case LBA_LT_SYNC: {
        u16 nonce = (u16)(a | b << 8);
        if (c == 1) {
            if (ss_state() == LBA_ST_RESYNC && nonce == s_sync_nonce) {
                g_ls.resync_ok++;
                s_sync_tries = 0;
                s_rto_count = 0;
                s_crc_cnt = 0;
                s_progress_frame = g_lw.frame;
                ss_set_state(LBA_ST_SESSION);
            }
        } else if (ss_state() == LBA_ST_SESSION) {
            // host-initiated RESYNC: drop partial, rewind, answer phase 1 + STATUS
            pk_abort_rx();
            tx_rewind(0);
            lw_ltx_push(lw_link_word(LBA_LT_SYNC, a, b, 1));
            s_st_valid = 0;
        }
        break;
    }
    default: break;
    }
}

// ---------------------------------------------------------------- DATA RX
static void nak(u8 reason)
{
    if (s_nak_valid && s_nak_exp == s_expect && g_lw.frame - s_nak_frame < LBA_NAK_HOLDOFF) return;
    s_nak_valid = 1; s_nak_exp = s_expect; s_nak_frame = g_lw.frame;
    g_ls.naks_tx++;
    lw_ltx_push(lw_link_word(LBA_LT_NAK, s_expect, reason, 0));
}

void pk_abort_rx(void) { s_ractive = 0; s_rhave = 0; }

static void on_packet(void)
{
    u16 plen = (u16)(s_rneed - LBA_PKT_OVERHEAD);
    u8 type = s_rbuf[1], seq = s_rbuf[2];
    const u8 *p = s_rbuf + LBA_PKT_HDR;
    if (seq == 0) {
        if (type == LBA_T_HELLO_ACK) ss_on_hello_ack(p, plen);
        return;
    }
    u8 st = ss_state();
    if (st != LBA_ST_SESSION && st != LBA_ST_RESYNC) return;   // not acked; the host re-sends
    if (seq == s_expect) {
        g_ls.pkts_rx++;
        s_crc_cnt = 0;
        ss_dispatch(type, p, plen);       // applied before the ack goes up (§8.5.3)
#ifdef LBA_DEBUG_SIM
        fprintf(stderr, "ROM frame %u deliver seq %u type %02x len %u\n", (unsigned)g_lw.frame, seq, type, plen);
#endif
        s_ack = seq;
        s_expect = seq_next(seq);
    } else if (s_ack && seq_dist(seq, s_ack) < LBA_DUP_RANGE) {
        g_ls.pkts_dup++;
        s_st_valid = 0;                   // re-send the ack
    } else {
        g_ls.pkts_ooo++;
        nak(LBA_NAK_ORDER);
    }
}

static void feed(u32 w)
{
    u32 h = w >> 24;
    u32 n = h & 3u;
    if (h & LBA_H_SOP) {
        s_ractive = 0;
        if ((u8)(w >> 16) != LBA_MAGIC) { g_ls.magic_err++; nak(LBA_NAK_MAGIC); return; }
        s_ractive = 1; s_rhave = 0; s_rneed = 0;
    } else if (!s_ractive) {
        return;
    }
    u8 by[3] = { (u8)(w >> 16), (u8)(w >> 8), (u8)w };
    for (u32 i = 0; i < n; i++) {
        s_rbuf[s_rhave++] = by[i];
        if (s_rhave == LBA_PKT_HDR) {
            u16 len = (u16)(s_rbuf[3] | s_rbuf[4] << 8);
            if (len > LBA_ROM_MAX_RX_PAYLOAD) { s_ractive = 0; g_ls.len_err++; nak(LBA_NAK_LEN); return; }
            s_rneed = (u16)(len + LBA_PKT_OVERHEAD);
        }
    }
    if (s_rneed && s_rhave >= s_rneed) {
        s_ractive = 0;
        if (s_rhave != s_rneed) { g_ls.len_err++; nak(LBA_NAK_LEN); return; }
        u16 plen = (u16)(s_rneed - LBA_PKT_OVERHEAD);
        u16 c = lba_crc16(s_rbuf + 1, 4u + plen);
        u16 got = (u16)(s_rbuf[LBA_PKT_HDR + plen] | s_rbuf[LBA_PKT_HDR + plen + 1] << 8);
        if (c != got) {
            g_ls.crc_err++;
            if (s_crc_exp == s_expect) s_crc_cnt++; else { s_crc_exp = s_expect; s_crc_cnt = 1; }
            nak(LBA_NAK_CRC);
            if (s_crc_cnt >= 3 && ss_state() == LBA_ST_SESSION) { s_crc_cnt = 0; pk_resync_start(); }
            return;
        }
        on_packet();
        return;
    }
    if (n != 3) { s_ractive = 0; g_ls.len_err++; nak(LBA_NAK_LEN); }
}

void pk_process_rx(void)
{
    while (g_lw.lq_tail != g_lw.lq_head) {
        u32 w = g_lw.lq[g_lw.lq_tail & (LW_LQ_CAP - 1)];
        g_lw.lq_tail = g_lw.lq_tail + 1;
        process_link(w);
    }
    // At most one window per frame: keeps the frame cost bounded.
    u32 budget = LBA_ROM_RX_WINDOW + 64;
    while (g_lw.rx_tail != g_lw.rx_head && budget--) {
        u32 w = g_lw.rx_ring[g_lw.rx_tail & (LW_RX_CAP - 1)];
        g_lw.rx_tail = g_lw.rx_tail + 1;
        if (w == LW_MARK_ABORT || w == LW_MARK_GAP) {
            if (s_ractive) { s_ractive = 0; nak(LBA_NAK_WSEQ_GAP); }
            continue;
        }
        s_consumed++;
        feed(w);
    }
}

// ---------------------------------------------------------------- timers, STATUS
void pk_resync_start(void)
{
    g_ls.resyncs++;
    ss_set_state(LBA_ST_RESYNC);
    pk_abort_rx();
    lw_tx_flush();
    s_send = 0;
    s_sync_nonce = (u16)(ss_rand() | 1);
    s_sync_frame = g_lw.frame;
    s_sync_tries++;
    for (int i = 0; i < 4; i++) lw_ltx_push(lw_link_word(LBA_LT_SYNC, s_sync_nonce, s_sync_nonce >> 8, 0));
    lw_poke();
}

static u32 s_stall_frames, s_credit_frame;

void pk_timers(void)
{
    u8 st = ss_state();
    if (st == LBA_ST_SESSION) {
        // R->H credit exhausted with data queued: send our DATA-word count twice (CREDIT
        // sync, M3) so the host can return credit for words it never received.
        bool stalled = g_lw.tx_head != g_lw.tx_tail && g_lw.peer_limit_ok
                       && (s16)(u16)(g_lw.peer_limit - g_lw.tx_data_sent) <= 0;
        s_stall_frames = stalled ? s_stall_frames + 1 : 0;
        if (s_stall_frames >= 4 && g_lw.frame - s_credit_frame >= 8) {
            s_credit_frame = g_lw.frame;
            u16 n = g_lw.tx_data_sent;
            lw_ltx_push(lw_link_word(LBA_LT_CREDIT, n, n >> 8, 0));
            lw_ltx_push(lw_link_word(LBA_LT_CREDIT, n, n >> 8, 0));
        }
        if (s_cnt && s_send && g_lw.frame - s_progress_frame >= LBA_T_RTO) {
            g_ls.rto++;
            s_progress_frame = g_lw.frame;
            if (++s_rto_count >= LBA_RTO_RESYNC) { s_rto_count = 0; pk_resync_start(); return; }
            tx_rewind(0);
        }
        // invalid headers: >= 4 within roughly 16 words (approximated per frame)
        if (g_lw.inval_recent >= 4) { g_lw.inval_recent = 0; pk_resync_start(); return; }
        g_lw.inval_recent = 0;
    } else if (st == LBA_ST_RESYNC) {
        if (g_lw.frame - s_sync_frame >= LBA_T_SYNC) {
            if (s_sync_tries >= LBA_SYNC_TRIES) { s_sync_tries = 0; ss_link_lost(); return; }
            g_ls.resyncs--;          // same RESYNC, next try (pk_resync_start counts tries)
            pk_resync_start();
        }
    }
}

void pk_update_status(void)
{
    u16 limit = (u16)(s_consumed + g_lw.credit_lost + LBA_ROM_RX_WINDOW);
    if (!s_st_valid || s_st_ack != s_ack || s_st_limit != limit) {
        bool changed = !s_st_valid || s_st_ack != s_ack || s_st_limit != limit;
        s_st_ack = s_ack; s_st_limit = limit; s_st_valid = 1;
        g_lw.status_word = lw_link_word(LBA_LT_STATUS, s_ack, limit, limit >> 8);
#ifdef LBA_DEBUG_SIM
        fprintf(stderr, "ROM frame %u STATUS ack %u limit %u\n", (unsigned)g_lw.frame, s_ack, limit);
#endif
        if (changed) g_lw.status_due = 2;     // twice: the host confirms on two equal STATUS
    }
}
