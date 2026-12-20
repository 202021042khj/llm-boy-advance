// LLM Boy Advance - app state machine and settings.
#include "core/sound.h"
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

// ---------------------------------------------------------------- SRAM settings (M6)
// SRAM 0x1000: "LBAS" ver len [AppSettings bytes] crc8. The offline queue owns 0x000-0x7FF
// (link/session.c). 8-bit accesses only (cart bus).
#define SET_SRAM_OFF 0x1000u
#define SET_VER      1u
#ifdef LBA_HOST_SIM
#define SET_SRAM ((volatile u8 *)0)
#else
#define SET_SRAM ((volatile u8 *)0x0E000000)
#endif
static u8 crc8(const u8 *p, u32 n) { u8 c = 0xA5; for (u32 i = 0; i < n; i++) { c ^= p[i]; for (int k = 0; k < 8; k++) c = (u8)((c & 0x80) ? (c << 1) ^ 0x07 : c << 1); } return c; }
void app_settings_save(void)
{
    u8 b[8 + sizeof(AppSettings)];
    const u8 *src = (const u8 *)&g_set;
    b[0] = 'L'; b[1] = 'B'; b[2] = 'A'; b[3] = 'S'; b[4] = SET_VER; b[5] = sizeof(AppSettings);
    for (u32 i = 0; i < sizeof(AppSettings); i++) b[6 + i] = src[i];
    b[6 + sizeof(AppSettings)] = crc8(b + 6, sizeof(AppSettings));
    volatile u8 *s = SET_SRAM + SET_SRAM_OFF;
    for (u32 i = 0; i < 7 + sizeof(AppSettings); i++) s[i] = b[i];
}
// Older records (shorter AppSettings, same SET_VER) load their prefix; newer fields keep
// their defaults (M7+: bgm was appended, an M6 record still restores everything else).
// M7+ sound levels: records without snd_rev used Off/Quiet/All (Quiet was the default). They
// map to Off/Normal/All, so the UI sounds play after the update too (Quiet stays selectable).
#define SET_LEN_MIN 12u
__attribute__((unused)) static bool settings_load(void)
{
    volatile u8 *s = SET_SRAM + SET_SRAM_OFF;
    u8 b[8 + sizeof(AppSettings)];
    for (u32 i = 0; i < 6; i++) b[i] = s[i];
    u32 n = b[5];
    if (b[0] != 'L' || b[1] != 'B' || b[2] != 'A' || b[3] != 'S' || b[4] != SET_VER || n < SET_LEN_MIN || n > sizeof(AppSettings)) return false;
    for (u32 i = 6; i < 7 + n; i++) b[i] = s[i];
    if (crc8(b + 6, n) != b[6 + n]) return false;
    AppSettings t = g_set; u8 *d = (u8 *)&t;
    for (u32 i = 0; i < n; i++) d[i] = b[6 + i];
    if (t.lang >= UI_LANG_COUNT || t.cut >= FONT_BODY_CUT_COUNT || t.theme >= THEME_COUNT || t.kb_start > 2) return false;
    g_set.lang = t.lang; g_set.lang_set = t.lang_set; g_set.cut = t.cut; g_set.kb_start = t.kb_start;
    g_set.motion = t.motion; g_set.sound = t.sound; g_set.hints = t.hints; g_set.speed = t.speed;
    g_set.bgm = t.bgm ? 1 : 0;
    if (n <= offsetof(AppSettings, snd_rev) || t.snd_rev != 1) g_set.sound = t.sound >= 1 ? (u8)(t.sound + 1) : 0;
    if (g_set.sound >= SND_LV_COUNT) g_set.sound = SND_LV_NORMAL;
    g_set.snd_rev = 1;
    app_set_theme(t.theme, t.gamma);
    return true;
}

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
    if (type == LBA_T_CAPS_ACK) {
        sound_play(SND_LINK);   // M7: link restored / session up (Quiet+)
        // M6: + ime_ja, ui_lang_hint. First boot shows en until the hint arrives (spec §5.11).
        if (len >= 3) g_ime_ja = p[2];
        if (len >= 4 && !g_set.lang_set && p[3] < UI_LANG_COUNT) { g_set.lang_set = 1; app_set_lang(p[3]); app_settings_save(); }
        return;
    }
    if (type >= LBA_T_MODEL_LIST_REQ && type <= LBA_T_MODEL_RESCAN) { models_on_packet(type, p, len); return; }
    chat_on_packet(type, p, len);
}

void app_set_scene(u8 scene)
{
    u8 prev = s_scene;
    if (scene != SCENE_TEXT_PAGE) app_hide_until_drawn();
    if (scene != prev && prev != SCENE_NONE && scene != SCENE_TEXT_PAGE) sound_play(SND_TRANSITION);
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
    g_set.sound = SND_LV_NORMAL;
    g_set.snd_rev = 1;
    g_set.bgm = 0;
    g_set.hints = 0;
    g_set.approvals = 0;
    app_set_theme(THEME_POCKET, GAMMA_EMULATOR);
    app_set_speed(0);
#ifndef TEST_MAILBOX
    if (settings_load()) app_set_speed(g_set.speed);   // goldens always start from the defaults
#endif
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
