// LLM Boy Advance - kana→kanji candidate sheet (spec §4.4.6, §5.10.1, M6).
// Replaces the OSK key grid while open: header (変換 chip, segment reading, page / "…"),
// 2 × 5 candidate cells numbered 1 2 / 3 4 / 5 6 / 7 8 / 9 0, hint bar.
// KANJI_QUERY (qid, flags b0 katakana b1 resegment b2 continue, seg_len, page, reading) →
// KANJI_CANDIDATES parts (assembled per (qid, page) before the sheet changes) → A commit
// (KANJI_COMMIT for bridge candidates) / B cancel (KANJI_CANCEL) / L R page / SELECT+←→ segment.
// No link session (Offline) or CAPS_ACK ime_ja = off: local [ひらがな, カタカナ] at once with
// ime.kana_only in the header. 90 f without a reply: the same local list with "…"; a late
// reply replaces it only while the user has not moved the focus.
#include "app/app.h"
#include "link/link.h"
#include "text/ime.h"

#define KJ_TIMEOUT_F 90
#define KJ_CACHE     3
#define KJ_PER_PAGE  10
#define KJ_SURF_MAX  63
#define KJ_READ_MAX  100            // 32 kana × 3 B
#define CELL_W       117
#define CELL_H       12
#define HDR_Y        (KJ_Y + 1)
#define CELLS_Y      (KJ_Y + 14)

u8 g_ime_ja;                        // CAPS_ACK: 0 full, 1 kana_only, 2 off
u8 g_kanji_test_online;

typedef struct KjCand { u8 consumed, flags, len; u8 s[KJ_SURF_MAX]; } KjCand;
typedef struct KjPage { s16 page; u8 n; u8 got; u8 parts; KjCand c[KJ_PER_PAGE]; } KjPage;

EWRAM_BSS static KjPage s_cache[KJ_CACHE];
EWRAM_BSS static KjPage s_stage;     // parts of the page being assembled
static u8  s_read[KJ_READ_MAX]; static u8 s_rlen, s_nch;
static bool s_open, s_wait, s_local, s_moved, s_kata, s_offline;
static u8  s_qid, s_focus, s_page, s_pages, s_seg, s_seg_auto, s_status, s_cur;   // s_cur: cache slot shown
static u32 s_sent_frame;
static u32 s_stats_q, s_stats_c;

bool kanji_active(void) { return s_open; }

static int cp_len(const u8 *p, u32 n) { int c = 0; for (u32 i = 0; i < n; i++) if ((p[i] & 0xC0) != 0x80) c++; return c; }

// local [hiragana, katakana] page
static void local_page(void)
{
    KjPage *pg = &s_cache[0];
    for (int i = 0; i < KJ_CACHE; i++) s_cache[i].page = -1;
    pg->page = 0; pg->n = 2;
    for (int k = 0; k < 2; k++) {
        KjCand *c = &pg->c[k];
        c->consumed = s_nch; c->flags = k == 0 ? 4 : 8; c->len = 0;
        const u8 *p = s_read, *e = s_read + s_rlen;
        while (p < e && c->len + 4 <= KJ_SURF_MAX) {
            u32 cp = utf8_next(&p, e);
            cp = k == 0 ? kana_to_hira(cp) : kana_to_kata(cp);
            c->len = (u8)(c->len + utf8_put(c->s + c->len, cp));
        }
    }
    if (s_kata) { KjCand t = pg->c[0]; pg->c[0] = pg->c[1]; pg->c[1] = t; }
    s_cur = 0; s_page = 0; s_pages = 1; s_seg_auto = s_nch; s_local = true; s_wait = false;
}

static KjPage *find_page(u8 page) { for (int i = 0; i < KJ_CACHE; i++) if (s_cache[i].page == page) return &s_cache[i]; return 0; }

static void send_query(u8 page, u8 flags)
{
    if (s_wait) { u8 c = s_qid; link_send(LBA_T_KANJI_CANCEL, &c, 1); }
    s_qid++;
    u8 b[4 + KJ_READ_MAX];
    b[0] = s_qid; b[1] = (u8)(flags | (s_kata ? 1 : 0)); b[2] = s_seg; b[3] = page;
    for (u32 i = 0; i < s_rlen; i++) b[4 + i] = s_read[i];
    if (link_send(LBA_T_KANJI_QUERY, b, (u16)(4 + s_rlen)) == 0 || g_kanji_test_online) {
        s_wait = true; s_sent_frame = g_frame; s_stats_q++;
        s_stage.page = -1; s_stage.got = 0;
    } else { s_wait = false; local_page(); }
}

// ------------------------------------------------------------------ drawing
static void cell_rect(int i, int *x, int *y) { *x = 3 + (i & 1) * CELL_W; *y = CELLS_Y + (i >> 1) * CELL_H; }

static void draw_cell(int i)
{
    int x, y; cell_rect(i, &x, &y);
    KjPage *pg = &s_cache[s_cur];
    bool focus = i == s_focus;
    pk_rect(x, y, CELL_W - 1, CELL_H, focus ? PK_SKY : PK_WHITE);
    if (focus) pk_frame(x, y, CELL_W - 1, CELL_H, PK_AMBER);
    if (pg->page < 0 || i >= pg->n) return;
    const KjCand *c = &pg->c[i];
    char num[2] = { (char)('0' + (i + 1) % 10), 0 };
    if (c->flags & 2) pk_text(x + 3, y + 2, "\302\267", FONT_G7, PK_AMBER, 0);   // learned: amber ·
    else pk_text(x + 2, y + 2, num, FONT_G7, PK_DARK, 0);
    TextStyle st = { FONT_G9, PK_INK, 0, 0 };
    int w = text_draw_n(CANVAS_FIXED, x + 10, y, (const char *)c->s, c->len, &st, CELL_W - 14);
    if (c->flags & 16) pk_text(x + 11 + w, y + 2, "+", FONT_G7, PK_DARK, 0);
}

static void draw_header(void)
{
    pk_rect(2, KJ_Y, 236, 13, PK_FACE);
    int cw = pk_chip(5, HDR_Y, S(STR_IME_CONVERT), PK_AMBER, PK_INK, PK_FACE);
    int rx = 5 + cw + 5;
    if (s_offline) pk_text(rx, HDR_Y + 1, S(STR_IME_KANA_ONLY), FONT_G7, PK_DARK, 195 - rx);
    else if (s_local && s_status == 0xFE) pk_text(rx, HDR_Y + 1, S(STR_IME_LOCAL), FONT_G7, PK_DARK, 195 - rx);
    else {
        // reading of the current segment (ink), rest dim
        u32 seg = s_seg ? s_seg : s_seg_auto, i = 0, nb = 0;
        const u8 *p = s_read, *e = s_read + s_rlen;
        while (p < e && i < seg) { utf8_next(&p, e); i++; }
        nb = (u32)(p - s_read);
        TextStyle a = { FONT_G7, PK_INK, 0, 0 }, b = { FONT_G7, PK_DARK, 0, 0 };
        int w = text_draw_n(CANVAS_FIXED, rx, HDR_Y + 1, (const char *)s_read, nb, &a, 195 - rx);
        if (nb < s_rlen && rx + w < 190) text_draw_n(CANVAS_FIXED, rx + w + 2, HDR_Y + 1, (const char *)s_read + nb, s_rlen - nb, &b, 193 - rx - w);
        pk_rect(rx, HDR_Y + 10, w, 1, PK_ORANGE);
    }
    char pg[12];
    if (s_wait) { pg[0] = (char)0xE2; pg[1] = (char)0x80; pg[2] = (char)0xA6; pg[3] = 0; }   // …
    else { int k = 0; u8 a = (u8)(s_page + 1), b = s_pages ? s_pages : 1;
        if (a >= 10) { pg[k++] = (char)('0' + a / 10); }
        pg[k++] = (char)('0' + a % 10); pg[k++] = '/';
        if (b >= 10) { pg[k++] = (char)('0' + b / 10); }
        pg[k++] = (char)('0' + b % 10); pg[k] = 0; }
    pk_text_r(235, HDR_Y + 1, pg, FONT_G7, s_local && !s_offline ? PK_ORANGE : PK_DARK);
    pk_rect(2, KJ_Y + 13, 236, 1, PK_BEV);
}

void kanji_draw(void)
{
    if (!s_open) return;
    pk_rect(2, KJ_Y, 236, 145 - KJ_Y, PK_FACE);
    draw_header();
    pk_rect(2, CELLS_Y + 5 * CELL_H, 236, 145 - (CELLS_Y + 5 * CELL_H), PK_FACE);
    for (int i = 0; i < KJ_PER_PAGE; i++) draw_cell(i);
    pk_taskbar(S(STR_HINT_IME_SHEET), 0);
}

// ------------------------------------------------------------------ open / close
bool kanji_open(const u8 *reading, u32 len, bool cont)
{
    if (!len) return false;
    if (len > KJ_READ_MAX) { len = KJ_READ_MAX; while (len && (reading[len] & 0xC0) == 0x80) len--; }
    for (u32 i = 0; i < len; i++) s_read[i] = reading[i];
    s_rlen = (u8)len; s_nch = (u8)cp_len(reading, len);
    { const u8 *p = s_read; u32 cp = utf8_next(&p, s_read + s_rlen); s_kata = cp >= 0x30A1 && cp <= 0x30FA; }
    s_open = true; s_focus = 0; s_moved = false; s_seg = 0; s_status = 0; s_local = false; s_page = 0; s_pages = 1; s_seg_auto = s_nch;
    for (int i = 0; i < KJ_CACHE; i++) s_cache[i].page = -1;
    s_offline = (link_state() != LBA_ST_SESSION && !g_kanji_test_online) || g_ime_ja == 2;
    if (s_offline) local_page();
    else send_query(0, cont ? 4 : 0);
    kanji_draw();
    return true;
}

void kanji_close(void)
{
    if (!s_open) return;
    if (s_wait) { u8 c = s_qid; link_send(LBA_T_KANJI_CANCEL, &c, 1); }
    s_open = false; s_wait = false;
}

// Focused candidate for the INPUT inline preview: surface and consumed kana count.
const u8 *kanji_preview(u32 *len, u32 *consumed)
{
    KjPage *pg = &s_cache[s_cur];
    if (!s_open || pg->page < 0 || s_focus >= pg->n) { *len = 0; *consumed = 0; return 0; }
    *len = pg->c[s_focus].len; *consumed = pg->c[s_focus].consumed;
    return pg->c[s_focus].s;
}

// ------------------------------------------------------------------ packets
void kanji_on_packet(u8 type, const u8 *p, u16 len)
{
    if (type != LBA_T_KANJI_CANDIDATES || len < 8 || !s_open) return;
    if (p[0] != s_qid) return;                                   // stale
    u8 page = p[1], pages = p[2], part = p[3], parts = p[4], n = p[5];
    if (parts == 0 || parts > 4 || part >= parts) return;
    if (s_stage.page != page) { s_stage.page = page; s_stage.got = 0; s_stage.n = 0; s_stage.parts = parts; }
    u32 o = 8;
    for (u32 i = 0; i < n && s_stage.n < KJ_PER_PAGE && o + 3 <= len; i++) {
        u8 l = p[o + 2]; if (o + 3 + l > len) break;
        KjCand *c = &s_stage.c[s_stage.n++];
        c->consumed = p[o]; c->flags = p[o + 1];
        u8 m = l < KJ_SURF_MAX ? l : KJ_SURF_MAX;
        while (m < l && m && (p[o + 3 + m] & 0xC0) == 0x80) m--;
        c->len = m; for (u32 k = 0; k < m; k++) c->s[k] = p[o + 3 + k];
        o += 3u + l;
    }
    s_stage.got |= (u8)(1u << part);
    if (s_stage.got != (u8)((1u << parts) - 1)) return;          // wait for every part
    // a late reply after the local fallback replaces it only if the focus did not move
    if (s_local && s_moved) { s_wait = false; return; }
    int slot = page % KJ_CACHE;
    s_cache[slot] = s_stage; s_cache[slot].page = page;
    s_stage.page = -1;
    s_wait = false; s_local = false;
    s_pages = pages ? pages : 1; s_page = page; s_cur = (u8)slot;
    s_status = p[6];
    if (page == 0) s_seg_auto = p[7] ? p[7] : s_nch;
    if (s_focus >= s_cache[slot].n) s_focus = 0;
    kanji_draw();
}

// ------------------------------------------------------------------ input
static void show_page(u8 page)
{
    KjPage *pg = find_page(page);
    if (pg) { s_cur = (u8)(pg - s_cache); s_page = page; s_focus = 0; kanji_draw(); return; }
    if (s_offline || s_local) return;
    send_query(page, 0);
    draw_header();
}

static void move_focus(int to)
{
    int old = s_focus;
    if (to != old) sound_play(SND_CURSOR);
    s_focus = (u8)to; s_moved = true;
    draw_cell(old); draw_cell(s_focus);
}

// Returns KJ_* (app.h); on KJ_COMMIT / KJ_COMMIT_SEND, out holds the surface (len) and
// *consumed the number of reading characters it replaces.
int kanji_update(u16 hit, u16 rep, u8 *out, u32 *out_len, u32 *consumed)
{
    if (!s_open) return KJ_NONE;
    if (s_wait && g_frame - s_sent_frame >= KJ_TIMEOUT_F) {      // 90 f: local list + "…"
        local_page(); s_status = 0xFE; kanji_draw();
    }
    KjPage *pg = &s_cache[s_cur];
    int n = pg->page >= 0 ? pg->n : 0;
    bool sel = key_held() & KEY_SELECT;
    if (sel && (rep & (KEY_LEFT | KEY_RIGHT)) && !s_offline) {
        int seg = (s_seg ? s_seg : s_seg_auto) + ((rep & KEY_LEFT) ? -1 : 1);
        if (seg >= 1 && seg <= s_nch) { sound_play(SND_TAB); s_seg = (u8)seg; s_focus = 0; s_moved = false; for (int i = 0; i < KJ_CACHE; i++) s_cache[i].page = -1; send_query(0, 2); kanji_draw(); }
        return KJ_NONE;
    }
    if (n) {
        if (rep & KEY_UP) {     // same column, wraps inside the page
            int t = s_focus >= 2 ? s_focus - 2 : s_focus & 1;
            if (s_focus < 2) while (t + 2 < n) t += 2;
            if (t < n) move_focus(t);
        }
        if (rep & KEY_DOWN) move_focus(s_focus + 2 < n ? s_focus + 2 : ((s_focus & 1) < n ? (s_focus & 1) : 0));
        if (rep & (KEY_LEFT | KEY_RIGHT)) move_focus((s_focus ^ 1) < n ? (s_focus ^ 1) : s_focus);
    }
    if (hit & KEY_L) { if (s_page > 0) { sound_play(SND_PAGE); show_page((u8)(s_page - 1)); } else sound_play(SND_BUZZ); }
    if (hit & KEY_R) { if (s_page + 1 < s_pages) { sound_play(SND_PAGE); show_page((u8)(s_page + 1)); } else sound_play(SND_BUZZ); }
    if (hit & KEY_B) { sound_play(SND_BACK); kanji_close(); return KJ_CANCEL; }
    if ((hit & (KEY_A | KEY_START)) && n && s_focus < n) {
        const KjCand *c = &pg->c[s_focus];
        for (u32 i = 0; i < c->len; i++) out[i] = c->s[i];
        *out_len = c->len; *consumed = c->consumed;
        if (!s_local && !s_offline) { u8 b[3] = { s_qid, s_page, s_focus }; link_send(LBA_T_KANJI_COMMIT, b, 3); s_stats_c++; }
        s_open = false; s_wait = false;
        if (!(hit & KEY_START)) sound_play(SND_SELECT);   // START: the send sound follows
        return (hit & KEY_START) ? KJ_COMMIT_SEND : KJ_COMMIT;
    }
    return KJ_NONE;
}

u32 kanji_stats(u32 *commits) { *commits = s_stats_c; return s_stats_q; }
