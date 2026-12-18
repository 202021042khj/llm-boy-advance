// LLM Boy Advance - VWF blitter (ARM, IWRAM). Shadow canvases only.
#include <tonc_types.h>
#include "text/font.h"

static u32 s_lut[256];   // 1bpp byte -> 4bpp nibble mask (bit i -> nibble i = 0xF)

void vwf_init_lut(void)
{
    for (u32 b = 0; b < 256; b++) {
        u32 m = 0;
        for (u32 i = 0; i < 8; i++)
            if (b & (1u << i)) m |= 0xFu << (i * 4);
        s_lut[b] = m;
    }
}

int vwf_blit(CanvasId cv, int x, int y, u16 gid, const TextStyle *st)
{
    const FontCut *fc = &g_font_cuts[st->cut];
    u32 g = gid < fc->gid_count ? gid : fc->gid_tofu;
    const u8 *cell = fc->cells + g * fc->cell_bytes;
    int adv = fc->adv[g];
    const Canvas *c = &g_canvas[cv];
    u32 fgx = PAL_NIBBLE_X8(st->fg & 15);
    u32 bold = st->flags & TS_BOLD;
    u32 sh = (u32)x & 7;
    int tx0 = x >> 3;                     // arithmetic shift: floor for negatives
    int top = y + fc->cell_y;
    u32 rows = c->rows;
    u32 *tiles = c->tiles;
    u32 *dirty = c->dirty;
    u32 rb = fc->row_bytes;
    u32 h = fc->cell_h;

    for (u32 r = 0; r < h; r++, cell += rb) {
        u32 bits = cell[0];
        if (rb == 2) bits |= (u32)cell[1] << 8;
        if (!bits) continue;
        if (bold) bits |= bits << 1;
        int py = top + (int)r;
        if (cv == CANVAS_LOG) py &= GFX_LOG_H - 1;
        else if (py < 0 || py >= c->height) continue;
        bits <<= sh;
        u32 ty = (u32)py >> 3, wy = (u32)py & 7;
        for (int k = 0; bits; k++, bits >>= 8) {
            u32 b = bits & 0xFF;
            if (!b) continue;
            int tx = tx0 + k;
            if (tx < 0 || tx >= c->cols) continue;
            u32 t = (u32)tx * rows + ty;
            u32 *w = &tiles[t * 8 + wy];
            u32 m = s_lut[b];
            *w = (*w & ~m) | (m & fgx);
            dirty[t >> 5] |= 1u << (t & 31);
        }
    }
    if (bold) adv++;
    if (st->flags & TS_UNDERLINE) {
        int uy = fc->cell_y + fc->baseline;
        if (uy >= fc->line_px) uy = fc->line_px - 1;
        canvas_hline(cv, x, y + uy, adv, st->fg);
    }
    return adv;
}
