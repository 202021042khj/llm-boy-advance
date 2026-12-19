// LLM Boy Advance - LBA-Link v1 word layer (spec §8.3.3, §8.3.5-8.3.7, §8.4).
// Serial ISR, TM3 SI-retry ISR and the VBlank kick. ARM in IWRAM on the GBA.
// No packet parsing, CRC or VRAM here: DATA words go to the RX ring, LINK words to
// the LINK queue, and the main loop (packet.c) does the rest.
#include "link/link_internal.h"
#include "link/spi32.h"

LinkWordState g_lw;

static inline bool tx_credit_ok(void)
{
    return !g_lw.peer_limit_ok || (s16)(u16)(g_lw.peer_limit - g_lw.tx_data_sent) > 0;
}

static inline bool tx_data_ready(void)
{
    return g_lw.tx_head != g_lw.tx_tail && tx_credit_ok();
}

static inline bool tx_anything(void)
{
    return g_lw.ltx_head != g_lw.ltx_tail || g_lw.status_due || tx_data_ready();
}

// Classify one received word (§8.4.3, §8.3.7).
static inline void on_rx(u32 w)
{
    if (w == LBA_WORD_NULL) {
        g_lw.null_rx++;
        g_lw.ff_run = 0;
        g_lw.peer_more = 0;
        g_lw.valid_seen = 1;
        return;
    }
    u32 h = w >> 24;
    u32 k = h >> 6;
    if (k == LBA_KIND_INVALID || k == LBA_KIND_NULL || (k == LBA_KIND_DATA && (h & 3u) == 0)) {
        if (w == LBA_WORD_NODEV) { g_lw.ff_run++; g_lw.ff_total++; }
        else { g_lw.ff_run = 0; g_lw.inval_rx++; g_lw.inval_recent++; }
        g_lw.peer_more = 0;
        if (g_lw.marker_armed && g_lw.rx_head - g_lw.rx_tail < LW_RX_CAP) {
            g_lw.rx_ring[g_lw.rx_head & (LW_RX_CAP - 1)] = LW_MARK_ABORT;
            g_lw.rx_head = g_lw.rx_head + 1;
            g_lw.marker_armed = 0;
        }
        return;
    }
    g_lw.ff_run = 0;
    g_lw.valid_seen = 1;
    g_lw.last_nonnull_frame = g_lw.frame;
    u32 s = (h >> 3) & 3u;
    if (g_lw.rx_have) {
        if (s == g_lw.rx_last) { g_lw.dup_rx++; return; }      // slave reload failure
        if (s != ((g_lw.rx_last + 1u) & 3u)) {                  // lost word(s)
            g_lw.gap_rx++;
            if (g_lw.rx_head - g_lw.rx_tail < LW_RX_CAP) {
                g_lw.rx_ring[g_lw.rx_head & (LW_RX_CAP - 1)] = LW_MARK_GAP;
                g_lw.rx_head = g_lw.rx_head + 1;
            }
        }
    }
    g_lw.rx_have = 1;
    g_lw.rx_last = (u8)s;
    g_lw.peer_more = (h & LBA_H_MORE) != 0;
    if (k == LBA_KIND_DATA) {
        g_lw.rx_data_total++;
        if (g_lw.rx_head - g_lw.rx_tail < LW_RX_CAP) {
            g_lw.rx_ring[g_lw.rx_head & (LW_RX_CAP - 1)] = w;
            g_lw.rx_head = g_lw.rx_head + 1;
            g_lw.marker_armed = 1;
        } else {
            g_lw.rx_overflow++;
        }
        g_lw.prev_credit = 0;
    } else if ((h & 7u) == LBA_LT_CREDIT) {
        // CREDIT sync (M3): two identical words in a row carry the host's DATA-word count.
        // Words it counted that we never accepted were lost in transit: give the credit back.
        u32 body = w & 0x00FFFFFFu;
        if (g_lw.prev_credit == (body | 0x01000000u)) {
            u16 lost = (u16)(((body >> 16) & 0xFFu) | ((body >> 8) & 0xFFu) << 8);
            lost = (u16)(lost - (u16)g_lw.rx_data_total);
            if (lost <= LW_RX_CAP) { g_lw.credit_lost += lost; g_lw.rx_data_total += lost; }
            g_lw.credit_syncs++;
            g_lw.prev_credit = 0;
        } else {
            g_lw.prev_credit = body | 0x01000000u;
        }
    } else {
        g_lw.prev_credit = 0;
        if (g_lw.lq_head - g_lw.lq_tail < LW_LQ_CAP) {
            g_lw.lq[g_lw.lq_head & (LW_LQ_CAP - 1)] = w;
            g_lw.lq_head = g_lw.lq_head + 1;
        } else {
            g_lw.lq_overflow++;
        }
    }
}

// Next TX word: LINK > STATUS > DATA > NULL (§8.3.6), stamped with WSEQ and MORE.
static inline u32 next_tx(void)
{
    u32 w;
    if (g_lw.ltx_head != g_lw.ltx_tail) {
        w = g_lw.ltx[g_lw.ltx_tail & (LW_LTX_CAP - 1)];
        g_lw.ltx_tail = g_lw.ltx_tail + 1;
    } else if (g_lw.status_due) {
        g_lw.status_due--;
        w = g_lw.status_word;
    } else if (tx_data_ready()) {
        w = g_lw.tx_ring[g_lw.tx_tail & (LW_TX_CAP - 1)];
        g_lw.tx_tail = g_lw.tx_tail + 1;
        g_lw.tx_data_sent = (u16)(g_lw.tx_data_sent + 1);
    } else {
        return LBA_WORD_NULL;
    }
    g_lw.tx_wseq = (u8)((g_lw.tx_wseq + 1u) & 3u);
    w &= ~((u32)(LBA_H_MORE | 0x18u) << 24);
    w |= (u32)g_lw.tx_wseq << 27;
    if (tx_anything()) w |= (u32)LBA_H_MORE << 24;
    return w;
}

// Burst continuation rule (§8.3.5).
static inline bool should_continue(void)
{
    if (g_lw.clk_mode != LW_CLK_RUN) return false;
    if (g_lw.words_frame >= g_lw.burst_max) return false;
    if (g_lw.words_frame < LBA_POLL_MIN) return true;
    return tx_anything() || g_lw.peer_more || g_lw.waiting;
}

// §8.3.3 steps 1-3. Never starts while Start=1; SI High -> TM3 retry, no busy wait.
static void try_start(void)
{
    if (spi_busy()) { g_lw.overlap++; return; }
    // 8 x 0xFFFFFFFF in a session: stop clocking until link_update enters NO_DEVICE, so
    // detection is exactly LBA_T_NODEV_WORDS words (§8.3.7) and not "8 + whatever the ISR
    // clocked before the main loop ran" (T7 unplug saw 9).
    if (g_lw.clk_mode == LW_CLK_RUN && g_lw.ff_run >= LBA_T_NODEV_WORDS) {
        g_lw.probe_burst = 0;
        g_lw.chain_active = 0;
        return;
    }
    bool force = g_lw.probe_burst != 0;
    if (!force && !spi_si_ready()) {
        if (++g_lw.si_retries > LBA_SI_RETRY_MAX) {
            g_lw.si_burst_end++;
            g_lw.si_retries = 0;
            g_lw.chain_active = 0;           // end of this burst; next VBlank retries
            return;
        }
        g_lw.si_retry_total++;
        spi_retry_arm();
        return;
    }
    g_lw.si_retries = 0;
    u32 tx;
    if (force) { g_lw.probe_burst--; g_lw.probes_forced++; tx = LBA_WORD_NULL; }
    else tx = next_tx();
    g_lw.xfer_active = 1;
    g_lw.xfer_frame = g_lw.frame;
    g_lw.last_word_frame = g_lw.frame;
    spi_start(tx);
}

void lw_serial_isr(void)
{
    u32 t0 = spi_cycles();
    u32 rx = spi_read();
    g_lw.xfer_active = 0;
    g_lw.words_frame++;
    g_lw.words_total++;
    on_rx(rx);
    if (g_lw.probe_burst && rx != LBA_WORD_NODEV) g_lw.probe_burst = 0;   // device answered
    if (g_lw.probe_burst || should_continue()) try_start();
    else g_lw.chain_active = 0;
    u32 dt = (spi_cycles() - t0) & 0xFFFFu;
    g_lw.isr_count++;
    g_lw.isr_cycles_total += dt;
    if (dt > g_lw.isr_cycles_max) g_lw.isr_cycles_max = dt;
}

void lw_timer_isr(void)
{
    spi_retry_disarm();
    if (g_lw.chain_active && !g_lw.xfer_active) try_start();
}

// End of the VBlank ISR (§8.3.5): reset the per-frame budget and start a burst.
void lw_kick(void)
{
    g_lw.frame = g_lw.frame + 1;
    g_lw.words_frame = 0;
    u8 mode = g_lw.clk_mode;
    if (mode == LW_CLK_OFF) return;
    if (mode == LW_CLK_RUN && g_lw.status_due == 0) g_lw.status_due = 1;   // >= 1 STATUS per frame
    if (g_lw.chain_active) return;          // previous chain still running: it continues
    if (mode == LW_CLK_PROBE && (g_lw.frame % LBA_NODEV_PROBE_EVERY) != 0 && !g_lw.probe_burst) return;
    g_lw.chain_active = 1;
    g_lw.si_retries = 0;
    try_start();
}

// ---------------------------------------------------------------- main context
void lw_init(void)
{
    u8 *p = (u8 *)&g_lw;
    for (u32 i = 0; i < sizeof g_lw; i++) p[i] = 0;
    g_lw.burst_max = LBA_BURST_MAX_256K;
    spi_init();
}

void lw_poke(void)
{
    LW_IRQ_SAVE();
    if (!g_lw.chain_active && g_lw.clk_mode == LW_CLK_RUN && g_lw.words_frame < g_lw.burst_max) {
        g_lw.chain_active = 1;
        g_lw.si_retries = 0;
        try_start();
    }
    LW_IRQ_RESTORE();
}

void lw_tx_flush(void)
{
    LW_IRQ_SAVE();
    g_lw.tx_tail = g_lw.tx_head;     // a cut packet is dropped by the receiver at the next SOP
    LW_IRQ_RESTORE();
}

// T_WORD_WD (§8.3.8): Start set but no completion IRQ for 2 frames -> reinit.
void lw_watchdog(void)
{
    LW_IRQ_SAVE();
    if (g_lw.xfer_active && g_lw.frame - g_lw.xfer_frame >= LBA_T_WORD_WD) {
        spi_retry_disarm();
        spi_init();
        g_lw.xfer_active = 0;
        g_lw.chain_active = 0;
        g_ls.wd_resets++;
    }
    LW_IRQ_RESTORE();
}
