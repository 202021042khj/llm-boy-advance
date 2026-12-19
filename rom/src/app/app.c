// LLM Boy Advance - app state machine and settings.
#include "app/app.h"
#include "palettes.h"
#include "link/link.h"

AppSettings g_set;
char g_title[APP_TITLE_MAX + 1];
static u8 s_scene;

static const u8 k_speed_rate[3] = { 3, 10, GLYPHS_PER_FRAME };

void app_set_title(const u8 *utf8, u32 len)
{
    if (len > APP_TITLE_MAX) {
        len = APP_TITLE_MAX;
        while (len && (utf8[len] & 0xC0) == 0x80) len--;   // keep whole UTF-8 sequences
    }
    for (u32 i = 0; i < len; i++) g_title[i] = (char)utf8[i];
    g_title[len] = 0;
    if (s_scene == SCENE_CHAT) chat_redraw_title();
}

void app_set_theme(u8 theme, u8 gamma)
{
    if (theme >= THEME_COUNT) theme = THEME_POCKET;
    if (gamma >= GAMMA_COUNT) gamma = GAMMA_EMULATOR;
    g_set.theme = theme;
    g_set.gamma = gamma;
    gfx_palette_set(g_theme_pal[theme][gamma]);
}

void app_set_speed(u8 speed)
{
    if (speed > 2) speed = 2;
    g_set.speed = speed;
    textq_set_rate(k_speed_rate[speed]);
}

void app_set_cut(u8 cut)
{
    if (cut >= FONT_BODY_CUT_COUNT) cut = FONT_G9;
    if (cut == g_set.cut) return;
    g_set.cut = cut;
    chatlog_relayout();   // log canvas re-rendered in the shadow, committed over a few VBlanks
}

void app_set_lang(u8 lang)
{
    if (lang >= UI_LANG_COUNT) lang = UI_LANG_EN;
    g_set.lang = lang;
    // Re-enter the current scene so every string is redrawn in the new language.
    if (s_scene == SCENE_SETTINGS) return;   // settings redraws itself
    if (s_scene != SCENE_NONE) app_set_scene(s_scene);
}

u8 app_scene(void) { return s_scene; }

// Screen switches repaint up to 600 FIXED tiles (5 VBlanks at COMMIT_TILES_MAX). Instead of
// showing the half-committed canvas, darken the whole display (BLDY 16) until the dirty
// tiles are gone, at most HIDE_MAX_F frames.
#define HIDE_MAX_F 10
static u8 s_hide;
void app_hide_until_drawn(void)
{
    s_hide = HIDE_MAX_F;
    g_regs.bldcnt = BLD_BUILD(BLD_ALL | BLD_BACKDROP, 0, 3);   // brightness decrease, every layer + backdrop
    g_regs.bldy = 16;
}

static void hide_update(void)
{
    if (!s_hide) return;
    if (canvas_dirty_count() == 0 || --s_hide == 0) {
        s_hide = 0;
        g_regs.bldcnt = 0;
        g_regs.bldy = 0;
        return;
    }
    TC_SET(busy, 1);
}

// Incoming LBA-Link app packets (link/session.c → here).
void link_app_on_packet(u8 type, const u8 *p, u16 len)
{
    if (type == LBA_T_ECHO_RSP) { linktest_on_packet(type, p, len); return; }
    if (type >= LBA_T_MODEL_LIST_REQ && type <= LBA_T_MODEL_RESCAN) { models_on_packet(type, p, len); return; }
    chat_on_packet(type, p, len);
}

void app_set_scene(u8 scene)
{
    u8 prev = s_scene;
    if (scene != SCENE_TEXT_PAGE) app_hide_until_drawn();
    s_scene = scene;
    TC_SET(scene, scene);
    switch (scene) {
    case SCENE_BOOT:      boot_enter(); break;
    case SCENE_CHAT:      chat_enter(); break;
    case SCENE_SETTINGS:  settings_enter((prev == SCENE_SETTINGS || prev == SCENE_LINK_TEST) ? SCENE_NONE : prev); break;
    case SCENE_TEXT_PAGE: textpage_enter(); break;
    case SCENE_LINK_TEST: linktest_enter(); break;
    case SCENE_MODELS:    models_enter(); break;
    default: break;
    }
}

void app_init(void)
{
    g_set.cut = FONT_G9;
    g_set.lang = UI_LANG_EN;
    g_set.motion = 0;
    g_set.sound = 1;
    g_set.hints = 0;
    g_set.approvals = 0;
    app_set_theme(THEME_POCKET, GAMMA_EMULATOR);
    app_set_speed(0);
#ifdef TEST_MAILBOX
    static const char k_title[] = "qwen2.5-coder:7b";   // golden fixtures
#else
    static const char k_title[] = "no model";
#endif
    app_set_title((const u8 *)k_title, sizeof(k_title) - 1);
    chatlog_clear();
    // M4: the log is real now (HIST_REQ restores it from the bridge); no demo seed.
    TC_SET(busy, 0);
    app_set_scene(SCENE_BOOT);
}

void app_update(void)
{
    switch (s_scene) {
    case SCENE_BOOT:     boot_update(); break;
    case SCENE_CHAT:     chat_update(); break;
    case SCENE_SETTINGS: settings_update(); break;
    case SCENE_LINK_TEST: linktest_update(); break;
    case SCENE_MODELS:   models_update(); break;
    default: break;
    }
    hide_update();
}
