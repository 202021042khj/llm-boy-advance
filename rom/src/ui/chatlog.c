// LLM Boy Advance - chat log: append store + layout into the LOG ring canvas
// (spec 4.3). The LOG canvas is a 256px pixel-addressed ring; abs y & 255.
#include "app/app.h"

#define STORE_BYTES   16384
#define ENTRY_HDR     4
#define TURN_GAP      4
#define TEXT_RIGHT    (UI_TEXT_X + UI_TEXT_W)     // 232
#define SCROLL_MAX    (GFX_LOG_H - UI_BODY_H)     // keep the view inside valid ring rows

enum { MODE_MEASURE = 0, MODE_DRAW = 1, MODE_QUEUE = 2 };

EWRAM_BSS static u8 s_store[STORE_BYTES];
static u32 s_store_len;

static u32 s_y;          // abs y of the current (or next) line top
static int s_x;          // pen x on the open line
static bool s_open;      // a line is open
static u8  s_line_h;     // height of the open line
static bool s_any;       // log has content
static u32 s_draw_from;  // lines above this abs y are not drawn (relayout)
static int s_scroll;     // px scrolled up from the bottom (0 = follow)
static int s_vy = UI_BODY_Y, s_vh = UI_BODY_H;   // visible band

static u8 role_cut(u8 role)
{
    if (role == MB_ROLE_CODE) return g_set.cut == FONT_G7 ? FONT_MONO7 : FONT_MONO9;
    return g_set.cut;
}

static u8 role_fg(u8 role)
{
    switch (role) {
    case MB_ROLE_USER:   return PAL_INK_HI;
    case MB_ROLE_SYSTEM: return PAL_INK_DIM;
    default:             return PAL_INK;
    }
}

static u32 content_end(void) { return s_y + (s_open ? s_line_h : 0); }

static void line_open(u8 role, bool turn_first, int mode)
{
    u8 cut = role_cut(role);
    s_line_h = font_cut(cut)->line_px;
    s_open = true;
    s_x = UI_TEXT_X;
    if (mode == MODE_MEASURE || s_y < s_draw_from) return;
    canvas_fill_rect(CANVAS_LOG, 0, (int)(s_y & 255), GFX_LOG_W, s_line_h, PAL_PAPER);
    if (role == MB_ROLE_CODE)
        canvas_fill_rect(CANVAS_LOG, UI_TEXT_X - 2, (int)(s_y & 255), UI_TEXT_W + 4, s_line_h, PAL_PAPER2);
    if (role == MB_ROLE_USER)   // Pocket OS: user turns sit in a sky "bubble" band
        canvas_fill_rect(CANVAS_LOG, UI_TEXT_X - 2, (int)(s_y & 255), UI_TEXT_W + 4, s_line_h, PK_SKY);
    if (turn_first && (role == MB_ROLE_USER || role == MB_ROLE_MODEL)) {
        int ay = (int)(s_y & 255) + ((s_line_h - 8) >> 1);
        if (role == MB_ROLE_USER) pk_icon_cv(CANVAS_LOG, PK_ICON_USER, 1, ay, PK_INK, PK_FACE);
        else pk_icon_cv(CANVAS_LOG, PK_ICON_SPARK, 1, ay, PK_TITLE, PK_TITLE);
    }
}

static void line_close(void)
{
    if (!s_open) return;
    s_y += s_line_h;
    s_open = false;
}

static void emit(u32 cp, u8 role, int mode)
{
    u8 cut = role_cut(role);
    int w = text_cp_width(cp, cut);
    if (w == 0) return;
    if (mode != MODE_MEASURE && s_y >= s_draw_from) {
        TextStyle st = { cut, role_fg(role), 0, 0 };
        int y = (int)(s_y & 255);
        if (mode == MODE_DRAW) {
            text_draw_cp(CANVAS_LOG, s_x, y, cp, &st);
        } else {
            u16 fb;
            u16 g = text_gid_for(cut, cp, &fb);
            GlyphJob j = { (s16)s_x, (s16)y, g, CANVAS_LOG, cut, st.fg, 0 };
            if (g == GID_NONE && fb != GID_NONE) {
                const FontCut *fc = font_cut(cut);
                int off = (2 * fc->mono_cw - (int)glyph_adv(fc->pair_cut, fb)) >> 1;
                j.x = (s16)(s_x + (off > 0 ? off : 0));
                j.gid = fb;
                j.cut = fc->pair_cut;
            }
            textq_push(&j);   // capacity checked by chatlog_append
        }
    }
    s_x += w;
}

static void layout(u8 role, u8 flags, const u8 *s, u32 len, int mode)
{
    const u8 *p = s, *end = s + len;
    bool turn_first = false;
    if (flags & MB_APPEND_NEW_TURN) {
        line_close();
        if (s_any) {
            if (mode != MODE_MEASURE && s_y >= s_draw_from)
                canvas_fill_rect(CANVAS_LOG, 0, (int)(s_y & 255), GFX_LOG_W, TURN_GAP, PAL_PAPER);
            s_y += TURN_GAP;
        }
        turn_first = true;
    }
    if (len) s_any = true;
    u8 cut = role_cut(role);
    while (p < end) {
        if (!s_open) { line_open(role, turn_first, mode); turn_first = false; }
        if (role == MB_ROLE_CODE) {
            // Code: no wrap, clip at the text column (pan later).
            while (p < end) {
                u32 cp = utf8_next(&p, end);
                if (cp == '\n') { line_close(); break; }
                if (s_x + text_cp_width(cp, cut) <= TEXT_RIGHT) emit(cp, role, mode);
            }
            continue;
        }
        const u8 *le, *nx;
        bool hard = text_fit_line(p, end, cut, TEXT_RIGHT - s_x, s_x > UI_TEXT_X, &le, &nx);
        const u8 *q = p;
        while (q < le) emit(utf8_next(&q, le), role, mode);
        if (hard || le != end) line_close();
        p = nx;
    }
    if (flags & MB_APPEND_LINE_END) line_close();
}

static void layout_reset(void)
{
    s_y = 0;
    s_x = UI_TEXT_X;
    s_open = false;
    s_line_h = 0;
    s_any = false;
    s_draw_from = 0;
}

void chatlog_apply_scroll(void)
{
    s32 end = (s32)content_end();
    s32 max = end - s_vh;
    if (max > SCROLL_MAX) max = SCROLL_MAX;
    if (max < 0) max = 0;
    if (s_scroll > max) s_scroll = max;
    if (s_scroll < 0) s_scroll = 0;
    s32 top = end - s_vh - s_scroll;
    if (top < 0) top = 0;
    g_regs.bg_hofs[GFX_BG_LOG] = 0;
    g_regs.bg_vofs[GFX_BG_LOG] = (u16)((top - s_vy) & 0x1FF);
}

void chatlog_set_view(int y, int h)
{
    s_vy = y; s_vh = h;
    g_regs.win0v = (u16)((y << 8) | (y + h));
    chatlog_apply_scroll();
}

bool chatlog_empty(void) { return !s_any; }

void chatlog_scroll(int dy_px)
{
    s_scroll += dy_px;
    chatlog_apply_scroll();
}

void chatlog_clear(void)
{
    s_store_len = 0;
    s_scroll = 0;
    layout_reset();
    textq_clear();
    canvas_clear(CANVAS_LOG, PAL_PAPER);
    chatlog_apply_scroll();
}

static void store_put(u8 role, u8 flags, const u8 *s, u32 len)
{
    u32 need = ENTRY_HDR + len;
    if (need > STORE_BYTES) return;
    // Drop oldest entries until it fits (only the newest 256px are ever shown).
    while (s_store_len + need > STORE_BYTES) {
        u32 first = ENTRY_HDR + (s_store[2] | (u32)s_store[3] << 8);
        for (u32 i = first; i < s_store_len; i++) s_store[i - first] = s_store[i];
        s_store_len -= first;
    }
    u8 *e = s_store + s_store_len;
    e[0] = role;
    e[1] = flags;
    e[2] = (u8)len;
    e[3] = (u8)(len >> 8);
    for (u32 i = 0; i < len; i++) e[ENTRY_HDR + i] = s[i];
    s_store_len += need;
}

int chatlog_append(u8 role, u8 flags, const u8 *utf8, u32 len)
{
    if (role > MB_ROLE_CODE) return MB_ST_BAD_ARG;
    bool instant = (flags & MB_APPEND_INSTANT) || g_set.speed == 2;
    if (!instant) {
        u32 cps = 0;
        for (u32 i = 0; i < len; i++) if ((utf8[i] & 0xC0) != 0x80) cps++;
        if (textq_pending() + cps > TEXTQ_CAP) return MB_ST_FULL;
    }
    store_put(role, flags & (MB_APPEND_LINE_END | MB_APPEND_NEW_TURN), utf8, len);
    layout(role, flags, utf8, len, instant ? MODE_DRAW : MODE_QUEUE);
    s_scroll = 0;     // appending follows the bottom
    chatlog_apply_scroll();
    return MB_ST_OK;
}

static void replay(int mode)
{
    u32 off = 0;
    while (off + ENTRY_HDR <= s_store_len) {
        const u8 *e = s_store + off;
        u32 len = e[2] | (u32)e[3] << 8;
        layout(e[0], e[1], e + ENTRY_HDR, len, mode);
        off += ENTRY_HDR + len;
    }
}

void chatlog_relayout(void)
{
    textq_clear();
    canvas_clear(CANVAS_LOG, PAL_PAPER);
    layout_reset();
    replay(MODE_MEASURE);
    u32 end = content_end();
    layout_reset();
    s_draw_from = end > GFX_LOG_H ? end - GFX_LOG_H : 0;
    replay(MODE_DRAW);
    s_draw_from = 0;
    s_scroll = 0;
    chatlog_apply_scroll();
}

typedef struct DemoLine { u8 role; u8 flags; const char *text; } DemoLine;
#define NT (MB_APPEND_NEW_TURN | MB_APPEND_LINE_END)
#define LE MB_APPEND_LINE_END
static const DemoLine k_demo[] = {
    { MB_ROLE_SYSTEM, NT, "connected \302\267 qwen2.5-coder:7b \302\267 ollama" },
    { MB_ROLE_USER, NT, "\343\201\223\343\201\256\351\226\242\346\225\260\343\200\201\343\201\252\343\202\223\343\201\247\343\201\223\343\202\223\343\201\252\343\201\253\351\201\205\343\201\204\343\201\256\357\274\237" },
    { MB_ROLE_MODEL, NT, "parse()\352\260\200 \353\243\250\355\224\204\353\247\210\353\213\244 Vec\354\235\204 \354\203\210\353\241\234 \353\247\214\353\223\244\354\226\264\354\204\234 \353\212\220\353\240\244. \353\260\226\354\234\274\353\241\234 \353\271\274\353\251\264 \355\225\234 \353\262\210\354\234\274\353\241\234 \353\201\235\353\202\234\353\213\244." },
    { MB_ROLE_CODE, LE, "let mut buf = Vec::with_capacity(64);" },
    { MB_ROLE_CODE, LE, "for line in input.lines() {" },
    { MB_ROLE_CODE, LE, "    buf.clear(); parse_into(line, &mut buf);" },
    { MB_ROLE_CODE, LE, "}" },
    { MB_ROLE_MODEL, LE, "Hoisting the buffer out of the loop removes one allocation per line." },
    { MB_ROLE_USER, NT, "\354\242\213\354\225\204, \352\267\270\353\240\207\352\262\214 \352\263\240\354\263\220\354\244\230." },
    { MB_ROLE_MODEL, NT, "\347\233\264\343\201\227\343\201\246\343\201\277\343\202\213\357\274\237\345\244\211\346\233\264\343\201\2572\343\201\213\346\211\200\343\201\240\343\202\210\343\200\202 Done \342\200\224 2 edits in src/parse.rs." },
};

void chatlog_seed_demo(void)
{
    for (u32 i = 0; i < sizeof(k_demo) / sizeof(k_demo[0]); i++) {
        const char *t = k_demo[i].text;
        u32 n = 0;
        while (t[n]) n++;
        store_put(k_demo[i].role, k_demo[i].flags, (const u8 *)t, n);
    }
    chatlog_relayout();
}
