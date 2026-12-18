// LLM Boy Advance - shared chrome on the FIXED canvas (spec 4.0).
#include "app/app.h"

void ui_clear_fixed(void)
{
    canvas_clear(CANVAS_FIXED, PAL_PAPER);
}

void ui_status(const char *tab, const char *title)
{
    static const TextStyle tab_st = { FONT_G7, PAL_INK_HI, 0, 0 };
    static const TextStyle title_st = { FONT_G7, PAL_INK, 0, 0 };
    static const TextStyle dot_st = { FONT_G7, PAL_ACCENT, 0, 0 };
    canvas_fill_rect(CANVAS_FIXED, 0, UI_STATUS_Y, 240, UI_STATUS_H - 1, PAL_PAPER2);
    canvas_hline(CANVAS_FIXED, 0, UI_STATUS_Y + UI_STATUS_H - 1, 240, PAL_RULE);
    int w = text_draw(CANVAS_FIXED, 2, 0, tab, &tab_st, 60);
    canvas_hline(CANVAS_FIXED, 2, 10, w, PAL_ACCENT);            // active tab underline
    if (title && title[0])
        text_draw(CANVAS_FIXED, 64, 0, title, &title_st, 100);
    text_draw(CANVAS_FIXED, 228, 0, "\342\227\217", &dot_st, 0);  // U+25CF link dot
}

void ui_rule_and_hint(StrId hint)
{
    static const TextStyle hint_st = { FONT_G7, PAL_INK_DIM, 0, 0 };
    canvas_hline(CANVAS_FIXED, 0, UI_RULE_Y, 240, PAL_RULE);
    canvas_fill_rect(CANVAS_FIXED, 0, UI_HINT_Y, 240, UI_HINT_H, PAL_PAPER);
    text_draw(CANVAS_FIXED, 2, UI_HINT_Y + 2, S(hint), &hint_st, 236);
}
