// LLM Boy Advance - "Pocket OS" chrome (design renewal 2026-12, spec 4.0a / 5.1 Pocket).
// Reference renderer: docs/design/renewal/render.mjs (d3*). Everything draws into the
// FIXED shadow canvas with palette roles; colours come from the active theme.
#include "app/app.h"

void pk_rect(int x, int y, int w, int h, u8 role) { canvas_fill_rect(CANVAS_FIXED, x, y, w, h, role); }
static void px1(int x, int y, u8 role) { canvas_fill_rect(CANVAS_FIXED, x, y, 1, 1, role); }

void pk_frame(int x, int y, int w, int h, u8 role)
{
    pk_rect(x, y, w, 1, role); pk_rect(x, y + h - 1, w, 1, role);
    pk_rect(x, y, 1, h, role); pk_rect(x + w - 1, y, 1, h, role);
}

// Desk: navy with a deep dot every 4px, alternate rows offset by 2.
void pk_desk(int x, int y, int w, int h)
{
    pk_rect(x, y, w, h, PK_DESK);
    for (int j = y + ((4 - (y & 3)) & 3); j < y + h; j += 4)
        for (int i = ((j >> 2) & 1) ? 2 : 0; i < x + w; i += 4)
            if (i >= x) px1(i, j, PK_DEEP);
}

void pk_bevel(int x, int y, int w, int h, bool up)
{
    pk_rect(x, y, w, h, PK_FACE);
    u8 tl = up ? PK_WHITE : PK_BEV, br = up ? PK_BEV : PK_WHITE;
    pk_rect(x, y, w, 1, tl); pk_rect(x, y, 1, h, tl);
    pk_rect(x, y + h - 1, w, 1, br); pk_rect(x + w - 1, y, 1, h, br);
}

// 8x8 icons: '1'..'4' index the colour map, '.' transparent.
static const char *const k_icons[PK_ICON_COUNT][8] = {
    [PK_ICON_SPARK] = { "...1....", ".1.1.1..", "..111...", "1111111.", "..111...", ".1.1.1..", "...1....", "........" },
    [PK_ICON_GEAR]  = { "...11...", ".1.11.1.", "..1111..", "1111.111", "111.1111", "..1111..", ".1.11.1.", "...11..." },
    [PK_ICON_CROSS] = { "........", ".1...1..", "..1.1...", "...1....", "..1.1...", ".1...1..", "........", "........" },
    [PK_ICON_LINK]  = { "........", ".11..11.", "1..11..1", "1..11..1", ".11..11.", "........", "........", "........" },
    [PK_ICON_USER]  = { "..1111..", ".122221.", ".122221.", "..1111..", ".111111.", "12222221", "12222221", "........" },
};

void pk_icon_cv(CanvasId cv, u8 icon, int x, int y, u8 c1, u8 c2)
{
    if (icon >= PK_ICON_COUNT) return;
    for (int j = 0; j < 8; j++) {
        const char *row = k_icons[icon][j];
        for (int i = 0; i < 8; i++) {
            if (row[i] == '1') canvas_fill_rect(cv, x + i, y + j, 1, 1, c1);
            else if (row[i] == '2') canvas_fill_rect(cv, x + i, y + j, 1, 1, c2);
        }
    }
}

void pk_icon(u8 icon, int x, int y, u8 c1, u8 c2) { pk_icon_cv(CANVAS_FIXED, icon, x, y, c1, c2); }

int pk_text_bold(int x, int y, const char *s, u8 cut, u8 role)
{
    TextStyle st = { cut, role, 0, 0 };
    text_draw(CANVAS_FIXED, x + 1, y, s, &st, 0);
    return text_draw(CANVAS_FIXED, x, y, s, &st, 0) + 1;
}

// Title band: 11px blue with a sky top line and navy bottom line, white bold title, close box.
void pk_titlebar(int x, int y, int w, const char *title, u8 icon, bool close)
{
    pk_rect(x, y, w, 11, PK_TITLE);
    pk_rect(x, y, w, 1, PK_TITLE_HI);
    pk_rect(x, y + 10, w, 1, PK_TITLE_LO);
    int tx = x + 3;
    if (icon < PK_ICON_COUNT) { pk_icon(icon, x + 2, y + 2, PK_WHITE, PK_AMBER); tx = x + 12; }
    if (title && title[0]) pk_text_bold(tx, y + 1, title, FONT_G7, PK_WHITE);
    if (close) {
        int bx = x + w - 11;
        pk_bevel(bx, y + 1, 9, 9, true);
        pk_icon(PK_ICON_CROSS, bx + 1, y + 2, PK_INK, PK_INK);
    }
}

// Window with ink outline, deep drop shadow, raised face and title band. Returns interior.
PkRect pk_window(int x, int y, int w, int h, const char *title, u8 icon)
{
    pk_rect(x + 2, y + 2, w, h, PK_DEEP);
    pk_rect(x, y, w, h, PK_INK);
    pk_bevel(x + 1, y + 1, w - 2, h - 2, true);
    pk_titlebar(x + 2, y + 2, w - 4, title, icon, true);
    PkRect r = { (s16)(x + 3), (s16)(y + 15), (s16)(w - 6), (s16)(h - 18) };
    return r;
}

// 14px button: ink outline, face (or amber when primary), dark key cap with white key name.
void pk_button(int x, int y, int w, const char *label, const char *key, bool primary)
{
    pk_rect(x, y, w, 14, PK_INK);
    int ix = x + 1, iy = y + 1, iw = w - 2;
    u8 face = primary ? PK_AMBER : PK_FACE, lo = primary ? PK_ORANGE : PK_BEV;
    pk_rect(ix, iy, iw, 12, face);
    pk_rect(ix, iy, iw, 1, PK_WHITE);
    pk_rect(ix, iy + 11, iw, 1, lo);
    pk_rect(ix + iw - 1, iy, 1, 12, lo);
    int kw = text_width(key, FONT_G7) + 4;
    if (kw < 9) kw = 9;
    pk_rect(ix + 2, iy + 2, kw, 8, primary ? PK_INK : PK_DARK);
    px1(ix + 2, iy + 2, face); px1(ix + 1 + kw, iy + 2, face);
    px1(ix + 2, iy + 9, face); px1(ix + 1 + kw, iy + 9, face);
    static const TextStyle k = { FONT_G7, PK_WHITE, 0, 0 };
    text_draw(CANVAS_FIXED, ix + 2 + ((kw - text_width(key, FONT_G7)) >> 1), iy, key, &k, 0);
    if (primary) pk_text_bold(ix + kw + 5, iy + 1, label, FONT_G7, PK_INK);
    else { static const TextStyle l = { FONT_G7, PK_INK, 0, 0 }; text_draw(CANVAS_FIXED, ix + kw + 5, iy + 1, label, &l, 0); }
}

// Taskbar (y146..159): ink line, raised face strip, hint tokens "KEY label" separated by
// two spaces drawn as dark key caps + label, sunken tray on the right (link icon + text).
void pk_taskbar(const char *hint, const char *tray)
{
    const int y = UI_HINT_Y;
    pk_rect(0, y, 240, 1, PK_INK);
    pk_rect(0, y + 1, 240, 13, PK_FACE);
    pk_rect(0, y + 1, 240, 1, PK_WHITE);
    static const TextStyle cap = { FONT_G7, PK_WHITE, 0, 0 };
    static const TextStyle lab = { FONT_G7, PK_INK, 0, 0 };
    int tray_w = tray ? text_width(tray, FONT_G7) + 16 : 14;
    int limit = 240 - tray_w - 6;
    int x = 3;
    const char *p = hint;
    char buf[48];
    while (p && *p && x < limit) {
        while (*p == ' ') p++;
        if (!*p) break;
        // key = up to first single space; label = up to the next double space
        const char *k0 = p; while (*p && *p != ' ') p++;
        int kl = (int)(p - k0); if (kl > 15) kl = 15;
        if (*p == ' ') p++;
        const char *l0 = p; while (*p && !(p[0] == ' ' && p[1] == ' ')) p++;
        int ll = (int)(p - l0); if (ll > 31) ll = 31;
        for (int i = 0; i < kl; i++) buf[i] = k0[i];
        buf[kl] = 0;
        int kw = text_width(buf, FONT_G7);
        if (x + kw + 4 > limit) break;
        pk_rect(x, y + 3, kw + 4, 10, PK_DARK);
        text_draw(CANVAS_FIXED, x + 2, y + 2, buf, &cap, 0);
        x += kw + 6;
        for (int i = 0; i < ll; i++) buf[i] = l0[i];
        buf[ll] = 0;
        x += text_draw(CANVAS_FIXED, x, y + 3, buf, &lab, limit - x) + 6;
    }
    int tx = 240 - tray_w - 2;
    pk_bevel(tx, y + 3, tray_w, 10, false);
    pk_icon(PK_ICON_LINK, tx + 2, y + 4, PK_GREEN, PK_GREEN);
    if (tray) text_draw(CANVAS_FIXED, tx + 12, y + 3, tray, &lab, 0);
}

// Logo text: nearest-neighbour `sc`x, faux bold (+1px), italic shear 1px per `ital` px above
// the baseline (render.mjs text() with {scale, bold, italic}).
int pk_logo_text(int x, int y, const char *utf8, u8 cut, int sc, int base, int ital, int track, u8 role)
{
    const u8 *p = (const u8 *)utf8, *end = p;
    while (*end) end++;
    const FontCut *fc = font_cut(cut);
    int pen = x, by = y + base * sc;
    while (p < end) {
        u32 cp = utf8_next(&p, end);
        u16 g = (cp == UTF8_BAD) ? GID_NONE : glyph_lookup(cp);
        const u8 *cell = glyph_cell(cut, g);
        for (u32 r = 0; r < fc->cell_h; r++) {
            u32 bits = cell[r * fc->row_bytes];
            if (fc->row_bytes == 2) bits |= (u32)cell[r * 2 + 1] << 8;
            int gy = y + sc * (fc->cell_y + (int)r);
            int sh = ital ? (by - gy) / ital : 0;
            for (u32 i = 0; bits; i++, bits >>= 1)
                if (bits & 1) canvas_fill_rect(CANVAS_FIXED, pen + (int)i * sc + sh, gy, sc + 1, sc, role);
        }
        pen += (glyph_adv(cut, g) + 1 + track) * sc;
    }
    return pen - x;
}
