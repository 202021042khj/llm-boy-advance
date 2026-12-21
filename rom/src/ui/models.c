// LLM Boy Advance - model select (spec §4.2, §8.8.3): MODEL_LIST_REQ → MODEL_ITEM… /
// MODEL_LIST_END, A = MODEL_SELECT → MODEL_SELECTED → chat. ST rescan, B back.
// Pocket OS look (design pass 2, docs/design/renewal/png/d3_models.png): LOCAL / CLOUD group
// tabs (L/R), one card per provider (header: name, address, local/cloud + online chips; rows:
// radio, model name, size, "in use" chip), offline / key-less providers collapsed, footer
// with the other group's providers and a SCAN (START) button.
#include "app/app.h"
#include "link/link.h"
#include "llm/tinyllm.h"

// Cloud providers list many models (Gemini 30+, OpenAI 20-30), so the list holds 80.
// A row keeps only its own text; the provider label and address are shared in s_provs.
// Tables live in EWRAM (~6 KB).
#define MAX_ITEMS 80
#define MAX_ROWS  (MAX_ITEMS * 2 + 2)
#define ROW_H     17
#define F_LOCAL   0x01
#define F_CLOUD   0x02
#define F_ONLINE  0x10
#define F_NO_KEY  0x20
#define F_SEL     0x40

// Geometry (window 0,0,240,146 → interior x3 y15 w234 h128).
#define WX        3
#define WY        15
#define WW        234
#define TAB_Y     (WY + 2)
#define CARD_Y    (WY + 18)
#define CARD_H    92
#define LIST_Y    (CARD_Y + 2)
#define LIST_H    (CARD_H - 4)
#define FOOT_Y    (WY + 113)

typedef struct ModelRow { u32 id; u8 flags; u8 runtime; u8 prov; char name[41]; char detail[20]; } ModelRow;
// Provider label ("Gemini", "oMLX:8000") and host:port, shared by its models. Entries are
// added as items arrive and never removed; the last slot is the GBA's own model.
#define MAX_PROVS 16
#define PROV_GBA  (MAX_PROVS - 1)
typedef struct Prov { char ep[20]; char addr[24]; } Prov;
EWRAM_BSS static Prov s_provs[MAX_PROVS];
static u8 s_nprovs;
#define EP(m)   (s_provs[(m)->prov].ep)
#define ADDR(m) (s_provs[(m)->prov].addr)
// One extra slot after the bridge items: the offline model that runs on the GBA itself
// (stories260K, rom/src/llm). It is listed first in LOCAL and needs no link.
#define LOCAL_IDX MAX_ITEMS
EWRAM_BSS static ModelRow s_items[MAX_ITEMS + 1];
u8 g_local_model;
static u8 s_n, s_total, s_cur, s_scanning, s_dirty, s_retry;
static u16 s_gen;
static u32 s_req_frame, s_sel_frame;
static u8 s_msg;           // 0 none, 1 no link, 2 select failed, 3 selecting
static u8 s_was_session;
static u8 s_group;         // 0 LOCAL, 1 CLOUD
static u8 s_group_set;     // group chosen by the user (else follows the current model)
u32 g_models_rx, g_model_selected;

// View rows of the current group: provider headers and model rows.
enum { R_HDR = 0, R_MODEL = 1 };
enum { P_ONLINE = 0, P_OFFLINE = 1, P_NOKEY = 2 };
typedef struct ViewRow { u8 kind, item, pstate, first; s16 y; } ViewRow;
EWRAM_BSS static ViewRow s_rows[MAX_ROWS];
static u8 s_nrows, s_top;      // s_top: first row drawn
static s16 s_sel_row = -1;      // row index of s_cur (or -1)

static void cpy(char *d, u32 cap, const u8 *s, u32 n)
{
    if (n >= cap) { n = cap - 1; while (n && (s[n] & 0xC0) == 0x80) n--; }
    for (u32 i = 0; i < n; i++) d[i] = (char)s[i];
    d[n] = 0;
}
static bool streq(const char *a, const char *b) { while (*a && *a == *b) { a++; b++; } return *a == *b; }
// Slot of a provider, added when new. When the table is full the last free slot is
// reused (a mislabelled header, never a crash); 15 distinct providers is far past normal.
static u8 prov_slot(const Prov *pv)
{
    for (u8 i = 0; i < s_nprovs; i++)
        if (streq(s_provs[i].ep, pv->ep) && streq(s_provs[i].addr, pv->addr)) return i;
    u8 i = s_nprovs < PROV_GBA ? s_nprovs++ : PROV_GBA - 1;
    s_provs[i] = *pv;
    return i;
}
static u8 item_group(const ModelRow *m) { return (m->flags & F_CLOUD) && !(m->flags & F_LOCAL) ? 1 : 0; }
static bool is_model(const ModelRow *m) { return (m->flags & F_ONLINE) && !(m->flags & F_NO_KEY); }

// Provider state over every item with the same endpoint label.
static u8 provider_state(const char *ep)
{
    u8 st = P_OFFLINE;
    for (int i = 0; i < s_n; i++) {
        if (!streq(EP(&s_items[i]), ep)) continue;
        if (is_model(&s_items[i])) return P_ONLINE;
        if (s_items[i].flags & F_NO_KEY) st = P_NOKEY;
    }
    return st;
}

static void build_rows(void)
{
    s_nrows = 0; s_sel_row = -1;
    int y = 0;
#if TL_PRESENT
    if (s_group == 0) {
        ViewRow *h = &s_rows[s_nrows++];
        h->kind = R_HDR; h->item = LOCAL_IDX; h->pstate = P_ONLINE; h->first = 1; h->y = 0;
        ViewRow *r = &s_rows[s_nrows];
        r->kind = R_MODEL; r->item = LOCAL_IDX; r->pstate = P_ONLINE; r->first = 0; r->y = ROW_H;
        if (s_cur == LOCAL_IDX) s_sel_row = (s16)s_nrows;
        s_nrows++;
        y = 2 * ROW_H;
    }
#endif
    for (int i = 0; i < s_n && s_nrows < MAX_ROWS; i++) {
        const ModelRow *m = &s_items[i];
        if (item_group(m) != s_group) continue;
        bool seen = false;
        for (int j = 0; j < i; j++) if (item_group(&s_items[j]) == s_group && streq(EP(&s_items[j]), EP(m))) { seen = true; break; }
        if (seen) continue;
        u8 ps = provider_state(EP(m));
        ViewRow *h = &s_rows[s_nrows++];
        h->kind = R_HDR; h->item = (u8)i; h->pstate = ps; h->first = s_nrows == 1; h->y = (s16)y;
        y += ROW_H;
        if (ps != P_ONLINE) continue;
        for (int k = i; k < s_n && s_nrows < MAX_ROWS; k++) {
            const ModelRow *q = &s_items[k];
            if (item_group(q) != s_group || !streq(EP(q), EP(m)) || !is_model(q)) continue;
            ViewRow *r = &s_rows[s_nrows];
            r->kind = R_MODEL; r->item = (u8)k; r->pstate = ps; r->first = 0; r->y = (s16)y;
            if (k == s_cur) s_sel_row = (s16)s_nrows;
            s_nrows++;
            y += ROW_H;
        }
    }
}

// First selectable model in the group (current model preferred).
static void pick_default(void)
{
    build_rows();
    if (s_sel_row >= 0) return;
    for (int i = 0; i < s_nrows; i++)
        if (s_rows[i].kind == R_MODEL && (s_items[s_rows[i].item].flags & F_SEL)) { s_cur = s_rows[i].item; build_rows(); return; }
    for (int i = 0; i < s_nrows; i++)
        if (s_rows[i].kind == R_MODEL) { s_cur = s_rows[i].item; build_rows(); return; }
}

static void request(void)
{
    u8 p[3] = { 0, 0, MAX_ITEMS };
    if (link_send(LBA_T_MODEL_LIST_REQ, p, 3) == 0) { s_req_frame = g_frame; s_scanning = 1; s_dirty = 1; }
}

// "oMLX :8000" → name "oMLX"; port part kept for the address fallback.
static void split_ep(const char *ep, char *name, u32 cap, const char **port)
{
    u32 n = 0;
    *port = 0;
    while (ep[n] && !(ep[n] == ' ' && ep[n + 1] == ':')) n++;
    if (ep[n]) *port = ep + n + 1;
    cpy(name, cap, (const u8 *)ep, n);
}

static int row_screen_y(int i) { return LIST_Y + s_rows[i].y - s_rows[s_top].y; }
static bool row_visible(int i) { int y = row_screen_y(i); return i >= s_top && y + ROW_H - 2 <= LIST_Y + LIST_H; }

static void draw_header(int i, int y)
{
    const ViewRow *v = &s_rows[i];
    const ModelRow *m = &s_items[v->item];
    char name[20]; const char *port;
    split_ep(EP(m), name, sizeof name, &port);
    const char *addr = ADDR(m)[0] ? ADDR(m) : port;
    int x0 = WX + 5, w0 = WW - 10;
    if (v->pstate == P_ONLINE) {
        pk_rect(x0, y, w0, 14, PK_SHADE);
        u8 map[4] = { PK_INK, PK_WHITE, PK_GREEN, PK_GREEN };
        pk_icon_map(PK_ICON_TERM, WX + 8, y + 3, map);
        int nx = WX + 19;
        int nw = pk_text_bold(nx, y + 1, name, FONT_G9, PK_INK);
        int cx = WX + WW - 8;
        cx -= text_width("\342\227\217 online", FONT_G7) + 6;
        pk_chip(cx, y + 2, "\342\227\217 online", PK_GREEN, PK_WHITE, PK_SHADE);
        const char *kind = s_group ? "cloud" : "local";
        cx -= text_width(kind, FONT_G7) + 9;
        pk_chip(cx, y + 2, kind, s_group ? PK_PURPLE : PK_CYAN, s_group ? PK_WHITE : PK_INK, PK_SHADE);
        if (addr) pk_text(nx + nw + 4, y + 2, addr, FONT_G7, PK_DARK, cx - 4 - (nx + nw + 4));
    } else {
        if (!v->first) pk_rect(WX + 6, y - 2, WW - 12, 1, PK_BEV);
        u8 map[4] = { PK_BEV, PK_FACE, PK_BEV, PK_BEV };
        pk_icon_map(PK_ICON_TERM, WX + 8, y + 3, map);
        int nx = WX + 19;
        int nw = pk_text(nx, y + 1, name, FONT_G9, PK_BEV, 0);
        const char *chip = v->pstate == P_NOKEY ? S(STR_MODELS_KEY_NEEDED) : "offline";
        int cw = text_width(chip, FONT_G7) + 6;
        int cx = WX + WW - 8 - cw;
        pk_chip(cx, y + 2, chip, PK_BEV, PK_FACE, PK_FACE);
        if (addr) pk_text(nx + nw + 4, y + 2, addr, FONT_G7, PK_BEV, cx - 4 - (nx + nw + 4));
    }
}

static void draw_model(int i, int y)
{
    const ModelRow *m = &s_items[s_rows[i].item];
    bool sel = i == s_sel_row;
    bool cur = s_rows[i].item == LOCAL_IDX ? g_local_model : (m->flags & F_SEL) && !g_local_model;
    int x0 = WX + 6, w0 = WW - 12;
    pk_rect(x0, y - 1, w0, 16, PK_FACE);
    if (sel) {
        pk_rbox(x0, y - 1, w0, 16, PK_SKY, PK_TITLE, 2, PK_FACE);
        u8 map[4] = { PK_INK, PK_INK, PK_INK, PK_INK };
        pk_icon_map(PK_ICON_ARROW_R, WX + 8, y + 3, map);
    }
    u8 bg = sel ? PK_SKY : PK_FACE;
    pk_radio(WX + 18, y + 3, cur, bg);
    int right = WX + WW - (cur ? 46 : 10);
    int mw = m->detail[0] ? text_width(m->detail, FONT_G7) : 0;
    if (mw) pk_text_r(right, y + 3, m->detail, FONT_G7, sel ? PK_DESK : PK_DARK);
    int nmax = right - mw - 6 - (WX + 32);
    if (cur) {
        TextStyle st = { FONT_G9, PK_INK, 0, 0 };
        text_draw(CANVAS_FIXED, WX + 33, y + 1, m->name, &st, nmax - 1);
        text_draw(CANVAS_FIXED, WX + 32, y + 1, m->name, &st, nmax - 1);
        pk_chip(WX + WW - 42, y + 3, S(STR_MODELS_IN_USE), PK_AMBER, PK_INK, bg);
    } else {
        pk_text(WX + 32, y + 1, m->name, FONT_G9, PK_INK, nmax);
    }
}

static void draw_row(int i)
{
    if (i < 0 || i >= s_nrows || !row_visible(i)) return;
    int y = row_screen_y(i);
    if (s_rows[i].kind == R_HDR) draw_header(i, y); else draw_model(i, y);
}

static void draw_list(void)
{
    pk_bevel(WX, CARD_Y, WW, CARD_H, false);
    TextStyle ink = { FONT_G9, PK_INK, 0, 0 };
    const char *t = 0;
    if (s_nrows) t = 0;
    else if (link_state() != LBA_ST_SESSION && !s_n) t = "No link to the desktop app. Start LLM Boy Advance on the PC and connect.";
    else if (!s_n) t = s_scanning ? "Scanning\342\200\246" : S(STR_MODELS_EMPTY);
    if (t) {
        u32 n = 0; while (t[n]) n++;
        text_draw_wrapped(CANVAS_FIXED, WX + 6, CARD_Y + 4, WW - 12, CARD_H - 8, (const u8 *)t, n, &ink);
        return;
    }
    for (int i = s_top; i < s_nrows && row_visible(i); i++) draw_row(i);
    if (s_top > 0) pk_text_r(WX + WW - 4, CARD_Y + CARD_H - 10, "\342\226\262", FONT_G7, PK_DARK);
    int last = s_nrows - 1;
    if (last >= 0 && !row_visible(last)) pk_text_r(WX + WW - 4, CARD_Y + CARD_H - 10, "\342\226\274", FONT_G7, PK_DARK);
}

static void draw_tabs(void)
{
    pk_rect(WX, TAB_Y, WW, 14, PK_FACE);
    static const char *const k_lab[2] = { "LOCAL", "CLOUD" };
    static const u8 k_ic[2] = { PK_ICON_PLUG, PK_ICON_GLOBE };
    pk_rect(WX + 3, TAB_Y + 1, 11, 10, PK_DARK); pk_text(WX + 6, TAB_Y + 1, "L", FONT_G7, PK_WHITE, 0);
    pk_rect(WX + WW - 14, TAB_Y + 1, 11, 10, PK_DARK); pk_text(WX + WW - 11, TAB_Y + 1, "R", FONT_G7, PK_WHITE, 0);
    for (int i = 0; i < 2; i++) {
        int x = WX + 18 + i * 98, w = 96;
        bool on = i == s_group;
        if (on) { pk_rect(x, TAB_Y, w, 13, PK_TITLE); pk_frame(x, TAB_Y, w, 13, PK_DESK); pk_rect(x + 1, TAB_Y + 1, w - 2, 1, PK_SKY); }
        else pk_bevel(x, TAB_Y, w, 13, true);
        u8 map[4] = { on ? PK_AMBER : PK_DARK, 0, 0, 0 };
        pk_icon_map(k_ic[i], x + 30, TAB_Y + 3, map);
        if (on) pk_text_bold(x + 41, TAB_Y + 2, k_lab[i], FONT_G7, PK_WHITE);
        else pk_text(x + 41, TAB_Y + 2, k_lab[i], FONT_G7, PK_DARK, 0);
    }
}

// Footer: the other group's providers as chips, "key needed" note, SCAN (START) button.
static void draw_footer(void)
{
    int y = FOOT_Y;
    pk_rect(WX, y, WW, 14, PK_FACE);
    u8 other = (u8)!s_group;
    pk_text_bold(WX + 5, y + 2, other ? "CLOUD" : "LOCAL", FONT_G7, PK_DARK);
    int x = WX + 38, limit = WX + WW - 60;
    bool nokey = false;
    for (int i = 0; i < s_n; i++) {
        const ModelRow *m = &s_items[i];
        if (item_group(m) != other) continue;
        bool seen = false;
        for (int j = 0; j < i; j++) if (streq(EP(&s_items[j]), EP(m))) { seen = true; break; }
        if (seen) continue;
        char name[20]; const char *port;
        split_ep(EP(m), name, sizeof name, &port);
        u8 ps = provider_state(EP(m));
        if (ps == P_NOKEY) nokey = true;
        int w = text_width(name, FONT_G7) + 6;
        if (x + w > limit) break;
        u8 fill = ps == P_ONLINE ? (other ? PK_PURPLE : PK_CYAN) : PK_BEV;
        u8 ink = ps == P_ONLINE ? (other ? PK_WHITE : PK_INK) : PK_FACE;
        x += pk_chip(x, y + 2, name, fill, ink, PK_FACE) + 3;
    }
    const char *kn = S(STR_MODELS_KEY_NEEDED);
    if (nokey && x + text_width(kn, FONT_G7) < limit) pk_text(x + 1, y + 2, kn, FONT_G7, PK_BEV, 0);
    pk_button(WX + WW - 56, y, 54, "SCAN", "ST", false);
}

static void draw_msg(void)
{
    if (s_msg == 2) pk_text(WX + 6, CARD_Y + CARD_H - 11, "Cannot use this model (key/offline)", FONT_G7, PK_RED, WW - 12);
    if (s_msg == 3) pk_text(WX + 6, CARD_Y + CARD_H - 11, "\342\200\246", FONT_G7, PK_DARK, 0);
}

static void ensure_visible(void)
{
    if (s_sel_row < 0) { if (s_top >= s_nrows) s_top = 0; return; }
    int sel = s_sel_row;
    // keep the provider header above the first model visible
    int want_top = sel;
    while (want_top > 0 && s_rows[want_top].kind == R_MODEL) want_top--;
    if (sel < s_top || want_top < s_top) s_top = (u8)(want_top < sel ? want_top : sel);
    while (!row_visible(sel) && s_top < sel) s_top++;
}

static void draw(void)
{
    pk_desk(0, 0, 240, UI_HINT_Y);
    PkRect r = pk_window(0, 0, 240, 146, S(STR_MODELS_TITLE), PK_ICON_CHIP);
    pk_rect(r.x, r.y, r.w, r.h, PK_FACE);
    build_rows();
    ensure_visible();
    draw_tabs();
    draw_list();
    draw_footer();
    draw_msg();
    pk_taskbar(S(STR_HINT_MODELS), 0);
    s_dirty = 0;
}

void models_enter(void)
{
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    oam_shadow_reset();
    ui_clear_fixed();
    s_msg = 0; s_retry = 0; s_group_set = 0; s_top = 0;
#if TL_PRESENT
    {
        ModelRow *m = &s_items[LOCAL_IDX];
        static const char k_name[] = "stories260K", k_det[] = "story \302\267 260K", k_ep[] = "This GBA";
        cpy(m->name, sizeof m->name, (const u8 *)k_name, sizeof k_name - 1);
        cpy(m->detail, sizeof m->detail, (const u8 *)k_det, sizeof k_det - 1);
        cpy(s_provs[PROV_GBA].ep, sizeof s_provs[0].ep, (const u8 *)k_ep, sizeof k_ep - 1);
        s_provs[PROV_GBA].addr[0] = 0; m->prov = PROV_GBA; m->id = 0xFFFFFFFFu;
        m->flags = F_LOCAL | F_ONLINE | (g_local_model ? F_SEL : 0);
        if (g_local_model || !s_n) { s_cur = LOCAL_IDX; s_group = 0; }
    }
#endif
    s_was_session = link_state() == LBA_ST_SESSION;
    if (s_was_session) request();
    app_send_focus(7, 1);
    draw();
}

static void follow_current(void)
{
    if (s_group_set || s_cur >= s_n) return;
    s_group = item_group(&s_items[s_cur]);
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
        Prov pv;
        n = p[o]; if (o + 1 + n > len) return; cpy(pv.ep, sizeof pv.ep, p + o + 1, n); o += 1 + n;
        pv.addr[0] = 0;   // optional trailing str8 (design pass 2): provider host:port
        if (o < len) { n = p[o]; if (o + 1 + n <= len) cpy(pv.addr, sizeof pv.addr, p + o + 1, n); }
        m->prov = prov_slot(&pv);
        if (idx + 1 > s_n) s_n = (u8)(idx + 1);
        if ((m->flags & F_SEL) && !g_local_model) { s_cur = (u8)idx; follow_current(); }
        g_models_rx++;
        s_dirty = 1;
    } else if (type == LBA_T_MODEL_LIST_END && len >= 5) {
        u16 total = (u16)(p[0] | p[1] << 8);
        s_gen = (u16)(p[2] | p[3] << 8);
        s_scanning = p[4];
        if (!s_scanning) { s_n = (u8)(total < MAX_ITEMS ? total : MAX_ITEMS); if (s_cur >= s_n && s_cur != LOCAL_IDX) s_cur = 0; follow_current(); pick_default(); }
        s_dirty = 1;
    } else if (type == LBA_T_MODEL_SELECTED && len >= 7) {
        u8 st = p[0];
        if (st == 0) {
            u32 n = p[6]; if (7 + n > len) n = len - 7;
            app_set_title(p + 7, n);
            g_local_model = 0;
            g_model_selected++;
            if (app_scene() == SCENE_MODELS) app_set_scene(SCENE_CHAT);
        } else { s_msg = 2; s_dirty = 1; }
    }
}

// Move the cursor to the next / previous model row; redraws only the two rows.
static void move(int d)
{
    if (s_sel_row < 0) return;
    int i = s_sel_row + d;
    while (i >= 0 && i < s_nrows && s_rows[i].kind != R_MODEL) i += d;
    if (i < 0 || i >= s_nrows) { sound_play(SND_BUZZ); return; }
    sound_play(SND_CURSOR);
    int old = s_sel_row, old_top = s_top;
    s_cur = s_rows[i].item;
    s_sel_row = (s16)i;
    ensure_visible();
    if (s_top != old_top) { s_dirty = 1; return; }
    draw_row(old);
    draw_row(i);
}

void models_update(void)
{
    bool sess = link_state() == LBA_ST_SESSION;
    if (sess != s_was_session) { s_was_session = sess; if (sess) request(); s_dirty = 1; }
    // MODEL_LIST_REQ timeout: 120 f, one retry (§8.8.11)
    if (sess && !s_n && !s_scanning && s_retry < 1 && g_frame - s_req_frame > 120) { s_retry++; request(); }
    if (sess && s_scanning && g_frame - s_req_frame > 600 && s_retry < 2) { s_retry++; request(); }
    u16 rep = key_repeat() | key_hit(), hit = key_hit();
    if (rep & KEY_UP) move(-1);
    if (rep & KEY_DOWN) move(+1);
    if (hit & (KEY_L | KEY_R)) {
        u8 g = (hit & KEY_L) ? 0 : 1;
        if (g != s_group) { sound_play(SND_TAB); s_group = g; s_group_set = 1; s_top = 0; s_sel_row = -1; pick_default(); s_dirty = 1; }
    }
#if TL_PRESENT
    if ((hit & KEY_A) && s_cur == LOCAL_IDX && s_sel_row >= 0) {
        sound_play(SND_SELECT);
        g_local_model = 1;
        static const char k_t[] = "stories260K \302\267 GBA";
        app_set_title((const u8 *)k_t, sizeof k_t - 1);
        app_set_scene(SCENE_CHAT);
        return;
    }
#endif
    if ((hit & KEY_A) && s_n && sess && s_sel_row >= 0 && s_cur != LOCAL_IDX) {
        const ModelRow *m = &s_items[s_cur];
        u8 b[7] = { (u8)m->id, (u8)(m->id >> 8), (u8)(m->id >> 16), (u8)(m->id >> 24), (u8)s_gen, (u8)(s_gen >> 8), 0 };
        if (link_send(LBA_T_MODEL_SELECT, b, 7) == 0) { sound_play(SND_SELECT); s_msg = 3; s_sel_frame = g_frame; s_dirty = 1; }
    }
    if ((hit & KEY_START) && sess) { sound_play(SND_SELECT); link_send(LBA_T_MODEL_RESCAN, 0, 0); s_n = 0; s_scanning = 1; s_req_frame = g_frame; s_retry = 0; s_dirty = 1; request(); }
    if (hit & KEY_B) { app_set_scene(SCENE_CHAT); return; }
    if (hit & KEY_SELECT) { app_set_scene(SCENE_SETTINGS); return; }
    if (s_dirty) draw();
}
