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
