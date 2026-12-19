// LLM Boy Advance - chat log: append store + layout into the LOG ring canvas
// (spec 4.3). The LOG canvas is a 256px pixel-addressed ring; abs y & 255.
#include "app/app.h"

#define STORE_BYTES   16384
#define ENTRY_HDR     4
#define TURN_GAP      3
#define SCROLL_MAX    (GFX_LOG_H - UI_BODY_H)     // keep the view inside valid ring rows
#define ROLE_TOOL     4                           // internal: M5 tool card (READ path), test preview only

// Pocket OS chat (design pass 2, docs/design/renewal/png/d3_chat.png). Inside the chat window
// (interior x3..236): user turns are sky bubbles with a blue border, right-aligned (right edge
// x211) next to a 16x16 person avatar at x216; model turns are face panels with a bevel border
// (x24..235) next to a 16x16 robot avatar at x5; system turns are plain dim lines at x8.
#define AV_H          16
#define USER_AV_X     216
#define USER_RIGHT    212                         // bubble spans [bx, USER_RIGHT)
#define USER_TEXT_W   198             // = HELLO text_px (session.c)
#define MODEL_AV_X    5
#define MODEL_X       24
#define MODEL_RIGHT   236                         // panel spans [MODEL_X, MODEL_RIGHT)
#define MODEL_TEXT_X  29
#define MODEL_TEXT_R  (MODEL_TEXT_X + 198)
#define PLAIN_X       8
#define PLAIN_R       232
#define CARD_W        120
#define CARD_H        13
#define CARD_ROWS     16

enum { MODE_MEASURE = 0, MODE_DRAW = 1, MODE_QUEUE = 2 };
enum { TK_NONE = 0, TK_USER = 1, TK_MODEL = 2, TK_PLAIN = 3 };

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
// current turn
static u8  s_tk;         // TK_*
static u32 s_ttop;       // abs y of the turn top (avatar row)
static bool s_panel;     // bubble/panel open: top border drawn, bottom cap pending
static int s_bx;         // user bubble left x
static int s_bw_hint;    // replay lookahead: widest line of the next user turn (0 = measure)
static bool s_relayout;  // a later user line is wider than its bubble: relayout after append

static u8 role_cut(u8 role)
{
    if (role == MB_ROLE_CODE) return g_set.cut == FONT_G7 ? FONT_MONO7 : FONT_MONO9;
    return g_set.cut;
}

static u8 role_fg(u8 role)
{
    return role == MB_ROLE_SYSTEM ? PAL_INK_DIM : PAL_INK;
}

static bool drawing(int mode) { return mode != MODE_MEASURE && s_y >= s_draw_from; }
static int top_rows(void) { return s_tk == TK_USER ? 2 : 2; }
static int cap_rows(void) { return s_tk == TK_USER ? 1 : 2; }
static int text_x0(void) { return s_tk == TK_USER ? s_bx + 5 : s_tk == TK_MODEL ? MODEL_TEXT_X : PLAIN_X; }
static int text_right(void) { return s_tk == TK_USER ? s_bx + 5 + USER_TEXT_W : s_tk == TK_MODEL ? MODEL_TEXT_R : PLAIN_R; }

static u32 content_end(void)
{
    u32 e = s_y + (s_open ? s_line_h : 0) + (s_panel ? (u32)cap_rows() : 0);
    if ((s_tk == TK_USER || s_tk == TK_MODEL) && e < s_ttop + AV_H) e = s_ttop + AV_H;
    return e;
}

static void draw_avatar(void)
{
    g_pk_cv = CANVAS_LOG;
    int y = (int)(s_ttop & 255);
    if (s_tk == TK_USER) {
        u8 m[5] = { PK_INK, PK_AMBER, PK_INK, PK_ORANGE, PK_TITLE };
        pk_icon16(PK_ICON16_PERSON, USER_AV_X, y, m);
    } else {
        u8 m[5] = { PK_INK, PK_FACE, g_set.theme == THEME_POCKET ? PK_CYAN : PK_SKY, PK_INK, PK_ORANGE };
        pk_icon16(PK_ICON16_ROBOT, MODEL_AV_X, y, m);
    }
    g_pk_cv = CANVAS_FIXED;
}

// Clear rows [y, y+h) of the ring; repaint the turn avatar if the band crosses it.
static void band_clear(u32 y, int h)
{
    if (h <= 0) return;
    canvas_fill_rect(CANVAS_LOG, 0, (int)(y & 255), GFX_LOG_W, h, PAL_PAPER);
    if ((s_tk == TK_USER || s_tk == TK_MODEL) && y < s_ttop + AV_H && y + (u32)h > s_ttop) draw_avatar();
}

static void bubble_span(int *x0, int *x1, u8 *fill, u8 *edge)
{
    if (s_tk == TK_USER) { *x0 = s_bx; *x1 = USER_RIGHT; *fill = PK_SKY; *edge = PK_TITLE; }
    else { *x0 = MODEL_X; *x1 = MODEL_RIGHT; *fill = PK_FACE; *edge = PK_BEV; }
}

// One row band of bubble interior: fill + side borders.
static void bubble_rows(u32 y, int h, bool code)
{
    int x0, x1; u8 fill, edge;
    bubble_span(&x0, &x1, &fill, &edge);
    int yy = (int)(y & 255);
    canvas_fill_rect(CANVAS_LOG, x0 + 1, yy, x1 - x0 - 2, h, fill);
    canvas_fill_rect(CANVAS_LOG, x0, yy, 1, h, edge);
    canvas_fill_rect(CANVAS_LOG, x1 - 1, yy, 1, h, edge);
    if (code) canvas_fill_rect(CANVAS_LOG, x0 + 2, yy, x1 - x0 - 4, h, PK_WHITE);
}

static void panel_open(int mode)
{
    int t = top_rows();
    if (drawing(mode)) {
        band_clear(s_y, t);
        int x0, x1; u8 fill, edge;
        bubble_span(&x0, &x1, &fill, &edge);
        u32 by = s_tk == TK_USER ? s_y + 1 : s_y;          // user bubble sits 1px below the avatar top
        canvas_fill_rect(CANVAS_LOG, x0, (int)(by & 255), x1 - x0, 1, edge);
        if (s_tk == TK_USER) {                              // knocked-out top corners
            canvas_fill_rect(CANVAS_LOG, x0, (int)(by & 255), 1, 1, PAL_PAPER);
            canvas_fill_rect(CANVAS_LOG, x1 - 1, (int)(by & 255), 1, 1, PAL_PAPER);
        } else {
            bubble_rows(s_y + 1, 1, false);
        }
    }
    s_y += (u32)t;
    s_panel = true;
}

// Bottom cap below the last line (not counted in s_y; the next line paints over it).
static void panel_cap(int mode)
{
    if (!s_panel || !drawing(mode)) return;
    int c = cap_rows();
    band_clear(s_y, c);
    if (c > 1) bubble_rows(s_y, c - 1, false);
    int x0, x1; u8 fill, edge;
    bubble_span(&x0, &x1, &fill, &edge);
    canvas_fill_rect(CANVAS_LOG, x0, (int)((s_y + (u32)c - 1) & 255), x1 - x0, 1, edge);
}

static void line_open(u8 role, int mode)
{
    u8 cut = role_cut(role);
    s_line_h = font_cut(cut)->line_px;
    s_open = true;
    s_x = text_x0();
    if (!drawing(mode)) return;
    band_clear(s_y, s_line_h);
    if (s_panel) {
        bubble_rows(s_y, s_line_h, role == MB_ROLE_CODE);
        s_y += s_line_h; panel_cap(mode); s_y -= s_line_h;   // provisional cap while streaming
    }
}

static void line_close(int mode)
{
    if (!s_open) return;
    s_y += s_line_h;
    s_open = false;
    panel_cap(mode);
}

static void emit(u32 cp, u8 role, int mode)
{
    u8 cut = role_cut(role);
    int w = text_cp_width(cp, cut);
    if (w == 0) return;
    if (drawing(mode)) {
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

// Widest wrapped line of `s` at the user bubble text width.
static int measure_w(u8 role, const u8 *s, u32 len)
{
    u8 cut = role_cut(role);
    const u8 *p = s, *end = s + len;
    int best = 0;
    while (p < end) {
        const u8 *le, *nx;
        text_fit_line(p, end, cut, USER_TEXT_W, false, &le, &nx);
        int w = 0;
        const u8 *q = p;
        while (q < le) w += text_cp_width(utf8_next(&q, le), cut);
        if (w > best) best = w;
        if (nx == p) break;
        p = nx;
    }
    return best;
}

static void turn_finish(int mode)
{
    if (s_open) line_close(mode);
    if (s_panel) { s_y += (u32)cap_rows(); s_panel = false; }
    if ((s_tk == TK_USER || s_tk == TK_MODEL) && s_y < s_ttop + AV_H) {
        if (drawing(mode)) band_clear(s_y, (int)(s_ttop + AV_H - s_y));
        s_y = s_ttop + AV_H;
    }
}

// M5 shape: READ tool card (file icon, bold blue verb, path, green check). Static data only.
static void tool_card(const u8 *s, u32 len, int mode)
{
    if (s_open) line_close(mode);
    if (s_panel) { s_y += (u32)cap_rows(); s_panel = false; }
    if (drawing(mode)) {
        band_clear(s_y, CARD_ROWS);
        int y = (int)(s_y & 255);
        g_pk_cv = CANVAS_LOG;
        pk_rect(MODEL_X, y, CARD_W, CARD_H, PK_FACE);
        pk_frame(MODEL_X, y, CARD_W, CARD_H, PK_INK);
        u8 fm[4] = { PK_INK, PK_TITLE, PK_TITLE, PK_TITLE };
        pk_icon_map(PK_ICON_FILE, MODEL_X + 3, y + 3, fm);
        int x = MODEL_X + 13 + pk_text_bold(MODEL_X + 13, y + 2, "READ", FONT_G7, PK_TITLE);
        TextStyle st = { FONT_G7, PK_INK, 0, 0 };
        text_draw_n(CANVAS_LOG, x + 3, y + 2, (const char *)s, len, &st, MODEL_X + CARD_W - 14 - (x + 3));
        u8 cm[4] = { PK_GREEN, PK_GREEN, PK_GREEN, PK_GREEN };
        pk_icon_map(PK_ICON_CHECK, MODEL_X + CARD_W - 11, y + 3, cm);
        g_pk_cv = CANVAS_FIXED;
    }
    s_y += CARD_ROWS;
}

static void layout(u8 role, u8 flags, const u8 *s, u32 len, int mode)
{
    const u8 *p = s, *end = s + len;
    u8 want = role == MB_ROLE_USER ? TK_USER : role == MB_ROLE_SYSTEM ? TK_PLAIN : TK_MODEL;
    if ((flags & MB_APPEND_NEW_TURN) || s_tk == TK_NONE || (role == ROLE_TOOL && s_tk != TK_MODEL)) {
        turn_finish(mode);
        if (s_any) {
            if (drawing(mode)) band_clear(s_y, TURN_GAP);
            s_y += TURN_GAP;
        }
        s_tk = want;
        s_ttop = s_y;
        s_panel = false;
        if (s_tk == TK_USER) {
            int w = s_bw_hint ? s_bw_hint : measure_w(role, s, len);
            s_bx = USER_RIGHT - (w + 10);
        }
    } else if (s_tk == TK_USER && role == MB_ROLE_USER && !s_bw_hint && mode != MODE_MEASURE) {
        if (USER_RIGHT - (measure_w(role, s, len) + 10) < s_bx) s_relayout = true;
    }
    if (len) s_any = true;
    if (role == ROLE_TOOL) { tool_card(s, len, mode); return; }
    if ((s_tk == TK_USER || s_tk == TK_MODEL) && !s_panel && len) panel_open(mode);
    u8 cut = role_cut(role);
    while (p < end) {
        if (!s_open) line_open(role, mode);
        if (role == MB_ROLE_CODE) {
            // Code: no wrap, clip at the text column (pan later).
            while (p < end) {
                u32 cp = utf8_next(&p, end);
                if (cp == '\n') { line_close(mode); break; }
                if (s_x + text_cp_width(cp, cut) <= text_right()) emit(cp, role, mode);
            }
            continue;
        }
        const u8 *le, *nx;
        bool hard = text_fit_line(p, end, cut, text_right() - s_x, s_x > text_x0(), &le, &nx);
        const u8 *q = p;
        while (q < le) emit(utf8_next(&q, le), role, mode);
        if (hard || le != end) line_close(mode);
        p = nx;
    }
    if (flags & MB_APPEND_LINE_END) line_close(mode);
}

static void layout_reset(void)
{
    s_y = 0;
    s_x = UI_TEXT_X;
    s_open = false;
    s_line_h = 0;
    s_any = false;
    s_draw_from = 0;
    s_tk = TK_NONE;
    s_ttop = 0;
    s_panel = false;
    s_bx = MODEL_X;
    s_bw_hint = 0;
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
    s_relayout = false;
    layout(role, flags, utf8, len, instant ? MODE_DRAW : MODE_QUEUE);
    if (s_relayout) { s_relayout = false; chatlog_relayout(); }
    s_scroll = 0;     // appending follows the bottom
    chatlog_apply_scroll();
    return MB_ST_OK;
}

// M5 shape only (test preview): READ tool card in the current model turn.
void chatlog_append_tool(const char *path)
{
    u32 n = 0; while (path[n]) n++;
    store_put(ROLE_TOOL, 0, (const u8 *)path, n);
    layout(ROLE_TOOL, 0, (const u8 *)path, n, MODE_DRAW);
    s_scroll = 0;
    chatlog_apply_scroll();
}

// Widest line of the user turn that starts at store offset `off` (all its entries).
static int user_turn_w(u32 off)
{
    int best = 0;
    bool first = true;
    while (off + ENTRY_HDR <= s_store_len) {
        const u8 *e = s_store + off;
        u32 len = e[2] | (u32)e[3] << 8;
        if (e[0] != MB_ROLE_USER || (!first && (e[1] & MB_APPEND_NEW_TURN))) break;
        int w = measure_w(e[0], e + ENTRY_HDR, len);
        if (w > best) best = w;
        first = false;
        off += ENTRY_HDR + len;
    }
    return best;
}

static void replay(int mode)
{
    u32 off = 0;
    while (off + ENTRY_HDR <= s_store_len) {
        const u8 *e = s_store + off;
        u32 len = e[2] | (u32)e[3] << 8;
        bool new_user = e[0] == MB_ROLE_USER && ((e[1] & MB_APPEND_NEW_TURN) || s_tk != TK_USER);
        s_bw_hint = new_user ? user_turn_w(off) : 0;
        if (s_bw_hint == 0 && new_user) s_bw_hint = 1;
        layout(e[0], e[1], e + ENTRY_HDR, len, mode);
        s_bw_hint = 0;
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
