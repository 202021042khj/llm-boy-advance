// LLM Boy Advance - Settings-lite (spec 4.13): text size, language, theme, ...
#include "app/app.h"

enum { IT_SIZE, IT_LANG, IT_THEME, IT_GAMMA, IT_SPEED, IT_MOTION, IT_SOUND, IT_HINTS, IT_APPROVALS, IT_LINK_TEST, IT_COUNT };

typedef struct Item { StrId label; StrId val0; u8 count; StrId desc; } Item;
static const Item k_items[IT_COUNT] = {
    { STR_SETTINGS_TEXT_SIZE,    STR_VAL_SIZE_COMPACT,        3, STR_SETTINGS_DESC_TEXT_SIZE },
    { STR_SETTINGS_LANGUAGE,     STR_LANG_KO,                 3, STR_SETTINGS_DESC_LANGUAGE },
    { STR_SETTINGS_THEME,        STR_VAL_THEME_GRAPHITE,      THEME_COUNT, STR_SETTINGS_DESC_THEME },
    { STR_SETTINGS_LCD_GAMMA,    STR_VAL_GAMMA_EMULATOR,      2, STR_SETTINGS_DESC_LCD_GAMMA },
    { STR_SETTINGS_TYPING_SPEED, STR_VAL_SPEED_NATURAL,       3, STR_SETTINGS_DESC_TYPING_SPEED },
    { STR_SETTINGS_MOTION,       STR_VAL_MOTION_FULL,         2, STR_SETTINGS_DESC_MOTION },
    { STR_SETTINGS_SOUND,        STR_VAL_SOUND_OFF,           3, STR_SETTINGS_DESC_SOUND },
    { STR_SETTINGS_HINTS,        STR_VAL_ON,                  2, STR_SETTINGS_DESC_HINTS },
    { STR_SETTINGS_APPROVALS,    STR_VAL_APPROVALS_READS_AUTO,2, STR_COUNT },
    { STR_SETTINGS_LINK_TEST,    STR_VAL_LINK_OPEN,           1, STR_SETTINGS_DESC_LINK_TEST },
};

#define ROW_Y(i)   (UI_BODY_Y + (i) * 12)
#define VAL_RIGHT  218

static u8 s_focus;
static u8 s_return;

static u8 *item_value(u32 i)
{
    switch (i) {
    case IT_SIZE:   return &g_set.cut;
    case IT_LANG:   return &g_set.lang;
    case IT_THEME:  return &g_set.theme;
    case IT_GAMMA:  return &g_set.gamma;
    case IT_SPEED:  return &g_set.speed;
    case IT_MOTION: return &g_set.motion;
    case IT_SOUND:  return &g_set.sound;
    case IT_HINTS:  return &g_set.hints;
    case IT_LINK_TEST: { static u8 zero; zero = 0; return &zero; }
    default:        return &g_set.approvals;
    }
}

static void draw_row(u32 i)
{
    int y = ROW_Y(i);
    bool focus = (i == s_focus);
    canvas_fill_rect(CANVAS_FIXED, 0, y, 240, 12, PAL_PAPER);
    if (focus) { pk_rect(3, y, 234, 12, PK_SKY); pk_frame(3, y, 234, 12, PK_TITLE); }
    static const TextStyle lab = { FONT_G9, PAL_INK, 0, 0 };
    static const TextStyle val = { FONT_G9, PAL_INK_HI, 0, 0 };
    static const TextStyle arr = { FONT_G9, PAL_ACCENT, 0, 0 };
    static const TextStyle arr_dim = { FONT_G9, PAL_INK_DIM, 0, 0 };
    const Item *it = &k_items[i];
    u8 v = *item_value(i);
    text_draw(CANVAS_FIXED, UI_TEXT_X, y, S(it->label), &lab, 100);
    const char *vs = S((StrId)(it->val0 + v));
    int w = text_width(vs, FONT_G9);
    text_draw(CANVAS_FIXED, VAL_RIGHT - w, y, vs, focus ? &val : &lab, 0);
    if (focus && it->count > 1) {
        text_draw(CANVAS_FIXED, VAL_RIGHT - w - 8, y, "\342\227\202", v > 0 ? &arr : &arr_dim, 0);            // U+25C2
        text_draw(CANVAS_FIXED, VAL_RIGHT + 2, y, "\342\226\270", v + 1 < it->count ? &arr : &arr_dim, 0);  // U+25B8
    }
}

static void draw_desc(void)
{
    static const TextStyle d = { FONT_G9, PAL_INK_DIM, 0, 0 };
    ui_input_field();
    StrId id = k_items[s_focus].desc;
    if (id != STR_COUNT) text_draw(CANVAS_FIXED, UI_TEXT_X, UI_INPUT_Y, S(id), &d, UI_TEXT_W);
}

static void draw_all(void)
{
    ui_clear_fixed();
    ui_status(S(STR_SETTINGS_TITLE), 0);
    pk_rect(0, ROW_Y(IT_COUNT), 240, UI_RULE_Y - ROW_Y(IT_COUNT), PK_WHITE);
    for (u32 i = 0; i < IT_COUNT; i++) draw_row(i);
    ui_rule_and_hint(STR_HINT_SETTINGS);
    draw_desc();
}

void settings_enter(u8 return_scene)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    oam_shadow_reset();
    s_focus = 0;
    if (return_scene == SCENE_BOOT || return_scene == SCENE_CHAT) s_return = return_scene;
    else if (s_return == SCENE_NONE) s_return = SCENE_BOOT;
    draw_all();
}

static void change(u32 i, int d)
{
    u8 *pv = item_value(i);
    int v = *pv + d;
    if (v < 0 || v >= k_items[i].count) return;
    switch (i) {
    case IT_SIZE:  app_set_cut((u8)v); break;
    case IT_LANG:  app_set_lang((u8)v); draw_all(); return;
    case IT_THEME: app_set_theme((u8)v, g_set.gamma); break;
    case IT_GAMMA: app_set_theme(g_set.theme, (u8)v); break;
    case IT_SPEED: app_set_speed((u8)v); break;
    default:       *pv = (u8)v; break;
    }
    draw_row(i);
}

void settings_update(void)
{
    u16 rep = key_repeat() | key_hit();
    if (rep & (KEY_UP | KEY_DOWN)) {
        u32 old = s_focus;
        s_focus = (rep & KEY_UP) ? (u8)((s_focus + IT_COUNT - 1) % IT_COUNT) : (u8)((s_focus + 1) % IT_COUNT);
        draw_row(old);
        draw_row(s_focus);
        draw_desc();
    }
    if (s_focus == IT_LINK_TEST && (key_hit() & (KEY_A | KEY_RIGHT))) { app_set_scene(SCENE_LINK_TEST); return; }
    if (rep & KEY_LEFT) change(s_focus, -1);
    else if (rep & KEY_RIGHT) change(s_focus, +1);
    if (key_hit() & KEY_B) app_set_scene(s_return);
}
