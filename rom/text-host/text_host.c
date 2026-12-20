// Host wrappers around the ROM text code (rom/src/text). Used by the Rust T4 tests
// (bridge feature "romtext") to prove Rust wrap == ROM wrap, and to export the
// font metrics table Rust uses (tools: bridge/examples/dump_font_metrics.rs).
#include "text/font.h"

int th_fit_line(const u8 *s, u32 len, u8 cut, int avail, int at_break, u32 *line_end, u32 *next)
{
    const u8 *le, *nx;
    bool hard = text_fit_line(s, s + len, cut, avail, at_break != 0, &le, &nx);
    *line_end = (u32)(le - s);
    *next = (u32)(nx - s);
    return hard ? 1 : 0;
}
int th_cp_width(u32 cp, u8 cut) { return text_cp_width(cp, cut); }
u16 th_gid(u32 cp) { return glyph_lookup(cp); }
u8 th_class(u32 cp) { return glyph_class(glyph_lookup(cp)); }
u8 th_kinsoku(u32 cp) { u16 g = glyph_lookup(cp); return g == GID_NONE ? 0 : glyph_kinsoku(g); }
u32 th_font_hash(void) { return FONT_HASH; }

// ---- stubs for drawing symbols text.c references (never called by the wrappers)
int vwf_blit(CanvasId cv, int x, int y, u16 gid, const TextStyle *st) { (void)cv; (void)x; (void)y; (void)st; return glyph_adv(st->cut, gid); }
void vwf_init_lut(void) {}
void textq_clear(void) {}
void canvas_fill_rect(CanvasId id, int x, int y, int w, int h, u8 role) { (void)id; (void)x; (void)y; (void)w; (void)h; (void)role; }

// ---- IME (rom/src/text/ime.c): keys = compatibility jamo, 8 = backspace. Writes the final
// text (committed + flushed preedit) to out, returns its length.
#include "text/ime.h"
int th_hangul_type(const u32 *keys, int n, u8 *out)
{
    HangulState h; hangul_reset(&h);
    int o = 0; u32 pre = 0;
    for (int i = 0; i < n; i++) {
        if (keys[i] == 8) {
            if (!hangul_backspace(&h, &pre)) {          // delete the last committed character
                while (o > 0 && (out[o - 1] & 0xC0) == 0x80) o--;
                if (o > 0) o--;
            }
        } else o += hangul_input(&h, keys[i], out + o, &pre);
    }
    o += hangul_flush(&h, out + o);
    return o;
}
u32 th_kana_modify(u32 cp, u8 mod) { return kana_modify(cp, mod); }

// ---- M7 sound (rom/src/core/sound.c): host register array + stats
#include "core/sound.h"
extern u16 g_snd_host_regs[0x50];
void th_snd_level(u8 l) { sound_set_level(l); }
int th_snd_play(u8 id) { return sound_play(id) ? 1 : 0; }
void th_snd_tick(u32 n) { while (n--) sound_tick(); }
void th_snd_approval_repeat(int arm) { sound_approval_repeat(arm != 0); }
void th_snd_stats(u16 *out4) { const SndStats *s = sound_stats(); out4[0] = s->last_id; out4[1] = s->played; out4[2] = s->suppressed; out4[3] = s->triggers; }
u16 th_snd_reg(u32 addr) { return g_snd_host_regs[(addr - 0x60) >> 1]; }

// ---- M7+ BGM (sound_bgm) + register write log (every SNDW with its frame number)
#include "music_data.h"
typedef struct SndLogW { u32 frame; u16 off, val; } SndLogW;
extern SndLogW g_snd_log[];
extern u32 g_snd_log_n;
extern u8 g_snd_log_on;
void th_snd_bgm(u8 song) { sound_bgm(song); }
u32 th_snd_bgm_now(void) { return sound_stats()->bgm; }
void th_snd_log_on(int on) { g_snd_log_on = (u8)(on != 0); g_snd_log_n = 0; }
// Copies up to max entries (frame, off, val) and clears the log. Returns the count.
u32 th_snd_log_take(u32 *frame, u16 *off, u16 *val, u32 max)
{
    u32 n = g_snd_log_n < max ? g_snd_log_n : max;
    for (u32 i = 0; i < n; i++) { frame[i] = g_snd_log[i].frame; off[i] = g_snd_log[i].off; val[i] = g_snd_log[i].val; }
    g_snd_log_n = 0;
    return n;
}
// song info: loop / total frames (0 for an unknown id). Returns BGM_COUNT.
u32 th_mus_song(u32 id, u32 *loop_f, u32 *total_f)
{
    *loop_f = *total_f = 0;
    if (id > 0 && id < BGM_COUNT) { *loop_f = k_mus_song[id].loop_frames; *total_f = k_mus_song[id].total_frames; }
    return BGM_COUNT;
}

// ---- M7+ DirectSound BGM: the mixer output (MUS_MIX_N samples per sound_tick while logging)
extern s8 g_snd_pcm[];
extern u32 g_snd_pcm_n;
void th_snd_pcm_clear(void) { g_snd_pcm_n = 0; }
// Copies up to max samples and clears the buffer. Returns the count.
u32 th_snd_pcm_take(s8 *out, u32 max)
{
    u32 n = g_snd_pcm_n < max ? g_snd_pcm_n : max;
    for (u32 i = 0; i < n; i++) out[i] = g_snd_pcm[i];
    g_snd_pcm_n = 0;
    return n;
}
// [mix rate, samples per frame, sample voices, DirectSound on, voices max]
void th_snd_ds_info(u32 *out5)
{
    const SndStats *s = sound_stats();
    out5[0] = MUS_MIX_RATE; out5[1] = MUS_MIX_N; out5[2] = MUS_SV; out5[3] = s->ds_on; out5[4] = s->voices_max;
}
