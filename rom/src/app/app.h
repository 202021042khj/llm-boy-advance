// LLM Boy Advance - app state, scenes and screen modules (M1).
#ifndef LBA_APP_APP_H
#define LBA_APP_APP_H

#include <tonc_types.h>
#include "core/core.h"
#include "core/test_mailbox.h"
#include "gfx/gfx.h"
#include "text/font.h"
#include "strings.h"

typedef struct AppSettings {
    u8 cut;         // body FontCutId (text size)
    u8 lang;        // UiLang
    u8 theme;       // ThemeId
    u8 gamma;       // GammaId
    u8 speed;       // 0 natural, 1 fast, 2 instant
    u8 motion;      // 0 full, 1 reduced
    u8 sound;       // 0 off, 1 quiet, 2 all
    u8 hints;       // 0 on, 1 off
    u8 approvals;   // 0 reads auto, 1 ask all
    u8 pad[3];
} AppSettings;

extern AppSettings g_set;

#define APP_TITLE_MAX 48
extern char g_title[APP_TITLE_MAX + 1];

// app.c
void app_init(void);
void app_update(void);
void app_set_scene(u8 scene);          // MbScene
u8   app_scene(void);
void app_set_theme(u8 theme, u8 gamma);
void app_set_cut(u8 cut);
void app_set_lang(u8 lang);
void app_set_speed(u8 speed);
void app_set_title(const u8 *utf8, u32 len);
static inline const char *S(StrId id) { return str_get((UiLang)g_set.lang, id); }

// ui/chrome.c - shared STATUS / RULE / HINT drawing on the FIXED canvas
void ui_status(const char *tab, const char *title);
void ui_rule_and_hint(StrId hint);
void ui_clear_fixed(void);
void ui_input_field(void);

// ui/pocket.c - "Pocket OS" chrome (design renewal 2026-12). Role aliases: the Pocket theme
// fills these roles with the window/desk colours; other themes reuse the same roles.
#define PK_WHITE    PAL_PAPER       // window interior, bevel highlight (nibble 0 = backdrop)
#define PK_FACE     PAL_PAPER2      // raised face, taskbar, cards
#define PK_SKY      PAL_PAPER3      // selection, user bubble
#define PK_BEV      PAL_RULE        // bevel shadow
#define PK_DARK     PAL_INK_DIM     // key caps, secondary text
#define PK_INK      PAL_INK         // outlines, text
#define PK_TITLE    PAL_INK_HI      // title band (blue in Pocket)
#define PK_TITLE_HI PAL_PAPER3
#define PK_TITLE_LO PAL_CODE_DIM
#define PK_AMBER    PAL_ACCENT
#define PK_ORANGE   PAL_ACCENT_DIM
#define PK_GREEN    PAL_ADD
#define PK_RED      PAL_DEL
#define PK_DESK     PAL_CODE_DIM    // desktop navy
#define PK_DEEP     PAL_RESERVED    // desk dither, drop shadow
enum { PK_ICON_SPARK, PK_ICON_GEAR, PK_ICON_CROSS, PK_ICON_LINK, PK_ICON_USER, PK_ICON_COUNT };
#define PK_ICON_NONE PK_ICON_COUNT
typedef struct PkRect { s16 x, y, w, h; } PkRect;
void pk_rect(int x, int y, int w, int h, u8 role);
void pk_frame(int x, int y, int w, int h, u8 role);
void pk_desk(int x, int y, int w, int h);
void pk_bevel(int x, int y, int w, int h, bool up);
void pk_icon(u8 icon, int x, int y, u8 c1, u8 c2);
void pk_icon_cv(CanvasId cv, u8 icon, int x, int y, u8 c1, u8 c2);
int  pk_text_bold(int x, int y, const char *s, u8 cut, u8 role);
void pk_titlebar(int x, int y, int w, const char *title, u8 icon, bool close);
PkRect pk_window(int x, int y, int w, int h, const char *title, u8 icon);
void pk_button(int x, int y, int w, const char *label, const char *key, bool primary);
void pk_taskbar(const char *hint, const char *tray);
int  pk_logo_text(int x, int y, const char *utf8, u8 cut, int sc, int base, int ital, int track, u8 role);

// ui/chatlog.c
void chatlog_clear(void);
int  chatlog_append(u8 role, u8 flags, const u8 *utf8, u32 len);   // MbStatus
void chatlog_relayout(void);
void chatlog_seed_demo(void);
void chatlog_scroll(int dy_px);       // + = older
void chatlog_apply_scroll(void);      // writes g_regs BG0 offsets
void chatlog_set_view(int y, int h);   // visible body band (WIN0 + scroll); M4 OSK shrinks it
bool chatlog_empty(void);

// M4 scenes and network glue
void models_enter(void);
void models_update(void);
void models_on_packet(u8 type, const u8 *p, u16 len);
void chat_on_packet(u8 type, const u8 *p, u16 len);
void chat_net_update(void);      // every frame, all scenes: drains pending log text, B-hold STOP
void chat_publish(void);         // result struct for LBA_STATUS (every frame)
void linktest_on_packet(u8 type, const u8 *p, u16 len);
void app_send_focus(u8 focus, u8 screen);

// ui/osk.c - on-screen keyboard (4 layers), draws on the FIXED canvas at OSK_Y..159
#define OSK_Y        89
enum { OSK_EN = 0, OSK_KO = 1, OSK_KANA = 2, OSK_NUM = 3, OSK_LAYERS = 4 };
typedef struct OskKey { u32 cp; u8 kind; } OskKey;   // kind: 0 char, 1 dakuten, 2 handakuten, 3 small
void osk_open(void);
void osk_draw(void);
bool osk_update(OskKey *out);    // D-pad + A; returns true when a key was pressed
u8   osk_layer(void);
u8   osk_shift(void);            // 0 off, 1 one-shot, 2 caps/katakana lock
void osk_next_layer(void);
void osk_toggle_shift(void);
void osk_shift_used(void);       // one-shot shift consumed

// ui/scenes
void boot_enter(void);
void boot_update(void);
void chat_enter(void);
void chat_update(void);
void settings_enter(u8 return_scene);
void settings_update(void);
void textpage_enter(void);
void linktest_enter(void);
void linktest_update(void);
void linktest_publish(void);   // result struct for LBA_STATUS (every frame)
void textpage_draw(const u8 *utf8, u32 len, u8 cut, u8 fg);

#endif // LBA_APP_APP_H
