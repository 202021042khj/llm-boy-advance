// LLM Boy Advance - boot / title screen (spec 4.1, Pocket OS look: design renewal 2026-12).
// Reference: docs/design/renewal/render.mjs d3Boot(), png/d3_boot.png.
#include "app/app.h"
#include "link/link.h"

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
void boot_enter(void)
{
    s_boot_f = 0; s_boot_off = 0;
    g_regs.dispcnt &= (u16)~DCNT_BG0;
    textq_clear();
    oam_shadow_reset();
    ui_clear_fixed();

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

    draw_logo();

    PkRect r = pk_window(60, 76, 150, 52, "WELCOME", PK_ICON_SPARK);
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
#ifndef TEST_MAILBOX
    if (!s_boot_off && s_boot_f >= 180 && link_state() != LBA_ST_SESSION) draw_offline();
#endif
    if (g_boot_offline_preview && !s_boot_off) draw_offline();
    if (s_boot_off && link_state() == LBA_ST_SESSION) app_set_scene(SCENE_BOOT);   // back online: plain title
    u16 hit = key_hit();
    if (hit & (KEY_START | KEY_A)) app_set_scene(link_state() == LBA_ST_SESSION ? SCENE_MODELS : SCENE_CHAT);
    else if (hit & KEY_SELECT) app_set_scene(SCENE_SETTINGS);
}
