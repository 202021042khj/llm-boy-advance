// LLM Boy Advance - Settings > Link test (spec §8.8.2 ECHO, M3 criterion 3).
// Phase 1 RTT: 16 small ECHO_REQ one at a time, frames from send to ECHO_RSP.
// Phase 2 throughput: 512-byte ECHO_REQ kept in flight; ECHO_RSP payload bytes
// counted over 300 frames from the first response. Echo bytes are verified.
// SELECT queues a CHAT_SEND through the offline queue (works without a link).
// Results are published every frame at LINKTEST_RESULT_ADDR for LBA_STATUS.
#include "app/app.h"
#include "link/link.h"
#include "core/sound.h"
#include "music_data.h"

#define RTT_N        16
#define RTT_LEN      16
#define TPUT_LEN     512                 // ECHO payload incl. 5-byte header
#define TPUT_FRAMES  300
#define TPUT_INFLIGHT 6
#define FPS_X1000    59727

enum { LT_IDLE, LT_RTT, LT_TPUT, LT_DONE, LT_FAIL };

// Result struct for the app's status report (docs/m3/link-test.md). Fixed EWRAM
// address, all u32 LE, magic written last.
#define LINKTEST_RESULT_ADDR 0x0203F000u
#define LINKTEST_MAGIC       0x4C41424Cu   // "LBAL"
typedef struct LinkTestResult {
    u32 magic, version, size, phase;
    u32 rtt_n, rtt_min, rtt_max, rtt_sum, rtt_timeouts;
    u32 tput_bytes, tput_frames, tput_bps, tput_tx_bytes, echo_bad, runs;
    u32 chat_queued, frame, reserved;   // reserved: BGM check, see linktest_publish
    LinkStats ls;
    // M7+ DirectSound BGM: sound_tick cycles (average, max), voices max | DirectSound on << 16, mix rate,
    // the sample mixer alone (max cycles, part of sound_tick)
    u32 snd_avg, snd_max, snd_voices, snd_rate, snd_mix_max;
} LinkTestResult;

static u8  s_phase;
static u16 s_echo_id;
static u32 s_t0;
static u8  s_rtt_i;
static u32 s_rtt_min, s_rtt_max, s_rtt_sum, s_rtt_to;
static u32 s_tput_start;        // frame of the first throughput response (0 = none yet)
static u32 s_tput_bytes, s_tput_tx, s_bad, s_runs, s_chat_q;
static u16 s_inflight;
static u8  s_dirty;

static u8 pat(u16 id, u32 k) { return (u8)(id * 31u + k * 7u + 1u); }

static int send_echo(u16 len)
{
    u8 p[TPUT_LEN];
    u16 id = ++s_echo_id;
    p[0] = (u8)id; p[1] = (u8)(id >> 8); p[2] = 0; p[3] = 0; p[4] = 1;
    for (u32 k = 5; k < len; k++) p[k] = pat(id, k);
    return link_send(LBA_T_ECHO_REQ, p, len);
}

void linktest_on_packet(u8 type, const u8 *p, u16 len)
{
    if (type != LBA_T_ECHO_RSP || len < 5) return;
    u16 id = (u16)(p[0] | p[1] << 8);
    for (u32 k = 5; k < len; k++) if (p[k] != pat(id, k)) { s_bad++; break; }
    u32 f = g_frame;
    if (s_phase == LT_RTT && id == s_echo_id) {
        u32 d = f - s_t0;
        if (d < s_rtt_min) s_rtt_min = d;
        if (d > s_rtt_max) s_rtt_max = d;
        s_rtt_sum += d;
        s_rtt_i++;
        s_t0 = 0;
        s_dirty = 1;
    } else if (s_phase == LT_TPUT) {
        if (s_inflight) s_inflight--;
        if (!s_tput_start) s_tput_start = f;
        else if (f - s_tput_start <= TPUT_FRAMES) s_tput_bytes += len;
    }
}

static void start(void)
{
    s_phase = LT_RTT;
    s_rtt_i = 0; s_rtt_min = ~0u; s_rtt_max = 0; s_rtt_sum = 0; s_rtt_to = 0;
    s_tput_start = 0; s_tput_bytes = 0; s_tput_tx = 0; s_bad = 0; s_inflight = 0;
    s_t0 = 0;
    s_runs++;
    s_dirty = 1;
}

// ---------------------------------------------------------------- drawing
static char *u2a(char *o, u32 v)
{
    char t[11]; int n = 0;
    do { t[n++] = (char)('0' + v % 10); v /= 10; } while (v);
    while (n) *o++ = t[--n];
    *o = 0;
    return o;
}
static char *cat(char *o, const char *s) { while (*s) *o++ = *s++; *o = 0; return o; }

static void row(int i, const char *label, const char *val)
{
    static const TextStyle lab = { FONT_G9, PAL_INK, 0, 0 };
    static const TextStyle v = { FONT_G9, PAL_INK_HI, 0, 0 };
    int y = UI_BODY_Y + 2 + i * 12;
    canvas_fill_rect(CANVAS_FIXED, 0, y, 240, 12, PAL_PAPER);
    text_draw(CANVAS_FIXED, UI_TEXT_X, y, label, &lab, 70);
    text_draw(CANVAS_FIXED, 84, y, val, &v, 150);
}

static void draw_values(void)
{
    const LinkStats *ls = link_stats();
    static const char *const k_st[5] = { "DISABLED", "NO_DEVICE", "HELLO_WAIT", "SESSION", "RESYNC" };
    static const char *const k_ph[5] = { "idle", "RTT...", "throughput...", "done", "failed" };
    char b[64], *o;

    o = cat(b, ls->state < 5 ? k_st[ls->state] : "?"); o = cat(o, "  epoch "); u2a(o, ls->epoch);
    row(0, "link", b);
    row(1, "test", k_ph[s_phase]);
    o = b; *o = 0;
    if (s_rtt_i) { o = u2a(o, s_rtt_min); o = cat(o, "/"); o = u2a(o, s_rtt_sum / s_rtt_i); o = cat(o, "/"); o = u2a(o, s_rtt_max); o = cat(o, " f  n="); u2a(o, s_rtt_i); }
    else cat(o, "-");
    row(2, "RTT", b);
    o = b; *o = 0;
    if (s_tput_start) {
        u32 fr = g_frame - s_tput_start; if (fr > TPUT_FRAMES) fr = TPUT_FRAMES; if (!fr) fr = 1;
        u32 bps = (u32)((u64)s_tput_bytes * FPS_X1000 / (fr * 1000u));
        o = u2a(o, bps / 1000); o = cat(o, "."); o = u2a(o, (bps % 1000) / 100); cat(o, " KB/s");
    } else cat(o, "-");
    row(3, "echo", b);
    o = u2a(b, ls->crc_err); o = cat(o, " crc  "); o = u2a(o, ls->naks_rx + ls->naks_tx); o = cat(o, " nak  "); o = u2a(o, ls->resyncs); cat(o, " sync");
    row(4, "errors", b);
    o = u2a(b, ls->words_total); o = cat(o, " w  si "); o = u2a(o, ls->si_retry_total); o = cat(o, "  ovl "); u2a(o, ls->overlap);
    row(5, "words", b);
    o = b; *o = 0;
    if (ls->isr_count) {
        u32 ns = (u32)((u64)ls->isr_cycles_total * 1000u / ((u64)ls->isr_count * 16780u / 1000u)) ;   // ns/word
        o = u2a(o, ns / 1000); o = cat(o, "."); o = u2a(o, (ns % 1000) / 100); o = cat(o, " us/w  max "); u2a(o, ls->isr_cycles_max);
    } else cat(o, "-");
    row(6, "ISR", b);
    o = u2a(b, link_oq_count()); o = cat(o, " queued  "); o = u2a(o, ls->oq_accepted); cat(o, " accepted");
    row(7, "queue", b);
    o = u2a(b, s_bad); o = cat(o, " bad  "); o = u2a(o, s_rtt_to); cat(o, " timeouts");
    row(8, "verify", b);
}

void linktest_enter(void)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    oam_shadow_reset();
    ui_clear_fixed();
    ui_status(S(STR_STATUS_LINK_TEST), 0);
    ui_rule_and_hint(STR_HINT_LINK_TEST);
    ui_input_field();
    s_phase = LT_IDLE;
    draw_values();
    if (link_state() == LBA_ST_SESSION) start();
}

void linktest_update(void)
{
    u16 hit = key_hit();
    if (hit & KEY_B) { link_set_waiting(false); app_set_scene(SCENE_SETTINGS); return; }
    if ((hit & KEY_A) && s_phase != LT_RTT && s_phase != LT_TPUT) start();
    if (hit & KEY_SELECT) {
        static const char msg[] = "link test queued message";
        if (link_chat_send((const u8 *)msg, sizeof msg - 1) >= 0) s_chat_q++;
    }
    u32 f = g_frame;
    switch (s_phase) {
    case LT_RTT:
        if (!s_t0) {
            if (s_rtt_i >= RTT_N) { s_phase = LT_TPUT; s_dirty = 1; break; }
            if (link_can_send() && send_echo(RTT_LEN) == 0) { s_t0 = f; link_set_waiting(true); }
        } else if (f - s_t0 > LBA_T_ECHO) {
            s_rtt_to++; s_t0 = 0;
            if (s_rtt_to >= 3) { s_phase = LT_FAIL; link_set_waiting(false); }
        }
        break;
    case LT_TPUT: {
        bool sending = !s_tput_start || f - s_tput_start < TPUT_FRAMES;
        while (sending && s_inflight < TPUT_INFLIGHT && link_can_send() && send_echo(TPUT_LEN) == 0) {
            s_inflight++;
            s_tput_tx += TPUT_LEN;
        }
        if (s_tput_start && f - s_tput_start > TPUT_FRAMES + 30) { s_phase = LT_DONE; link_set_waiting(false); s_dirty = 1; }
        if (!s_tput_start && f - s_t0 > 600 && s_t0) { s_phase = LT_FAIL; link_set_waiting(false); }
        if (!s_t0) s_t0 = f;
        break;
    }
    default: break;
    }
    if (s_dirty || (f & 63) == 0) { draw_values(); s_dirty = 0; }
}

void linktest_publish(void)
{
    volatile LinkTestResult *r = (volatile LinkTestResult *)LINKTEST_RESULT_ADDR;
    const LinkStats *ls = link_stats();
    r->version = 1;
    r->size = sizeof(LinkTestResult);
    r->phase = s_phase;
    r->rtt_n = s_rtt_i; r->rtt_min = s_rtt_i ? s_rtt_min : 0; r->rtt_max = s_rtt_max; r->rtt_sum = s_rtt_sum; r->rtt_timeouts = s_rtt_to;
    u32 fr = 0;
    if (s_tput_start) { fr = g_frame - s_tput_start; if (fr > TPUT_FRAMES) fr = TPUT_FRAMES; }
    r->tput_bytes = s_tput_bytes; r->tput_frames = fr;
    r->tput_bps = fr ? (u32)((u64)s_tput_bytes * FPS_X1000 / (fr * 1000u)) : 0;
    r->tput_tx_bytes = s_tput_tx; r->echo_bad = s_bad; r->runs = s_runs;
    r->chat_queued = s_chat_q; r->frame = g_frame;
    // M7+ BGM check (T7 "bgm" profile): b31 BGM playing, b16-30 late main-loop passes, b0-15 sound_tick max cycles
    const SndStats *ss = sound_stats();
    u32 late = g_frames_late > 0x7FFF ? 0x7FFF : g_frames_late;
    r->reserved = (ss->bgm ? 0x80000000u : 0) | late << 16 | ss->tick_max;
    r->snd_avg = ss->tick_n ? ss->tick_sum / ss->tick_n : 0;
    r->snd_max = ss->tick_max;
    r->snd_voices = ss->voices_max | (u32)ss->ds_on << 16;
    r->snd_rate = MUS_MIX_RATE;
    r->snd_mix_max = ss->mix_max;
    const u32 *src = (const u32 *)ls;
    volatile u32 *dst = (volatile u32 *)&r->ls;
    for (u32 i = 0; i < sizeof(LinkStats) / 4; i++) dst[i] = src[i];
    r->magic = LINKTEST_MAGIC;
}
