// LLM Boy Advance - chat screen (spec §4.3, M4): log (BG0 ring in WIN0), input field,
// OSK (4 layers, 두벌식 automaton, kana preedit), PC input passthrough (INPUT_COMMIT/
// COMPOSE/KEY), CHAT_SEND through the offline queue, streaming blocks (LINE_PUT /
// STREAM_APPEND / BLOCK_END), STATUS chip, TURN_END, STOP (B held 30 f → "◼ stopped").
// M5: approval sheet (APPROVAL_REQ/PART → DECISION, spec §4.7), tool cards (CARD_UPSERT),
// thought blocks, Start menu (SELECT: Mode / New chat / Session rules / Settings).
#include "core/sound.h"
#include "app/app.h"
#include "link/link.h"
#include "llm/tinyllm.h"
#include <tonc_memmap.h>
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
static u8  s_kana[100];          // M6: 32 kana (spec §4.4.5 preedit max)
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
static u8  s_blk_role, s_blk_skip, s_blk_first, s_blk_hist, s_blk_kind;
// pending log text (typewriter backpressure): records {role, flags, len lo, len hi, bytes}
EWRAM_BSS static u8 s_pq[PQ_BYTES];
static u32 s_pq_len;
static u8  s_hist_sent, s_focus_last = 0xFF, s_layer_last = 0xFF;
static u32 s_last_session;
static u8  s_m5;                 // approval sheet / Start menu / rules list owns the lower area
static void draw_lower(void);
static void draw_hint(void);
static void draw_chip(void);

// ------------------------------------------------------------------ M5 approval sheet
#define AP_LOCK_F     18
#define AP_HOLD_HIGH  30
#define AP_HOLD_R     45
#define AP_TGT_MAX    240
#define AP_PREV_N     4
#define AP_ROW_MAX    100
enum { AP_NONE, AP_RECEIVING, AP_LOCKED, AP_ARMED, AP_SENT };
enum { M5_OFF, M5_SHEET, M5_MENU, M5_RULES, M5_CONFIRM, M5_KANJI, M5_CHATS, M5_CVACT, M5_CVDEL };
typedef struct Appr {
    u32 req, crc;
    u8  hash[8];
    u8  kind, risk, flags, qpos, qlen, nparts, got, state;
    u16 card, view, frames, lock, a_hold, r_hold;
    u16 eject;                       // keys held when the sheet (re)opened: ignored until released
    u8  viewed, full, a_fresh, r_fresh, preview, had_session;
    u16 full_off, full_total;
    char title[48], scope[48];
    u8  tgt[AP_TGT_MAX]; u16 tn;
    u8  prev[AP_PREV_N][72]; u8 pl[AP_PREV_N], pk[AP_PREV_N]; u8 pn;
    char fact[96]; u8 fn;
    char why[64]; u8 wn;
    u8  rows[6][AP_ROW_MAX]; u8 rl[6], rk[6];
} Appr;
EWRAM_BSS static Appr s_ap;
static u32 s_ap_sent, s_ap_results, s_ap_cancels, s_ap_rejected;
static u8  s_menu_i;
static u8  s_rule_n, s_rule_total, s_rule_i;
static u16 s_rule_id[8]; static u8 s_rule_kind[8]; static char s_rule_lab[8][40];

static u32 crc32_upd(u32 c, const u8 *p, u32 n)
{
    c = ~c;
    for (u32 i = 0; i < n; i++) { c ^= p[i]; for (int k = 0; k < 8; k++) c = (c >> 1) ^ (0xEDB88320u & (0u - (c & 1))); }
    return ~c;
}


typedef struct ChatResult {
    u32 magic, version, frame, scene, link_state, models_rx, model_selected, turns_sent, accepts,
        turn_ends, last_reason, stops_sent, stopped_shown, blocks_rx, lines_rx, appends_rx, bytes_rx, status_rx, last_state,
        errors_rx, focus, osk_layer, input_len, commits_rx, compose_rx, hist_done, osk, reserved,
        cards_rx, approvals_rx, appr_sent, appr_results, appr_cancels, appr_rejected, appr_state, mode;
    char last_line[128];
    char title[128];
    u32 kanji_queries, kanji_commits, kanji_open, conv_items, conv_opens, conv_resets, offline_shown, lang;   // M6
} ChatResult;
static ChatResult s_res;
extern u32 g_models_rx, g_model_selected;

// ------------------------------------------------------------------ M6 conversation list
#define CV_MAX 16
typedef struct CvItem { u16 id; u8 flags; char title[100]; char model[28]; } CvItem;
EWRAM_BSS static CvItem s_cv[CV_MAX];
static u8 s_cv_n, s_cv_total = 0xFF, s_cv_i, s_cv_top;
// List actions (START/R on an item): Open / Rename / Delete. Rename edits the title in the OSK
// (the chat draft is stashed meanwhile), ≤ REN_MAX code points → CONV_RENAME. Delete asks
// first and needs A held CV_DEL_HOLD frames (HIGH approval style) → CONV_DELETE.
#define REN_MAX     24
#define CV_DEL_HOLD 30
static u8  s_act_i, s_del_fresh;
static u16 s_del_hold;
static bool s_ren;
static u16 s_ren_id;
EWRAM_BSS static u8 s_ren_stash[IN_MAX];
static u16 s_ren_stash_len;
static u8 s_offline_drawn, s_force_offline;
static bool chat_offline(void)
{
    if (s_force_offline) return true;
    if (g_local_model) return false;
    return link_state() != LBA_ST_SESSION && link_stats()->sessions > 0;
}
static StrId mode_str(u8 m) { static const StrId k[4] = { STR_MODE_CHAT, STR_MODE_AGENT, STR_MODE_AGENT_EDIT, STR_MODE_PLAN }; return k[m & 3]; }

// ------------------------------------------------------------------ pending queue
#define PQ_CARD 0x80   // record = packed tool card (chatlog_card)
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
        if (s_pq[0] == PQ_CARD) chatlog_card(s_pq + 4, n);
        else if (chatlog_append(s_pq[0], s_pq[1], s_pq + 4, n) == MB_ST_FULL) return;
        if (s_busy && n && (s_pq[0] == MB_ROLE_MODEL || s_pq[0] == MB_ROLE_CODE)) sound_play(SND_TICK);   // All only, 8f rule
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
static int cp_count(const u8 *p, u32 n);
static void insert_bytes(const u8 *b, u32 n)
{
    if (s_in_len + n > IN_MAX) return;
    if (s_ren && cp_count(s_in, s_in_len) + cp_count(b, n) > REN_MAX) { sound_play(SND_BUZZ); return; }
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
    if (!s_active || (s_m5 && s_m5 != M5_KANJI)) return;
    int y = input_y();
    pk_rect(IN_X, y, IN_W, IN_H, PK_WHITE);
    pk_frame(IN_X, y, IN_W, IN_H, PK_INK);
    pk_rect(IN_X + 1, y + 1, IN_W - 2, 1, PK_SHADE);
    u8 pm[4] = { PK_INK, PK_AMBER, PK_ORANGE, PK_ORANGE };
    pk_icon_map(PK_ICON_PENCIL, IN_X + 4, y + 4, pm);
    // composing text: hangul syllable, kana preedit or PC IME preedit
    u8 pb[180]; u32 pn = 0;
    u32 hp = hangul_preedit(&s_hs);
    if (hp) pn = (u32)utf8_put(pb, hp);
    u32 kv_len = 0, kv_cons = 0; const u8 *kv = s_m5 == M5_KANJI ? kanji_preview(&kv_len, &kv_cons) : 0;
    if (kv) {   // focused candidate replaces the consumed kana (spec §4.4.6 inline preview)
        for (u32 i = 0; i < kv_len && pn < sizeof pb; i++) pb[pn++] = kv[i];
        const u8 *q = s_kana, *e = s_kana + s_kana_len; for (u32 i = 0; i < kv_cons && q < e; i++) utf8_next(&q, e);
        while (q < e && pn < sizeof pb) pb[pn++] = *q++;
    } else
    for (u32 i = 0; i < s_kana_len && pn < sizeof pb; i++) pb[pn++] = s_kana[i];
    for (u32 i = 0; i < s_pc_len && pn < sizeof pb; i++) pb[pn++] = s_pc_pre[i];
    char cnt[12]; { int c = cp_count(s_in, s_in_len) + cp_count(pb, pn), m = s_ren ? REN_MAX : IN_MAX, k = 0; char d[8]; int j = 0;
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
    else if (chat_offline()) t = S(STR_CHIP_OFFLINE);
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
    if (s_m5 == M5_SHEET) pk_taskbar(S(s_ap.full ? STR_HINT_APPR_FULL : s_ap.risk >= 3 ? STR_HINT_APPR_HIGH : STR_HINT_APPR), 0);
    else if (s_m5 == M5_MENU) pk_taskbar(S(STR_HINT_MENU), 0);
    else if (s_m5 == M5_RULES) pk_taskbar(S(STR_HINT_RULES), 0);
    else if (s_m5 == M5_CONFIRM) pk_taskbar(S(STR_HINT_CONFIRM), 0);
    else if (s_m5 == M5_KANJI) pk_taskbar(S(STR_HINT_IME_SHEET), 0);
    else if (s_m5 == M5_CHATS) pk_taskbar(S(STR_HINT_CHATS), 0);
    else if (s_m5 == M5_CVACT) pk_taskbar(S(STR_HINT_CHAT_ACT), 0);
    else if (s_m5 == M5_CVDEL) pk_taskbar(S(STR_HINT_CHAT_DEL), 0);
    else if (s_osk && s_ren) pk_taskbar(S(STR_HINT_RENAME), 0);
    else pk_taskbar(S(s_osk ? (osk_layer() == OSK_KANA ? STR_HINT_OSK_KANA : STR_HINT_OSK) : s_busy ? STR_HINT_STREAMING : chat_offline() ? STR_HINT_CHAT_OFFLINE : STR_HINT_CHAT), 0);
}

// Approval sheet (spec §4.7 in the Pocket look of d3_chat.png): window 2,30,236,112.
// Title row (tag chip + question + queue), TARGET (2 rows, full path/command/URL, wraps),
// PAYLOAD inset (4 mono rows: diff / $ command / URL), FACTS row, buttons + hold bar.
#define SH_X 2
#define SH_Y 30
#define SH_W 236
#define SH_H 112
static const char *const k_tag[5] = { "EDIT", "WRITE", "RUN", "FETCH", "READ" };
static const char *const k_q[5] = { "Edit this file?", "Write this file?", "Run this command?", "Fetch this URL?", "Read this file?" };
static const StrId k_wt[5] = { STR_APPROVAL_TITLE_EDIT, STR_APPROVAL_TITLE_WRITE, STR_APPROVAL_TITLE_RUN, STR_APPROVAL_TITLE_FETCH, STR_APPROVAL_TITLE_READ };

static void sheet_buttons(void)
{
    const int y = SH_Y + SH_H - 17;
    pk_rect(SH_X + 3, y, SH_W - 6, 14, PK_FACE);
    bool armed = s_ap.state == AP_ARMED;
    bool view_first = (s_ap.flags & 0x08) && !s_ap.viewed;
    const char *al = S(view_first ? STR_APPROVAL_VIEW_FIRST : s_ap.risk >= 3 ? STR_APPROVAL_HOLD : STR_APPROVAL_ALLOW);
    pk_button(SH_X + 4, y, 66, al, "A", armed && !view_first);
    pk_button(SH_X + 73, y, 56, S(STR_APPROVAL_DENY), "B", false);
    bool r_ok = armed && (s_ap.flags & 0x01) && s_ap.scope[0] && s_ap.risk < 3;
    if (r_ok) {
        // scope label as sent; too wide → cut at a UTF-8 boundary with "…" (full text in SELECT view)
        char lab[52]; u32 n = 0;
        for (const char *q = s_ap.scope; *q && n < 47; q++) lab[n++] = *q;
        lab[n] = 0;
        while (n > 1 && text_width(lab, FONT_G7) > SH_W - 136 - 20) {
            do { n--; } while (n && ((u8)lab[n] & 0xC0) == 0x80);
            lab[n] = (char)0xE2; lab[n + 1] = (char)0x80; lab[n + 2] = (char)0xA6; lab[n + 3] = 0;
        }
        pk_button(SH_X + 132, y, SH_W - 136, lab, "R", false);
    }
    else { pk_button(SH_X + 132, y, SH_W - 136, "\342\200\224", "R", false); pk_rect(SH_X + 150, y + 7, SH_W - 160, 1, PK_DARK); }
    // hold bars (2px under the button being held)
    pk_rect(SH_X + 4, y + 14, SH_W - 8, 1, PK_FACE);
    if (s_ap.risk >= 3 && s_ap.a_hold) pk_rect(SH_X + 4, y + 14, 66 * (s_ap.a_hold > AP_HOLD_HIGH ? AP_HOLD_HIGH : s_ap.a_hold) / AP_HOLD_HIGH, 1, PK_RED);
    if (s_ap.r_hold) pk_rect(SH_X + 132, y + 14, (SH_W - 136) * (s_ap.r_hold > AP_HOLD_R ? AP_HOLD_R : s_ap.r_hold) / AP_HOLD_R, 1, PK_AMBER);
}

static void sheet_body(PkRect d)
{
    // TARGET (wrapped, never cut: 2 rows; longer → "SELECT view full")
    pk_rect(d.x, d.y + 11, d.w, 20, PK_FACE);
    if (s_ap.state == AP_RECEIVING) { pk_text(d.x + 2, d.y + 11, "\342\200\223", FONT_G7, PK_DARK, 0); }
    else {
        TextStyle t = { FONT_G7, PK_INK, 0, 0 };
        int h = text_draw_wrapped(CANVAS_FIXED, d.x + 2, d.y + 11, d.w - 4, 18, s_ap.tgt, s_ap.tn, &t);
        (void)h;
    }
    // PAYLOAD inset: 4 mono rows
    const int py = d.y + 31;
    pk_rect(d.x + 1, py, d.w - 2, 38, PK_WHITE);
    pk_frame(d.x + 1, py, d.w - 2, 38, PK_BEV);
    if (s_ap.full) {
        for (int i = 0; i < 4 && i < 6; i++) {
            if (!s_ap.rl[i] && s_ap.full_off + i >= s_ap.full_total) continue;
            u8 k = s_ap.rk[i], c = k == 1 ? PK_GREEN : k == 2 ? PK_RED : k == 3 ? PK_TITLE : PK_INK;
            TextStyle ms = { FONT_MONO7, c, 0, 0 };
            text_draw_n(CANVAS_FIXED, d.x + 4, py + 1 + i * 9, (const char *)s_ap.rows[i], s_ap.rl[i], &ms, d.w - 8);
        }
        char pos[24]; u32 a = s_ap.full_off + 1, n = 0; char t[8]; int j = 0;
        do { t[j++] = (char)('0' + a % 10); a /= 10; } while (a); while (j) pos[n++] = t[--j];
        pos[n++] = '/'; a = s_ap.full_total; do { t[j++] = (char)('0' + a % 10); a /= 10; } while (a); while (j) pos[n++] = t[--j]; pos[n] = 0;
        pk_text_r(d.x + d.w - 3, py + 28, pos, FONT_G7, PK_BEV);
    } else if (s_ap.state != AP_RECEIVING && !s_ap.pn) {
        TextStyle ms = { FONT_MONO7, PK_INK, 0, 0 };
        text_draw_n(CANVAS_FIXED, d.x + 4, py + 1, (const char *)s_ap.tgt, s_ap.tn, &ms, d.w - 8);
        TextStyle ds = { FONT_MONO7, PK_DARK, 0, 0 };
        if (s_ap.kind == 3) text_draw(CANVAS_FIXED, d.x + 4, py + 10, "GET Â· no cookies", &ds, d.w - 8);
    } else if (s_ap.state != AP_RECEIVING) {
        for (int i = 0; i < s_ap.pn && i < 4; i++) {
            u8 k = s_ap.pk[i], c = k == 1 ? PK_GREEN : k == 2 ? PK_RED : PK_INK;
            if (k == 1 || k == 2) pk_rect(d.x + 2, py + 1 + i * 9, d.w - 4, 9, k == 1 ? PK_SHADE : PK_CYAN);
            TextStyle ms = { FONT_MONO7, c, 0, 0 };
            int px = d.x + 4;
            if (k == 3) px += text_draw(CANVAS_FIXED, px, py + 1 + i * 9, "$ ", &ms, 0);
            text_draw_n(CANVAS_FIXED, px, py + 1 + i * 9, (const char *)s_ap.prev[i], s_ap.pl[i], &ms, d.x + d.w - 4 - px);
        }
    }
    // FACTS (risk reasons in red for R3, otherwise dim)
    pk_rect(d.x, d.y + 69, d.w, 10, PK_FACE);
    // FACTS: R3 leads with "RISK HIGH: <reasons>" (del); then the facts (dim)
    int fx = d.x + 2;
    if (s_ap.risk >= 3) {
        TextStyle rs = { FONT_G7, PK_RED, 0, 0 };
        fx += text_draw(CANVAS_FIXED, fx, d.y + 69, "RISK HIGH: ", &rs, d.w - 4);
        fx += text_draw_n(CANVAS_FIXED, fx, d.y + 69, s_ap.why, s_ap.wn, &rs, d.x + d.w - 2 - fx) + 4;
    }
    TextStyle fs = { FONT_G7, PK_DARK, 0, 0 };
    if (fx < d.x + d.w - 12) text_draw_n(CANVAS_FIXED, fx, d.y + 69, s_ap.fact, s_ap.fn, &fs, d.x + d.w - 2 - fx);
}

static void draw_sheet(void)
{
    u8 tk = s_ap.kind < 5 ? s_ap.kind : 4;
    PkRect d = pk_window(SH_X, SH_Y, SH_W, SH_H, S(k_wt[tk]), tk == 2 ? PK_ICON_TERM : tk == 3 ? PK_ICON_GLOBE : tk == 4 ? PK_ICON_FILE : PK_ICON_PENCIL);
    pk_rect(d.x, d.y, d.w, d.h, PK_FACE);
    // risk rule + tag chip + question + queue
    pk_rect(d.x, d.y - 1, d.w, 1, s_ap.risk >= 3 || tk == 2 ? PK_RED : PK_AMBER);
    int cw = pk_chip(d.x + 1, d.y, k_tag[tk], s_ap.risk >= 3 ? PK_RED : PK_TITLE, PK_WHITE, PK_FACE);
    pk_text_bold(d.x + cw + 4, d.y, s_ap.title[0] ? s_ap.title : k_q[tk], FONT_G7, PK_INK);
    if (s_ap.qlen > 1) {
        char q[8] = { (char)('0' + s_ap.qpos % 10), '/', (char)('0' + s_ap.qlen % 10), 0 };
        pk_text_r(d.x + d.w - 2, d.y, q, FONT_G7, PK_DARK);
    }
    sheet_body(d);
    sheet_buttons();
}


// Start menu (SELECT) and the session rules list share one small window.
// M6: Mode / New chat / Chats / Session rules / Settings
#define MENU_N 5
#define MENU_Y 32
static const StrId k_menu[MENU_N] = { STR_AGENT_MODE, STR_MENU_NEW_CHAT, STR_MENU_CHATS, STR_MENU_SESSION_RULES, STR_MENU_SETTINGS };
static void draw_menu(void)
{
    PkRect d = pk_window(40, MENU_Y, 160, 90, S(STR_CHAT_MENU_TITLE), PK_ICON_SPARK);
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    for (int i = 0; i < MENU_N; i++) {
        int y = d.y + 2 + i * 14;
        if (i == s_menu_i) pk_rect(d.x + 1, y - 1, d.w - 2, 13, PK_SKY);
        pk_text(d.x + 5, y, S(k_menu[i]), FONT_G7, PK_INK, 0);
        if (i == 0) pk_text_r(d.x + d.w - 4, y, S(mode_str(g_set.agent_mode)), FONT_G7, PK_TITLE);
    }
}
static void draw_confirm(void)
{
    PkRect d = pk_window(20, 52, 200, 50, S(STR_CHAT_NEW_TITLE), PK_ICON_SPARK);
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    pk_text(d.x + 4, d.y + 2, S(STR_CHAT_NEW_CONFIRM), FONT_G7, PK_INK, d.w - 8);
    pk_button(d.x + 4, d.y + 16, 60, S(STR_CHAT_OK), "A", true);
    pk_button(d.x + 68, d.y + 16, 60, S(STR_CHAT_NO), "B", false);
}
// Conversation list (CHATS): "+ New chat", then CONV_ITEMs (title, model, current dot).
#define CV_X 6
#define CV_Y 18
#define CV_W 228
#define CV_H 124
#define CV_ROW 14
#define CV_ROWS 7
static void draw_chats(void)
{
    PkRect d = pk_window(CV_X, CV_Y, CV_W, CV_H, S(STR_CHAT_CHATS_TITLE), PK_ICON_FILE);
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    int rows = s_cv_n + 1;
    if (s_cv_i < s_cv_top) s_cv_top = s_cv_i;
    if (s_cv_i >= s_cv_top + CV_ROWS) s_cv_top = (u8)(s_cv_i - CV_ROWS + 1);
    for (int r = 0; r < CV_ROWS && s_cv_top + r < rows; r++) {
        int i = s_cv_top + r, y = d.y + 2 + r * CV_ROW;
        bool f = i == s_cv_i;
        if (f) pk_rect(d.x + 1, y - 1, d.w - 2, CV_ROW - 1, PK_SKY);
        if (i == 0) { pk_text_bold(d.x + 5, y, S(STR_CHAT_CHATS_NEW), FONT_G7, PK_TITLE); continue; }
        const CvItem *c = &s_cv[i - 1];
        if (c->flags & 2) pk_rect(d.x + 3, y + 3, 3, 5, PK_AMBER);
        int mw = c->model[0] ? text_width(c->model, FONT_G7) : 0; if (mw > 70) mw = 70;
        int cw = 0;
        if (c->flags & 2) cw = pk_chip(d.x + d.w - 6 - mw - (mw ? 4 : 0) - text_width(S(STR_CHAT_CHATS_NOW), FONT_G7) - 4, y, S(STR_CHAT_CHATS_NOW), PK_AMBER, PK_INK, f ? PK_SKY : PK_WHITE) + 4;
        if (mw) pk_text(d.x + d.w - 4 - mw, y, c->model, FONT_G7, PK_DARK, 70);
        TextStyle st = { FONT_G9, PK_INK, 0, 0 };
        text_draw(CANVAS_FIXED, d.x + 9, y - 2, c->title[0] ? c->title : S(STR_CHAT_CHATS_EMPTY), &st, d.w - 18 - mw - cw - 6);
    }
    if (s_cv_total == 0xFF) pk_text(d.x + 9, d.y + 2 + CV_ROW, S(chat_offline() || link_state() != LBA_ST_SESSION ? STR_CHAT_CHATS_OFFLINE : STR_CHAT_CHATS_LOADING), FONT_G7, PK_DARK, 0);
    if (rows > CV_ROWS) {   // scroll bar
        int h = d.h - 4, bh = h * CV_ROWS / rows, by = h * s_cv_top / rows;
        pk_rect(d.x + d.w - 2, d.y + 2, 1, h, PK_SHADE); pk_rect(d.x + d.w - 2, d.y + 2 + by, 1, bh, PK_TITLE);
    }
}
static void chats_request(void)
{
    s_cv_n = 0; s_cv_total = 0xFF; s_cv_i = 0; s_cv_top = 0;
    u8 r[2] = { 0, CV_MAX };
    link_send(LBA_T_CONV_LIST_REQ, r, 2);
}
// Action menu over the list: Open / Rename / Delete (Delete in red).
#define ACT_N 3
static void draw_cvact(void)
{
    static const StrId k[ACT_N] = { STR_CHAT_ACT_OPEN, STR_CHAT_ACT_RENAME, STR_CHAT_ACT_DELETE };
    PkRect d = pk_window(70, 50, 100, 14 * ACT_N + 18, S(STR_CHAT_ACT_TITLE), PK_ICON_FILE);
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    for (int i = 0; i < ACT_N; i++) {
        int y = d.y + 2 + i * 14;
        if (i == s_act_i) pk_rect(d.x + 1, y - 1, d.w - 2, 13, PK_SKY);
        pk_text(d.x + 5, y, S(k[i]), FONT_G7, i == 2 ? PK_RED : PK_INK, d.w - 10);
    }
}
static void cvdel_bar(PkRect d)
{
    int y = d.y + d.h - 3;
    pk_rect(d.x + 4, y, 88, 1, PK_WHITE);
    if (s_del_hold) pk_rect(d.x + 4, y, 88 * (s_del_hold > CV_DEL_HOLD ? CV_DEL_HOLD : s_del_hold) / CV_DEL_HOLD, 1, PK_RED);
}
static PkRect s_del_d;
static void draw_cvdel(void)
{
    PkRect d = pk_window(20, 52, 200, 64, S(STR_CHAT_DEL_TITLE), PK_ICON_SHIELD); s_del_d = d;
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    const CvItem *c = &s_cv[s_cv_i ? s_cv_i - 1 : 0];
    TextStyle st = { FONT_G9, PK_INK, 0, 0 };
    text_draw(CANVAS_FIXED, d.x + 4, d.y, c->title[0] ? c->title : S(STR_CHAT_CHATS_EMPTY), &st, d.w - 8);
    pk_text(d.x + 4, d.y + 14, S(STR_CHAT_DEL_CONFIRM), FONT_G7, PK_DARK, d.w - 8);
    pk_button(d.x + 4, d.y + 28, 88, S(STR_CHAT_DEL_HOLD), "A", true);
    pk_button(d.x + 96, d.y + 28, 60, S(STR_CHAT_NO), "B", false);
    cvdel_bar(d);
}
static void draw_rules(void)
{
    PkRect d = pk_window(10, 30, 220, 110, S(STR_CHAT_RULES_TITLE), PK_ICON_SHIELD);
    pk_rect(d.x, d.y, d.w, d.h, PK_WHITE);
    static const char *const k_rk[3] = { "edit", "run", "fetch" };
    if (!s_rule_n) { pk_text(d.x + 4, d.y + 4, s_rule_total == 0xFF ? "\342\200\246" : S(STR_CHAT_NO_RULES), FONT_G7, PK_DARK, 0); return; }
    for (int i = 0; i < s_rule_n; i++) {
        int y = d.y + 2 + i * 11;
        if (i == s_rule_i) pk_rect(d.x + 1, y - 1, d.w - 2, 11, PK_SKY);
        int w = pk_chip(d.x + 3, y, k_rk[s_rule_kind[i] < 3 ? s_rule_kind[i] : 0], PK_TITLE, PK_WHITE, i == s_rule_i ? PK_SKY : PK_WHITE);
        pk_text(d.x + 6 + w, y, s_rule_lab[i], FONT_G7, PK_INK, d.w - 10 - w);
    }
}

// Rows LOWER_Y..144 of the window: interior, input field, OSK panel (or approval box).
static u8 s_m5_drawn;
// M7: the offline banner takes the top 12 px; the log view starts below it.
static bool chat_offline(void);
static void set_view(int h)
{
    int off = chat_offline() ? 12 : 0;
    chatlog_set_view(VIEW_Y + off, h - off);
}

static void draw_lower(void)
{
    // M5 overlays reach above LOWER_Y: repaint from the sheet top when one opens or closes
    const int top = (s_m5 == M5_CHATS || s_m5_drawn == M5_CHATS || s_m5 == M5_CVACT || s_m5_drawn == M5_CVACT || s_m5 == M5_CVDEL || s_m5_drawn == M5_CVDEL) ? CV_Y - 1 : (s_m5 == M5_MENU || s_m5_drawn == M5_MENU) ? MENU_Y - 1 : ((s_m5 && s_m5 != M5_KANJI) || (s_m5_drawn && s_m5_drawn != M5_KANJI)) ? SH_Y - 2 : LOWER_Y;
    s_m5_drawn = s_m5;
    pk_rect(2, top, 236, 143 - top, PK_FACE);
    pk_rect(1, 144, 238, 1, PK_BEV);
    pk_rect(3, top, 234, 142 - top, PK_WHITE);
    pk_rect(3, top, 1, 142 - top, PK_BEV);
    pk_rect(236, top, 1, 142 - top, PK_BEV);
    pk_rect(3, 142, 234, 1, PK_BEV);
    if (s_m5 == M5_SHEET) { set_view(SH_Y - VIEW_Y - 2); draw_sheet(); }
    else if (s_m5 == M5_MENU) { set_view(MENU_Y - VIEW_Y - 2); draw_menu(); }
    else if (s_m5 == M5_CHATS) { set_view(CV_Y - VIEW_Y - 2); draw_chats(); }
    else if (s_m5 == M5_CVACT) { set_view(CV_Y - VIEW_Y - 2); draw_chats(); draw_cvact(); }
    else if (s_m5 == M5_CVDEL) { set_view(CV_Y - VIEW_Y - 2); draw_chats(); draw_cvdel(); }
    else if (s_m5 == M5_KANJI) { set_view(OSK_VIEW_H); kanji_draw(); }
    else if (s_m5 == M5_RULES) { set_view(30 - VIEW_Y - 2); draw_rules(); }
    else if (s_m5 == M5_CONFIRM) { set_view(52 - VIEW_Y - 2); draw_confirm(); }
    else if (s_osk) { set_view(OSK_VIEW_H); osk_open(); }
    else set_view(CHAT_VIEW_H);
    draw_input();
    draw_hint();
}

// Offline (spec §4.12, in session): fixed banner over the top log row.
static void draw_banner(void)
{
    s_offline_drawn = chat_offline();
    if (!s_offline_drawn) return;
    pk_rect(3, VIEW_Y - 1, 234, 12, PK_SHADE);
    pk_rect(3, VIEW_Y + 11, 234, 1, PK_BEV);
    u8 m[4] = { PK_DARK, PK_DARK, PK_DARK, PK_DARK };
    pk_icon_map(PK_ICON_PLUG, 6, VIEW_Y, m);
    pk_text(17, VIEW_Y + 1, S(STR_OFFLINE_BANNER), FONT_G7, PK_INK, 214);
    s_res.offline_shown++;
}
static void layout(void)
{
    ui_clear_fixed();
    PkRect r = pk_window(0, 0, 240, 146, 0, PK_ICON_SPARK);
    pk_rect(r.x, r.y, r.w, r.h, PK_WHITE);
    pk_frame(r.x, r.y, r.w, r.h, PK_BEV);
    draw_chip();
    draw_lower();
    draw_banner();
}
// Test preview (MB_CMD_PREVIEW 3): offline look without a real link loss.
void chat_preview_offline(bool on) { s_force_offline = on; if (s_active) layout(); }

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
    s_m5 = s_ap.state != AP_NONE ? M5_SHEET : M5_OFF;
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
    static u8 s_kb_applied = 0xFF;   // M6: Settings > Keyboards (first open after a change)
    if (on && s_kb_applied != g_set.kb_start) { osk_set_layer(g_set.kb_start); s_kb_applied = g_set.kb_start; }
    s_osk = on;
    draw_lower();     // ~360 tiles (3 VBlanks) instead of the whole canvas
    app_send_focus(on ? 2 : 1, 2);
}

static void ap_open_req(const u8 *p, u16 len);
static void ap_part(const u8 *p, u16 len);
// Test preview (MB_CMD_PREVIEW 2): a READ card plus an approval sheet built from a synthetic
// APPROVAL_REQ/PART pair through the real parser (nothing is sent: no link session in tests).
void chat_preview_m5(void)
{
    if (app_scene() != SCENE_CHAT) return;
    chatlog_append_tool("src/main.rs");
    static const u8 req[] = { 1,0,0,0, 1,2,3,4,5,6,7,8, 0,1,1, 1,1, 1,0, 1,0, 4,
        15,'E','d','i','t',' ','t','h','i','s',' ','f','i','l','e','?', 11,'e','d','i','t',' ','s','r','c','/','*','*' };
    ap_open_req(req, sizeof req);
    static const char *const parts[4] = { "src/main.rs", "-let mut v = Vec::new();", "+buf.clear();", "+3 -5 \302\267 1 hunk \302\267 in workspace" };
    static const u8 fk[4][2] = { {0,3}, {1,2}, {1,1}, {2,0} };
    for (int i = 0; i < 4; i++) {
        u8 b[64]; u32 n = 0, l = 0; while (parts[i][l]) l++;
        b[n++] = 1; b[n++] = 0; b[n++] = 0; b[n++] = 0; b[n++] = (u8)i; b[n++] = fk[i][0]; b[n++] = fk[i][1]; b[n++] = (u8)l; b[n++] = 0;
        for (u32 k = 0; k < l; k++) b[n++] = (u8)parts[i][k];
        ap_part(b, (u16)n);
    }
    s_ap.preview = 1;
    s_osk = false;
    draw_lower();
}

// Rename: start (stash the draft, load the title), finish (send or cancel, restore the draft).
static void ren_restore(void)
{
    for (u16 i = 0; i < s_ren_stash_len; i++) s_in[i] = s_ren_stash[i];
    s_in_len = s_ren_stash_len; s_ren = false;
}
static void ren_start(const CvItem *c)
{
    flush_preedit();
    for (u16 i = 0; i < s_in_len; i++) s_ren_stash[i] = s_in[i];
    s_ren_stash_len = s_in_len;
    s_in_len = 0;
    const u8 *p = (const u8 *)c->title, *e = p; while (*e) e++;
    for (int k = 0; p < e && k < REN_MAX; k++) { const u8 *q = p; utf8_next(&p, e); while (q < p && s_in_len < IN_MAX) s_in[s_in_len++] = *q++; }
    s_ren = true; s_ren_id = c->id;
    s_m5 = M5_OFF;
    set_osk(true);
}
static void ren_finish(bool ok)
{
    flush_preedit();
    if (ok) {
        const u8 *p = s_in, *e = s_in + s_in_len;      // preedit flush may add one past the limit
        for (int k = 0; p < e && k < REN_MAX; k++) utf8_next(&p, e);
        u32 n = (u32)(p - s_in);
        bool blank = true; for (u32 i = 0; i < n; i++) if (s_in[i] != ' ') blank = false;
        if (blank) { sound_play(SND_BUZZ); draw_input(); return; }
        u8 b[3 + REN_MAX * 4]; b[0] = (u8)s_ren_id; b[1] = (u8)(s_ren_id >> 8); b[2] = (u8)n;
        for (u32 i = 0; i < n; i++) b[3 + i] = s_in[i];
        link_send(LBA_T_CONV_RENAME, b, 3 + n);
        for (int i = 0; i < s_cv_n; i++) if (s_cv[i].id == s_ren_id) {   // show it at once (no list round trip)
            u32 m = n < sizeof s_cv[i].title - 1 ? n : sizeof s_cv[i].title - 1;
            for (u32 j = 0; j < m; j++) s_cv[i].title[j] = (char)s_in[j];
            s_cv[i].title[m] = 0;
        }
        sound_play(SND_SELECT);
    } else sound_play(SND_BACK);
    ren_restore();
    s_m5 = M5_CHATS;
    set_osk(false);
}

static u32 s_turn_f0;   // M7: frame of the last send (long-task jingle)

// ------------------------------------------------------------------ on-GBA model
// g_local_model: the message is the start of a story; stories260K continues it here in
// slices of a forward pass (tl_step, about 1.5-2 frames each), and the text goes through
// the same pending queue as streamed model text. About 2-3 tokens per second.
#if TL_PRESENT
#define TL_PROMPT_MAX 56
static void show_stopped(void);
static u8 s_tl_run, s_tl_open;
static void local_finish(bool stopped)
{
    if (!s_tl_run) return;
    s_tl_run = 0;
    if (s_tl_open) { pq_push(MB_ROLE_MODEL, MB_APPEND_LINE_END, 0, 0); s_tl_open = 0; }
    if (stopped) show_stopped();
    sound_play(SND_REPLY);
    s_busy = 0; s_state = ST_IDLE; s_stop_sent = 0;
    if (s_active) { draw_chip(); draw_hint(); }
}
static void local_send(void)
{
    char prompt[TL_PROMPT_MAX + 1];
    u32 n = s_in_len;
    if (n > TL_PROMPT_MAX) { n = TL_PROMPT_MAX; while (n && (s_in[n] & 0xC0) == 0x80) n--; }
    for (u32 i = 0; i < n; i++) prompt[i] = (char)s_in[i];
    prompt[n] = 0;
    if (tl_begin(prompt, 52429 /* 0.8 */, g_frame * 2654435761u + 1) < 0) { sound_play(SND_BUZZ); return; }
    pq_push(MB_ROLE_USER, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, s_in, s_in_len);
    pq_push(MB_ROLE_MODEL, MB_APPEND_NEW_TURN, (const u8 *)prompt, n);   // the story starts with the prompt
    s_tl_run = 1; s_tl_open = 1;
    s_res.turns_sent++;
    sound_play(SND_SEND); s_turn_f0 = g_frame;
    s_in_len = 0;
    s_stop_sent = 0; s_stopped_shown = 0;
    s_busy = 1; s_state = ST_STREAMING;
    if (s_osk) set_osk(false); else draw_input();
    draw_chip(); draw_hint();
}
// Slices run back to back while the frame has room: lines since VBlank start plus the
// longest recent slice must stay under TL_LINE_BUDGET, which leaves the rest of the frame
// for sound_tick and render_step (a frame is 228 lines, VBlank starts at line 160).
#define TL_LINE_BUDGET 175
static u8 s_tl_lines = 100;   // recent slice length in scanlines (decays by one per slice)
static void local_emit(const char *b, int n)
{
    int st = 0;
    for (int i = 0; i <= n; i++) {
        if (i < n && b[i] != '\n') continue;
        if (i < n) { pq_push(MB_ROLE_MODEL, MB_APPEND_LINE_END, (const u8 *)b + st, (u32)(i - st)); s_tl_open = 0; }
        else if (i > st) { pq_push(MB_ROLE_MODEL, 0, (const u8 *)b + st, (u32)(i - st)); s_tl_open = 1; }
        st = i + 1;
    }
}
static void local_update(void)
{
    while (s_tl_run) {
        char b[24];
        u32 v0 = REG_VCOUNT;
        int n = tl_step(b, sizeof b);
        u32 d = (REG_VCOUNT + 228 - v0) % 228;
        u32 decay = s_tl_lines ? s_tl_lines - 1u : 0u;
        s_tl_lines = (u8)(d > decay ? d : decay);
        if (n < 0 && n != TL_BUSY) { local_finish(false); return; }
        if (n > 0) local_emit(b, n);
        u32 since = (REG_VCOUNT + 228 - 160) % 228;
        if (since + s_tl_lines > TL_LINE_BUDGET) return;
    }
}
#endif

static void send_message(void)
{
    if (s_ren) { ren_finish(true); return; }
    flush_preedit();
    if (!s_in_len || s_busy) { sound_play(SND_BUZZ); draw_input(); return; }
#if TL_PRESENT
    if (g_local_model) { local_send(); return; }
#endif
    int id = link_chat_send(s_in, s_in_len);
    if (id < 0) return;                              // offline queue full: keep the draft
    s_msg_id = id;
    pq_push(MB_ROLE_USER, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, s_in, s_in_len);   // local echo
    s_res.turns_sent++;
    sound_play(SND_SEND); s_turn_f0 = g_frame;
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

// ------------------------------------------------------------------ approval logic
static void ap_close(const char *why)
{
    if (why) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, why);
    s_ap.state = AP_NONE; s_ap.full = 0; sound_approval_repeat(false);
    if (s_m5 == M5_SHEET) { s_m5 = M5_OFF; if (s_active) draw_lower(); }
    s_focus_last = 0xFF;
    if (s_active) app_send_focus(s_osk ? 2 : 1, 2);
}

static void ap_send(u8 decision, u16 hold)
{
    u8 b[22];
    for (int i = 0; i < 4; i++) b[i] = (u8)(s_ap.req >> (8 * i));
    for (int i = 0; i < 8; i++) b[4 + i] = s_ap.hash[i];
    for (int i = 0; i < 4; i++) b[12 + i] = (u8)(s_ap.crc >> (8 * i));
    b[16] = decision; b[17] = s_ap.viewed ? 1 : 0;
    b[18] = (u8)hold; b[19] = (u8)(hold >> 8);
    b[20] = (u8)s_ap.frames; b[21] = (u8)(s_ap.frames >> 8);
    if (link_send(LBA_T_APPROVAL_DECISION, b, 22) != 0) return;   // no session: Rust closes on link loss
    s_ap_sent++;
    s_ap.state = AP_SENT;
    sound_approval_repeat(false); sound_play(decision ? SND_ALLOW : SND_DENY);
    const char *why = decision == 0 ? S(STR_CHAT_DENIED_YOU) : (const char *)0;
    if (decision == 2) {
        char t[64] = "Auto-allow: "; u32 n = 12;
        for (const char *q = s_ap.scope; *q && n < sizeof t - 1; q++) t[n++] = *q;
        t[n] = 0;
        pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, t);
    }
    ap_close(why);
}

static void ap_relock(void) { s_ap.state = AP_LOCKED; s_ap.lock = 0; s_ap.eject = key_held(); s_ap.a_hold = s_ap.r_hold = 0; s_ap.a_fresh = s_ap.r_fresh = 0; }

static void ap_open_req(const u8 *p, u16 len)
{
    if (len < 24) return;
    u32 tl = p[22]; if (23 + tl >= len) return;
    u32 sl = p[23 + tl]; if (24 + tl + sl > len) return;
    // a new REQ replaces any open one (Rust re-issues with a new req_id)
    for (u32 i = 0; i < sizeof s_ap; i++) ((u8 *)&s_ap)[i] = 0;
    s_ap.req = p[0] | (u32)p[1] << 8 | (u32)p[2] << 16 | (u32)p[3] << 24;
    for (int i = 0; i < 8; i++) s_ap.hash[i] = p[4 + i];
    s_ap.kind = p[12]; s_ap.risk = p[13]; s_ap.flags = p[14]; s_ap.qpos = p[15]; s_ap.qlen = p[16];
    s_ap.card = (u16)(p[17] | p[18] << 8); s_ap.view = (u16)(p[19] | p[20] << 8); s_ap.nparts = p[21];
    u32 k = tl < sizeof s_ap.title - 1 ? tl : sizeof s_ap.title - 1;
    for (u32 i = 0; i < k; i++) s_ap.title[i] = (char)p[23 + i];
    k = sl < sizeof s_ap.scope - 1 ? sl : sizeof s_ap.scope - 1;
    for (u32 i = 0; i < k; i++) s_ap.scope[i] = (char)p[24 + tl + i];
    s_ap.crc = crc32_upd(0, p, len);
    s_ap.had_session = link_state() == LBA_ST_SESSION;
    s_ap.eject = key_held();
    s_ap.state = s_ap.nparts ? AP_RECEIVING : AP_LOCKED;
    // the sheet outranks OSK / menu / other screens (OSK draft kept)
    if (app_scene() != SCENE_CHAT) app_set_scene(SCENE_CHAT);
    if (s_osk) { flush_preedit(); s_osk = false; }
    if (s_ren) ren_restore();
    s_m5 = M5_SHEET;
    if (s_active) draw_lower();
}

static void ap_part(const u8 *p, u16 len)
{
    if (s_ap.state != AP_RECEIVING || len < 9) return;
    u32 req = p[0] | (u32)p[1] << 8 | (u32)p[2] << 16 | (u32)p[3] << 24;
    if (req != s_ap.req || p[4] != s_ap.got) return;
    u32 n = p[7] | (u32)p[8] << 8; if (9 + n > len) return;
    const u8 *t = p + 9;
    s_ap.crc = crc32_upd(s_ap.crc, p, len);
    switch (p[5]) {
    case 0: for (u32 i = 0; i < n && s_ap.tn < AP_TGT_MAX; i++) s_ap.tgt[s_ap.tn++] = t[i]; break;
    case 1: if (s_ap.pn < AP_PREV_N) { u32 m = n < 72 ? n : 72; while (m < n && m && (t[m] & 0xC0) == 0x80) m--; for (u32 i = 0; i < m; i++) s_ap.prev[s_ap.pn][i] = t[i]; s_ap.pl[s_ap.pn] = (u8)m; s_ap.pk[s_ap.pn++] = p[6]; } break;
    case 3:   // risk reasons
        if (s_ap.wn && s_ap.wn + 2u < sizeof s_ap.why) { s_ap.why[s_ap.wn++] = ','; s_ap.why[s_ap.wn++] = ' '; }
        for (u32 i = 0; i < n && s_ap.wn < sizeof s_ap.why; i++) s_ap.why[s_ap.wn++] = (char)t[i];
        break;
    default:
        if (s_ap.fn) { if (s_ap.fn + 4u < sizeof s_ap.fact) { s_ap.fact[s_ap.fn++] = ' '; s_ap.fact[s_ap.fn++] = (char)0xC2; s_ap.fact[s_ap.fn++] = (char)0xB7; s_ap.fact[s_ap.fn++] = ' '; } }
        for (u32 i = 0; i < n && s_ap.fn < sizeof s_ap.fact; i++) s_ap.fact[s_ap.fn++] = (char)t[i];
        break;
    }
    if (++s_ap.got >= s_ap.nparts) { ap_relock(); if (s_m5 == M5_SHEET && s_active) draw_lower(); }
}

static void ap_full_req(u16 off)
{
    s_ap.full_off = off;
    for (int i = 0; i < 6; i++) s_ap.rl[i] = 0;
    u8 q[4] = { 1, (u8)off, (u8)(off >> 8), 4 };
    link_send(LBA_T_PAGE_REQ, q, 4);
}

static void ap_update(u16 hit, u16 held)
{
    s_ap.eject &= held;
    if (s_ap.state == AP_NONE || s_ap.state == AP_SENT) return;
    u16 fresh = hit & (u16)~s_ap.eject;
    if (s_ap.full) {   // full-text viewer inside the sheet
        u16 rep = key_repeat() | hit;
        if ((rep & KEY_DOWN) && s_ap.full_off + 4 < s_ap.full_total) { sound_play(SND_CURSOR); ap_full_req((u16)(s_ap.full_off + 1)); }
        if ((rep & KEY_UP) && s_ap.full_off) { sound_play(SND_CURSOR); ap_full_req((u16)(s_ap.full_off - 1)); }
        if (fresh & KEY_B) { sound_play(SND_BACK); s_ap.full = 0; ap_relock(); draw_lower(); }
        return;
    }
    // B denies at once (new edge only, never the press that was down when the sheet opened)
    if (fresh & KEY_B) { ap_send(0, 0); return; }
    if (fresh & KEY_SELECT) {
        u8 v[4] = { 1, 2, (u8)s_ap.view, (u8)(s_ap.view >> 8) };
        if (link_send(LBA_T_VIEW_OPEN, v, 4) == 0) { sound_play(SND_PAGE); s_ap.full = 1; s_ap.full_total = 0; ap_full_req(0); draw_lower(); }
        return;
    }
    if (fresh & KEY_L) {
        u8 w[5] = { 5, (u8)s_ap.req, (u8)(s_ap.req >> 8), (u8)(s_ap.req >> 16), (u8)(s_ap.req >> 24) };
        link_send(LBA_T_AGENT_CONTROL, w, 5);
        sound_play(SND_SELECT);
        pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, "Asked the agent why");
    }
    if (s_ap.state == AP_RECEIVING) return;
    if (s_ap.frames < 0xFFFF) s_ap.frames++;
    if (s_ap.state == AP_LOCKED) {
        if (++s_ap.lock >= AP_LOCK_F) { s_ap.state = AP_ARMED; s_ap.a_fresh = s_ap.r_fresh = 0; sheet_buttons(); }
        return;
    }
    // armed: only presses that start after the lock count
    if (fresh & KEY_A) s_ap.a_fresh = 1;
    if (fresh & KEY_R) s_ap.r_fresh = 1;
    if (!(held & KEY_A)) { if (s_ap.a_hold) { s_ap.a_hold = 0; sheet_buttons(); } s_ap.a_fresh = 0; }
    if (!(held & KEY_R)) { if (s_ap.r_hold) { s_ap.r_hold = 0; sheet_buttons(); } s_ap.r_fresh = 0; }
    bool view_ok = !(s_ap.flags & 0x08) || s_ap.viewed;
    if (s_ap.a_fresh && view_ok) {
        if (s_ap.risk >= 3) {
            s_ap.a_hold++;
            if ((s_ap.a_hold & 3) == 0) sheet_buttons();
            if (s_ap.a_hold >= AP_HOLD_HIGH) { ap_send(1, s_ap.a_hold); return; }
        } else { ap_send(1, 0); return; }
    }
    if (s_ap.r_fresh && (s_ap.flags & 0x01) && s_ap.scope[0] && s_ap.risk < 3 && view_ok) {
        s_ap.r_hold++;
        if ((s_ap.r_hold & 3) == 0) sheet_buttons();
        if (s_ap.r_hold >= AP_HOLD_R) { ap_send(2, s_ap.r_hold); return; }
    }
}

static void rules_request(void) { s_rule_n = 0; s_rule_total = 0xFF; s_rule_i = 0; link_send(LBA_T_RULE_LIST_REQ, 0, 0); }

static void m5_overlay_update(u16 hit, u16 rep)
{
    if (s_m5 == M5_MENU) {
        if (rep & (KEY_UP | KEY_DOWN)) { sound_play(SND_CURSOR); s_menu_i = (u8)((s_menu_i + ((rep & KEY_UP) ? MENU_N - 1 : 1)) % MENU_N); draw_menu(); }
        if (s_menu_i == 0 && (rep & (KEY_LEFT | KEY_RIGHT))) {
            int v = g_set.agent_mode + ((rep & KEY_LEFT) ? -1 : 1);
            if (v >= 0 && v <= 3) { sound_play(SND_CURSOR); g_set.agent_mode = (u8)v; app_send_agent_settings(); draw_menu(); }
            else sound_play(SND_BUZZ);
        }
        if (hit & KEY_A) {
            sound_play(s_menu_i == 0 ? SND_MENU_CLOSE : SND_SELECT);
            switch (s_menu_i) {
            case 0: s_m5 = M5_OFF; draw_lower(); break;
            case 1: s_m5 = M5_CONFIRM; draw_lower(); break;
            case 2: s_m5 = M5_CHATS; chats_request(); draw_lower(); break;
            case 3: s_m5 = M5_RULES; rules_request(); draw_lower(); break;
            default: s_m5 = M5_OFF; s_active = false; app_set_scene(SCENE_SETTINGS); return;
            }
        }
        if (hit & (KEY_B | KEY_SELECT)) { sound_play(SND_MENU_CLOSE); s_m5 = M5_OFF; draw_lower(); }
        return;
    }
    if (s_m5 == M5_CHATS) {
        int rows = s_cv_n + 1;
        if (rep & (KEY_UP | KEY_DOWN)) { sound_play(SND_CURSOR); s_cv_i = (u8)((s_cv_i + ((rep & KEY_UP) ? rows - 1 : 1)) % rows); draw_chats(); }
        if (hit & KEY_A) {
            sound_play(SND_SELECT);
            if (s_cv_i == 0) { s_m5 = M5_CONFIRM; draw_lower(); return; }
            const CvItem *c = &s_cv[s_cv_i - 1];
            if (!(c->flags & 2)) {
                if (s_busy) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, S(STR_CHAT_STOP_FIRST));
                else { u8 b[2] = { (u8)c->id, (u8)(c->id >> 8) }; if (link_send(LBA_T_CONV_OPEN, b, 2) == 0) s_res.conv_opens++; }
            }
            s_m5 = M5_OFF; draw_lower(); return;
        }
        if (hit & (KEY_START | KEY_R)) {
            if (s_cv_i == 0) { sound_play(SND_BUZZ); return; }
            sound_play(SND_MENU_OPEN); s_act_i = 0; s_m5 = M5_CVACT; draw_lower(); return;
        }
        if (hit & KEY_B) { sound_play(SND_BACK); s_m5 = M5_MENU; draw_lower(); }
        return;
    }
    if (s_m5 == M5_CVACT) {
        const CvItem *c = &s_cv[s_cv_i - 1];
        if (rep & (KEY_UP | KEY_DOWN)) { sound_play(SND_CURSOR); s_act_i = (u8)((s_act_i + ((rep & KEY_UP) ? ACT_N - 1 : 1)) % ACT_N); draw_cvact(); }
        if (hit & KEY_A) {
            if (s_act_i == 0) {
                sound_play(SND_SELECT);
                if (!(c->flags & 2)) {
                    if (s_busy) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, S(STR_CHAT_STOP_FIRST));
                    else { u8 b[2] = { (u8)c->id, (u8)(c->id >> 8) }; if (link_send(LBA_T_CONV_OPEN, b, 2) == 0) s_res.conv_opens++; }
                }
                s_m5 = M5_OFF; draw_lower(); return;
            }
            if (s_busy && (c->flags & 2)) {   // the running conversation: stop it first
                sound_play(SND_BUZZ); pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, S(STR_CHAT_STOP_FIRST));
                s_m5 = M5_OFF; draw_lower(); return;
            }
            sound_play(SND_SELECT);
            if (s_act_i == 1) { ren_start(c); return; }
            s_del_hold = 0; s_del_fresh = 0; s_m5 = M5_CVDEL; draw_lower(); return;
        }
        if (hit & (KEY_B | KEY_START | KEY_R)) { sound_play(SND_BACK); s_m5 = M5_CHATS; draw_lower(); }
        return;
    }
    if (s_m5 == M5_CVDEL) {
        u16 held = key_held();
        if (hit & KEY_A) { s_del_fresh = 1; s_del_hold = 0; }   // the press must start on this sheet
        if ((held & KEY_A) && s_del_fresh) {
            s_del_hold++;
            if ((s_del_hold & 3) == 0) cvdel_bar(s_del_d);
            if (s_del_hold >= CV_DEL_HOLD) {
                const CvItem *c = &s_cv[s_cv_i - 1];
                u8 b[2] = { (u8)c->id, (u8)(c->id >> 8) };
                link_send(LBA_T_CONV_DELETE, b, 2);
                sound_play(SND_SELECT);
                s_del_hold = 0; s_del_fresh = 0;
                s_m5 = M5_CHATS; chats_request(); draw_lower();   // the bridge answers with the new list
                return;
            }
        } else if (s_del_fresh) {
            if (s_del_hold) sound_play(SND_BUZZ);   // released early: nothing is deleted
            s_del_hold = 0; s_del_fresh = 0; cvdel_bar(s_del_d);
        }
        if (hit & KEY_B) { sound_play(SND_BACK); s_m5 = M5_CHATS; draw_lower(); }
        return;
    }
    if (s_m5 == M5_CONFIRM) {
        if (hit & KEY_A) {
            sound_play(SND_SELECT);
            if (s_busy) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, S(STR_CHAT_STOP_FIRST));
            else { u8 c[5] = { 0, 0, 0, 0, 0 }; link_send(LBA_T_AGENT_CONTROL, c, 5); }
            s_m5 = M5_OFF; draw_lower();
        } else if (hit & KEY_B) { sound_play(SND_BACK); s_m5 = M5_OFF; draw_lower(); }
        return;
    }
    if (s_m5 == M5_RULES) {
        if (s_rule_n && (rep & (KEY_UP | KEY_DOWN))) { sound_play(SND_CURSOR); s_rule_i = (u8)((s_rule_i + ((rep & KEY_UP) ? s_rule_n - 1 : 1)) % s_rule_n); draw_rules(); }
        if ((hit & KEY_A) && s_rule_n) { sound_play(SND_SELECT); u8 r[2] = { (u8)s_rule_id[s_rule_i], (u8)(s_rule_id[s_rule_i] >> 8) }; if (link_send(LBA_T_RULE_REVOKE, r, 2) == 0) { s_rule_n = 0; s_rule_total = 0xFF; draw_rules(); } }
        if (hit & KEY_B) { sound_play(SND_MENU_CLOSE); s_m5 = M5_OFF; draw_lower(); }
    }
}

// Candidate sheet result: replace the consumed kana with the surface; keep converting the
// rest (continuous conversion, qid+1 / continue) or go back to the OSK.
static void kanji_keys(u16 hit, u16 rep)
{
    u8 out[64]; u32 n = 0, cons = 0;
    int r = kanji_update(hit, rep, out, &n, &cons);
    if (r == KJ_NONE) { if (rep & (KEY_UP | KEY_DOWN | KEY_LEFT | KEY_RIGHT)) draw_input(); return; }
    if (r == KJ_CANCEL) { s_m5 = M5_OFF; draw_lower(); return; }
    insert_bytes(out, n);
    const u8 *q = s_kana, *e = s_kana + s_kana_len;
    for (u32 i = 0; i < cons && q < e; i++) utf8_next(&q, e);
    u32 rest = (u32)(e - q);
    for (u32 i = 0; i < rest; i++) s_kana[i] = q[i];
    s_kana_len = (u8)rest;
    s_res.kanji_commits++;
    if (r == KJ_COMMIT_SEND) { s_m5 = M5_OFF; flush_preedit(); draw_lower(); send_message(); return; }
    if (s_kana_len && kanji_open(s_kana, s_kana_len, true)) { draw_input(); return; }
    s_m5 = M5_OFF; draw_lower();
}

void chat_update(void)
{
    u16 hit = key_hit(), rep = key_repeat() | hit, held = key_held();
    // STOP: B held 30 frames while a turn runs (spec 8.9.2), OSK closed or input empty
#if TL_PRESENT
    if (s_tl_run && (held & KEY_B) && key_held_frames(KEY_B) >= STOP_HOLD_F && (!s_osk || !s_in_len)) { s_b_long = 1; local_finish(true); }
#endif
    if (s_busy && (held & KEY_B) && key_held_frames(KEY_B) >= STOP_HOLD_F && !s_stop_sent && !s_ren && (!s_osk || !s_in_len)) {
        u8 p[5] = { (u8)s_turn, (u8)(s_turn >> 8), 0, 0, 0 };
        if (link_send(LBA_T_STOP, p, 5) == 0) { s_stop_sent = 1; s_res.stops_sent++; s_state = ST_STOPPING; s_b_long = 1; draw_chip(); }
    }
    // M6: a B press that closed an overlay / the OSK must not reach the B-release → Models rule
    static u8 s_b_owned;
    if ((hit & KEY_B) && (s_m5 || s_osk)) s_b_owned = 1;
    if (key_released() & KEY_B) { bool was_long = s_b_long || s_b_owned; s_b_long = 0; s_b_owned = 0; if (was_long) return; }
    if (s_m5 == M5_SHEET) { ap_update(hit, held); return; }
    if (s_m5 == M5_KANJI) { kanji_keys(hit, rep); return; }
    if (s_m5) { m5_overlay_update(hit, rep); return; }
    if (s_osk) {
        OskKey k;
        u8 layer0 = osk_layer();
        if (osk_update(&k)) {
            if (key_hit() & KEY_A) sound_play(SND_KEY);   // fresh press only, never auto-repeat (Normal+)
            switch (k.kind) {
            case OSK_K_BS:      backspace(); break;
            case OSK_K_SPACE:   if (s_kana_len || hangul_preedit(&s_hs)) flush_preedit(); else insert_cp(' '); draw_input(); break;
            case OSK_K_SEND:    send_message(); return;
            case OSK_K_LAYER:   if (osk_layer() != layer0) { flush_preedit(); draw_input(); app_send_focus(2, 2); } break;
            case OSK_K_REPLACE: flush_preedit(); delete_last(s_in, &s_in_len); insert_cp(k.cp); draw_input(); break;
            case OSK_K_CONVERT: if (s_kana_len && kanji_open(s_kana, s_kana_len, false)) { sound_play(SND_MENU_OPEN); s_m5 = M5_KANJI; s_res.kanji_open++; draw_input(); draw_hint(); } break;
            default:            osk_key(&k); break;
            }
        }
        if (s_ren && (hit & KEY_B)) { ren_finish(false); return; }
        if (s_ren && (rep & KEY_B)) return;
        if (rep & KEY_B) {
            if (!s_in_len && !hangul_preedit(&s_hs) && !s_kana_len && (hit & KEY_B)) { sound_play(SND_MENU_CLOSE); set_osk(false); return; }
            if (!s_busy || key_held_frames(KEY_B) < 16) { sound_play(SND_BACK); backspace(); }
        }
        if (hit & KEY_L) { sound_play(SND_TAB); osk_toggle_shift(); }
        if (hit & KEY_R) { sound_play(SND_KEY); if (s_kana_len || hangul_preedit(&s_hs)) flush_preedit(); else insert_cp(' '); draw_input(); }
        if (hit & KEY_SELECT) { sound_play(SND_TAB); flush_preedit(); osk_next_layer(); draw_input(); app_send_focus(2, 2); }
        if (hit & KEY_START) send_message();
        return;
    }
    int line = font_cut(g_set.cut)->line_px;
    if (rep & (KEY_UP | KEY_DOWN)) sound_play(SND_PAGE);   // log scroll (8f rule: at most every 8 frames)
    if (rep & KEY_UP) chatlog_scroll(line);
    if (rep & KEY_DOWN) chatlog_scroll(-line);
    if (hit & KEY_A) { sound_play(SND_MENU_OPEN); set_osk(true); return; }
    if (hit & KEY_L) { sound_play(SND_TAB); chatlog_toggle_thoughts(); }   // thought blocks: collapsed "thought for Ns" <-> first 6 lines
    if (hit & KEY_START) send_message();
    if (hit & KEY_SELECT) { sound_play(SND_MENU_OPEN); s_menu_i = 0; s_m5 = M5_MENU; draw_lower(); return; }
    if ((key_released() & KEY_B) && !s_busy) { s_active = false; app_set_scene(SCENE_MODELS); }
}

// ------------------------------------------------------------------ packets
static u8 wire_role(u8 r)
{
    switch (r) { case 0: return MB_ROLE_MODEL; case 1: return MB_ROLE_USER; case 3: return MB_ROLE_CODE; case 8: return CHATLOG_ROLE_THOUGHT; default: return MB_ROLE_SYSTEM; }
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
        else if (p[2] == 1) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, S(STR_CHAT_BUSY));
        else if (p[2] == 2) { pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, S(STR_CHAT_NO_MODEL)); s_state = ST_IDLE; }
        draw_chip();
        break;
    case LBA_T_BLOCK_BEGIN:
        if (len < 8) return;
        close_open_line();
        s_blk = (u16)(p[2] | p[3] << 8);
        s_blk_skip = (p[7] & 0x04) && s_blk == s_user_blk;     // replaces our local echo (same wrap, T4)
        s_blk_hist = p[7] & 0x01;
        s_blk_role = p[6] == 0 ? MB_ROLE_USER : p[6] == 1 ? MB_ROLE_MODEL : MB_ROLE_SYSTEM;
        s_blk_kind = p[6];
        if (p[6] == 3) s_blk_role = CHATLOG_ROLE_THOUGHT;
        if (p[6] == 4 && !s_blk_hist) s_blk_skip = 1;          // card anchor: CARD_UPSERT draws the card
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
        if (p[6] & 0x02) pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_LINE_END, S(STR_CHAT_INTERRUPTED));
        s_blk = 0;
        break;
    case LBA_T_TURN_END:
        if (len < 3) return;
        s_res.turn_ends++; s_res.last_reason = p[2];
        sound_play(s_turn_f0 && g_frame - s_turn_f0 > 600 ? SND_JINGLE : SND_REPLY); s_turn_f0 = 0;
        if (p[2] == 2) show_stopped();
        s_busy = 0; s_state = ST_IDLE; s_tps = 0; s_stop_sent = 0;
        if (s_ap.state != AP_NONE) ap_close(S(STR_CHAT_DENIED_STOP));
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
        sound_play(SND_ERROR);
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
        chatlog_clear(); s_pq_len = 0; s_blk = 0; s_res.conv_resets++;
        if (s_ap.state != AP_NONE) ap_close(0);
        break;
    case LBA_T_CONV_ITEM: {
        if (len < 10) return;   // idx total id:u16 updated:u32 flags title:str8 model:str8
        u8 idx = p[0], total = p[1]; u32 n = p[9]; if (10 + n > len) return;
        s_cv_total = total; s_res.conv_items++;
        if (total && idx < CV_MAX && (p[2] | p[3])) {
            CvItem *c = &s_cv[idx];
            c->id = (u16)(p[2] | p[3] << 8); c->flags = p[8];
            u32 m = n < sizeof c->title - 1 ? n : sizeof c->title - 1; while (m < n && m && (p[10 + m] & 0xC0) == 0x80) m--;
            for (u32 i = 0; i < m; i++) { c->title[i] = (char)p[10 + i]; }
            c->title[m] = 0;
            c->model[0] = 0;
            u32 o = 10 + n;
            if (o < len) { u32 k = p[o]; if (o + 1 + k <= len) { u32 mm = k < sizeof c->model - 1 ? k : sizeof c->model - 1; while (mm < k && mm && (p[o + 1 + mm] & 0xC0) == 0x80) mm--; for (u32 i = 0; i < mm; i++) c->model[i] = (char)p[o + 1 + i]; c->model[mm] = 0; } }
            if (idx + 1 > s_cv_n) s_cv_n = idx + 1;
        }
        if (s_m5 == M5_CHATS) draw_chats();
        break;
    }
    case LBA_T_KANJI_CANDIDATES:
        kanji_on_packet(type, p, len);
        if (s_m5 == M5_KANJI) draw_input();
        break;
    case LBA_T_CARD_UPSERT: {
        if (len < 17) return;
        u32 an = p[15]; if (16 + an >= len) return;
        u32 sn = p[16 + an]; if (17 + an + sn > len) return;
        u8 b[CHATLOG_CARD_MAX];
        u32 n = chatlog_card_pack(b, (u16)(p[0] | p[1] << 8), p[6], p[7], p[8], p[9], p + 16, an, p + 17 + an, sn);
        close_open_line();
        pq_push(PQ_CARD, 0, b, n);
        s_res.cards_rx++;
        {   // M7: tool done / command exit, once per card (upserts repeat)
            static u16 s_card_done;
            u16 cid = (u16)(p[0] | p[1] << 8);
            if ((p[7] == 3 || p[7] == 4) && cid != s_card_done) {
                s_card_done = cid;
                sound_play(p[6] == 6 ? (p[7] == 3 ? SND_EXIT_OK : SND_EXIT_FAIL) : SND_TOOL);
            }
        }
        break;
    }
    case LBA_T_APPROVAL_REQ:   ap_open_req(p, len); s_res.approvals_rx++; sound_play(SND_APPROVAL); sound_approval_repeat(true); break;
    case LBA_T_APPROVAL_PART:  ap_part(p, len); break;
    case LBA_T_APPROVAL_RESULT:
        if (len < 6) return;
        s_ap_results++;
        if (p[4] != 0) { s_ap_rejected++; pq_push_str(MB_ROLE_SYSTEM, MB_APPEND_NEW_TURN | MB_APPEND_LINE_END, S(STR_CHAT_APPR_FAILED)); }
        break;
    case LBA_T_APPROVAL_CANCEL: {
        if (len < 5) return;
        u32 req = p[0] | (u32)p[1] << 8 | (u32)p[2] << 16 | (u32)p[3] << 24;
        s_ap_cancels++;
        if (req == s_ap.req && s_ap.state != AP_NONE) {
            static const StrId k_why[4] = { STR_CHAT_DENIED_STOP, STR_CHAT_DENIED_SUPER, STR_CHAT_DENIED_CHANGED, STR_CHAT_DENIED_RESET };
            ap_close(S(p[4] == 1 ? STR_CHAT_DENIED_SYNTH : k_why[p[4] < 4 ? p[4] : 0]));
        }
        break;
    }
    case LBA_T_VIEW_INFO:
        if (len >= 3 && p[0] == 1 && s_ap.full) { s_ap.full_total = (u16)(p[1] | p[2] << 8); if (s_ap.full_total <= 4) s_ap.viewed = 1; if (s_m5 == M5_SHEET) draw_sheet(); }
        break;
    case LBA_T_TEXT_ROWS: {
        if (len < 4 || p[0] != 1 || !s_ap.full) return;
        u16 first = (u16)(p[1] | p[2] << 8);
        u32 o = 4;
        for (u32 i = 0; i < p[3] && o + 2 <= len; i++) {
            u8 k = p[o]; u32 n = p[o + 1]; if (o + 2 + n > len) break;
            int r = (int)(first + i) - (int)s_ap.full_off;
            if (r >= 0 && r < 6) { u32 m = n < AP_ROW_MAX ? n : AP_ROW_MAX; for (u32 j = 0; j < m; j++) s_ap.rows[r][j] = p[o + 2 + j]; s_ap.rl[r] = (u8)m; s_ap.rk[r] = k; }
            if (first + i + 1 >= s_ap.full_total) s_ap.viewed = 1;   // last row reached the screen
            o += 2 + n;
        }
        if (s_m5 == M5_SHEET) draw_sheet();
        break;
    }
    case LBA_T_RULE_ITEM: {
        if (len < 6) return;
        u8 idx = p[0], total = p[1]; u32 n = p[5]; if (6 + n > len) return;
        s_rule_total = total;
        if (total && idx < 8) {
            s_rule_id[idx] = (u16)(p[2] | p[3] << 8); s_rule_kind[idx] = p[4];
            u32 m = n < sizeof s_rule_lab[0] - 1 ? n : sizeof s_rule_lab[0] - 1;
            while (m < n && m && ((u8)p[6 + m] & 0xC0) == 0x80) m--;
            for (u32 i = 0; i < m; i++) s_rule_lab[idx][i] = (char)p[6 + i];
            s_rule_lab[idx][m] = 0;
            if (idx + 1 > s_rule_n) s_rule_n = idx + 1;
        }
        if (s_m5 == M5_RULES) draw_rules();
        break;
    }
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
#if TL_PRESENT
    local_update();
#endif
    pq_drain();
    u32 sess = link_state() == LBA_ST_SESSION ? link_stats()->sessions : 0;
    if (sess && sess != s_last_session) {
        s_last_session = sess; s_hist_sent = 0; s_focus_last = 0xFF;
        link_set_caps(g_set.cut, g_set.lang);
        if (g_set.agent_mode || g_set.approvals) app_send_agent_settings();   // defaults: the desktop decides
        if (s_active) app_send_focus(s_osk ? 2 : 1, 2);
    }
    // link loss closes an open sheet as a denial (Rust does the same on its side)
    if (s_ap.state != AP_NONE && s_ap.had_session && link_state() != LBA_ST_SESSION) ap_close(S(STR_CHAT_DENIED_LINK));
    if (s_m5 == M5_KANJI && !kanji_active()) { s_m5 = M5_OFF; if (s_active) draw_lower(); }
    if (s_active && chat_offline() != (bool)s_offline_drawn) { layout(); }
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
    s_res.appr_sent = s_ap_sent; s_res.appr_results = s_ap_results; s_res.appr_cancels = s_ap_cancels; s_res.appr_rejected = s_ap_rejected;
    s_res.appr_state = s_ap.state; s_res.mode = g_set.agent_mode;
    s_res.reserved = (u32)s_busy | (u32)s_m5 << 8 | (u32)s_state << 16;   // M7 soak diagnostics: busy, overlay, chip state
    { u32 kc; s_res.kanji_queries = kanji_stats(&kc); } s_res.lang = g_set.lang;
    u32 k = 0; while (g_title[k] && k < sizeof s_res.title - 1) { s_res.title[k] = g_title[k]; k++; } s_res.title[k] = 0;
    const u32 *src = (const u32 *)&s_res;
    volatile u32 *dst = (volatile u32 *)r;
    for (u32 i = 1; i < sizeof s_res / 4; i++) dst[i] = src[i];
    dst[0] = CHAT_MAGIC;
}
