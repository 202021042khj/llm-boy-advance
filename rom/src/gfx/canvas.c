// LLM Boy Advance - shadow canvases (EWRAM) and OAM shadow (IWRAM).
// Shadow-only: nothing here touches VRAM/OAM/palette RAM (commit.c does).
#include <tonc_types.h>
#include <string.h>
#include "gfx/gfx.h"

#define LOG_DIRTY_WORDS   ((VRAM_BG_LOG_TILES + 31) / 32)
#define FIXED_DIRTY_WORDS ((VRAM_BG_FIXED_TILES + 31) / 32)

EWRAM_BSS static u32 s_log_tiles[VRAM_BG_LOG_TILES * 8] __attribute__((aligned(4)));
EWRAM_BSS static u32 s_fixed_tiles[VRAM_BG_FIXED_TILES * 8] __attribute__((aligned(4)));
static u32 s_log_dirty[LOG_DIRTY_WORDS];       // IWRAM .bss (zeroed by crt0)
static u32 s_fixed_dirty[FIXED_DIRTY_WORDS];

const Canvas g_canvas[CANVAS_COUNT] = {
    { s_log_tiles,   s_log_dirty,   GFX_LOG_COLS,   GFX_LOG_ROWS,   GFX_LOG_W,   GFX_LOG_H,
      VRAM_BG_LOG_TILES,   0, GFX_LOG_CBB,    {0, 0, 0} },
    { s_fixed_tiles, s_fixed_dirty, GFX_FIXED_COLS, GFX_FIXED_ROWS, GFX_FIXED_W, GFX_FIXED_H,
      VRAM_BG_FIXED_TILES, 0, GFX_SHARED_CBB, {0, 0, 0} },
};

OBJ_ATTR g_oam_shadow[OAM_MAX] __attribute__((aligned(4)));
u8 g_oam_used;

void oam_shadow_reset(void)
{
    for (int i = 0; i < OAM_MAX; i++) {
        g_oam_shadow[i].attr0 = ATTR0_HIDE;
        g_oam_shadow[i].attr1 = 0;
        g_oam_shadow[i].attr2 = 0;
        g_oam_shadow[i].fill = 0;
    }
    g_oam_used = 0;
}

// Fill span [x0,x1) of one pixel row y (canvas coordinates, already clipped/wrapped).
static void fill_row_span(const Canvas *c, CanvasId id, int x0, int x1, u32 y, u32 fill)
{
    while (x0 < x1) {
        int tx = x0 >> 3;
        int sx = x0 & 7;
        int ex = (tx << 3) + 8;
        if (ex > x1) ex = x1;
        int n = ex - x0;                       // 1..8 pixels in this tile
        u32 m = (n == 8) ? 0xFFFFFFFFu : (((1u << (n * 4)) - 1u) << (sx * 4));
        u32 t = (u32)tx * c->rows + (y >> 3);
        u32 *w = &c->tiles[t * 8 + (y & 7)];
        *w = (*w & ~m) | (fill & m);
        canvas_mark_dirty(id, t);
        x0 = ex;
    }
}

void canvas_fill_rect(CanvasId id, int x, int y, int w, int h, u8 role)
{
    const Canvas *c = &g_canvas[id];
    if (x < 0) { w += x; x = 0; }
    if (x + w > c->width) w = c->width - x;
    if (w <= 0 || h <= 0) return;
    u32 fill = PAL_NIBBLE_X8(role & 15);
    for (int r = 0; r < h; r++) {
        int py = y + r;
        if (id == CANVAS_LOG) py &= GFX_LOG_H - 1;
        else if (py < 0 || py >= c->height) continue;
        fill_row_span(c, id, x, x + w, (u32)py, fill);
    }
}

void canvas_hline(CanvasId id, int x, int y, int w, u8 role)
{
    canvas_fill_rect(id, x, y, w, 1, role);
}

void canvas_clear(CanvasId id, u8 role)
{
    const Canvas *c = &g_canvas[id];
    u32 fill = PAL_NIBBLE_X8(role & 15);
    u32 n = (u32)c->tile_count * 8;
    for (u32 i = 0; i < n; i++) c->tiles[i] = fill;
    u32 words = (c->tile_count + 31u) / 32u;
    for (u32 i = 0; i < words; i++) c->dirty[i] = 0xFFFFFFFFu;
    if (c->tile_count & 31) c->dirty[words - 1] = (1u << (c->tile_count & 31)) - 1u;
}

void canvas_mark_dirty_rect(CanvasId id, int x, int y, int w, int h)
{
    const Canvas *c = &g_canvas[id];
    if (x < 0) { w += x; x = 0; }
    if (x + w > c->width) w = c->width - x;
    if (w <= 0 || h <= 0) return;
    int tx0 = x >> 3, tx1 = (x + w - 1) >> 3;
    int ty0 = y >> 3, ty1 = (y + h - 1) >> 3;
    for (int ty = ty0; ty <= ty1; ty++) {
        int row = ty;
        if (id == CANVAS_LOG) row &= GFX_LOG_ROWS - 1;
        else if (row < 0 || row >= c->rows) continue;
        for (int tx = tx0; tx <= tx1; tx++)
            canvas_mark_dirty(id, (u32)tx * c->rows + (u32)row);
    }
}

static u32 popcnt32(u32 v)
{
    v = v - ((v >> 1) & 0x55555555u);
    v = (v & 0x33333333u) + ((v >> 2) & 0x33333333u);
    return (((v + (v >> 4)) & 0x0F0F0F0Fu) * 0x01010101u) >> 24;
}

u32 canvas_dirty_count(void)
{
    u32 n = 0;
    for (int i = 0; i < LOG_DIRTY_WORDS; i++) n += popcnt32(s_log_dirty[i]);
    for (int i = 0; i < FIXED_DIRTY_WORDS; i++) n += popcnt32(s_fixed_dirty[i]);
    return n;
}
