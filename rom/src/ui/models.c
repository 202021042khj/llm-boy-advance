// LLM Boy Advance - model select (spec §4.2, §8.8.3): MODEL_LIST_REQ → MODEL_ITEM… /
// MODEL_LIST_END, A = MODEL_SELECT → MODEL_SELECTED → chat. ST rescan, B back.
#include "app/app.h"
#include "link/link.h"

#define MAX_ITEMS 16
#define ROW_H     13
#define LIST_Y    27
#define VISIBLE   8

typedef struct ModelRow { u32 id; u8 flags; u8 runtime; char name[44]; char detail[24]; char ep[20]; } ModelRow;
static ModelRow s_items[MAX_ITEMS];
static u8 s_n, s_total, s_cur, s_top, s_scanning, s_dirty, s_retry;
static u16 s_gen;
static u32 s_req_frame, s_sel_frame;
static u8 s_msg;           // 0 none, 1 no link, 2 select failed, 3 selecting
static u8 s_was_session;
u32 g_models_rx, g_model_selected;

static void cpy(char *d, u32 cap, const u8 *s, u32 n)
{
    if (n >= cap) { n = cap - 1; while (n && (s[n] & 0xC0) == 0x80) n--; }
    for (u32 i = 0; i < n; i++) d[i] = (char)s[i];
    d[n] = 0;
}

static void request(void)
{
    u8 p[3] = { 0, 0, MAX_ITEMS };
    if (link_send(LBA_T_MODEL_LIST_REQ, p, 3) == 0) { s_req_frame = g_frame; s_scanning = 1; s_dirty = 1; }
}

static void draw(void)
{
    pk_desk(0, 0, 240, UI_HINT_Y);
    PkRect r = pk_window(4, 2, 230, 141, S(STR_MODELS_TITLE), PK_ICON_SPARK);
    pk_rect(r.x, r.y, r.w, r.h, PK_WHITE);
    TextStyle ink = { FONT_G7, PK_INK, 0, 0 }, dim = { FONT_G7, PK_DARK, 0, 0 }, hi = { FONT_G7, PK_WHITE, 0, 0 };
    if (link_state() != LBA_ST_SESSION && !s_n) {
        text_draw_wrapped(CANVAS_FIXED, r.x + 4, r.y + 4, r.w - 8, 60, (const u8 *)"No link to the desktop app. Start LLM Boy Advance on the PC and connect.", 72, &ink);
    } else if (!s_n) {
        const char *t = s_scanning ? "Scanning\342\200\246" : S(STR_MODELS_EMPTY);
        u32 n = 0; while (t[n]) n++;
        text_draw_wrapped(CANVAS_FIXED, r.x + 4, r.y + 4, r.w - 8, 60, (const u8 *)t, n, &ink);
    }
    for (int i = 0; i < VISIBLE && s_top + i < s_n; i++) {
        const ModelRow *m = &s_items[s_top + i];
        int y = r.y + 1 + i * ROW_H;
        bool sel = s_top + i == s_cur;
        if (sel) pk_rect(r.x + 1, y, r.w - 2, ROW_H, PK_TITLE);
        bool nokey = m->flags & 0x20;
        TextStyle a = sel ? hi : (nokey ? dim : ink), b = sel ? hi : dim;
        int ew = text_width(m->ep, FONT_G7);
        if (m->flags & 0x40) pk_icon(PK_ICON_SPARK, r.x + 3, y + 2, sel ? PK_WHITE : PK_AMBER, 0);
        text_draw(CANVAS_FIXED, r.x + 13, y + 2, m->name, &a, r.w - 22 - ew);
        text_draw_right(CANVAS_FIXED, r.x + r.w - 4, y + 2, m->ep, &b);
    }
    if (s_msg == 2) { TextStyle e = { FONT_G7, PK_RED, 0, 0 }; text_draw(CANVAS_FIXED, r.x + 4, r.y + r.h - 12, "Cannot use this model (key/offline)", &e, r.w - 8); }
    if (s_msg == 3) text_draw(CANVAS_FIXED, r.x + 4, r.y + r.h - 12, "\342\200\246", &dim, 0);
    pk_taskbar(S(STR_HINT_MODELS), 0);
    s_dirty = 0;
}

void models_enter(void)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    oam_shadow_reset();
    ui_clear_fixed();
    s_msg = 0; s_retry = 0;
    s_was_session = link_state() == LBA_ST_SESSION;
    if (s_was_session) request();
    app_send_focus(7, 1);
    draw();
}

void models_on_packet(u8 type, const u8 *p, u16 len)
{
    if (type == LBA_T_MODEL_ITEM && len >= 18) {
        u16 idx = (u16)(p[0] | p[1] << 8);
        s_total = (u8)(p[2] | p[3] << 8);
        s_gen = (u16)(p[4] | p[5] << 8);
        if (idx >= MAX_ITEMS) return;
        ModelRow *m = &s_items[idx];
        m->id = (u32)p[6] | (u32)p[7] << 8 | (u32)p[8] << 16 | (u32)p[9] << 24;
        m->flags = p[10]; m->runtime = p[11];
        u32 o = 14;
        u32 n = p[o]; if (o + 1 + n > len) return; cpy(m->name, sizeof m->name, p + o + 1, n); o += 1 + n;
        n = p[o]; if (o + 1 + n > len) return; cpy(m->detail, sizeof m->detail, p + o + 1, n); o += 1 + n;
        n = p[o]; if (o + 1 + n > len) return; cpy(m->ep, sizeof m->ep, p + o + 1, n);
        if (idx + 1 > s_n) s_n = (u8)(idx + 1);
        if (m->flags & 0x40) s_cur = (u8)idx;
        g_models_rx++;
        s_dirty = 1;
    } else if (type == LBA_T_MODEL_LIST_END && len >= 5) {
        u16 total = (u16)(p[0] | p[1] << 8);
        s_gen = (u16)(p[2] | p[3] << 8);
        s_scanning = p[4];
        if (!s_scanning) { s_n = (u8)(total < MAX_ITEMS ? total : MAX_ITEMS); if (s_cur >= s_n) s_cur = 0; }
        s_dirty = 1;
    } else if (type == LBA_T_MODEL_SELECTED && len >= 7) {
        u8 st = p[0];
        if (st == 0) {
            u32 n = p[6]; if (7 + n > len) n = len - 7;
            app_set_title(p + 7, n);
            g_model_selected++;
            if (app_scene() == SCENE_MODELS) app_set_scene(SCENE_CHAT);
        } else { s_msg = 2; s_dirty = 1; }
    }
}

void models_update(void)
{
    bool sess = link_state() == LBA_ST_SESSION;
    if (sess != s_was_session) { s_was_session = sess; if (sess) request(); s_dirty = 1; }
    // MODEL_LIST_REQ timeout: 120 f, one retry (§8.8.11)
    if (sess && !s_n && !s_scanning && s_retry < 1 && g_frame - s_req_frame > 120) { s_retry++; request(); }
    if (sess && s_scanning && g_frame - s_req_frame > 600 && s_retry < 2) { s_retry++; request(); }
    u16 rep = key_repeat() | key_hit(), hit = key_hit();
    if ((rep & KEY_UP) && s_cur) { s_cur--; s_dirty = 1; }
    if ((rep & KEY_DOWN) && s_cur + 1 < s_n) { s_cur++; s_dirty = 1; }
    if (s_cur < s_top) s_top = s_cur;
    if (s_cur >= s_top + VISIBLE) s_top = (u8)(s_cur - VISIBLE + 1);
    if ((hit & KEY_A) && s_n && sess) {
        const ModelRow *m = &s_items[s_cur];
        u8 b[7] = { (u8)m->id, (u8)(m->id >> 8), (u8)(m->id >> 16), (u8)(m->id >> 24), (u8)s_gen, (u8)(s_gen >> 8), 0 };
        if (link_send(LBA_T_MODEL_SELECT, b, 7) == 0) { s_msg = 3; s_sel_frame = g_frame; s_dirty = 1; }
    }
    if ((hit & KEY_START) && sess) { link_send(LBA_T_MODEL_RESCAN, 0, 0); s_n = 0; s_scanning = 1; s_req_frame = g_frame; s_retry = 0; s_dirty = 1; request(); }
    if (hit & KEY_B) { app_set_scene(SCENE_CHAT); return; }
    if (hit & KEY_SELECT) { app_set_scene(SCENE_SETTINGS); return; }
    if (s_dirty) draw();
}
