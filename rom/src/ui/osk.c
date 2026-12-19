// LLM Boy Advance - on-screen keyboard (spec M4): 4 layers EN QWERTY / 한글 두벌식 /
// かな 50音 / 123, 5 rows. Button grammar (handled by chat.c): A input, B ⌫, L ⇧,
// R ␣, SELECT layer, START send. Drawn on the FIXED canvas (shadow only) at OSK_Y.
#include "app/app.h"

#define TAB_H   11
#define ROW_H   12
#define ROWS    5

// One string per row; keys separated by nothing (UTF-8 code points). KANA row strings use
// '1' '2' '3' for the ゛ ゜ 小 modifier keys.
static const char *const k_rows[OSK_LAYERS][2][ROWS] = {
    [OSK_EN] = {
        { "1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm,.?", "-/:;()@\"!&" },
        { "1234567890", "QWERTYUIOP", "ASDFGHJKL'", "ZXCVBNM,.?", "_\\#$%^*+=~" },
    },
    [OSK_KO] = {
        { "1234567890", "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔ", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ'", "ㅋㅌㅊㅍㅠㅜㅡ,.?", "-/:;()~\"!…" },
        { "1234567890", "ㅃㅉㄸㄲㅆㅛㅕㅑㅒㅖ", "ㅁㄴㅇㄹㅎㅗㅓㅏㅣ'", "ㅋㅌㅊㅍㅠㅜㅡ,.?", "-/:;()~\"!…" },
    },
    [OSK_KANA] = {
        { "あかさたなはまやらわ1", "いきしちにひみ「りを2", "うくすつぬふむゆるん3", "えけせてねへめ」れー、", "おこそとのほもよろ〜。" },
        { "アカサタナハマヤラワ1", "イキシチニヒミ「リヲ2", "ウクスツヌフムユルン3", "エケセテネヘメ」レー、", "オコソトノホモヨロ〜。" },
    },
    [OSK_NUM] = {
        { "1234567890", "+-*/=%<>[]", "!?@#$&_~^|", ".,:;'\"`\\{}", "()·…→←↑↓°" },
        { "１２３４５６７８９０", "±×÷≠≤≥∞√π∴", "「」『』【】《》〈〉", "★☆○●◎□■△▲♪", "→←↑↓⇒⇔∀∃∈∩" },
    },
};
static const char *const k_tab[OSK_LAYERS] = { "EN", "\355\225\234", "\343\201\213\343\201\252", "123" };

static u8 s_layer, s_shift, s_row, s_col;
static u8 s_drawn;     // full redraw needed when 0

static int row_keys(const char *r) { int n = 0; const u8 *p = (const u8 *)r, *e = p; while (*e) e++; while (p < e) { utf8_next(&p, e); n++; } return n; }
static u32 key_cp(u8 layer, u8 shift, int row, int col)
{
    const char *r = k_rows[layer][shift ? 1 : 0][row];
    const u8 *p = (const u8 *)r, *e = p; while (*e) e++;
    u32 cp = 0;
    for (int i = 0; i <= col && p < e; i++) cp = utf8_next(&p, e);
    return cp;
}
static int cols(void) { return row_keys(k_rows[s_layer][0][s_row]); }
static int key_w(void) { return s_layer == OSK_KANA ? 21 : 24; }
static int key_x0(void) { return s_layer == OSK_KANA ? 4 : 0; }

static void draw_key(int row, int col, bool sel)
{
    int w = key_w(), x = key_x0() + col * w, y = OSK_Y + TAB_H + row * ROW_H;
    u32 cp = key_cp(s_layer, s_shift, row, col);
    pk_rect(x, y, w, ROW_H, PK_FACE);
    if (sel) { pk_rect(x + 1, y + 1, w - 2, ROW_H - 2, PK_TITLE); pk_frame(x, y, w, ROW_H, PK_INK); }
    else pk_bevel(x + 1, y + 1, w - 2, ROW_H - 2, true);
    u8 fg = sel ? PK_WHITE : PK_INK;
    TextStyle st = { FONT_G7, fg, 0, 0 };
    const char *lab = 0;
    if (s_layer == OSK_KANA && cp == '1') lab = "\343\202\233";        // ゛
    else if (s_layer == OSK_KANA && cp == '2') lab = "\343\202\234";   // ゜
    else if (s_layer == OSK_KANA && cp == '3') lab = "\345\260\217";   // 小
    if (lab) {
        st.fg = sel ? PK_WHITE : PK_ORANGE;
        text_draw(CANVAS_FIXED, x + (w - text_width(lab, FONT_G7)) / 2, y + 2, lab, &st, w);
    } else {
        int cw = text_cp_width(cp, FONT_G7);
        text_draw_cp(CANVAS_FIXED, x + (w - cw) / 2, y + 2, cp, &st);
    }
}

static void draw_tabs(void)
{
    int y = OSK_Y;
    pk_rect(0, y, 240, TAB_H, PK_DESK);
    int x = 2;
    for (int i = 0; i < OSK_LAYERS; i++) {
        int w = text_width(k_tab[i], FONT_G7) + 8;
        bool cur = i == s_layer;
        if (cur) pk_bevel(x, y + 1, w, TAB_H - 1, true);
        TextStyle st = { FONT_G7, cur ? PK_INK : PK_SKY, 0, 0 };
        text_draw(CANVAS_FIXED, x + 4, y + 1, k_tab[i], &st, 0);
        x += w + 2;
    }
    // shift state + grammar legend
    static const char *const k_shift[3] = { "", "\342\207\247", "\342\207\252" };   // ⇧ ⇪
    TextStyle sh = { FONT_G7, PK_AMBER, 0, 0 };
    if (s_shift) text_draw(CANVAS_FIXED, x + 2, y + 1, s_layer == OSK_KANA ? "\343\202\253\343\202\277" : k_shift[s_shift], &sh, 0);
    TextStyle lg = { FONT_G7, PK_SKY, 0, 0 };
    text_draw_right(CANVAS_FIXED, 238, y + 1, "B:del L:shift R:spc", &lg);
}

void osk_draw(void)
{
    pk_rect(0, OSK_Y, 240, 160 - OSK_Y, PK_FACE);
    draw_tabs();
    for (int r = 0; r < ROWS; r++) {
        int n = row_keys(k_rows[s_layer][0][r]);
        for (int c = 0; c < n; c++) draw_key(r, c, r == s_row && c == s_col);
    }
    s_drawn = 1;
}

void osk_open(void) { if (s_col >= 11) s_col = 0; osk_draw(); }
u8 osk_layer(void) { return s_layer; }
u8 osk_shift(void) { return s_shift; }
void osk_next_layer(void) { s_layer = (u8)((s_layer + 1) % OSK_LAYERS); s_shift = 0; if (s_col >= cols()) s_col = (u8)(cols() - 1); osk_draw(); }
void osk_toggle_shift(void) { s_shift = (u8)((s_shift + 1) % 3); osk_draw(); }
void osk_shift_used(void) { if (s_shift == 1 && s_layer != OSK_KANA) { s_shift = 0; osk_draw(); } }

bool osk_update(OskKey *out)
{
    u16 rep = key_repeat() | key_hit();
    int orow = s_row, ocol = s_col;
    if (rep & KEY_UP) s_row = (u8)((s_row + ROWS - 1) % ROWS);
    if (rep & KEY_DOWN) s_row = (u8)((s_row + 1) % ROWS);
    int n = cols();
    if (s_col >= n) s_col = (u8)(n - 1);
    if (rep & KEY_LEFT) s_col = (u8)((s_col + n - 1) % n);
    if (rep & KEY_RIGHT) s_col = (u8)((s_col + 1) % n);
    if (orow != s_row || ocol != s_col) { draw_key(orow, ocol, false); draw_key(s_row, s_col, true); }
    if (!(key_hit() & KEY_A)) return false;
    u32 cp = key_cp(s_layer, s_shift, s_row, s_col);
    out->kind = 0;
    if (s_layer == OSK_KANA && cp >= '1' && cp <= '3') { out->kind = (u8)(cp - '0'); cp = 0; }
    out->cp = cp;
    return true;
}
