// LLM Boy Advance - "Pocket OS" chrome (design renewal 2026-12, spec 4.0a / 5.1 Pocket).
// Reference renderer: docs/design/renewal/render.mjs (d3*). Everything draws into the
// FIXED shadow canvas with palette roles; colours come from the active theme.
#include "app/app.h"

// Target canvas: FIXED by default; chatlog switches to LOG while it paints bubbles/cards.
CanvasId g_pk_cv = CANVAS_FIXED;
void pk_rect(int x, int y, int w, int h, u8 role) { canvas_fill_rect(g_pk_cv, x, y, w, h, role); }
static void px1(int x, int y, u8 role) { canvas_fill_rect(g_pk_cv, x, y, 1, 1, role); }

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
    // design pass 2 (render.mjs ICON)
    [PK_ICON_CHIP]    = { ".1.1.1..", "1111111.", ".1...1..", "11.2.11.", ".1...1..", "1111111.", ".1.1.1..", "........" },
    [PK_ICON_GLOBE]   = { "..111...", ".1.1.1..", "1111111.", "1..1..1.", "1111111.", ".1.1.1..", "..111...", "........" },
    [PK_ICON_PALETTE] = { "..1111..", ".1....1.", "1.2.3..1", "1......1", "1.4..111", ".1...1..", "..111...", "........" },
    [PK_ICON_SHIELD]  = { ".111111.", ".1....1.", ".1.11.1.", ".1.11.1.", "..1..1..", "..1..1..", "...11...", "........" },
    [PK_ICON_SPEAKER] = { "...1....", "..11..1.", "1111.1..", "1111.1.1", "1111.1..", "..11..1.", "...1....", "........" },
    [PK_ICON_TERM]    = { "11111111", "12222221", "1.1....1", "1..1...1", "1.1.33.1", "1......1", "11111111", "........" },
    [PK_ICON_PLUG]    = { "..1..1..", "..1..1..", ".111111.", ".111111.", "..1111..", "...11...", "...11...", "........" },
    [PK_ICON_FILE]    = { "11111...", "1...11..", "1...1.1.", "1...1111", "1.22..21", "1......1", "1.222..1", "11111111" },
    [PK_ICON_PENCIL]  = { ".....11.", "....1221", "...1221.", "..1221..", ".1221...", "1331....", "111.....", "........" },
    [PK_ICON_CHECK]   = { "........", "......1.", ".....11.", "1...11..", "11.11...", ".111....", "..1.....", "........" },
    [PK_ICON_ARROW_R] = { "........", "..1.....", "..11....", "..111...", "..11....", "..1.....", "........", "........" },
    [PK_ICON_ARROW_L] = { "........", "....1...", "...11...", "..111...", "...11...", "....1...", "........", "........" },
    [PK_ICON_BOT]     = { "...1....", ".11111..", "1.2.2.1.", "1.....1.", ".11111..", "..1.1...", ".11111..", "........" },
};

void pk_icon_cv(CanvasId cv, u8 icon, int x, int y, u8 c1, u8 c2)
{
    u8 map[4] = { c1, c2, c2, c2 };
    pk_icon_map_cv(cv, icon, x, y, map);
}

void pk_icon_map_cv(CanvasId cv, u8 icon, int x, int y, const u8 map[4])
{
    if (icon >= PK_ICON_COUNT) return;
    for (int j = 0; j < 8; j++) {
        const char *row = k_icons[icon][j];
        for (int i = 0; i < 8; i++) {
            char ch = row[i];
            if (ch >= '1' && ch <= '4') canvas_fill_rect(cv, x + i, y + j, 1, 1, map[ch - '1']);
        }
    }
}

void pk_icon(u8 icon, int x, int y, u8 c1, u8 c2) { pk_icon_cv(g_pk_cv, icon, x, y, c1, c2); }
void pk_icon_map(u8 icon, int x, int y, const u8 map[4]) { pk_icon_map_cv(g_pk_cv, icon, x, y, map); }

// 16x16 avatars (render.mjs ICON16). '1'..'5' index the colour map.
static const char *const k_icon16[PK_ICON16_COUNT][16] = {
    [PK_ICON16_ROBOT] = {
        ".......11.......", ".......22.......", "...1111111111...", "..122222222221..",
        "..123333333321..", ".1123433334321.1", ".1123433334321.1", "..123333333321..",
        "..123335533321..", "..122222222221..", "...1111111111...", "....12222221....",
        "..112222222211..", ".12212222221221.", ".11.12222221.11.", ".....111111.....",
    },
    [PK_ICON16_PERSON] = {
        ".....111111.....", "....12222221....", "...1222222221...", "...1232222321...",
        "...1222222221...", "...1222442221...", "....12222221....", ".....111111.....",
        "...1155555511...", "..155555555551..", ".15555555555551.", ".15555555555551.",
        ".15555555555551.", ".11111111111111.", "................", "................",
    },
};

// Runs of equal colour per row keep the canvas call count low (avatars repaint per line).
void pk_icon16(u8 which, int x, int y, const u8 map[5])
{
    if (which >= PK_ICON16_COUNT) return;
    for (int j = 0; j < 16; j++) {
        const char *row = k_icon16[which][j];
        int i = 0;
        while (i < 16) {
            char ch = row[i];
            int n = 1;
            while (i + n < 16 && row[i + n] == ch) n++;
            if (ch >= '1' && ch <= '5') canvas_fill_rect(g_pk_cv, x + i, y + j, n, 1, map[ch - '1']);
            i += n;
        }
    }
}

int pk_text_bold(int x, int y, const char *s, u8 cut, u8 role)
{
    TextStyle st = { cut, role, 0, 0 };
    text_draw(g_pk_cv, x + 1, y, s, &st, 0);
    return text_draw(g_pk_cv, x, y, s, &st, 0) + 1;
}

int pk_text(int x, int y, const char *s, u8 cut, u8 role, int max_w)
{
    TextStyle st = { cut, role, 0, 0 };
    return text_draw(g_pk_cv, x, y, s, &st, max_w);
}

int pk_text_c(int cx, int y, const char *s, u8 cut, u8 role)
{
    return pk_text(cx - (text_width(s, cut) >> 1), y, s, cut, role, 0);
}

int pk_text_r(int xr, int y, const char *s, u8 cut, u8 role)
{
    return pk_text(xr - text_width(s, cut), y, s, cut, role, 0);
}

// Rounded box (render.mjs rbox): fill, optional border (PK_NONE), corners knocked back to `bg`.
// r = 1 knocks one pixel per corner, r = 2 three pixels plus an inner border pixel.
void pk_rbox(int x, int y, int w, int h, u8 fill, u8 border, int r, u8 bg)
{
    pk_rect(x, y, w, h, fill);
    if (border != PK_NONE) pk_frame(x, y, w, h, border);
    px1(x, y, bg); px1(x + w - 1, y, bg); px1(x, y + h - 1, bg); px1(x + w - 1, y + h - 1, bg);
    if (r == 2) {
        px1(x + 1, y, bg); px1(x + w - 2, y, bg); px1(x + 1, y + h - 1, bg); px1(x + w - 2, y + h - 1, bg);
        px1(x, y + 1, bg); px1(x + w - 1, y + 1, bg); px1(x, y + h - 2, bg); px1(x + w - 1, y + h - 2, bg);
        if (border != PK_NONE) {
            px1(x + 1, y + 1, border); px1(x + w - 2, y + 1, border);
            px1(x + 1, y + h - 2, border); px1(x + w - 2, y + h - 2, border);
        }
    }
}

// Chip: 10px rounded label in G7 (render.mjs chip). Returns its width.
int pk_chip(int x, int y, const char *label, u8 fill, u8 ink, u8 bg)
{
    int w = text_width(label, FONT_G7) + 6;
    pk_rbox(x, y, w, 10, fill, PK_NONE, 1, bg);
    pk_text(x + 3, y, label, FONT_G7, ink, 0);
    return w;
}

// Toggle switch 22x9: green track when on, white knob with a shade lip.
void pk_toggle(int x, int y, bool on)
{
    pk_rect(x, y, 22, 9, on ? PK_GREEN : PK_BEV);
    pk_frame(x, y, 22, 9, PK_INK);
    int kx = on ? x + 12 : x + 1;
    pk_rect(kx, y + 1, 9, 7, PK_WHITE);
    pk_rect(kx, y + 7, 9, 1, PK_SHADE);
}

// Radio 9x9: white disc with ink ring, blue dot when on.
void pk_radio(int x, int y, bool on, u8 bg)
{
    pk_rbox(x, y, 9, 9, PK_WHITE, PK_INK, 2, bg);
    if (on) pk_rect(x + 3, y + 3, 3, 3, PK_TITLE);
}

// Key cap: ink outline with cut corners, white / shade (modifier) / amber (selected) face,
// bevel (or orange) bottom lip, label centred. G9 for CJK labels, G7 otherwise.
void pk_keycap(int x, int y, int w, int h, const char *label, u8 style, u8 bg)
{
    pk_rect(x, y, w, h, PK_INK);
    u8 fill = style == PK_KEY_SEL ? PK_AMBER : style == PK_KEY_MOD ? PK_SHADE : style == PK_KEY_ON ? PK_TITLE : PK_WHITE;
    pk_rect(x + 1, y + 1, w - 2, h - 2, fill);
    pk_rect(x + 1, y + h - 2, w - 2, 1, style == PK_KEY_SEL ? PK_ORANGE : style == PK_KEY_ON ? PK_TITLE_LO : PK_BEV);
    px1(x, y, bg); px1(x + w - 1, y, bg); px1(x, y + h - 1, bg); px1(x + w - 1, y + h - 1, bg);
    if (!label || !label[0]) return;
    const u8 *p = (const u8 *)label, *e = p; while (*e) e++;
    u32 cp = utf8_next(&p, e);
    u8 cut = (cp >= 0x2E80 && cp != 0xFF0E) ? FONT_G9 : FONT_G7;
    u8 ink = style == PK_KEY_ON ? PK_WHITE : PK_INK;
    int ty = cut == FONT_G9 ? y + ((h - 12) >> 1) : y + ((h - 10) >> 1);
    int tw = text_width(label, cut) + (style == PK_KEY_SEL && cut == FONT_G7 ? 1 : 0);
    int tx = x + ((w - tw) >> 1);
    if (style == PK_KEY_SEL && cut == FONT_G7) pk_text_bold(tx, ty, label, cut, ink);
    else pk_text(tx, ty, label, cut, ink, w);
}

// Tab: blue rounded tab with bold white label when on, raised bevel with dark label when off.
void pk_tab(int x, int y, int w, int h, const char *label, bool on, u8 bg)
{
    if (on) {
        pk_rbox(x, y, w, h, PK_TITLE, PK_DESK, 1, bg);
        pk_rect(x + 1, y + 1, w - 2, 1, PK_SKY);
        int tw = text_width(label, FONT_G7) + 1;
        pk_text_bold(x + ((w - tw) >> 1), y + ((h - 10) >> 1), label, FONT_G7, PK_WHITE);
    } else {
        pk_bevel(x, y, w, h, true);
        pk_text_c(x + (w >> 1), y + ((h - 10) >> 1), label, FONT_G7, PK_DARK);
    }
}

// Control-panel tile 36x30 (settings categories): icon well + label. `focus` adds an amber ring.
void pk_tile(int x, int y, u8 icon, const char *label, bool on, bool focus)
{
    if (on) { pk_rect(x, y, 36, 30, PK_TITLE); pk_frame(x, y, 36, 30, PK_DESK); }
    else pk_bevel(x, y, 36, 30, true);
    if (focus) pk_frame(x + 1, y + 1, 34, 28, PK_AMBER);
    pk_rect(x + 10, y + 3, 16, 14, on ? PK_DESK : PK_SHADE);
    u8 map[4] = { on ? PK_AMBER : PK_DARK, PK_RED, PK_GREEN, PK_TITLE };
    pk_icon_map(icon, x + 14, y + 6, map);
    pk_text_c(x + 18, y + 19, label, FONT_G7, on ? PK_WHITE : PK_INK);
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
    text_draw(g_pk_cv, ix + 2 + ((kw - text_width(key, FONT_G7)) >> 1), iy, key, &k, 0);
    if (primary) pk_text_bold(ix + kw + 5, iy + 1, label, FONT_G7, PK_INK);
    else { static const TextStyle l = { FONT_G7, PK_INK, 0, 0 }; text_draw(g_pk_cv, ix + kw + 5, iy + 1, label, &l, 0); }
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
                if (bits & 1) canvas_fill_rect(g_pk_cv, pen + (int)i * sc + sh, gy, sc + 1, sc, role);
        }
        pen += (glyph_adv(cut, g) + 1 + track) * sc;
    }
    return pen - x;
}
