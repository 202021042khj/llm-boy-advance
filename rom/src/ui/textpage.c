// LLM Boy Advance - TEXT_PAGE test scene: STATUS + wrapped BODY text on FIXED.
#include "app/app.h"

void textpage_enter(void)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    textq_clear();
    oam_shadow_reset();
    ui_clear_fixed();
    ui_status("TEXT", g_title);
    canvas_hline(CANVAS_FIXED, 0, UI_RULE_Y, 240, PAL_RULE);
}

void textpage_draw(const u8 *utf8, u32 len, u8 cut, u8 fg)
{
    if (cut >= FONT_CUT_COUNT) cut = FONT_G9;
    TextStyle st = { cut, (u8)(fg & 15), 0, 0 };
    canvas_fill_rect(CANVAS_FIXED, 0, UI_BODY_Y, 240, UI_BODY_H, PAL_PAPER);
    text_draw_wrapped(CANVAS_FIXED, UI_TEXT_X, UI_BODY_Y, UI_TEXT_W, UI_BODY_H, utf8, len, &st);
}
