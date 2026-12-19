// LLM Boy Advance - chat screen (spec §4.3, M4): log (BG0 ring in WIN0), input field,
// OSK (4 layers, 두벌식 automaton, kana preedit), PC input passthrough (INPUT_COMMIT/
// COMPOSE/KEY), CHAT_SEND through the offline queue, streaming blocks (LINE_PUT /
// STREAM_APPEND / BLOCK_END), STATUS chip, TURN_END, STOP (B held 30 f → "◼ stopped").
#include "app/app.h"
#include "link/link.h"
#include "text/ime.h"

#define IN_MAX        LINK_OQ_TEXT_MAX
#define STOP_HOLD_F   30
// Pocket OS chat window (design pass 2): window 0,0,240,146, interior x3..236 y15..142.
#define VIEW_Y        16
#define CHAT_VIEW_H   108            // log band 16..123, input field 126..141
#define CHAT_INPUT_Y  126
#define OSK_VIEW_H    35             // ~2 bubbles above the input while the OSK is open
#define OSK_INPUT_Y   52
#define IN_X          5
#define IN_W          230
#define IN_H          16
#define LOWER_Y       51             // first row repainted when the OSK opens/closes
#define PQ_BYTES      6144
#define CHAT_RESULT_ADDR 0x0203F400u
#define CHAT_MAGIC       0x4841424Cu   // "LBAH"

enum { ST_IDLE = 0, ST_CONNECTING = 1, ST_THINKING = 2, ST_STREAMING = 3, ST_STOPPING = 7 };

static u8  s_in[IN_MAX];
static u16 s_in_len;
static HangulState s_hs;
static u8  s_kana[64];
static u8  s_kana_len;
static u8  s_pc_pre[64];
static u8  s_pc_len;
static bool s_osk;
static bool s_active;            // chat scene is shown
// turn
static u16 s_turn, s_user_blk;
static int s_msg_id = -1;
static u8  s_busy, s_state, s_stop_sent, s_stopped_shown, s_b_long;
static u16 s_tps;
// incoming block
static u16 s_blk, s_li, s_ll;
static u8  s_blk_role, s_blk_skip, s_blk_first, s_blk_hist;
// pending log text (typewriter backpressure): records {role, flags, len lo, len hi, bytes}
EWRAM_BSS static u8 s_pq[PQ_BYTES];
static u32 s_pq_len;
static u8  s_hist_sent, s_focus_last = 0xFF, s_layer_last = 0xFF;
static u32 s_last_session;
static u8  s_m5;                 // test preview: APPROVE EDIT box shown (M5 shape, dummy data)

typedef struct ChatResult {
    u32 magic, version, frame, scene, link_state, models_rx, model_selected, turns_sent, accepts,
        turn_ends, last_reason, stops_sent, stopped_shown, blocks_rx, lines_rx, appends_rx, bytes_rx, status_rx, last_state,
        errors_rx, focus, osk_layer, input_len, commits_rx, compose_rx, hist_done, osk, reserved;
    char last_line[128];
    char title[128];
} ChatResult;
static ChatResult s_res;
extern u32 g_models_rx, g_model_selected;

// ------------------------------------------------------------------ pending queue
static void pq_push(u8 role, u8 flags, const u8 *s, u32 n)
{
    if (n > 1000) n = 1000;
    if (s_pq_len + 4 + n > PQ_BYTES) return;   // overflow: drop (host keeps history; HIST_REQ restores)
    u8 *e = s_pq + s_pq_len;
    e[0] = role; e[1] = flags; e[2] = (u8)n; e[3] = (u8)(n >> 8);
    for (u32 i = 0; i < n; i++) e[4 + i] = s[i];
    s_pq_len += 4 + n;
}
static void pq_push_str(u8 role, u8 flags, const char *s) { u32 n = 0; while (s[n]) n++; pq_push(role, flags, (const u8 *)s, n); }

static void pq_drain(void)
{
    while (s_pq_len >= 4) {
        u32 n = s_pq[2] | (u32)s_pq[3] << 8;
        if (chatlog_append(s_pq[0], s_pq[1], s_pq + 4, n) == MB_ST_FULL) return;
        if ((s_pq[1] & MB_APPEND_LINE_END) && s_pq[0] == MB_ROLE_MODEL && n) {
            u32 k = n < sizeof s_res.last_line - 1 ? n : sizeof s_res.last_line - 1;
            while (k && (s_pq[4 + k] & 0xC0) == 0x80) k--;
            for (u32 i = 0; i < k; i++) s_res.last_line[i] = (char)s_pq[4 + i];
            s_res.last_line[k] = 0;
        }
        u32 rec = 4 + n;
        for (u32 i = rec; i < s_pq_len; i++) s_pq[i - rec] = s_pq[i];
        s_pq_len -= rec;
    }
}

// ------------------------------------------------------------------ input field
static void flush_preedit(void)
{
    u8 b[8];
    int n = hangul_flush(&s_hs, b);
    for (int i = 0; i < n && s_in_len < IN_MAX; i++) s_in[s_in_len++] = b[i];
    for (u32 i = 0; i < s_kana_len && s_in_len < IN_MAX; i++) s_in[s_in_len++] = s_kana[i];
    s_kana_len = 0;
}
static void insert_bytes(const u8 *b, u32 n)
{
    if (s_in_len + n > IN_MAX) return;
    for (u32 i = 0; i < n; i++) s_in[s_in_len++] = b[i];
}
static void insert_cp(u32 cp) { u8 b[4]; insert_bytes(b, (u32)utf8_put(b, cp)); }
static void delete_last(u8 *buf, u16 *len)
{
    u32 n = *len;
    while (n && (buf[n - 1] & 0xC0) == 0x80) n--;
    if (n) n--;
    *len = (u16)n;
}

static int input_y(void) { return s_osk ? OSK_INPUT_Y : CHAT_INPUT_Y; }

static int cp_count(const u8 *p, u32 n) { int c = 0; for (u32 i = 0; i < n; i++) if ((p[i] & 0xC0) != 0x80) c++; return c; }

// Input field (d3_osk.png): white box, ink outline, shade inner top line, pencil icon, text,
// preedit as an amber block with an orange underline, blue caret, "n/max" counter.
static void draw_input(void)
{
    if (!s_active || s_m5) return;
    int y = input_y();
    pk_rect(IN_X, y, IN_W, IN_H, PK_WHITE);
    pk_frame(IN_X, y, IN_W, IN_H, PK_INK);
    pk_rect(IN_X + 1, y + 1, IN_W - 2, 1, PK_SHADE);
    u8 pm[4] = { PK_INK, PK_AMBER, PK_ORANGE, PK_ORANGE };
    pk_icon_map(PK_ICON_PENCIL, IN_X + 4, y + 4, pm);
    // composing text: hangul syllable, kana preedit or PC IME preedit
    u8 pb[72]; u32 pn = 0;
    u32 hp = hangul_preedit(&s_hs);
    if (hp) pn = (u32)utf8_put(pb, hp);
    for (u32 i = 0; i < s_kana_len && pn < sizeof pb; i++) pb[pn++] = s_kana[i];
    for (u32 i = 0; i < s_pc_len && pn < sizeof pb; i++) pb[pn++] = s_pc_pre[i];
    char cnt[12]; { int c = cp_count(s_in, s_in_len) + cp_count(pb, pn), m = IN_MAX, k = 0; char d[8]; int j = 0;
        do { d[j++] = (char)('0' + c % 10); c /= 10; } while (c); while (j) cnt[k++] = d[--j];
        cnt[k++] = '/'; do { d[j++] = (char)('0' + m % 10); m /= 10; } while (m); while (j) cnt[k++] = d[--j]; cnt[k] = 0; }
    int cw = pk_text_r(IN_X + IN_W - 4, y + 4, cnt, FONT_G7, PK_BEV);
    const int tx0 = IN_X + 15, avail = IN_W - 15 - cw - 10;
    TextStyle ink = { FONT_G9, PK_INK, 0, 0 };
    if (!s_in_len && !pn) {
        if (!s_osk) { TextStyle ph = { FONT_G9, PK_DARK, 0, 0 }; text_draw(CANVAS_FIXED, tx0, y + 2, S(STR_CHAT_PLACEHOLDER), &ph, avail); }
        else pk_rect(tx0, y + 3, 1, 11, PK_TITLE);
        return;
    }
    // show the tail that fits
    int pw = 0;
    { const u8 *q = pb, *e = pb + pn; while (q < e) pw += text_cp_width(utf8_next(&q, e), FONT_G9); }
    if (pn) pw += 2;
    const u8 *p = s_in, *end = s_in + s_in_len;
    int w = 0; { const u8 *q = p; while (q < end) w += text_cp_width(utf8_next(&q, end), FONT_G9); }
    while (p < end && w + pw > avail) { w -= text_cp_width(utf8_next(&p, end), FONT_G9); }
    int x = tx0;
    x += text_draw_n(CANVAS_FIXED, x, y + 2, (const char *)p, (u32)(end - p), &ink, 0);
    if (pn) {
        int x0 = x;
        pk_rect(x0, y + 2, pw, 12, PK_AMBER);
        text_draw_n(CANVAS_FIXED, x0 + 1, y + 2, (const char *)pb, pn, &ink, 0);
        pk_rect(x0, y + 14, pw, 1, PK_ORANGE);   // preedit underline
        x = x0 + pw;
    }
    pk_rect(x + 1, y + 3, 1, 11, PK_TITLE);
}

// Window title band: "CHAT · model" and the turn state chip (think / t/s / ▶ / stopping).
static void draw_chip(void)
{
    if (!s_active) return;
    char title[96]; u32 n = 0;
    const char *a = S(STR_STATUS_CHAT);
    while (*a && n < 40) title[n++] = *a++;
    if (g_title[0]) { title[n++] = ' '; title[n++] = (char)0xC2; title[n++] = (char)0xB7; title[n++] = ' '; for (const char *b = g_title; *b && n < sizeof title - 1; b++) title[n++] = *b; }
    title[n] = 0;
    char buf[24]; const char *t = 0;
    if (s_state == ST_THINKING) t = S(STR_CHIP_THINK);
    else if (s_state == ST_STREAMING && s_tps) {
        u32 a2 = s_tps / 10, b = s_tps % 10, i = 0;
        char d[6]; int k = 0; do { d[k++] = (char)('0' + a2 % 10); a2 /= 10; } while (a2 && k < 5);
        while (k) buf[i++] = d[--k];
        buf[i++] = '.'; buf[i++] = (char)('0' + b); buf[i++] = 't'; buf[i++] = '/'; buf[i++] = 's'; buf[i] = 0;
        t = buf;
    } else if (s_state == ST_STREAMING) t = "\342\226\266";
    else if (s_state == ST_STOPPING) t = "\342\227\274\342\200\246";
    else if (link_oq_count() && link_state() != LBA_ST_SESSION) t = S(STR_CHAT_QUEUED);
    int cw = t ? text_width(t, FONT_G7) + 6 : 0;
    pk_titlebar(2, 2, 236, 0, PK_ICON_SPARK, true);
    TextStyle st = { FONT_G7, PK_WHITE, 0, 0 };
    int lim = 222 - cw - (cw ? 4 : 0) - 14;
    text_draw(CANVAS_FIXED, 15, 3, title, &st, lim);
    text_draw(CANVAS_FIXED, 14, 3, title, &st, lim);
    if (t) pk_chip(222 - cw, 3, t, PK_DESK, PK_AMBER, PK_TITLE);
}

void chat_redraw_title(void) { draw_chip(); }

static void draw_hint(void)
{
    if (!s_active) return;
    if (s_m5) pk_taskbar("A yes  B no  R always", 0);
    else pk_taskbar(S(s_osk ? STR_HINT_OSK : s_busy ? STR_HINT_STREAMING : STR_HINT_CHAT), 0);
}

// M5 shape (test preview only): APPROVE EDIT? dialog with a 2-line diff and YES / NO buttons.
static void draw_approve(void)
{
    static const char *const k_always[3] = { "R \352\270\270\352\262\214=\355\225\255\354\203\201", "hold R=always", "R\351\225\267\346\212\274\343\201\227=\345\270\270\343\201\253" };
    PkRect d = pk_window(10, 84, 224, 58, "APPROVE EDIT?", PK_ICON_PENCIL);
    pk_rect(d.x + 1, d.y, d.w - 2, 20, PK_WHITE);
    pk_frame(d.x + 1, d.y, d.w - 2, 20, PK_BEV);
    pk_text(d.x + 4, d.y, "- let mut v = Vec::new();", FONT_MONO7, PK_RED, 0);
    pk_text(d.x + 4, d.y + 9, "+ buf.clear();", FONT_MONO7, PK_GREEN, 0);
    pk_text_r(d.x + d.w - 4, d.y + 9, "main.rs +3 -5", FONT_G7, PK_BEV);
    pk_button(d.x + 1, d.y + 22, 66, "YES", "A", true);
    pk_button(d.x + 70, d.y + 22, 60, "NO", "B", false);
    pk_text(d.x + 136, d.y + 25, k_always[g_set.lang < 3 ? g_set.lang : 1], FONT_G7, PK_DARK, d.w - 138);
}

// Rows LOWER_Y..144 of the window: interior, input field, OSK panel (or approval box).
static void draw_lower(void)
{
    pk_rect(2, LOWER_Y, 236, 143 - LOWER_Y, PK_FACE);
    pk_rect(1, 144, 238, 1, PK_BEV);
    pk_rect(3, LOWER_Y, 234, 142 - LOWER_Y, PK_WHITE);
    pk_rect(3, LOWER_Y, 1, 142 - LOWER_Y, PK_BEV);
    pk_rect(236, LOWER_Y, 1, 142 - LOWER_Y, PK_BEV);
    pk_rect(3, 142, 234, 1, PK_BEV);
    if (s_m5) { chatlog_set_view(VIEW_Y, 84 - VIEW_Y - 2); draw_approve(); }
    else if (s_osk) { chatlog_set_view(VIEW_Y, OSK_VIEW_H); osk_open(); }
    else chatlog_set_view(VIEW_Y, CHAT_VIEW_H);
    draw_input();
    draw_hint();
}

static void layout(void)
{
    ui_clear_fixed();
    PkRect r = pk_window(0, 0, 240, 146, 0, PK_ICON_SPARK);
    pk_rect(r.x, r.y, r.w, r.h, PK_WHITE);
    pk_frame(r.x, r.y, r.w, r.h, PK_BEV);
    draw_chip();
    draw_lower();
}

void app_send_focus(u8 focus, u8 screen)
{
    u8 layer = osk_layer();
    if (focus == s_focus_last && layer == s_layer_last) return;
    if (link_state() != LBA_ST_SESSION) return;
    u8 p[8] = { focus, screen, layer, (u8)((osk_shift() ? 1 : 0) | (hangul_preedit(&s_hs) || s_kana_len ? 8 : 0)), (u8)s_in_len, (u8)(s_in_len >> 8), 0, 4 };
    if (link_send(LBA_T_FOCUS, p, 8) == 0) { s_focus_last = focus; s_layer_last = layer; }
}

void chat_enter(void)
{
    s_active = true;
    s_m5 = 0;
    oam_shadow_reset();
    g_regs.dispcnt |= DCNT_BG0 | DCNT_WIN0;
    layout();
    s_focus_last = 0xFF;
    app_send_focus(s_osk ? 2 : 1, 2);
}

static void set_osk(bool on)
{
    if (on == s_osk) return;
    if (!on) flush_preedit();
    s_osk = on;
    draw_lower();     // ~360 tiles (3 VBlanks) instead of the whole canvas
    app_send_focus(on ? 2 : 1, 2);
}

void chat_preview_m5(void)
{
    if (app_scene() != SCENE_CHAT) return;
    chatlog_append_tool("src/main.rs");
    s_osk = false;
    s_m5 = 1;
    draw_lower();
}

static void send_message(void)
{
    flush_preedit();
    if (!s_in_len || s_busy) { draw_input(); return; }
    int id = link_chat_send(s_in, s_in_len);
    if (id < 0) return;                              // offline queue full: keep the draft
    s_msg_id = id;
    pq_push(MB_ROLE_USER, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, s_in, s_in_len);   // local echo
    s_res.turns_sent++;
    s_in_len = 0;
    s_stop_sent = 0; s_stopped_shown = 0;
    s_state = ST_CONNECTING;
    if (s_osk) set_osk(false); else draw_input();
    draw_chip();
}

static void backspace(void)
{
    u32 pre;
    if (s_pc_len) return;                            // PC IME owns its preedit
    if (osk_layer() == OSK_KO && hangul_backspace(&s_hs, &pre)) { draw_input(); return; }
    if (s_kana_len) { u16 l = s_kana_len; delete_last(s_kana, &l); s_kana_len = (u8)l; draw_input(); return; }
    delete_last(s_in, &s_in_len);
    draw_input();
}

static void osk_key(const OskKey *k)
{
    u8 layer = osk_layer();
    if (layer == OSK_KO && k->cp >= 0x3131 && k->cp <= 0x3163) {
        u8 b[16]; u32 pre;
        int n = hangul_input(&s_hs, k->cp, b, &pre);
        insert_bytes(b, (u32)n);
        if (osk_shift() == 1) osk_shift_used();
    } else if (layer == OSK_KANA) {
        if (k->kind) {
            if (s_kana_len) {
                const u8 *p = s_kana, *e = s_kana + s_kana_len, *last = p;
                u32 cp = 0;
                while (p < e) { last = p; cp = utf8_next(&p, e); }
                u32 m = kana_modify(cp, k->kind);
                s_kana_len = (u8)(last - s_kana);
                s_kana_len = (u8)(s_kana_len + utf8_put(s_kana + s_kana_len, m));
            }
        } else if (s_kana_len + 4u < sizeof s_kana) {
            s_kana_len = (u8)(s_kana_len + utf8_put(s_kana + s_kana_len, k->cp));
        }
    } else {
        flush_preedit();
        insert_cp(k->cp);
        osk_shift_used();
    }
    draw_input();
}

void chat_update(void)
{
    u16 hit = key_hit(), rep = key_repeat() | hit, held = key_held();
    // STOP: B held 30 frames while a turn runs (spec 8.9.2), OSK closed or input empty
    if (s_busy && (held & KEY_B) && key_held_frames(KEY_B) >= STOP_HOLD_F && !s_stop_sent && (!s_osk || !s_in_len)) {
        u8 p[5] = { (u8)s_turn, (u8)(s_turn >> 8), 0, 0, 0 };
        if (link_send(LBA_T_STOP, p, 5) == 0) { s_stop_sent = 1; s_res.stops_sent++; s_state = ST_STOPPING; s_b_long = 1; draw_chip(); }
    }
    if (key_released() & KEY_B) { bool was_long = s_b_long; s_b_long = 0; if (was_long) return; }
    if (s_m5) {
        if (hit & (KEY_A | KEY_B)) { s_m5 = 0; draw_lower(); }
        return;
    }
    if (s_osk) {
        OskKey k;
        u8 layer0 = osk_layer();
        if (osk_update(&k)) {
            switch (k.kind) {
            case OSK_K_BS:      backspace(); break;
            case OSK_K_SPACE:   if (s_kana_len || hangul_preedit(&s_hs)) flush_preedit(); else insert_cp(' '); draw_input(); break;
            case OSK_K_SEND:    send_message(); return;
            case OSK_K_LAYER:   if (osk_layer() != layer0) { flush_preedit(); draw_input(); app_send_focus(2, 2); } break;
            case OSK_K_REPLACE: flush_preedit(); delete_last(s_in, &s_in_len); insert_cp(k.cp); draw_input(); break;
            default:            osk_key(&k); break;
            }
        }
        if (rep & KEY_B) { if (!s_in_len && !hangul_preedit(&s_hs) && !s_kana_len && (hit & KEY_B)) { set_osk(false); return; } if (!s_busy || key_held_frames(KEY_B) < 16) backspace(); }
        if (hit & KEY_L) { osk_toggle_shift(); }
        if (hit & KEY_R) { if (s_kana_len || hangul_preedit(&s_hs)) flush_preedit(); else insert_cp(' '); draw_input(); }
        if (hit & KEY_SELECT) { flush_preedit(); osk_next_layer(); draw_input(); app_send_focus(2, 2); }
        if (hit & KEY_START) send_message();
        return;
    }
    int line = font_cut(g_set.cut)->line_px;
    if (rep & KEY_UP) chatlog_scroll(line);
    if (rep & KEY_DOWN) chatlog_scroll(-line);
    if (hit & KEY_A) { set_osk(true); return; }
    if (hit & KEY_START) send_message();
    if (hit & KEY_SELECT) { s_active = false; app_set_scene(SCENE_SETTINGS); return; }
    if ((key_released() & KEY_B) && !s_busy) { s_active = false; app_set_scene(SCENE_MODELS); }
}

// ------------------------------------------------------------------ packets
static u8 wire_role(u8 r)
{
    switch (r) { case 0: return MB_ROLE_MODEL; case 1: return MB_ROLE_USER; case 3: return MB_ROLE_CODE; default: return MB_ROLE_SYSTEM; }
}
static void close_open_line(void)
{
    if (s_ll) { pq_push(s_blk_role, MB_APPEND_LINE_END, 0, 0); s_ll = 0; s_li++; }
}
static void show_stopped(void)
{
    if (s_stopped_shown) return;
    close_open_line();
    pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, S(STR_CHAT_STOPPED));
    s_stopped_shown = 1; s_res.stopped_shown++;
}

void chat_on_packet(u8 type, const u8 *p, u16 len)
{
    switch (type) {
    case LBA_T_CHAT_ACCEPT:
        if (len < 7) return;
        if ((int)(p[0] | p[1] << 8) != s_msg_id) return;
        s_res.accepts++;
        if (p[2] == 0) { s_turn = (u16)(p[3] | p[4] << 8); s_user_blk = (u16)(p[5] | p[6] << 8); s_busy = 1; s_state = ST_THINKING; draw_hint(); }
        else if (p[2] == 1) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, "bridge busy: wait for the answer");
        else if (p[2] == 2) { pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, "no model selected: B \342\206\222 models"); s_state = ST_IDLE; }
        draw_chip();
        break;
    case LBA_T_BLOCK_BEGIN:
        if (len < 8) return;
        close_open_line();
        s_blk = (u16)(p[2] | p[3] << 8);
        s_blk_skip = (p[7] & 0x04) && s_blk == s_user_blk;     // replaces our local echo (same wrap, T4)
        s_blk_hist = p[7] & 0x01;
        s_blk_role = p[6] == 0 ? MB_ROLE_USER : p[6] == 1 ? MB_ROLE_MODEL : MB_ROLE_SYSTEM;
        s_blk_first = 1; s_li = 0; s_ll = 0;
        s_res.blocks_rx++;
        break;
    case LBA_T_LINE_PUT: {
        if (len < 11) return;
        if ((u16)(p[2] | p[3] << 8) != s_blk || s_blk_skip) return;
        u32 nr = p[9], o = 10 + 3 * nr;
        if (o >= len) return;
        u32 n = p[o]; if (o + 1 + n > len) return;
        u8 f = MB_APPEND_LINE_END | (s_blk_first ? MB_APPEND_NEW_TURN : 0) | (s_blk_hist ? MB_APPEND_INSTANT : 0);
        pq_push(wire_role(p[6]), f, p + o + 1, n);
        s_blk_first = 0; s_res.lines_rx++;
        break;
    }
    case LBA_T_STREAM_APPEND: {
        if (len < 10) return;
        if ((u16)(p[2] | p[3] << 8) != s_blk || s_blk_skip) return;
        u16 li = (u16)(p[4] | p[5] << 8);
        u32 off = p[6]; u8 fl = p[7]; u32 nr = p[8], o = 9 + 3 * nr;
        if (o >= len) return;
        u32 n = p[o]; if (o + 1 + n > len) return;
        const u8 *t = p + o + 1;
        if (li < s_li) return;                                      // old line: duplicate
        if (li > s_li) { close_open_line(); s_li = li; s_ll = 0; }
        if (off > s_ll) return;                                     // gap (not on the normal path)
        u32 skip = s_ll - off; if (skip >= n && !(fl & 1)) return;
        if (skip > n) skip = n;
        u8 f = (s_blk_first ? MB_APPEND_NEW_TURN : 0) | ((fl & 1) ? MB_APPEND_LINE_END : 0);
        pq_push(s_blk_role, f, t + skip, n - skip);
        s_blk_first = 0;
        s_ll = (u16)(s_ll + n - skip);
        if (fl & 1) { s_li++; s_ll = 0; s_res.lines_rx++; }
        s_res.appends_rx++; s_res.bytes_rx += n - skip;
        if (s_state != ST_STOPPING) { s_state = ST_STREAMING; }
        break;
    }
    case LBA_T_BLOCK_END:
        if (len < 7 || (u16)(p[2] | p[3] << 8) != s_blk) return;
        if (!s_blk_skip) close_open_line();
        if (p[6] & 0x01) show_stopped();
        if (p[6] & 0x02) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, "[interrupted]");
        s_blk = 0;
        break;
    case LBA_T_TURN_END:
        if (len < 3) return;
        s_res.turn_ends++; s_res.last_reason = p[2];
        if (p[2] == 2) show_stopped();
        s_busy = 0; s_state = ST_IDLE; s_tps = 0; s_stop_sent = 0;
        draw_chip(); draw_hint();
        break;
    case LBA_T_STATUS:
        if (len < 9) return;
        s_res.status_rx++;
        if ((u16)(p[0] | p[1] << 8) == s_turn || !s_turn) {
            u8 st = p[2];
            if (s_state != ST_STOPPING || st == ST_IDLE) s_state = st == 8 ? ST_IDLE : st;
            s_tps = (u16)(p[7] | p[8] << 8);
            s_res.last_state = st;
            draw_chip();
        }
        break;
    case LBA_T_ERROR: {
        if (len < 12) return;
        u32 o = 9; u32 n = p[o]; o += 1 + n; if (o >= len) return;   // skip source
        n = p[o]; if (o + 1 + n > len) return;
        u8 b[160]; u32 k = 0;
        b[k++] = '!'; b[k++] = ' ';
        for (u32 i = 0; i < n && k < sizeof b; i++) b[k++] = p[o + 1 + i];
        close_open_line();
        pq_push(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, b, k);
        s_res.errors_rx++;
        break;
    }
    case LBA_T_INPUT_COMMIT: {
        if (len < 6) return;
        u32 n = p[5]; if (6 + n > len) return;
        flush_preedit();
        s_pc_len = 0;
        insert_bytes(p + 6, n);
        s_res.commits_rx++;
        draw_input();
        break;
    }
    case LBA_T_INPUT_COMPOSE: {
        if (len < 4) return;
        u32 n = p[3]; if (4 + n > len || n > sizeof s_pc_pre) return;
        for (u32 i = 0; i < n; i++) s_pc_pre[i] = p[4 + i];
        s_pc_len = (u8)n;
        s_res.compose_rx++;
        draw_input();
        break;
    }
    case LBA_T_KEY:
        if (len < 1) return;
        if (p[0] == 0x08) { s_pc_len = 0; backspace(); }
        else if (p[0] == 0x0D) send_message();
        break;
    case LBA_T_CONV_RESET:
        chatlog_clear(); s_pq_len = 0;
        break;
    case LBA_T_HIST_DONE:
        s_res.hist_done++;
        break;
    case LBA_T_STATE_SYNC:
        if (len >= 5 && p[4] == 0 && s_busy) { s_busy = 0; s_state = ST_IDLE; draw_chip(); draw_hint(); }
        break;
    default: break;
    }
}

void chat_net_update(void)
{
    if (app_scene() != SCENE_CHAT) s_active = false;
    pq_drain();
    u32 sess = link_state() == LBA_ST_SESSION ? link_stats()->sessions : 0;
    if (sess && sess != s_last_session) {
        s_last_session = sess; s_hist_sent = 0; s_focus_last = 0xFF;
        link_set_caps(g_set.cut, g_set.lang);
        if (s_active) app_send_focus(s_osk ? 2 : 1, 2);
    }
    if (sess && !s_hist_sent && chatlog_empty() && !s_pq_len) {
        u8 h[7] = { 1, 0, 0, 0, 40, 0, 0 };
        if (link_send(LBA_T_HIST_REQ, h, 7) == 0) s_hist_sent = 1;
    }
    if (!sess && s_busy && link_state() != LBA_ST_RESYNC) { /* keep busy until STATE_SYNC */ }
    link_set_caps(g_set.cut, g_set.lang);
}

void chat_publish(void)
{
    volatile ChatResult *r = (volatile ChatResult *)CHAT_RESULT_ADDR;
    s_res.version = 1; s_res.frame = g_frame; s_res.scene = app_scene(); s_res.link_state = link_state();
    s_res.models_rx = g_models_rx; s_res.model_selected = g_model_selected; s_res.focus = s_focus_last;
    s_res.osk_layer = osk_layer(); s_res.input_len = s_in_len; s_res.osk = s_osk;
    u32 k = 0; while (g_title[k] && k < sizeof s_res.title - 1) { s_res.title[k] = g_title[k]; k++; } s_res.title[k] = 0;
    const u32 *src = (const u32 *)&s_res;
    volatile u32 *dst = (volatile u32 *)r;
    for (u32 i = 1; i < sizeof s_res / 4; i++) dst[i] = src[i];
    dst[0] = CHAT_MAGIC;
}
