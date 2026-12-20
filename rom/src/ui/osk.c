// LLM Boy Advance - on-screen keyboard (spec M4, Pocket OS look: design pass 2,
// docs/design/renewal/png/d3_osk.png with the lower keys the user picked: key 12 px, pitch 13,
// panel from OSK_Y = 75). 4 layers EN QWERTY / 한글 두벌식 / かな 50音 (2 pages) / 123,
// 3 character rows + a bottom row (한/EN, space, .,?, ↵ send). Button grammar (chat.c):
// A key, B ⌫, L ⇧, R ␣, SELECT layer, START send. Drawn on the FIXED canvas (shadow only).
#include "app/app.h"
#include "text/ime.h"

#define PANEL_X   2
#define PANEL_W   236
#define PANEL_END 145            // window bottom ink row
#define TAB_Y     (OSK_Y + 3)
#define TAB_H     11
#define ROW_Y0    (OSK_Y + 16)
#define KEY_H     12
#define PITCH     13
#define ROWS      4              // 3 character rows + bottom row
#define BOTTOM    3

// Special keys inside the row strings (octal escapes): ⇧ ⌫ kana page ゛ ゜ 小.
#define K_SHIFT   1u
#define K_BS      2u
#define K_PAGE    3u
#define K_DAKU    4u
#define K_HANDA   5u
#define K_SMALL   6u

static const char *const k_rows[OSK_LAYERS][2][3] = {
    [OSK_EN] = {
        { "qwertyuiop", "asdfghjkl", "\001zxcvbnm\002" },
        { "QWERTYUIOP", "ASDFGHJKL", "\001ZXCVBNM\002" },
    },
    [OSK_KO] = {
        { "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔ", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ", "\001ㅋㅌㅊㅍㅠㅜㅡ\002" },
        { "ㅃㅉㄸㄲㅆㅛㅕㅑㅒㅖ", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ", "\001ㅋㅌㅊㅍㅠㅜㅡ\002" },
    },
    [OSK_KANA] = {   // [page]; L (shift) turns hiragana into katakana
        { "あいうえおかきくけこ\004", "さしすせそたちつてと\005", "\003なにぬねのはひふへほ\002" },
        { "まみむめもやゆよ「」\004", "らりるれろわをんー〜\005", "\003\006、。・！？…\002" },
    },
    [OSK_NUM] = {
        { "1234567890", "-/:;()@&\"'", "\001!#%*+=_~\002" },
        { "[]{}<>^|\\`", "$·…→←↑↓°★♪", "\001「」『』【】○●\002" },
    },
};
static const char *const k_tab[OSK_LAYERS] = { "EN", "\355\225\234", "\343\201\213\343\201\252", "123" };
static const char *const k_name[OSK_LAYERS] = { "QWERTY", "\353\221\220\353\262\214\354\213\235", "50\351\237\263", "123" };  // 두벌식, 50音
// bottom row: x, w (render.mjs d3Osk)
static const u8 k_bx[4] = { PANEL_X + 3, PANEL_X + 49, PANEL_X + 164, PANEL_X + 195 };
static const u8 k_bw[4] = { 45, 114, 30, 38 };
static const char k_punct[3] = { '.', ',', '?' };

static u8 s_layer, s_shift, s_row, s_col, s_page;
static u8 s_punct;          // index into k_punct of the last ".,?" press
static u32 s_punct_frame;

static const char *row_str(int row) { return k_rows[s_layer][s_layer == OSK_KANA ? s_page : (s_shift ? 1 : 0)][row]; }
static int row_keys(int row)
{
    if (row == BOTTOM) return 4;
    const u8 *p = (const u8 *)row_str(row), *e = p; while (*e) e++;
    int n = 0; while (p < e) { utf8_next(&p, e); n++; }
    return n;
}
static u32 key_cp(int row, int col)
{
    const u8 *p = (const u8 *)row_str(row), *e = p; while (*e) e++;
    u32 cp = 0;
    for (int i = 0; i <= col && p < e; i++) cp = utf8_next(&p, e);
    if (s_layer == OSK_KANA && s_shift && cp >= 0x3041 && cp <= 0x3096) cp += 0x60;   // katakana
    return cp;
}
static int row_pitch(int n) { return n <= 10 ? 23 : 230 / n; }
static void key_rect(int row, int col, int *x, int *y, int *w)
{
    *y = ROW_Y0 + row * PITCH;
    if (row == BOTTOM) { *x = k_bx[col]; *w = k_bw[col]; return; }
    int n = row_keys(row), p = row_pitch(n);
    int off = n <= 10 ? PANEL_X + 3 + ((10 - n) * p) / 2 : PANEL_X + 3 + (230 - n * p) / 2;
    *x = off + col * p; *w = p - 1;
}

static void draw_key(int row, int col, bool sel)
{
    int x, y, w;
    key_rect(row, col, &x, &y, &w);
    char lab[16];
    u8 style = sel ? PK_KEY_SEL : PK_KEY_NORMAL;
    if (row == BOTTOM) {
        // M6: in かな the ".,?" key is 変換 (、。 live on page 2); dim dot when ime_ja != full
        bool conv = col == 2 && s_layer == OSK_KANA;
        const char *t = col == 0 ? "\355\225\234/EN" : col == 1 ? "space" : conv ? S(STR_IME_CONVERT) : col == 2 ? ".,?" : S(STR_OSK_SEND);
        if (col != 1 && !sel) style = conv ? PK_KEY_ON : PK_KEY_MOD;
        pk_keycap(x, y, w, KEY_H, t, style, PK_FACE);
        if (conv && g_ime_ja) pk_rect(x + w - 4, y + 2, 2, 2, PK_DARK);
        return;
    }
    u32 cp = key_cp(row, col);
    const char *t = lab;
    switch (cp) {
    case K_SHIFT: t = s_shift == 2 ? "\342\207\252" : "\342\207\247"; if (!sel) style = s_shift ? PK_KEY_ON : PK_KEY_MOD; break;  // ⇪ ⇧
    case K_BS:    t = "\342\206\220"; if (!sel) style = PK_KEY_MOD; break;                                                        // ←
    case K_PAGE:  t = s_page ? "2/2" : "1/2"; if (!sel) style = PK_KEY_MOD; break;
    case K_DAKU:  t = "\343\202\233"; if (!sel) style = PK_KEY_MOD; break;                                                        // ゛
    case K_HANDA: t = "\343\202\234"; if (!sel) style = PK_KEY_MOD; break;                                                        // ゜
    case K_SMALL: t = "\345\260\217"; if (!sel) style = PK_KEY_MOD; break;                                                        // 小
    default: lab[utf8_put((u8 *)lab, cp)] = 0; break;
    }
    pk_keycap(x, y, w, KEY_H, t, style, PK_FACE);
}

static void draw_tabs(void)
{
    pk_rect(PANEL_X, OSK_Y + 2, PANEL_W, TAB_H + 2, PK_FACE);
    for (int i = 0; i < OSK_LAYERS; i++)
        pk_tab(PANEL_X + 3 + i * 34, TAB_Y, 32, TAB_H, k_tab[i], i == s_layer, PK_FACE);
    pk_text(PANEL_X + 142, TAB_Y + 1, S(STR_OSK_LAYER_HINT), FONT_G7, PK_DARK, 0);
    char buf[24]; u32 n = 0;
    const char *nm = k_name[s_layer];
    while (*nm && n < 12) buf[n++] = *nm++;
    if (s_shift) {
        const char *sh = s_layer == OSK_KANA ? "\343\202\253\343\203\212" : s_shift == 2 ? "\342\207\252" : "\342\207\247";  // カナ ⇪ ⇧
        buf[n++] = ' ';
        while (*sh) buf[n++] = *sh++;
    }
    buf[n] = 0;
    pk_text_r(PANEL_X + PANEL_W - 4, TAB_Y + 1, buf, FONT_G7, s_shift ? PK_ORANGE : PK_BEV);
}

void osk_draw(void)
{
    pk_rect(PANEL_X, OSK_Y, PANEL_W, PANEL_END - OSK_Y, PK_FACE);
    pk_rect(PANEL_X, OSK_Y, PANEL_W, 1, PK_INK);
    pk_rect(PANEL_X, OSK_Y + 1, PANEL_W, 1, PK_WHITE);
    draw_tabs();
    for (int r = 0; r < ROWS; r++) {
        int n = row_keys(r);
        for (int c = 0; c < n; c++) draw_key(r, c, r == s_row && c == s_col);
    }
}

static void clamp_col(void) { int n = row_keys(s_row); if (s_col >= n) s_col = (u8)(n - 1); }
void osk_open(void) { clamp_col(); osk_draw(); }
u8 osk_layer(void) { return s_layer; }
u8 osk_shift(void) { return s_shift; }
static void set_layer(u8 l) { s_layer = l; s_shift = 0; s_page = 0; clamp_col(); osk_draw(); }
void osk_set_layer(u8 l) { if (l < OSK_LAYERS && l != s_layer) { s_layer = l; s_shift = 0; s_page = 0; clamp_col(); } }
void osk_next_layer(void) { set_layer((u8)((s_layer + 1) % OSK_LAYERS)); }
void osk_toggle_shift(void) { s_shift = (u8)((s_shift + 1) % 3); clamp_col(); osk_draw(); }
void osk_shift_used(void) { if (s_shift == 1 && s_layer != OSK_KANA) { s_shift = 0; osk_draw(); } }

// Vertical move: the key in the new row whose centre is nearest the old one.
static int nearest_col(int row, int cx)
{
    int best = 0, bd = 1 << 30, n = row_keys(row);
    for (int c = 0; c < n; c++) {
        int x, y, w; key_rect(row, c, &x, &y, &w);
        int d = x + w / 2 - cx; if (d < 0) d = -d;
        if (d < bd) { bd = d; best = c; }
    }
    return best;
}

bool osk_update(OskKey *out)
{
    u16 rep = key_repeat() | key_hit();
    int orow = s_row, ocol = s_col;
    if (rep & (KEY_UP | KEY_DOWN)) {
        int x, y, w; key_rect(s_row, s_col, &x, &y, &w);
        s_row = (rep & KEY_UP) ? (u8)((s_row + ROWS - 1) % ROWS) : (u8)((s_row + 1) % ROWS);
        s_col = (u8)nearest_col(s_row, x + w / 2);
    }
    int n = row_keys(s_row);
    if (s_col >= n) s_col = (u8)(n - 1);
    if (rep & KEY_LEFT) s_col = (u8)((s_col + n - 1) % n);
    if (rep & KEY_RIGHT) s_col = (u8)((s_col + 1) % n);
    if (orow != s_row || ocol != s_col) { sound_play(SND_CURSOR); draw_key(orow, ocol, false); draw_key(s_row, s_col, true); }
    if (!(key_hit() & KEY_A)) return false;
    out->kind = OSK_K_CHAR; out->cp = 0;
    if (s_row == BOTTOM) {
        switch (s_col) {
        case 0: set_layer(s_layer == OSK_EN ? OSK_KO : OSK_EN); out->kind = OSK_K_LAYER; return true;
        case 1: out->kind = OSK_K_SPACE; return true;
        case 2:
            if (s_layer == OSK_KANA) { out->kind = OSK_K_CONVERT; return true; }
            if (s_punct < 3 && g_frame - s_punct_frame < 45) { s_punct = (u8)((s_punct + 1) % 3); out->kind = OSK_K_REPLACE; }
            else s_punct = 0;
            s_punct_frame = g_frame;
            out->cp = (u8)k_punct[s_punct];
            return true;
        default: out->kind = OSK_K_SEND; return true;
        }
    }
    s_punct = 0xFF;
    u32 cp = key_cp(s_row, s_col);
    switch (cp) {
    case K_SHIFT: osk_toggle_shift(); out->kind = OSK_K_LAYER; return true;
    case K_BS:    out->kind = OSK_K_BS; return true;
    case K_PAGE:  s_page ^= 1; clamp_col(); osk_draw(); out->kind = OSK_K_LAYER; return true;
    case K_DAKU:  out->kind = OSK_K_DAKU; return true;
    case K_HANDA: out->kind = OSK_K_HANDA; return true;
    case K_SMALL: out->kind = OSK_K_SMALL; return true;
    default: break;
    }
    out->cp = cp;
    return true;
}
