// LLM Boy Advance - boot / title screen (spec 4.1, Pocket OS look: design renewal 2026-12).
// Reference: docs/design/renewal/render.mjs d3Boot(), png/d3_boot.png.
// M7+ title animation (Motion Full only; Reduced = the static screen): the logo band drops in
// as OBJ sprites with a bounce, a golden shine sweeps across it, the robot blinks and its
// antenna light pulses, sparkles twinkle on the desk and "Press START" blinks. Everything is
// OBJ (VRAM 6.5 KB of the free OBJ area) + 3 OBJ palette banks; the BG canvas changes only
// twice (logo band erased before the drop, drawn back on landing), so the per-VBlank tile
// budget is untouched. The settled frame is exactly the static design (d3_boot.png).
#include "app/app.h"
#include "link/link.h"
#include "palettes.h"

#define ROM_VERSION "v0.1.0"

// 16x16 mascot, drawn 2x. '1'/'4' ink, '2' face, '3' sky, '5' orange.
static const char *const k_robot[16] = {
    ".......11.......", ".......22.......", "...1111111111...", "..122222222221..",
    "..123333333321..", ".1123433334321.1", ".1123433334321.1", "..123333333321..",
    "..123335533321..", "..122222222221..", "...1111111111...", "....12222221....",
    "..112222222211..", ".12212222221221.", ".11.12222221.11.", ".....111111.....",
};

static void draw_logo(void)
{
    static const char L1[] = "LLM BOY";
    // heavy = 3 horizontal passes of 2x bold italic Galmuri11
    #define HEAVY(x, y, role) for (int d = 0; d < 3; d++) pk_logo_text((x) + d, (y), L1, FONT_G11, 2, 12, 3, 0, (role))
    static const s8 k_out[8][2] = { {-1,0},{1,0},{0,-1},{0,1},{-1,-1},{1,1},{1,-1},{-1,1} };
    for (int i = 0; i < 8; i++) HEAVY(50 + k_out[i][0], 14 + k_out[i][1], PK_DESK);
    HEAVY(52, 17, PK_DEEP);
    // Pocket: white on navy. Dark/light themes keep the logo on their brightest/darkest ink.
    u8 face = g_set.theme == THEME_POCKET ? PK_WHITE : PAL_INK_HI;
    HEAVY(50, 14, face);
    #undef HEAVY
    pk_rect(52, 46, 156, 2, PK_ORANGE);
    for (int d = 0; d < 2; d++) pk_logo_text(52 + d, 52, "ADVANCE", FONT_G9, 1, 0, 0, 1, face);
    TextStyle tag = { FONT_G7, g_set.theme == THEME_POCKET ? PK_SKY : PAL_INK, 0, 0 };
    text_draw(CANVAS_FIXED, 132, 54, "chat \302\267 agent \302\267 \355\225\234/\346\227\245/EN", &tag, 106);
}

static u32 s_boot_f; static u8 s_boot_off;

// ---- title animation ------------------------------------------------------------------
#define BA_X0     48           // logo band: 12 x 2 sprites of 16x32 at (48, 8) .. (240, 72)
#define BA_Y0     8
#define BA_COLS   12
#define BA_ROWS   2
#define BA_SENT   PAL_ADD      // band background while capturing (unused by the logo)
#define BA_T_FX   (BA_COLS * BA_ROWS * 8)   // OBJ tile of the small effect sprites
enum { FX_TW0 = 0, FX_TW1, FX_TW2, FX_EYE, FX_ANT, FX_COVER, FX_TILES = FX_COVER + 8 };
#define BA_LAND   28           // frames: drop (ease-in 14) + two bounces
#define BA_SHINE0 (BA_LAND + 8)
#define BA_SHINE_EVERY 360
#define BA_SHINE_F 30

EWRAM_BSS static u32 s_logo_tiles[BA_COLS * BA_ROWS * 8 * 8];
EWRAM_BSS static u32 s_fx_tiles[FX_TILES * 8];
EWRAM_BSS static u16 s_objpal[3][16];
static u8  s_anim;             // 1 = animating (Motion Full)
static u8  s_cv_logo;          // the canvas holds the logo (else the band is plain desk)
static u8  s_cv_ready;         // ... and it has been committed
static u8  s_pal_key = 0xFF;
static u32 s_t;                // animation frame (counts from the first fully drawn frame)
static u8  s_started;
static PkRect s_win;
#ifdef TEST_MAILBOX
static u8 s_test_mode;         // 0 static (goldens), 1 play, 2 frozen at s_t
static u32 s_test_t;
#endif

static const s8 k_drop[BA_LAND] = {   // logo band y offset per frame: ease-in drop, two bounces
    -72, -72, -70, -68, -64, -59, -53, -46, -39, -30, -21, -12, -6, -2,
    0, -3, -5, -6, -7, -6, -5, -3, 0, -1, -2, -2, -1, 0 };

static u32 swap_nib(u32 w)
{
    u32 o = 0;
    for (int i = 0; i < 8; i++) {
        u32 n = (w >> (4 * i)) & 15;
        n = n == 0 ? BA_SENT : n == BA_SENT ? 0 : n;   // 0 is transparent in OBJ: swap with the sentinel
        o |= n << (4 * i);
    }
    return o;
}

static u16 mix_gold(u16 c, int k)   // k/4 of the way to a warm gold
{
    int r = c & 31, g = (c >> 5) & 31, b = (c >> 10) & 31;
    r += ((31 - r) * k) >> 2; g += ((28 - g) * k) >> 2; b += ((12 - b) * k) >> 2;
    return (u16)(r | g << 5 | b << 10);
}

static void anim_palettes(void)
{
    u8 key = (u8)(g_set.theme * 2 + g_set.gamma);
    if (key == s_pal_key) return;
    s_pal_key = key;
    const u16 *p = g_theme_pal[g_set.theme][g_set.gamma];
    for (int i = 0; i < 16; i++) s_objpal[0][i] = p[i];
    s_objpal[0][BA_SENT] = p[0];
    for (int i = 0; i < 16; i++) { s_objpal[1][i] = mix_gold(s_objpal[0][i], 2); s_objpal[2][i] = mix_gold(s_objpal[0][i], 1); }
    for (u8 b = 0; b < 3; b++) gfx_obj_palette_set((u8)(b + 1), s_objpal[b]);
}

static void px_tile(u32 *t, int x, int y, u8 role) { t[y] = (t[y] & ~(15u << (4 * x))) | (u32)role << (4 * x); }

static void anim_fx_tiles(void)
{
    for (u32 i = 0; i < FX_TILES * 8; i++) s_fx_tiles[i] = 0;
    u32 *t;
    // twinkles: dot, small plus, big plus (white core = sentinel index in bank 1)
    t = &s_fx_tiles[FX_TW0 * 8]; px_tile(t, 3, 3, BA_SENT);
    t = &s_fx_tiles[FX_TW1 * 8]; px_tile(t, 3, 3, BA_SENT); px_tile(t, 2, 3, PK_SKY); px_tile(t, 4, 3, PK_SKY); px_tile(t, 3, 2, PK_SKY); px_tile(t, 3, 4, PK_SKY);
    t = &s_fx_tiles[FX_TW2 * 8];
    for (int d = 1; d <= 3; d++) { u8 c = d == 1 ? BA_SENT : PK_SKY; px_tile(t, 3 - d, 3, c); px_tile(t, 3 + d, 3, c); px_tile(t, 3, 3 - d, c); px_tile(t, 3, 3 + d, c); }
    px_tile(t, 3, 3, BA_SENT); px_tile(t, 2, 2, PK_SKY); px_tile(t, 4, 4, PK_SKY); px_tile(t, 2, 4, PK_SKY); px_tile(t, 4, 2, PK_SKY);
    // closed eye: visor colour with an ink lid line (over the 4x4 eye at sprite (0..3, 2..5))
    t = &s_fx_tiles[FX_EYE * 8];
    for (int y = 2; y < 6; y++) for (int x = 0; x < 4; x++) px_tile(t, x, y, y == 4 ? PK_INK : PK_SKY);
    // antenna light: orange ball with a white glint
    t = &s_fx_tiles[FX_ANT * 8];
    for (int y = 4; y < 8; y++) for (int x = 0; x < 4; x++) if (!((x == 0 || x == 3) && (y == 4 || y == 7))) px_tile(t, x, y, PK_ORANGE);
    px_tile(t, 1, 5, BA_SENT);
    // "Press START" cover: window face colour (32x16 sprite = 8 tiles)
    for (u32 i = FX_COVER * 8; i < FX_TILES * 8; i++) s_fx_tiles[i] = PAL_NIBBLE_X8(PK_FACE);
    gfx_upload_tiles(GFX_DEST_OBJ, BA_T_FX, s_fx_tiles, FX_TILES);
}

// Draw the band with a sentinel background, copy it into OBJ tile order (16x32 sprites, 1D).
static void anim_capture(void)
{
    pk_rect(BA_X0, BA_Y0, BA_COLS * 16, BA_ROWS * 32, BA_SENT);
    draw_logo();
    const Canvas *cv = &g_canvas[CANVAS_FIXED];
    for (int r = 0; r < BA_ROWS; r++)
        for (int c = 0; c < BA_COLS; c++)
            for (int ty = 0; ty < 4; ty++)
                for (int tx = 0; tx < 2; tx++) {
                    u32 ct = canvas_tile_of(cv, (u32)(BA_X0 + c * 16 + tx * 8), (u32)(BA_Y0 + r * 32 + ty * 8));
                    u32 *d = &s_logo_tiles[((u32)(r * BA_COLS + c) * 8 + (u32)(ty * 2 + tx)) * 8];
                    for (int k = 0; k < 8; k++) d[k] = swap_nib(cv->tiles[ct * 8 + k]);
                }
    gfx_upload_tiles(GFX_DEST_OBJ, 0, s_logo_tiles, BA_COLS * BA_ROWS * 8);
}

static void draw_band(bool logo)
{
    pk_desk(BA_X0, BA_Y0, BA_COLS * 16, BA_ROWS * 32);
    if (logo) draw_logo();
    s_cv_logo = logo; s_cv_ready = 0;
}

static OBJ_ATTR *obj_next(void) { return g_oam_used < OAM_MAX ? &g_oam_shadow[g_oam_used++] : 0; }
// shape: 0 square, 1 wide, 2 tall; size 0-3 (tonc ATTR1_SIZE_*)
static void obj_put(int x, int y, u8 shape, u8 size, u16 tile, u8 bank)
{
    OBJ_ATTR *o = obj_next();
    if (!o) return;
    o->attr0 = (u16)((y & 0xFF) | (u16)shape << 14);
    o->attr1 = (u16)((x & 0x1FF) | (u16)size << 14);
    o->attr2 = (u16)(tile | (u16)bank << 12);
}

static void anim_logo_col(int c, int dy, u8 bank)
{
    for (int r = 0; r < BA_ROWS; r++) {
        int y = BA_Y0 + r * 32 + dy;
        if (y <= -32) continue;
        obj_put(BA_X0 + c * 16, y, 2, 2, (u16)((r * BA_COLS + c) * 8), bank);
    }
}

// OAM for animation frame t (a pure function of t, so tests can seek to any frame).
static void anim_frame(u32 t)
{
    oam_shadow_reset();
    // canvas band: plain desk while the sprites drop, the real logo from the landing on
    bool want = t >= BA_LAND;
    if (want != s_cv_logo) draw_band(want);
    if (s_cv_logo && !s_cv_ready && canvas_dirty_count() == 0) s_cv_ready = 1;
    // twinkles: 6 spots, 96-frame cycle each, staggered
    static const u8 k_tw[6][2] = { {8, 12}, {34, 36}, {18, 60}, {222, 82}, {230, 104}, {226, 124} };
    static const u8 k_tw_seq[9] = { 0, 1, 2, 2, 1, 1, 0, 0, 0xFF };
    for (int i = 0; i < 6; i++) {
        u32 ph = (t + (u32)i * 37) % 96;
        if (ph >= 16) continue;
        u8 f = k_tw_seq[ph >> 1];
        if (f != 0xFF) obj_put(k_tw[i][0], k_tw[i][1], 0, 0, (u16)(BA_T_FX + FX_TW0 + f), 1);
    }
    if (t < BA_LAND || !s_cv_ready) {           // whole logo band as sprites
        int dy = t < BA_LAND ? k_drop[t] : 0;
        for (int c = 0; c < BA_COLS; c++) anim_logo_col(c, dy, 1);
    }
    if (t < BA_LAND) return;
    // shine: a gold band (bank 2, edges bank 3) crosses the logo, 2 frames per column
    if (t >= BA_SHINE0 && s_cv_ready) {
        u32 ph = (t - BA_SHINE0) % BA_SHINE_EVERY;
        if (ph < BA_SHINE_F) {
            int p = (int)(ph >> 1) - 1;
            for (int c = p - 1; c <= p + 1; c++) if (c >= 0 && c < BA_COLS) anim_logo_col(c, 0, c == p ? 2 : 3);
        }
    }
    // robot: blink every 200 frames, antenna light 8 of every 64 frames
    if (t % 200 >= 120 && t % 200 < 126) { obj_put(24, 88, 0, 0, BA_T_FX + FX_EYE, 1); obj_put(34, 88, 0, 0, BA_T_FX + FX_EYE, 1); }
    if ((t & 63) < 8) obj_put(28, 74, 0, 0, BA_T_FX + FX_ANT, 1);
    // "Press START": hidden 20 of every 60 frames (a face-coloured cover over the line)
    if (!s_boot_off && (t % 60) >= 40) {
        int w = text_width(S(STR_BOOT_WELCOME), FONT_G9) + 2;
        if (w > s_win.w - 6) w = s_win.w - 6;
        for (int x = 0; x < w; x += 32) {
            int cx = s_win.x + 3 + x;
            if (x + 32 > w) cx = s_win.x + 3 + w - 32;   // last cover ends at the text end
            obj_put(cx, s_win.y + 1, 1, 2, BA_T_FX + FX_COVER, 1);
        }
    }
}

static bool anim_wanted(void)
{
#ifdef TEST_MAILBOX
    return s_test_mode != 0;
#else
    return g_set.motion == 0;
#endif
}

#ifdef TEST_MAILBOX
// MB_CMD_BOOT_ANIM: mode 0 static, 1 play from frame t, 2 show frame t and hold it.
void boot_anim_test(u8 mode, u32 t)
{
    s_test_mode = mode; s_test_t = t;
    if (app_scene() == SCENE_BOOT) app_set_scene(SCENE_BOOT);
}
#endif

void boot_enter(void)
{
    s_boot_f = 0; s_boot_off = 0;
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    textq_clear();
    oam_shadow_reset();
    ui_clear_fixed();
    s_anim = anim_wanted() ? 1 : 0;
    s_started = 0; s_t = 0;
#ifdef TEST_MAILBOX
    if (s_anim) s_t = s_test_t;
#endif

    pk_desk(0, 0, 240, UI_HINT_Y);
    // floor stripes under a sky horizon
    for (int y = 112; y < UI_HINT_Y; y++) pk_rect(0, y, 240, 1, ((y - 112) % 6) < 3 ? PK_TITLE : PK_DESK);
    pk_rect(0, 112, 240, 1, PK_SKY);

    for (int j = 0; j < 16; j++)
        for (int i = 0; i < 16; i++) {
            char ch = k_robot[j][i];
            if (ch == '.') continue;
            pk_rect(14 + i * 2, 80 + j * 2, 2, 2, (ch == '1' || ch == '4') ? PK_INK : ch == '2' ? PK_FACE : ch == '3' ? PK_SKY : PK_ORANGE);
        }

    if (s_anim) {
        s_pal_key = 0xFF;
        anim_palettes();
        anim_fx_tiles();
        anim_capture();
        s_cv_logo = 1;                        // (the capture left the band dirty: redraw it)
        draw_band(s_t >= BA_LAND);
    } else draw_logo();

    PkRect r = pk_window(60, 76, 150, 52, "WELCOME", PK_ICON_SPARK);
    s_win = r;
    static const TextStyle body = { FONT_G9, PK_INK, 0, 0 };
    text_draw(CANVAS_FIXED, r.x + 4, r.y + 1, S(STR_BOOT_WELCOME), &body, r.w - 8);
    pk_button(r.x + 4, r.y + 17, 74, "START", "ST", true);
    pk_button(r.x + 82, r.y + 17, 60, "MENU", "SE", false);

    pk_taskbar(S(STR_HINT_BOOT), ROM_VERSION);
}

// Offline (boot type, spec §4.12): no bridge within 180 f → "link ○ no partner" and the
// desktop-app hint inside the WELCOME window, retried every frame by the link layer.
u8 g_boot_offline_preview;
static void draw_offline(void)
{
    PkRect r = { 64, 91, 142, 33 };
    pk_rect(r.x, r.y, r.w, r.h, PK_WHITE);
    u8 m[4] = { PK_RED, PK_RED, PK_RED, PK_RED };
    pk_icon_map(PK_ICON_LINK, r.x, r.y + 1, m);
    pk_text(r.x + 11, r.y + 1, S(STR_OFFLINE_NO_PARTNER), FONT_G7, PK_RED, r.w - 12);
    TextStyle st = { FONT_G7, PK_INK, 0, 0 };
    const char *t = S(STR_OFFLINE_BOOT); u32 n = 0; while (t[n]) n++;
    text_draw_wrapped(CANVAS_FIXED, r.x, r.y + 11, r.w, 20, (const u8 *)t, n, &st);
    pk_text_r(r.x + r.w, r.y + 1, S(STR_OFFLINE_RETRY), FONT_G7, PK_DARK);
    s_boot_off = 1;
}

void boot_update(void)
{
    s_boot_f++;
    if (s_anim) {
        anim_palettes();
        // the clock starts once the screen is fully drawn (the scene switch keeps it dark until then)
        if (!s_started && canvas_dirty_count() == 0 && s_boot_f > 3) s_started = 1;
        if (s_started) {
            anim_frame(s_t);
#ifdef TEST_MAILBOX
            if (s_test_mode != 2) s_t++;
            TC_SET(busy, s_test_mode == 2 && (!s_cv_ready && s_t >= BA_LAND) ? 1 : 0);
#else
            s_t++;
#endif
        }
    }
#ifndef TEST_MAILBOX
    if (!s_boot_off && s_boot_f >= 180 && link_state() != LBA_ST_SESSION) draw_offline();
#endif
    if (g_boot_offline_preview && !s_boot_off) draw_offline();
    if (s_boot_off && link_state() == LBA_ST_SESSION) app_set_scene(SCENE_BOOT);   // back online: plain title
    u16 hit = key_hit();
    if (hit & (KEY_START | KEY_A)) app_set_scene(link_state() == LBA_ST_SESSION ? SCENE_MODELS : SCENE_CHAT);
    else if (hit & KEY_SELECT) app_set_scene(SCENE_SETTINGS);
}
