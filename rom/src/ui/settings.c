// LLM Boy Advance - Settings (spec 4.13), Pocket OS 2-pane look (design pass 2,
// docs/design/renewal/png/d3_settings.png): a 2x3 control-panel grid of categories on the
// left, the category's items on the right (cycle values, toggles, actions). Focus moves
// category → items (A or →), B goes back (items → categories → previous scene).
// M5 Agent category: Mode (Chat/Agent/Agent-Edit/Plan) and the approval toggles, sent to the
// bridge with SETTINGS_SET (key 1 mode, key 2 ask-all). "Ask before run" is locked on and
// "Outside workspace" locked off (policy relaxations live on the desktop only, spec §4.13).
#include "app/app.h"
#include "link/link.h"

enum { CAT_MODEL, CAT_LANG, CAT_THEME, CAT_AGENT, CAT_LINK, CAT_SOUND, CAT_COUNT };
enum { T_CYCLE, T_TOGGLE, T_ACTION, T_INFO, T_M5 };
enum { V_NONE, V_SIZE, V_LANG, V_THEME, V_GAMMA, V_SPEED, V_MOTION, V_SOUND, V_HINTS, V_APPROVALS, V_KB, V_BGM };
#define MAX_ITEMS 5

typedef struct Item { u8 type; u8 var; StrId label; StrId val0; u8 count; StrId desc; u8 arg; } Item;
typedef struct Cat { StrId name; u8 icon; u8 n; Item items[MAX_ITEMS]; } Cat;

static const Cat k_cats[CAT_COUNT] = {
    [CAT_MODEL] = { STR_CAT_MODEL, PK_ICON_CHIP, 3, {
        { T_ACTION, V_NONE,  STR_SETTINGS_MODEL_PICK,   STR_VAL_LINK_OPEN,     1, STR_SETTINGS_DESC_MODEL_PICK, SCENE_MODELS },
        { T_INFO,   V_NONE,  STR_SETTINGS_MODEL_NOW,    STR_COUNT,             0, STR_COUNT, 0 },
        { T_CYCLE,  V_SPEED, STR_SETTINGS_TYPING_SPEED, STR_VAL_SPEED_NATURAL, 3, STR_SETTINGS_DESC_TYPING_SPEED, 0 } } },
    [CAT_LANG] = { STR_CAT_LANG, PK_ICON_GLOBE, 4, {
        { T_CYCLE,  V_LANG,  STR_SETTINGS_LANGUAGE,     STR_LANG_KO,           3, STR_SETTINGS_DESC_LANGUAGE, 0 },
        { T_CYCLE,  V_KB,    STR_SETTINGS_KEYBOARDS,    STR_VAL_KB_EN,         3, STR_SETTINGS_DESC_KEYBOARDS, 0 },
        { T_CYCLE,  V_SIZE,  STR_SETTINGS_TEXT_SIZE,    STR_VAL_SIZE_COMPACT,  3, STR_SETTINGS_DESC_TEXT_SIZE, 0 },
        { T_TOGGLE, V_HINTS, STR_SETTINGS_HINTS,        STR_COUNT,             0, STR_SETTINGS_DESC_HINTS, 0 } } },
    [CAT_THEME] = { STR_CAT_THEME, PK_ICON_PALETTE, 3, {
        { T_CYCLE,  V_THEME, STR_SETTINGS_THEME,        STR_VAL_THEME_GRAPHITE, THEME_COUNT, STR_SETTINGS_DESC_THEME, 0 },
        { T_CYCLE,  V_GAMMA, STR_SETTINGS_LCD_GAMMA,    STR_VAL_GAMMA_EMULATOR, 2, STR_SETTINGS_DESC_LCD_GAMMA, 0 },
        { T_TOGGLE, V_MOTION, STR_SETTINGS_MOTION,      STR_COUNT,             0, STR_SETTINGS_DESC_MOTION, 0 } } },
    [CAT_AGENT] = { STR_CAT_AGENT, PK_ICON_SHIELD, 1, {
        { T_CYCLE,  V_APPROVALS, STR_SETTINGS_APPROVALS, STR_VAL_APPROVALS_READS_AUTO, 2, STR_SETTINGS_DESC_AGENT_M5, 0 } } },
    [CAT_LINK] = { STR_CAT_LINK, PK_ICON_LINK, 2, {
        { T_ACTION, V_NONE,  STR_SETTINGS_LINK_TEST,    STR_VAL_LINK_OPEN,     1, STR_SETTINGS_DESC_LINK_TEST, SCENE_LINK_TEST },
        { T_INFO,   V_NONE,  STR_SETTINGS_LINK_STATUS,  STR_COUNT,             1, STR_COUNT, 0 } } },
    [CAT_SOUND] = { STR_CAT_SOUND, PK_ICON_SPEAKER, 2, {
        { T_CYCLE,  V_SOUND, STR_SETTINGS_SOUND,        STR_VAL_SOUND_OFF,     SND_LV_COUNT, STR_SETTINGS_DESC_SOUND, 0 },
        { T_TOGGLE, V_BGM,   STR_SETTINGS_BGM,          STR_COUNT,             0, STR_SETTINGS_DESC_BGM, 0 } } },
};

// M5 Agent items: 0 Mode, 1 Ask before edit (off = Agent-Edit), 2 Ask before run (locked on),
// 3 Read without asking (= Approvals reads auto), 4 Outside workspace (locked off).
static const StrId k_m5_lab[5] = { STR_AGENT_MODE, STR_AGENT_ASK_EDIT, STR_AGENT_ASK_RUN, STR_AGENT_READ_AUTO, STR_AGENT_OUTSIDE };
static const StrId k_mode_str[4] = { STR_MODE_CHAT, STR_MODE_AGENT, STR_MODE_AGENT_EDIT, STR_MODE_PLAN };
const char *const g_mode_names[4] = { "Chat", "Agent", "Agent-Edit", "Plan" };
#define AGENT_ITEMS 5

void app_send_agent_settings(void)
{
    if (link_state() != LBA_ST_SESSION) return;
    u8 a[2] = { 1, g_set.agent_mode < 4 ? g_set.agent_mode : 0 };
    link_send(LBA_T_SETTINGS_SET, a, 2);
    u8 b[2] = { 2, g_set.approvals ? 1 : 0 };
    link_send(LBA_T_SETTINGS_SET, b, 2);
}

static bool agent_val(int i)
{
    switch (i) {
    case 1: return g_set.agent_mode != 2;
    case 2: return true;
    case 3: return g_set.approvals == 0;
    default: return false;
    }
}

// Geometry (window 0,0,240,146 → interior x3 y15 w234 h128).
#define RX      3
#define RY      15
#define RW      234
#define PX      (RX + 82)
#define PW      (RW - 84)
#define PY      (RY + 3)
#define PH      118
#define ITEM_Y(i) (RY + 24 + (i) * 15)

static u8 s_cat, s_item, s_pane;   // s_pane: 0 categories, 1 items
static u8 s_return;

static u8 *var_ptr(u8 v)
{
    switch (v) {
    case V_SIZE:   return &g_set.cut;
    case V_LANG:   return &g_set.lang;
    case V_THEME:  return &g_set.theme;
    case V_GAMMA:  return &g_set.gamma;
    case V_SPEED:  return &g_set.speed;
    case V_MOTION: return &g_set.motion;
    case V_SOUND:  return &g_set.sound;
    case V_HINTS:  return &g_set.hints;
    case V_APPROVALS: return &g_set.approvals;
    case V_KB:     return &g_set.kb_start;
    case V_BGM:    return &g_set.bgm;
    default: { static u8 zero; zero = 0; return &zero; }
    }
}

static int cat_items(void) { return s_cat == CAT_AGENT ? AGENT_ITEMS : k_cats[s_cat].n; }

static void draw_tile(int i)
{
    int x = RX + 3 + (i % 2) * 38, y = RY + 3 + (i / 2) * 32;
    pk_rect(x, y, 36, 30, PK_FACE);
    pk_tile(x, y, k_cats[i].icon, S(k_cats[i].name), i == s_cat, i == s_cat && s_pane == 0);
}

static void arrow(u8 icon, int x, int y, bool live)
{
    u8 c = live ? PK_TITLE : PK_BEV, m[4] = { c, c, c, c };
    pk_icon_map(icon, x, y + 1, m);
}

static void draw_item(int i)
{
    int y = ITEM_Y(i);
    bool focus = s_pane == 1 && i == s_item;
    pk_rect(PX + 3, y - 2, PW - 6, 14, focus ? PK_SKY : PK_FACE);
    int right = PX + PW - 6;
    if (s_cat == CAT_AGENT) {
        bool locked = i == 2 || i == 4;
        pk_text(PX + 7, y, S(k_m5_lab[i]), FONT_G7, locked ? PK_DARK : PK_INK, i == 0 ? PW - 70 : PW - 40);
        if (i == 0) {
            const char *vs = S(k_mode_str[g_set.agent_mode & 3]);
            int w = text_width(vs, FONT_G7), ax = right - 4;
            if (focus) arrow(PK_ICON_ARROW_R, ax - 2, y, g_set.agent_mode < 3);
            pk_text_r(ax - 1, y, vs, FONT_G7, focus ? PK_TITLE : PK_DARK);
            if (focus) arrow(PK_ICON_ARROW_L, ax - w - 8, y, g_set.agent_mode > 0);
        } else pk_toggle(PX + PW - 28, y, agent_val(i));
        return;
    }
    const Item *it = &k_cats[s_cat].items[i];
    u8 v = *var_ptr(it->var);
    int vw = 0;
    switch (it->type) {
    case T_TOGGLE: {
        bool on = it->var == V_BGM ? v != 0 : v == 0;   // hints / motion: 0 = on / full; bgm: 1 = on
        pk_toggle(PX + PW - 28, y, on);
        vw = 26;
        break;
    }
    case T_CYCLE: {
        const char *vs = S((StrId)(it->val0 + v));
        int w = text_width(vs, FONT_G7);
        int ax = right - 4;
        if (focus) arrow(PK_ICON_ARROW_R, ax - 2, y, v + 1 < it->count);
        pk_text_r(ax - 1, y, vs, FONT_G7, focus ? PK_TITLE : PK_DARK);
        if (focus) arrow(PK_ICON_ARROW_L, ax - w - 8, y, v > 0);
        vw = w + 14;
        break;
    }
    case T_ACTION:
        arrow(PK_ICON_ARROW_R, right - 6, y, true);
        vw = 8 + pk_text_r(right - 5, y, S(it->val0), FONT_G7, focus ? PK_TITLE : PK_DARK);
        break;
    case T_INFO: {
        const char *t = it->count ? S(link_state() == LBA_ST_SESSION ? STR_VAL_LINK_ON : STR_VAL_LINK_OFF) : (g_title[0] ? g_title : "-");
        int w = text_width(t, FONT_G7);
        if (w > 80) w = 80;
        pk_text(right - w, y, t, FONT_G7, PK_DARK, 80);
        vw = w;
        break;
    }
    default: break;
    }
    pk_text(PX + 7, y, S(it->label), FONT_G7, PK_INK, PW - 18 - vw);
}

static void draw_desc(void)
{
    int y = RY + 100;
    if (s_cat == CAT_AGENT) return;   // Risk chips + note live there
    pk_rect(PX + 3, y, PW - 6, 20, PK_FACE);
    StrId id = STR_COUNT;
    if (s_pane == 1) id = k_cats[s_cat].items[s_item].desc;
    if (s_cat == CAT_AGENT) id = STR_SETTINGS_DESC_AGENT_M5;
    if (id == STR_COUNT) return;
    TextStyle d = { FONT_G7, PK_DARK, 0, 0 };
    const char *t = S(id);
    u32 n = 0; while (t[n]) n++;
    text_draw_wrapped(CANVAS_FIXED, PX + 7, y, PW - 12, 20, (const u8 *)t, n, &d);
}

static void draw_panel(void)
{
    pk_bevel(PX, PY, PW, PH, false);
    pk_text_bold(PX + 6, RY + 6, S(k_cats[s_cat].name), FONT_G9, PK_INK);
    u8 m[4] = { PK_TITLE, PK_RED, PK_GREEN, PK_TITLE };
    pk_icon_map(k_cats[s_cat].icon, PX + PW - 14, RY + 8, m);
    pk_rect(PX + 4, RY + 19, PW - 8, 1, PK_BEV);
    for (int i = 0; i < cat_items(); i++) draw_item(i);
    if (s_cat == CAT_AGENT) {
        static const char *const k_note[3] = {
            "\353\206\222\354\235\200 \354\234\204\355\227\230\354\235\200 R \352\270\270\352\262\214 \353\210\214\353\237\254 \355\231\225\354\240\225",
            "High risk: hold R to confirm", "\351\253\230\343\203\252\343\202\271\343\202\257\343\201\257R\351\225\267\346\212\274\343\201\227\343\201\247\347\242\272\345\256\232" };
        pk_text(PX + 7, RY + 98, "Risk", FONT_G7, PK_DARK, 0);
        static const char *const k_risk[3] = { "LOW", "MID", "HIGH" };
        static const u8 k_col[3] = { PK_GREEN, PK_AMBER, PK_RED };
        for (int i = 0; i < 3; i++) {
            int x = PX + 34 + i * 34;
            pk_rect(x, RY + 98, 30, 10, k_col[i]);
            pk_frame(x, RY + 98, 30, 10, PK_INK);
            pk_text_c(x + 15, RY + 98, k_risk[i], FONT_G7, i == 1 ? PK_INK : PK_WHITE);
        }
        pk_text(PX + 7, RY + 108, k_note[g_set.lang < 3 ? g_set.lang : 1], FONT_G7, PK_DARK, PW - 10);
    } else {
        draw_desc();
    }
}

static void draw_hint(void) { pk_taskbar(S(s_pane ? STR_HINT_SETTINGS_ITEMS : STR_HINT_SETTINGS), 0); }

static void draw_all(void)
{
    ui_clear_fixed();
    pk_window(0, 0, 240, 146, S(STR_SETTINGS_TITLE), PK_ICON_GEAR);
    for (int i = 0; i < CAT_COUNT; i++) draw_tile(i);
    draw_panel();
    draw_hint();
}

void settings_enter(u8 return_scene)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    oam_shadow_reset();
    s_item = 0;
    if (return_scene == SCENE_BOOT || return_scene == SCENE_CHAT) { s_return = return_scene; s_cat = 0; s_pane = 0; }
    else if (s_return == SCENE_NONE) s_return = SCENE_BOOT;
    draw_all();
}

void settings_preview_m5(bool on)
{
    if (on) { s_cat = CAT_AGENT; s_pane = 1; s_item = 2; }
    if (app_scene() == SCENE_SETTINGS) draw_all();
}

static void change(int d, bool wrap)
{
    if (s_cat == CAT_AGENT) {
        switch (s_item) {
        case 0: { int v = g_set.agent_mode + d; if (wrap) v = (v + 4) % 4; if (v < 0 || v > 3) return; g_set.agent_mode = (u8)v; break; }
        case 1: g_set.agent_mode = g_set.agent_mode == 2 ? 1 : 2; break;            // ask before edit off = Agent-Edit
        case 3: g_set.approvals = g_set.approvals ? 0 : 1; break;
        default: sound_play(SND_BUZZ); return;                                      // locked rows
        }
        sound_play(s_item == 0 && !wrap ? SND_CURSOR : SND_SELECT);
        app_send_agent_settings();
        for (int i = 0; i < AGENT_ITEMS; i++) draw_item(i);
        return;
    }
    const Item *it = &k_cats[s_cat].items[s_item];
    u8 *pv = var_ptr(it->var);
    int v;
    if (it->type == T_TOGGLE) v = *pv ? 0 : 1;
    else if (it->type == T_CYCLE) {
        v = *pv + d;
        if (wrap) v = (v + it->count) % it->count;
        if (v < 0 || v >= it->count) { sound_play(SND_BUZZ); return; }
    } else return;
    switch (it->var) {
    case V_SIZE:  app_set_cut((u8)v); break;
    case V_LANG:  app_set_lang((u8)v); draw_all(); return;
    case V_THEME: app_set_theme((u8)v, g_set.gamma); break;
    case V_GAMMA: app_set_theme(g_set.theme, (u8)v); break;
    case V_SPEED: app_set_speed((u8)v); break;
    default:      *pv = (u8)v; break;
    }
    // apply the sound level now, so the confirmation is heard at the new level (Off: silent)
    if (it->var == V_SOUND) sound_set_level(g_set.sound);
    sound_play(it->type == T_CYCLE && !wrap ? SND_CURSOR : SND_SELECT);
    draw_item(s_item);
}

static void set_pane(u8 p)
{
    s_pane = p;
    draw_tile(s_cat);
    for (int i = 0; i < cat_items(); i++) draw_item(i);
    draw_desc();
    draw_hint();
}

void settings_update(void)
{
    u16 rep = key_repeat() | key_hit(), hit = key_hit();
    if (s_pane == 0) {
        int c = s_cat;
        if (rep & KEY_UP) c = (c + CAT_COUNT - 2) % CAT_COUNT;
        if (rep & KEY_DOWN) c = (c + 2) % CAT_COUNT;
        if ((rep & KEY_LEFT) && (c & 1)) c--;
        if ((hit & KEY_RIGHT) && (c & 1)) { sound_play(SND_SELECT); s_item = 0; set_pane(1); return; }
        if ((rep & KEY_RIGHT) && !(c & 1)) c++;
        if (c != s_cat) {
            sound_play(SND_CURSOR);
            int old = s_cat;
            s_cat = (u8)c; s_item = 0;
            draw_tile(old); draw_tile(s_cat);
            draw_panel();
        }
        if (hit & KEY_A) { sound_play(SND_SELECT); s_item = 0; set_pane(1); return; }
        if (hit & KEY_B) { app_settings_save(); app_set_scene(s_return); }
        return;
    }
    int n = cat_items();
    if (rep & (KEY_UP | KEY_DOWN)) {
        int old = s_item;
        s_item = (rep & KEY_UP) ? (u8)((s_item + n - 1) % n) : (u8)((s_item + 1) % n);
        if (s_item != old) sound_play(SND_CURSOR);
        draw_item(old);
        draw_item(s_item);
        draw_desc();
    }
    const Item *it = &k_cats[s_cat].items[s_item];
    bool m5 = s_cat == CAT_AGENT;
    if (!m5 && it->type == T_ACTION && (hit & (KEY_A | KEY_RIGHT))) { app_set_scene(it->arg); return; }
    if (hit & KEY_A) change(+1, true);
    else if (rep & KEY_LEFT) change(-1, false);
    else if (rep & KEY_RIGHT) change(+1, false);
    if (hit & KEY_B) { sound_play(SND_BACK); set_pane(0); }
}
