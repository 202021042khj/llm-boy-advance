// LLM Boy Advance - LBA-Link v1 session layer, ROM side (spec §8.3.7-8.3.8, §8.6).
// State machine DISABLED/NO_DEVICE/HELLO_WAIT/SESSION/RESYNC, HELLO, timeouts,
// offline queue (EWRAM copy + SRAM backup).
#include "link/link_internal.h"
#include "link/crc16.h"

static u8  s_state;
static u8  s_enabled;
static u16 s_epoch;
static u8  s_font_id = 1, s_ui_lang = 1;
static u32 s_host_session;
static u32 s_hello_frame;
static u8  s_hello_sent;
static u32 s_ping_frame;
static u32 s_session_frame;
static u8  s_oq_release;
static u32 s_rng;

// ---------------------------------------------------------------- offline queue
typedef struct OqEntry { u16 msg_id; u8 len; u8 st; u8 text[LINK_OQ_TEXT_MAX]; } OqEntry;   // st: 0 free, 1 queued, 2 sent
static OqEntry s_oq[LINK_OQ_MAX] LW_EWRAM_BSS;
static u16 s_last_msg_id;

// SRAM layout (§8.13 #6, M3): 0 "LBAQ", 4 version u8, 5 count u8, 6 last_msg_id u16,
// 8 host_session u32, 12 entries [msg_id u16, len u8, st u8, text 60] x 8, then crc16 u16.
#define SRAM_MAGIC   0x5141424Cu   // "LBAQ"
#define SRAM_VER     2u   // v2 (M4): 240-byte entries
#define SRAM_ENTRY   (4 + LINK_OQ_TEXT_MAX)
#define SRAM_BYTES   (12 + SRAM_ENTRY * LINK_OQ_MAX)

#ifdef LBA_HOST_SIM
u8 g_sim_sram[0x8000] __attribute__((aligned(4)));
#define SRAM_PTR ((volatile u8 *)g_sim_sram)
#else
#define SRAM_PTR ((volatile u8 *)0x0E000000)
// Save-type marker for emulators/flashcarts (32 KB SRAM).
__attribute__((used)) static const char k_save_id[] = "SRAM_V113";
#endif

static void sram_save(void)
{
    static u8 b[SRAM_BYTES];
    u32 o = 0, n = 0;
    b[o++] = 'L'; b[o++] = 'B'; b[o++] = 'A'; b[o++] = 'Q';
    b[o++] = SRAM_VER;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) if (s_oq[i].st) n++;
    b[o++] = (u8)n;
    b[o++] = (u8)s_last_msg_id; b[o++] = (u8)(s_last_msg_id >> 8);
    for (u32 k = 0; k < 4; k++) b[o++] = (u8)(s_host_session >> (8 * k));
    for (u32 i = 0; i < LINK_OQ_MAX; i++) {
        OqEntry *e = &s_oq[i];
        b[o++] = (u8)e->msg_id; b[o++] = (u8)(e->msg_id >> 8); b[o++] = e->len; b[o++] = e->st ? 1 : 0;
        for (u32 k = 0; k < LINK_OQ_TEXT_MAX; k++) b[o++] = e->text[k];
    }
    u16 c = lba_crc16(b, o);
    volatile u8 *s = SRAM_PTR;
    for (u32 i = 0; i < o; i++) s[i] = b[i];   // SRAM: 8-bit bus, byte writes only
    s[o] = (u8)c; s[o + 1] = (u8)(c >> 8);
}

static void sram_load(void)
{
    static u8 b[SRAM_BYTES + 2];
    volatile u8 *s = SRAM_PTR;
    for (u32 i = 0; i < sizeof b; i++) b[i] = s[i];
    if (b[0] != 'L' || b[1] != 'B' || b[2] != 'A' || b[3] != 'Q' || b[4] != SRAM_VER) return;
    u16 c = lba_crc16(b, SRAM_BYTES);
    if (c != (u16)(b[SRAM_BYTES] | b[SRAM_BYTES + 1] << 8)) return;
    s_last_msg_id = (u16)(b[6] | b[7] << 8);
    s_host_session = (u32)b[8] | (u32)b[9] << 8 | (u32)b[10] << 16 | (u32)b[11] << 24;
    u32 o = 12;
    for (u32 i = 0; i < LINK_OQ_MAX; i++, o += SRAM_ENTRY) {
        OqEntry *e = &s_oq[i];
        e->msg_id = (u16)(b[o] | b[o + 1] << 8);
        e->len = b[o + 2] > LINK_OQ_TEXT_MAX ? LINK_OQ_TEXT_MAX : b[o + 2];
        e->st = b[o + 3] ? 1 : 0;           // everything restored is re-sent
        for (u32 k = 0; k < LINK_OQ_TEXT_MAX; k++) e->text[k] = b[o + 4 + k];
    }
}

static void oq_send_pending(void)
{
    if (s_state != LBA_ST_SESSION || !s_oq_release) return;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) {
        OqEntry *e = &s_oq[i];
        if (e->st != 1) continue;
        u8 p[8 + LINK_OQ_TEXT_MAX];
        p[0] = (u8)e->msg_id; p[1] = (u8)(e->msg_id >> 8);
        p[2] = 1; p[3] = 0;          // conv_id 1
        p[4] = 0;                    // part
        p[5] = 0x01 | 0x04;          // last | from_offline_queue
        for (u32 k = 0; k < e->len; k++) p[6 + k] = e->text[k];
        if (pk_send(LBA_T_CHAT_SEND, p, (u16)(6 + e->len)) != 0) return;
        e->st = 2;
        g_ls.oq_sent++;
    }
}

static void oq_remove_upto(u16 msg_id, bool exact)
{
    bool ch = false;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) {
        OqEntry *e = &s_oq[i];
        if (!e->st) continue;
        if (exact ? e->msg_id == msg_id : (s16)(u16)(e->msg_id - msg_id) <= 0) {
            e->st = 0; ch = true;
            g_ls.oq_accepted++;
        }
    }
    if (ch) sram_save();
}

int link_chat_send(const u8 *utf8, u32 len)
{
    if (len > LINK_OQ_TEXT_MAX) len = LINK_OQ_TEXT_MAX;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) {
        OqEntry *e = &s_oq[i];
        if (e->st) continue;
        s_last_msg_id = (u16)(s_last_msg_id + 1);
        if (!s_last_msg_id) s_last_msg_id = 1;
        e->msg_id = s_last_msg_id;
        e->len = (u8)len;
        for (u32 k = 0; k < len; k++) e->text[k] = utf8[k];
        e->st = 1;
        sram_save();
        oq_send_pending();
        return e->msg_id;
    }
    return -1;
}

u32 link_oq_count(void)
{
    u32 n = 0;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) if (s_oq[i].st) n++;
    return n;
}

// ---------------------------------------------------------------- state machine
u32 ss_rand(void)
{
    s_rng ^= s_rng << 13; s_rng ^= s_rng >> 17; s_rng ^= s_rng << 5;
    return s_rng;
}

u8 ss_state(void) { return s_state; }

void ss_set_state(u8 st)
{
    if (st == s_state) return;
    s_state = st;
    g_ls.state_changes++;
    switch (st) {
    case LBA_ST_DISABLED:   g_lw.clk_mode = LW_CLK_OFF; break;
    case LBA_ST_NO_DEVICE:  g_lw.clk_mode = LW_CLK_PROBE; break;
    default:                g_lw.clk_mode = LW_CLK_RUN; break;
    }
}

static void enter_nodev(void)
{
    g_ls.nodev_enter++;
    g_ls.nodev_words = g_lw.ff_run;
    pk_abort_rx();
    lw_tx_flush();
    g_lw.probe_burst = 0;
    g_lw.valid_seen = 0;
    ss_set_state(LBA_ST_NO_DEVICE);
}

void ss_link_lost(void)
{
    g_ls.link_lost++;
    enter_nodev();
}

static void send_hello(void)
{
    u8 p[64];
    for (u32 i = 0; i < sizeof p; i++) p[i] = 0;
    p[0] = LBA_PROTO_MAJOR; p[1] = LBA_PROTO_MINOR;
    p[2] = (u8)s_epoch; p[3] = (u8)(s_epoch >> 8);
    p[4] = 3;                                   // rom_build (M3)
    p[8] = 0;                                   // console GBA
#ifdef TEST_MAILBOX
    p[9] = 0x01 | 0x10;                         // 2MHz capable | test build
#else
    p[9] = 0x01;
#endif
    if (s_host_session) p[9] |= 0x08;           // resume state present
    p[10] = (u8)LBA_ROM_MAX_RX_PAYLOAD; p[11] = (u8)(LBA_ROM_MAX_RX_PAYLOAD >> 8);
    p[12] = (u8)LBA_ROM_RX_WINDOW; p[13] = (u8)(LBA_ROM_RX_WINDOW >> 8);
    p[14] = 198;   // chat text_px (design pass 2 bubbles, chatlog.c CHAT_TEXT_PX)
    p[16] = 12; p[17] = 10; p[18] = 37; p[19] = 22; p[20] = 6; p[21] = 10;
    p[22] = 38; p[23] = 13; p[24] = 11; p[25] = s_font_id;
    p[30] = 0xFF; p[31] = 0x3F; p[32] = 0x07;   // scripts 0x00073FFF
    p[34] = s_ui_lang;
    p[35] = 0x0F;
    for (u32 k = 0; k < 4; k++) p[40 + k] = (u8)(s_host_session >> (8 * k));
    p[44] = 1;                                  // last_conv_id
    p[46] = (u8)s_last_msg_id; p[47] = (u8)(s_last_msg_id >> 8);
    static const char name[] = "LBA 0.1.0";
    p[48] = sizeof name - 1;
    for (u32 i = 0; i < sizeof name - 1; i++) p[49 + i] = (u8)name[i];
    if (pk_queue_raw(LBA_T_HELLO, p, (u16)(49 + sizeof name - 1))) {
        g_ls.hello_tx++;
        s_hello_frame = g_lw.frame;
        s_hello_sent = 1;
        lw_poke();
    }
}

void ss_on_hello_ack(const u8 *p, u16 len)
{
    if (len < 22 || (s_state != LBA_ST_HELLO_WAIT && s_state != LBA_ST_SESSION && s_state != LBA_ST_RESYNC)) return;
    u16 echo = (u16)(p[2] | p[3] << 8);
    if (echo != s_epoch || p[0] != 1) return;     // TODO(M4): PROTO_ERROR sheet when proto_ok = 0
    if (s_state != LBA_ST_HELLO_WAIT) return;      // stale duplicate
    pk_reset_session();
    lw_tx_flush();
    s_host_session = (u32)p[4] | (u32)p[5] << 8 | (u32)p[6] << 16 | (u32)p[7] << 24;
    g_ls.sessions++;
    s_session_frame = g_lw.frame;
    g_lw.last_nonnull_frame = g_lw.frame;
    s_oq_release = 0;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) if (s_oq[i].st == 2) s_oq[i].st = 1;   // host de-duplicates by msg_id
    sram_save();
    ss_set_state(LBA_ST_SESSION);
}

void ss_dispatch(u8 type, const u8 *p, u16 len)
{
    switch (type) {
    case LBA_T_STATE_SYNC:
        if (len >= 7) oq_remove_upto((u16)(p[5] | p[6] << 8), false);
        s_oq_release = 1;
        oq_send_pending();
        break;
    case LBA_T_CHAT_ACCEPT:
        // 0 ok, 3 duplicate: delivered. 2 rejected_no_model: final answer, never re-sent (M4).
        if (len >= 3 && (p[2] == 0 || p[2] == 2 || p[2] == 3)) oq_remove_upto((u16)(p[0] | p[1] << 8), true);
        break;
    default: break;
    }
    link_app_on_packet(type, p, len);
}

void link_init(u16 epoch_seed, bool enabled)
{
    for (u32 i = 0; i < sizeof g_ls / 4; i++) ((u32 *)&g_ls)[i] = 0;
    for (u32 i = 0; i < LINK_OQ_MAX; i++) s_oq[i].st = 0;
    s_last_msg_id = 0;
    s_host_session = 0;
    s_state = 0xFF;
    // epoch (§8.6.2): new value every boot. Emulators are deterministic, so a boot
    // counter in SRAM (offset 0x7F00) is mixed with the caller's frame/timer seed.
    volatile u8 *sr = SRAM_PTR;
    u32 boots = (u32)sr[0x7F00] | (u32)sr[0x7F01] << 8 | (u32)sr[0x7F02] << 16 | (u32)sr[0x7F03] << 24;
    boots++;
    for (u32 k = 0; k < 4; k++) sr[0x7F00 + k] = (u8)(boots >> (8 * k));
    s_rng = 0x2545F491u ^ epoch_seed ^ (boots * 0x9E3779B9u);
    if (!s_rng) s_rng = 1;
    s_epoch = (u16)(ss_rand() ^ epoch_seed);
    if (!s_epoch) s_epoch = 1;
    s_hello_sent = 0;
    s_oq_release = 0;
    lw_init();
    pk_init();
    sram_load();
    s_enabled = enabled;
    ss_set_state(enabled ? LBA_ST_NO_DEVICE : LBA_ST_DISABLED);
    g_ls.state_changes = 0;
}

void link_set_enabled(bool on)
{
    s_enabled = on;
    if (!on) ss_set_state(LBA_ST_DISABLED);
    else if (s_state == LBA_ST_DISABLED) enter_nodev();
}

void link_update(void)
{
    lw_watchdog();
    pk_process_rx();
    // Read the frame AFTER RX dispatch (M4): app handlers may run across a VBlank, and the
    // SIO ISR then stamps last_*_frame with a newer frame than an earlier `f`. Deltas are
    // also compared signed so such a stamp can never wrap to "silent for 2^32 frames".
    u32 f = g_lw.frame;

    // NO_DEVICE detection (§8.3.7): 8 x 0xFFFFFFFF in a row
    if ((s_state == LBA_ST_SESSION || s_state == LBA_ST_RESYNC || s_state == LBA_ST_HELLO_WAIT)
        && g_lw.ff_run >= LBA_T_NODEV_WORDS) {
        enter_nodev();
    }
    switch (s_state) {
    case LBA_ST_NO_DEVICE:
        if (g_lw.valid_seen && g_lw.ff_run == 0) {
            g_lw.rx_have = 0;                   // fresh WSEQ history for the new peer
            pk_reset_session();                 // §8.6.2: STATUS in HELLO_WAIT carries ack 0,
                                                // not the old session's ack (host rejected it)
            s_hello_sent = 0;
            ss_set_state(LBA_ST_HELLO_WAIT);
        }
        break;
    case LBA_ST_HELLO_WAIT:
        if (!s_hello_sent || f - s_hello_frame >= LBA_T_HELLO_RETRY) send_hello();
        break;
    case LBA_ST_SESSION:
        if ((s32)(f - g_lw.last_nonnull_frame) >= (s32)LBA_T_SILENT) { ss_link_lost(); break; }
        if ((s32)(f - g_lw.last_nonnull_frame) >= (s32)LBA_T_PING && f - s_ping_frame >= LBA_T_PING) {
            s_ping_frame = f;
            u16 nonce = (u16)ss_rand();
            lw_ltx_push(lw_link_word(LBA_LT_PING, nonce, nonce >> 8, 0));
            g_ls.pings_tx++;
        }
        if (!s_oq_release && f - s_session_frame >= 30) s_oq_release = 1;   // no STATE_SYNC: send anyway
        oq_send_pending();
        break;
    default: break;
    }
    // Forced probe (§8.3.7): 60 f without a word because SI stayed High.
    if (g_lw.clk_mode != LW_CLK_OFF && (s32)(f - g_lw.last_word_frame) >= (s32)LBA_T_SI_PROBE && !g_lw.probe_burst) {
        g_lw.last_word_frame = f;
        g_lw.probe_burst = (s_state == LBA_ST_NO_DEVICE) ? 1 : LBA_T_NODEV_WORDS;
    }
    if (s_state == LBA_ST_SESSION || s_state == LBA_ST_RESYNC) pk_timers();
    pk_fill_tx();
    if (s_state != LBA_ST_DISABLED && s_state != LBA_ST_NO_DEVICE) {
        pk_update_status();
        if (g_lw.status_due || g_lw.ltx_head != g_lw.ltx_tail) lw_poke();
    }
}

u8 link_state(void) { return s_state; }
u16 link_epoch(void) { return s_epoch; }

void link_set_caps(u8 font_id, u8 ui_lang)
{
    // spec ui_lang order is ko,en,ja (same as UiLang)
    if (font_id == s_font_id && ui_lang == s_ui_lang) return;
    s_font_id = font_id; s_ui_lang = ui_lang;
    if (s_state != LBA_ST_SESSION) return;   // next HELLO carries it
    u8 c[26];
    for (u32 i = 0; i < sizeof c; i++) c[i] = 0;
    c[0] = 198; c[2] = 12; c[3] = 10; c[11] = font_id; c[20] = ui_lang; c[21] = 0x0F;
    pk_send(LBA_T_CAPS_UPDATE, c, sizeof c);
}
bool link_can_send(void) { return s_state == LBA_ST_SESSION && pk_can_send(); }
void link_set_waiting(bool w) { g_lw.waiting = w; if (w) lw_poke(); }

int link_send(u8 type, const u8 *payload, u16 len)
{
    if (s_state != LBA_ST_SESSION) return -1;
    if (pk_send(type, payload, len) != 0) return -1;
    pk_fill_tx();
    return 0;
}

const LinkStats *link_stats(void)
{
    g_ls.state = s_state;
    g_ls.epoch = s_epoch;
    g_ls.host_session = s_host_session;
    g_ls.frame = g_lw.frame;
    g_ls.words_total = g_lw.words_total;
    g_ls.null_rx = g_lw.null_rx;
    g_ls.inval_rx = g_lw.inval_rx;
    g_ls.ff_total = g_lw.ff_total;
    g_ls.dup_rx = g_lw.dup_rx;
    g_ls.gap_rx = g_lw.gap_rx;
    g_ls.rx_overflow = g_lw.rx_overflow;
    g_ls.lq_overflow = g_lw.lq_overflow;
    g_ls.si_retry_total = g_lw.si_retry_total;
    g_ls.si_burst_end = g_lw.si_burst_end;
    g_ls.overlap = g_lw.overlap;
    g_ls.probes_forced = g_lw.probes_forced;
    g_ls.isr_count = g_lw.isr_count;
    g_ls.isr_cycles_total = g_lw.isr_cycles_total;
    g_ls.isr_cycles_max = g_lw.isr_cycles_max;
    g_ls.oq_count = link_oq_count();
    g_ls.last_msg_id = s_last_msg_id;
    return &g_ls;
}
