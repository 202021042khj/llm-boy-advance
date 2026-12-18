// LLM Boy Advance - immediate text helpers (static screens). Shadow only.
#include <tonc_types.h>
#include "text/font.h"

void text_init(void)
{
    vwf_init_lut();
    textq_clear();
}

u16 text_gid_for(u8 cut, u32 cp, u16 *fallback_gid)
{
    *fallback_gid = GID_NONE;
    if (cp == UTF8_BAD) return GID_NONE;
    if (cut < FONT_BODY_CUT_COUNT) return glyph_lookup(cp);
    u16 g = glyph_lookup_mono(cp);
    if (g == GID_NONE) *fallback_gid = glyph_lookup(cp);
    return g;
}

static bool is_control(u32 cp) { return cp != UTF8_BAD && (cp < 0x20 || cp == 0x7F); }

int text_cp_width(u32 cp, u8 cut)
{
    if (is_control(cp)) return 0;
    u16 fb;
    u16 g = text_gid_for(cut, cp, &fb);
    const FontCut *fc = font_cut(cut);
    if (g == GID_NONE && fb != GID_NONE) return 2 * fc->mono_cw;
    return glyph_adv(cut, g);
}

int text_draw_cp(CanvasId cv, int x, int y, u32 cp, const TextStyle *st)
{
    if (is_control(cp)) return 0;
    u16 fb;
    u16 g = text_gid_for(st->cut, cp, &fb);
    if (g == GID_NONE && fb != GID_NONE) {
        const FontCut *fc = font_cut(st->cut);
        TextStyle ps = *st;
        ps.cut = fc->pair_cut;
        int cw2 = 2 * fc->mono_cw;
        int off = (cw2 - (int)glyph_adv(ps.cut, fb)) >> 1;
        if (off < 0) off = 0;
        vwf_blit(cv, x + off, y, fb, &ps);
        return cw2;
    }
    return vwf_blit(cv, x, y, g, st);
}

int text_draw_n(CanvasId cv, int x, int y, const char *utf8, u32 len, const TextStyle *st, int max_w)
{
    const u8 *p = (const u8 *)utf8, *end = p + len;
    int pen = x;
    while (p < end) {
        const u8 *q = p;
        u32 cp = utf8_next(&q, end);
        if (cp == 0) break;
        int w = text_cp_width(cp, st->cut) + ((st->flags & TS_BOLD) && !is_control(cp) ? 1 : 0);
        if (max_w > 0 && pen + w > x + max_w) break;
        text_draw_cp(cv, pen, y, cp, st);
        pen += w;
        p = q;
    }
    return pen - x;
}

static u32 cstrlen(const char *s) { u32 n = 0; while (s[n]) n++; return n; }

int text_draw(CanvasId cv, int x, int y, const char *utf8, const TextStyle *st, int max_w)
{
    return text_draw_n(cv, x, y, utf8, cstrlen(utf8), st, max_w);
}

int text_width(const char *utf8, u8 cut)
{
    const u8 *p = (const u8 *)utf8, *end = p + cstrlen(utf8);
    int w = 0;
    while (p < end) w += text_cp_width(utf8_next(&p, end), cut);
    return w;
}

int text_draw_right(CanvasId cv, int x_right, int y, const char *utf8, const TextStyle *st)
{
    int w = text_width(utf8, st->cut);
    return text_draw(cv, x_right - w, y, utf8, st, 0);
}

int text_draw_scaled2(CanvasId cv, int x, int y, const char *utf8, const TextStyle *st)
{
    const u8 *p = (const u8 *)utf8, *end = p + cstrlen(utf8);
    const FontCut *fc = font_cut(st->cut);
    int pen = x;
    while (p < end) {
        u32 cp = utf8_next(&p, end);
        if (is_control(cp)) continue;
        u16 g = (cp == UTF8_BAD) ? GID_NONE : glyph_lookup(cp);
        const u8 *cell = glyph_cell(st->cut, g);
        for (u32 r = 0; r < fc->cell_h; r++) {
            u32 bits = cell[r * fc->row_bytes];
            if (fc->row_bytes == 2) bits |= (u32)cell[r * 2 + 1] << 8;
            int py = y + 2 * (fc->cell_y + (int)r);
            for (u32 i = 0; bits; ) {
                if (!(bits & 1)) { bits >>= 1; i++; continue; }
                u32 n = 0;
                while (bits & 1) { bits >>= 1; n++; }   // merge a horizontal run
                canvas_fill_rect(cv, pen + 2 * (int)i, py, 2 * (int)n, 2, st->fg);
                i += n;
            }
        }
        pen += 2 * glyph_adv(st->cut, g);
    }
    return pen - x;
}

static bool can_break_between(u32 a, u32 b)
{
    if (a == ' ') return true;
    if (a == UTF8_BAD || b == UTF8_BAD) return true;
    u16 ga = glyph_lookup(a), gb = glyph_lookup(b);
    u8 ca = glyph_class(ga), cb = glyph_class(gb);
    if (ca != LBC_CJK && cb != LBC_CJK) {
        // paths: break after '/'
        return a == '/' && cb != LBC_SPACE;
    }
    if (glyph_kinsoku(gb) & KINSOKU_NO_START) return false;
    if (glyph_kinsoku(ga) & KINSOKU_NO_END) return false;
    if (b == ' ') return false;
    return true;
}

bool text_fit_line(const u8 *s, const u8 *end, u8 cut, int avail, bool at_break,
                   const u8 **line_end, const u8 **next)
{
    const u8 *p = s, *last_break = at_break ? s : 0;
    u32 prev = 0;
    int w = 0;
    while (p < end) {
        const u8 *q = p;
        u32 cp = utf8_next(&q, end);
        if (cp == '\n') { *line_end = p; *next = q; return true; }
        if (p > s && can_break_between(prev, cp)) last_break = p;
        int cw = text_cp_width(cp, cut);
        if (w + cw > avail && (p > s || at_break)) {
            const u8 *brk = last_break ? last_break : p;
            if (brk == s && !at_break) brk = p;
            *line_end = brk;
            // trim trailing spaces from the drawn part is unnecessary (invisible);
            // skip leading spaces of the next line.
            while (brk < end && *brk == ' ') brk++;
            *next = brk;
            return false;
        }
        w += cw;
        prev = cp;
        p = q;
    }
    *line_end = end;
    *next = end;
    return false;
}

int text_draw_wrapped(CanvasId cv, int x, int y, int w, int max_h,
                      const u8 *utf8, u32 len, const TextStyle *st)
{
    const FontCut *fc = font_cut(st->cut);
    const u8 *p = utf8, *end = utf8 + len;
    int lines = 0;
    int py = y;
    while (p < end && py + fc->line_px <= y + max_h) {
        const u8 *le, *nx;
        text_fit_line(p, end, st->cut, w, false, &le, &nx);
        text_draw_n(cv, x, py, (const char *)p, (u32)(le - p), st, 0);
        lines++;
        py += fc->line_px;
        if (nx == p) break;   // safety: no progress
        p = nx;
    }
    return lines;
}
