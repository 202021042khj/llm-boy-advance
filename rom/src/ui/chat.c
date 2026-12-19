// LLM Boy Advance - chat screen (spec 4.3): STATUS + LOG ring (BG0 in WIN0) + INPUT + HINT.
#include "app/app.h"

void chat_enter(void)
{
    oam_shadow_reset();
    ui_clear_fixed();
    ui_status(S(STR_STATUS_CHAT), g_title);
    ui_rule_and_hint(STR_HINT_CHAT);
    ui_input_field();
    static const TextStyle gut = { FONT_G9, PAL_ACCENT, 0, 0 };
    static const TextStyle ph = { FONT_G9, PAL_INK_DIM, 0, 0 };
    text_draw(CANVAS_FIXED, 2, UI_INPUT_Y, "\342\200\272", &gut, 0);          // '›'
    text_draw(CANVAS_FIXED, UI_TEXT_X, UI_INPUT_Y, S(STR_CHAT_PLACEHOLDER), &ph, UI_TEXT_W);
    g_regs.dispcnt |= DCNT_BG0 | DCNT_WIN0;
    chatlog_apply_scroll();
}

void chat_update(void)
{
    u16 rep = key_repeat() | key_hit();
    int line = font_cut(g_set.cut)->line_px;
    if (rep & KEY_UP) chatlog_scroll(line);
    if (rep & KEY_DOWN) chatlog_scroll(-line);
    u16 hit = key_hit();
    if (hit & KEY_SELECT) app_set_scene(SCENE_SETTINGS);
    else if (hit & KEY_B) app_set_scene(SCENE_BOOT);
}
