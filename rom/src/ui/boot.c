// LLM Boy Advance - boot / title screen (spec 4.1), static bridge status.
#include "app/app.h"

#define ROM_VERSION "v0.1.0"

typedef struct BootRow { StrId label; u8 ok; const char *value; } BootRow;
static const BootRow k_rows[5] = {
    { STR_BOOT_ROW_LINK,      1, "desktop bridge 0.1.0" },
    { STR_BOOT_ROW_BRIDGE,    1, "proto 1 ok" },
    { STR_BOOT_ROW_LOCAL,     1, "3 runtimes \302\267 11 models" },
    { STR_BOOT_ROW_CLOUD,     0, "no keys" },
    { STR_BOOT_ROW_WORKSPACE, 1, "~/proj \302\267 reads auto" },
};

static void draw_box(int x, int y, int w, int h, u8 role)
{
    canvas_hline(CANVAS_FIXED, x, y, w, role);
    canvas_hline(CANVAS_FIXED, x, y + h - 1, w, role);
    canvas_fill_rect(CANVAS_FIXED, x, y, 1, h, role);
    canvas_fill_rect(CANVAS_FIXED, x + w - 1, y, 1, h, role);
}

void boot_enter(void)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    textq_clear();
    oam_shadow_reset();
    ui_clear_fixed();

    // Wordmark: Galmuri9 at 2x, ink-hi, amber 2x2 dot.
    static const TextStyle wm = { FONT_G9, PAL_INK_HI, 0, 0 };
    int w = text_draw_scaled2(CANVAS_FIXED, 12, 18, "LLM Boy Advance", &wm);
    canvas_fill_rect(CANVAS_FIXED, 12 + w + 1, 18 + 2 * (FONT_G9_BASELINE) - 2, 2, 2, PAL_ACCENT);

    static const TextStyle tag = { FONT_G9, PAL_INK_DIM, 0, 0 };
    text_draw(CANVAS_FIXED, 12, 52, S(STR_BOOT_TAGLINE), &tag, 216);

    // Link diagram (12,66,216,16): chip -> cable -> host.
    draw_box(12, 68, 22, 12, PAL_INK_DIM);
    canvas_fill_rect(CANVAS_FIXED, 15, 71, 16, 6, PAL_PAPER3);
    for (int i = 0; i < 4; i++) canvas_fill_rect(CANVAS_FIXED, 15 + i * 5, 80, 1, 2, PAL_INK_DIM);
    for (int x = 38; x < 202; x += 4) canvas_fill_rect(CANVAS_FIXED, x, 74, 2, 1, PAL_ACCENT_DIM);
    for (int i = 0; i < 4; i++) canvas_fill_rect(CANVAS_FIXED, 60 + i * 36, 73, 3, 3, PAL_ACCENT);
    draw_box(206, 68, 22, 12, PAL_INK_DIM);
    canvas_hline(CANVAS_FIXED, 209, 77, 16, PAL_INK_DIM);

    // Checklist (12,84,216,60).
    static const TextStyle lab = { FONT_G9, PAL_INK, 0, 0 };
    static const TextStyle ok = { FONT_G9, PAL_ACCENT, 0, 0 };
    static const TextStyle off = { FONT_G9, PAL_INK_DIM, 0, 0 };
    for (int i = 0; i < 5; i++) {
        int y = 84 + i * 12;
        text_draw(CANVAS_FIXED, 12, y, S(k_rows[i].label), &lab, 60);
        text_draw(CANVAS_FIXED, 74, y, k_rows[i].ok ? "\342\227\217" : "\342\227\213",
                  k_rows[i].ok ? &ok : &off, 0);
        text_draw(CANVAS_FIXED, 86, y, k_rows[i].value, &off, 142);
    }

    static const TextStyle hint = { FONT_G7, PAL_INK_DIM, 0, 0 };
    text_draw(CANVAS_FIXED, 2, UI_HINT_Y + 2, S(STR_HINT_BOOT), &hint, 190);
    text_draw_right(CANVAS_FIXED, 238, UI_HINT_Y + 2, ROM_VERSION, &hint);
}

void boot_update(void)
{
    u16 hit = key_hit();
    if (hit & (KEY_START | KEY_A)) app_set_scene(SCENE_CHAT);
    else if (hit & KEY_SELECT) app_set_scene(SCENE_SETTINGS);
}
