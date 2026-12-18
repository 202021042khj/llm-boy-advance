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

// ui/chatlog.c
void chatlog_clear(void);
int  chatlog_append(u8 role, u8 flags, const u8 *utf8, u32 len);   // MbStatus
void chatlog_relayout(void);
void chatlog_seed_demo(void);
void chatlog_scroll(int dy_px);       // + = older
void chatlog_apply_scroll(void);      // writes g_regs BG0 offsets

// ui/scenes
void boot_enter(void);
void boot_update(void);
void chat_enter(void);
void chat_update(void);
void settings_enter(u8 return_scene);
void settings_update(void);
void textpage_enter(void);
void textpage_draw(const u8 *utf8, u32 len, u8 cut, u8 fg);

#endif // LBA_APP_APP_H
