// LLM Boy Advance - shared chrome on the FIXED canvas (spec 4.0, Pocket OS look 4.0a).
#include "app/app.h"

void ui_clear_fixed(void)
{
    canvas_clear(CANVAS_FIXED, PAL_PAPER);
}

// STATUS (0,0,240,12): maximised-window title band. Tab bold white, title, link icon.
void ui_status(const char *tab, const char *title)
{
    static const TextStyle title_st = { FONT_G7, PK_WHITE, 0, 0 };
    pk_titlebar(0, UI_STATUS_Y, 240, 0, PK_ICON_SPARK, false);
    pk_rect(0, UI_STATUS_Y + UI_STATUS_H - 1, 240, 1, PK_INK);
    int w = pk_text_bold(12, 1, tab, FONT_G7, PK_WHITE);
    if (title && title[0]) {
        text_draw(CANVAS_FIXED, 12 + w + 2, 1, "\302\267", &title_st, 0);   // U+00B7
        text_draw(CANVAS_FIXED, 12 + w + 8, 1, title, &title_st, 200 - w);
    }
    pk_icon(PK_ICON_LINK, 229, 2, PK_GREEN, PK_GREEN);
}

// RULE (bevel shadow) + taskbar-style HINT.
void ui_rule_and_hint(StrId hint)
{
    pk_rect(0, UI_RULE_Y, 240, 1, PK_BEV);
    pk_taskbar(S(hint), 0);
}

// INPUT row as a sunken field on the window face.
void ui_input_field(void)
{
    pk_rect(0, UI_INPUT_Y, 240, UI_INPUT_H, PK_FACE);
    pk_bevel(UI_TEXT_X - 2, UI_INPUT_Y, 240 - UI_TEXT_X, UI_INPUT_H, false);
    pk_rect(UI_TEXT_X - 1, UI_INPUT_Y + 1, 240 - UI_TEXT_X - 2, UI_INPUT_H - 2, PK_WHITE);
}
