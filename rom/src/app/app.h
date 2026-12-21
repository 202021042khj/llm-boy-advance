// LLM Boy Advance - app state, scenes and screen modules (M1).
#ifndef LBA_APP_APP_H
#define LBA_APP_APP_H

#include <tonc_types.h>
#include "core/core.h"
#include "core/test_mailbox.h"
#include "gfx/gfx.h"
#include "text/font.h"
#include "strings.h"
#include "core/sound.h"

typedef struct AppSettings {
    u8 cut;         // body FontCutId (text size)
    u8 lang;        // UiLang
    u8 theme;       // ThemeId
    u8 gamma;       // GammaId
    u8 speed;       // 0 natural, 1 fast, 2 instant
    u8 motion;      // 0 full, 1 reduced
    u8 sound;       // SND_LV_*: 0 off, 1 quiet, 2 normal (default, UI sounds), 3 all (+ text tick)
    u8 hints;       // 0 on, 1 off
    u8 approvals;   // 0 reads auto, 1 ask all
    u8 agent_mode;  // M5: 0 Chat, 1 Agent, 2 Agent-Edit, 3 Plan (SETTINGS_SET key 1)
    u8 kb_start;    // M6: OSK layer the keyboard opens with (0 EN, 1 한, 2 かな)
    u8 lang_set;    // M6: 1 once the language was chosen (SRAM) or taken from CAPS_ACK ui_lang_hint
    u8 bgm;         // M7+: 0 off (default), 1 on - BGM (Settings > Sound > Music)
    u8 snd_rev;     // M7+: 1 = sound uses the 4-level scale (older records: 0 off, 1 quiet, 2 all)
} AppSettings;

extern AppSettings g_set;
extern u32 g_frames_late;   // main.c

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
void app_hide_until_drawn(void);      // darken until the dirty canvas tiles are committed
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
#define PK_SHADE    PAL_ADD_BG      // Pocket: #D9D1BE (wells, modifier keys, knob lip)
#define PK_CYAN     PAL_DEL_BG      // Pocket: #8AD5EA (local chip, robot eyes)
#define PK_PURPLE   PAL_STDERR      // Pocket: #B98DE2 (cloud provider chip)
#define PK_NONE     0xFF            // "no border" for pk_rbox
enum { PK_ICON_SPARK, PK_ICON_GEAR, PK_ICON_CROSS, PK_ICON_LINK, PK_ICON_USER,
       PK_ICON_CHIP, PK_ICON_GLOBE, PK_ICON_PALETTE, PK_ICON_SHIELD, PK_ICON_SPEAKER, PK_ICON_TERM,
       PK_ICON_PLUG, PK_ICON_FILE, PK_ICON_PENCIL, PK_ICON_CHECK, PK_ICON_ARROW_R, PK_ICON_ARROW_L, PK_ICON_BOT, PK_ICON_COUNT };
#define PK_ICON_NONE PK_ICON_COUNT
enum { PK_ICON16_ROBOT, PK_ICON16_PERSON, PK_ICON16_COUNT };
enum { PK_KEY_NORMAL = 0, PK_KEY_MOD = 1, PK_KEY_SEL = 2, PK_KEY_ON = 3 };
typedef struct PkRect { s16 x, y, w, h; } PkRect;
extern CanvasId g_pk_cv;         // pk_* target canvas (FIXED unless a caller switches it)
void pk_rect(int x, int y, int w, int h, u8 role);
void pk_frame(int x, int y, int w, int h, u8 role);
void pk_desk(int x, int y, int w, int h);
void pk_bevel(int x, int y, int w, int h, bool up);
void pk_icon(u8 icon, int x, int y, u8 c1, u8 c2);
void pk_icon_cv(CanvasId cv, u8 icon, int x, int y, u8 c1, u8 c2);
void pk_icon_map(u8 icon, int x, int y, const u8 map[4]);
void pk_icon_map_cv(CanvasId cv, u8 icon, int x, int y, const u8 map[4]);
void pk_icon16(u8 which, int x, int y, const u8 map[5]);
int  pk_text_bold(int x, int y, const char *s, u8 cut, u8 role);
int  pk_text(int x, int y, const char *s, u8 cut, u8 role, int max_w);
int  pk_text_c(int cx, int y, const char *s, u8 cut, u8 role);
int  pk_text_r(int xr, int y, const char *s, u8 cut, u8 role);
void pk_rbox(int x, int y, int w, int h, u8 fill, u8 border, int r, u8 bg);
int  pk_chip(int x, int y, const char *label, u8 fill, u8 ink, u8 bg);
void pk_toggle(int x, int y, bool on);
void pk_radio(int x, int y, bool on, u8 bg);
void pk_keycap(int x, int y, int w, int h, const char *label, u8 style, u8 bg);
void pk_tab(int x, int y, int w, int h, const char *label, bool on, u8 bg);
void pk_tile(int x, int y, u8 icon, const char *label, bool on, bool focus);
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
void chatlog_append_tool(const char *path);   // M5 shape (test preview): READ tool card
#define CHATLOG_CARD_MAX 200
u32  chatlog_card_pack(u8 *b, u16 id, u8 tool, u8 status, u8 risk, u8 flags, const u8 *arg, u32 an, const u8 *sum, u32 sn);
void chatlog_card(const u8 *packed, u32 n);   // CARD_UPSERT: append, or update in place by card id
#define CHATLOG_ROLE_THOUGHT 5
void chatlog_thought(bool first, const u8 *s, u32 len);
bool chatlog_toggle_thoughts(void);
void chatlog_scroll(int dy_px);       // + = older
void chatlog_apply_scroll(void);      // writes g_regs BG0 offsets
void chatlog_set_view(int y, int h);   // visible body band (WIN0 + scroll); M4 OSK shrinks it
bool chatlog_empty(void);

// M4 scenes and network glue
void models_enter(void);
void models_update(void);
void models_on_packet(u8 type, const u8 *p, u16 len);
extern u8 g_local_model;         // 1: chat runs the on-GBA model (rom/src/llm), no link needed
void chat_on_packet(u8 type, const u8 *p, u16 len);
void chat_net_update(void);      // every frame, all scenes: drains pending log text, B-hold STOP
void chat_publish(void);         // result struct for LBA_STATUS (every frame)
void chat_redraw_title(void);    // window title band: "CHAT · model" + state chip
void chat_preview_m5(void);      // test only: READ card + APPROVE EDIT box (M5 shapes, dummy data)
void settings_preview_m5(bool on); // test only: opens the Agent category with the item focus
void app_send_agent_settings(void); // M5: SETTINGS_SET mode + ask_all (on change and per session)
extern const char *const g_mode_names[4];
void linktest_on_packet(u8 type, const u8 *p, u16 len);
void app_send_focus(u8 focus, u8 screen);

// ui/osk.c - on-screen keyboard (4 layers), draws on the FIXED canvas at OSK_Y..159
#define OSK_Y        75         // design pass 2: keys 12 px, pitch 13 (user choice), panel 75..144
enum { OSK_EN = 0, OSK_KO = 1, OSK_KANA = 2, OSK_NUM = 3, OSK_LAYERS = 4 };
enum { OSK_K_CHAR = 0, OSK_K_DAKU = 1, OSK_K_HANDA = 2, OSK_K_SMALL = 3, OSK_K_BS = 4, OSK_K_SPACE = 5,
       OSK_K_SEND = 6, OSK_K_LAYER = 7, OSK_K_REPLACE = 8, OSK_K_CONVERT = 9 };
typedef struct OskKey { u32 cp; u8 kind; } OskKey;   // kind: OSK_K_* (1..3 = kana_modify kinds)
void osk_open(void);
void osk_draw(void);
bool osk_update(OskKey *out);    // D-pad + A; returns true when a key was pressed
u8   osk_layer(void);
u8   osk_shift(void);            // 0 off, 1 one-shot, 2 caps/katakana lock
void osk_next_layer(void);
void osk_toggle_shift(void);
void osk_shift_used(void);       // one-shot shift consumed

// ui/kanji.c - kana→kanji candidate sheet (M6, spec §4.4.6), drawn over the OSK grid
#define KJ_Y 70
enum { KJ_NONE = 0, KJ_COMMIT = 1, KJ_CANCEL = 2, KJ_COMMIT_SEND = 3 };
extern u8 g_ime_ja;                 // CAPS_ACK ime_ja: 0 full, 1 kana_only, 2 off
extern u8 g_kanji_test_online;      // test builds: pretend a link session for the sheet
bool kanji_open(const u8 *reading, u32 len, bool cont);
bool kanji_active(void);
void kanji_close(void);
void kanji_draw(void);
int  kanji_update(u16 hit, u16 rep, u8 *out, u32 *out_len, u32 *consumed);
void kanji_on_packet(u8 type, const u8 *p, u16 len);
const u8 *kanji_preview(u32 *len, u32 *consumed);
u32  kanji_stats(u32 *commits);
void chat_preview_offline(bool on);   // test only: offline banner / boot offline look
void osk_set_layer(u8 layer);
// app.c - settings record in SRAM (M6, spec §4.13: 8-bit access, version + CRC)
void app_settings_save(void);
extern u8 g_boot_offline_preview;

// ui/scenes
void boot_enter(void);
void boot_update(void);
#ifdef TEST_MAILBOX
void boot_anim_test(u8 mode, u32 t);   // MB_CMD_BOOT_ANIM
#endif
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
