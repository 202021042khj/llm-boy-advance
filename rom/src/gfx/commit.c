// LLM Boy Advance - the ONLY file that writes VRAM, OAM, palette RAM and the
// display IO registers (contracts.md "VRAM write rule").
//   gfx_init()          boot, forced blank
//   gfx_isr_vblank()    VBlank ISR: g_regs -> IO registers
//   gfx_vblank_commit() main loop right after VBlankIntrWait(): shadows -> VRAM (DMA3)
#include <tonc_types.h>
#include <tonc_memmap.h>
#include <tonc_memdef.h>
#include "gfx/gfx.h"
#include "core/test_mailbox.h"
#include "palettes.h"

GfxRegs g_regs;
EWRAM_BSS u16 g_map_chrome[32 * 32] __attribute__((aligned(4)));
EWRAM_BSS u16 g_map_back[32 * 32] __attribute__((aligned(4)));

static const u16 *s_pal_pending;
static u32 s_map_dirty_chrome, s_map_dirty_back;

typedef struct Upload {
    const u8 *src;
    u16 tile;
    u16 n;
    u8  dest;
} Upload;
static Upload s_upq[GFX_UPLOAD_QUEUE];
static u8 s_upq_head, s_upq_count;
#ifdef TEST_MAILBOX
static u32 s_obj_tiles_hi;
#endif

#define VRAM_CBB(n)     (MEM_VRAM + (u32)(n) * 0x4000u)
#define VRAM_SBB(n)     (MEM_VRAM + (u32)(n) * 0x800u)
#define VRAM_OBJ_BASE   (MEM_VRAM + 0x10000u)
#define MAP_ROW_BYTES   64
#define MAP_ROWS_MAX_PER_COMMIT 16

static inline void dma3_copy32(u32 dst, const void *src, u32 words)
{
    REG_DMA3CNT = 0;
    REG_DMA3SAD = (u32)src;
    REG_DMA3DAD = dst;
    REG_DMA3CNT = DMA_ENABLE | DMA_AT_NOW | DMA_32 | words;
    while (REG_DMA3CNT & DMA_ENABLE) { }   // finish before the next DMA reprograms DMA3
}

static inline void dma3_fill32(u32 dst, const volatile u32 *val, u32 words)
{
    REG_DMA3CNT = 0;
    REG_DMA3SAD = (u32)val;
    REG_DMA3DAD = dst;
    REG_DMA3CNT = DMA_ENABLE | DMA_AT_NOW | DMA_32 | DMA_SRC_FIXED | words;
    while (REG_DMA3CNT & DMA_ENABLE) { }
}

// ---------------------------------------------------------------------------
void gfx_palette_set(const u16 *pal16) { s_pal_pending = pal16; }
static const u16 *s_objpal_pending[4];
void gfx_obj_palette_set(u8 bank, const u16 *pal16) { if (bank >= 1 && bank <= 3) s_objpal_pending[bank] = pal16; }

void gfx_map_dirty_row(u8 bg, u8 row)
{
    if (row >= 32) return;
    if (bg == GFX_BG_CHROME) s_map_dirty_chrome |= 1u << row;
    else if (bg == GFX_BG_BACK) s_map_dirty_back |= 1u << row;
}

bool gfx_upload_tiles(GfxUploadDest dest, u16 tile_index, const void *src, u16 n_tiles)
{
    if (n_tiles == 0) return true;
    if (dest == GFX_DEST_BG_SHARED) {
        if (tile_index < GFX_CHROME_TILE_FIRST || tile_index + n_tiles > GFX_TILE_CLEAR + 1) return false;
    } else if (dest == GFX_DEST_OBJ) {
        if (tile_index + n_tiles > OBJ_TILES_MAX) return false;
    } else {
        return false;
    }
    if (s_upq_count >= GFX_UPLOAD_QUEUE) return false;
    Upload *u = &s_upq[(s_upq_head + s_upq_count) % GFX_UPLOAD_QUEUE];
    u->src = (const u8 *)src;
    u->tile = tile_index;
    u->n = n_tiles;
    u->dest = (u8)dest;
    s_upq_count++;
    return true;
}

// ---------------------------------------------------------------------------
void gfx_init(void)
{
    static volatile u32 zero;
    zero = 0;

    g_regs.dispcnt = DCNT_BLANK;   // ISR keeps forced blank until setup is done
    REG_DISPCNT = DCNT_BLANK;
    REG_BLDCNT = 0;
    REG_BLDY = 0;

    // Clear BG + OBJ VRAM (96KB), palette, OAM (hidden).
    dma3_fill32(MEM_VRAM, &zero, 0x18000u / 4);
    dma3_fill32(MEM_PAL, &zero, 0x400u / 4);

    // Shadows.
    canvas_clear(CANVAS_LOG, PAL_PAPER);
    canvas_clear(CANVAS_FIXED, PAL_PAPER);
    oam_shadow_reset();
    dma3_copy32(MEM_OAM, g_oam_shadow, sizeof(OBJ_ATTR) * OAM_MAX / 4);

    // Static LOG map (SBB28): column-major unique tiles, cols 30-31 -> tile 0.
    {
        static EWRAM_BSS u16 row[32] __attribute__((aligned(4)));
        for (u32 r = 0; r < 32; r++) {
            for (u32 c = 0; c < 32; c++)
                row[c] = (u16)(c < GFX_LOG_COLS ? c * GFX_LOG_ROWS + r : 0);
            dma3_copy32(VRAM_SBB(GFX_LOG_SBB) + r * MAP_ROW_BYTES, row, MAP_ROW_BYTES / 4);
        }
        // FIXED map (SBB29): rows 0-19 unique tiles, everything else the clear tile.
        for (u32 r = 0; r < 32; r++) {
            for (u32 c = 0; c < 32; c++)
                row[c] = (u16)((c < GFX_FIXED_COLS && r < GFX_FIXED_ROWS)
                               ? c * GFX_FIXED_ROWS + r : GFX_TILE_CLEAR);
            dma3_copy32(VRAM_SBB(GFX_FIXED_SBB) + r * MAP_ROW_BYTES, row, MAP_ROW_BYTES / 4);
        }
    }
    for (u32 i = 0; i < 32 * 32; i++) {
        g_map_chrome[i] = GFX_TILE_CLEAR;
        g_map_back[i] = GFX_TILE_CLEAR;
    }
    dma3_copy32(VRAM_SBB(GFX_CHROME_SBB), g_map_chrome, 2048 / 4);
    dma3_copy32(VRAM_SBB(GFX_BACK_SBB), g_map_back, 2048 / 4);
    s_map_dirty_chrome = s_map_dirty_back = 0;

    // Canvas tiles: everything is paper (0) == the cleared VRAM; drop dirty bits.
    for (int id = 0; id < CANVAS_COUNT; id++) {
        const Canvas *c = &g_canvas[id];
        for (u32 i = 0; i < (c->tile_count + 31u) / 32u; i++) c->dirty[i] = 0;
    }

    // Palette: Graphite, emulator gamma, BG bank 0 + OBJ bank 0.
    dma3_copy32(MEM_PAL, g_theme_pal[THEME_POCKET][GAMMA_EMULATOR], 32 / 4);
    dma3_copy32(MEM_PAL + 0x200, g_theme_pal[THEME_POCKET][GAMMA_EMULATOR], 32 / 4);
    s_pal_pending = 0;
    s_upq_head = s_upq_count = 0;

    // Register shadow (applied by the VBlank ISR).
    g_regs.dispcnt = DCNT_MODE0 | DCNT_BG0 | DCNT_BG1 | DCNT_BG2 | DCNT_OBJ | DCNT_OBJ_1D | DCNT_WIN0;
    g_regs.bgcnt[0] = (u16)(BG_CBB(GFX_LOG_CBB) | BG_SBB(GFX_LOG_SBB) | BG_4BPP | BG_REG_32x32 | BG_PRIO(2));
    g_regs.bgcnt[1] = (u16)(BG_CBB(GFX_SHARED_CBB) | BG_SBB(GFX_FIXED_SBB) | BG_4BPP | BG_REG_32x32 | BG_PRIO(0));
    g_regs.bgcnt[2] = (u16)(BG_CBB(GFX_SHARED_CBB) | BG_SBB(GFX_CHROME_SBB) | BG_4BPP | BG_REG_32x32 | BG_PRIO(1));
    g_regs.bgcnt[3] = (u16)(BG_CBB(GFX_SHARED_CBB) | BG_SBB(GFX_BACK_SBB) | BG_4BPP | BG_REG_32x32 | BG_PRIO(3));
    for (int i = 0; i < 4; i++) { g_regs.bg_hofs[i] = 0; g_regs.bg_vofs[i] = 0; }
    // WIN0 = BODY (0,12)-(240,132): log layer only shows inside it.
    g_regs.win0h = (0 << 8) | 240;
    g_regs.win0v = (UI_BODY_Y << 8) | (UI_BODY_Y + UI_BODY_H);
    g_regs.win1h = 0;
    g_regs.win1v = 0;
    g_regs.winin = 0x3F;                    // WIN0: BG0-3, OBJ, blend
    g_regs.winout = 0x3E;                   // outside: BG1-3, OBJ, blend (no log)
    g_regs.bldcnt = 0;
    g_regs.bldalpha = 0;
    g_regs.bldy = 0;
    g_regs.mosaic = 0;

    // Apply once now so the forced blank ends deterministically at first VBlank.
    REG_BG0CNT = g_regs.bgcnt[0];
    REG_BG1CNT = g_regs.bgcnt[1];
    REG_BG2CNT = g_regs.bgcnt[2];
    REG_BG3CNT = g_regs.bgcnt[3];

    TC_SET(vram_bg_bytes, VRAM_BG_BYTES_USED);
}

void gfx_isr_vblank(void)
{
    const GfxRegs *r = &g_regs;
    REG_DISPCNT = r->dispcnt;
    REG_BG0CNT = r->bgcnt[0];
    REG_BG1CNT = r->bgcnt[1];
    REG_BG2CNT = r->bgcnt[2];
    REG_BG3CNT = r->bgcnt[3];
    REG_BG0HOFS = r->bg_hofs[0]; REG_BG0VOFS = r->bg_vofs[0];
    REG_BG1HOFS = r->bg_hofs[1]; REG_BG1VOFS = r->bg_vofs[1];
    REG_BG2HOFS = r->bg_hofs[2]; REG_BG2VOFS = r->bg_vofs[2];
    REG_BG3HOFS = r->bg_hofs[3]; REG_BG3VOFS = r->bg_vofs[3];
    REG_WIN0H = r->win0h;
    REG_WIN1H = r->win1h;
    REG_WIN0V = r->win0v;
    REG_WIN1V = r->win1v;
    REG_WININ = r->winin;
    REG_WINOUT = r->winout;
    REG_BLDCNT = r->bldcnt;
    REG_BLDALPHA = r->bldalpha;
    REG_BLDY = r->bldy;
    REG_MOSAIC = r->mosaic;
}

// ---------------------------------------------------------------------------
static u32 commit_map_rows(u32 *dirty, u32 sbb, const u16 *map, u32 *rows_left)
{
    u32 bytes = 0;
    u32 d = *dirty;
    while (d && *rows_left) {
        u32 r = (u32)__builtin_ctz(d);
        dma3_copy32(VRAM_SBB(sbb) + r * MAP_ROW_BYTES, map + r * 32, MAP_ROW_BYTES / 4);
        d &= ~(1u << r);
        bytes += MAP_ROW_BYTES;
        (*rows_left)--;
    }
    *dirty = d;
    return bytes;
}

static inline bool vcount_ok_for_chunk(void)
{
    u32 vc = REG_VCOUNT;
    return vc >= VCOUNT_VBLANK_FIRST && vc < VCOUNT_COMMIT_LIMIT;
}

void gfx_vblank_commit(void)
{
#ifdef TEST_MAILBOX
    u32 vc_start = REG_VCOUNT;
#endif
    u32 bytes = 0;

    // 1. OAM (1KB).
    dma3_copy32(MEM_OAM, g_oam_shadow, sizeof(OBJ_ATTR) * OAM_MAX / 4);
    bytes += sizeof(OBJ_ATTR) * OAM_MAX;

    // 2. Palette (BG bank 0 + OBJ bank 0).
    if (s_pal_pending) {
        dma3_copy32(MEM_PAL, s_pal_pending, 32 / 4);
        dma3_copy32(MEM_PAL + 0x200, s_pal_pending, 32 / 4);
        s_pal_pending = 0;
        bytes += 64;
    }
    for (u32 b = 1; b <= 3; b++)
        if (s_objpal_pending[b]) {
            dma3_copy32(MEM_PAL + 0x200 + b * 32, s_objpal_pending[b], 32 / 4);
            s_objpal_pending[b] = 0;
            bytes += 32;
        }

    // 3. BG2/BG3 map rows.
    {
        u32 rows_left = MAP_ROWS_MAX_PER_COMMIT;
        bytes += commit_map_rows(&s_map_dirty_chrome, GFX_CHROME_SBB, g_map_chrome, &rows_left);
        bytes += commit_map_rows(&s_map_dirty_back, GFX_BACK_SBB, g_map_back, &rows_left);
    }

    // 4. Queued tile uploads (split if they do not fit the byte budget).
    while (s_upq_count) {
        Upload *u = &s_upq[s_upq_head];
        u32 room = (COMMIT_DMA_BYTES_MAX - COMMIT_TILES_MAX * TILE_BYTES - bytes) / TILE_BYTES;
        if (bytes + COMMIT_TILES_MAX * TILE_BYTES >= COMMIT_DMA_BYTES_MAX) room = 0;
        if (room == 0 || !vcount_ok_for_chunk()) break;
        u32 n = u->n < room ? u->n : room;
        if (n > COMMIT_CHUNK_TILES) n = COMMIT_CHUNK_TILES;
        u32 dst = (u->dest == GFX_DEST_OBJ)
                ? VRAM_OBJ_BASE + (u32)u->tile * TILE_BYTES
                : VRAM_CBB(GFX_SHARED_CBB) + (u32)u->tile * TILE_BYTES;
        dma3_copy32(dst, u->src, n * TILE_BYTES / 4);
        bytes += n * TILE_BYTES;
#ifdef TEST_MAILBOX
        if (u->dest == GFX_DEST_OBJ && u->tile + n > s_obj_tiles_hi) {
            s_obj_tiles_hi = u->tile + n;
            TC_SET(vram_obj_bytes, s_obj_tiles_hi * TILE_BYTES);
        }
#endif
        u->src += n * TILE_BYTES;
        u->tile = (u16)(u->tile + n);
        u->n = (u16)(u->n - n);
        if (u->n == 0) {
            s_upq_head = (u8)((s_upq_head + 1) % GFX_UPLOAD_QUEUE);
            s_upq_count--;
        }
    }

    // 5. Dirty canvas tiles: <= COMMIT_TILES_MAX, VCOUNT-guarded chunks of
    //    COMMIT_CHUNK_TILES. Consecutive dirty tiles are contiguous in both the
    //    shadow and VRAM, so runs become one DMA.
    {
        u32 budget = COMMIT_TILES_MAX;
        u32 left_bytes = (COMMIT_DMA_BYTES_MAX - bytes) / TILE_BYTES;
        if (left_bytes < budget) budget = left_bytes;
        u32 chunk_left = 0;
        bool stop = false;
        for (int id = 0; id < CANVAS_COUNT && budget && !stop; id++) {
            const Canvas *c = &g_canvas[id];
            u32 words = (c->tile_count + 31u) / 32u;
            u32 base = VRAM_CBB(c->cbb) + (u32)c->vram_tile0 * TILE_BYTES;
            for (u32 wi = 0; wi < words && budget && !stop; wi++) {
                while (c->dirty[wi] && budget) {
                    u32 d = c->dirty[wi];
                    if (chunk_left == 0) {
                        if (!vcount_ok_for_chunk()) { stop = true; break; }
                        chunk_left = COMMIT_CHUNK_TILES;
                    }
                    u32 b0 = (u32)__builtin_ctz(d);
                    // run of consecutive set bits starting at b0 inside this word
                    u32 run_bits = ~(d >> b0);
                    u32 run = run_bits ? (u32)__builtin_ctz(run_bits) : 32u - b0;
                    if (run > budget) run = budget;
                    if (run > chunk_left) run = chunk_left;
                    u32 t = wi * 32 + b0;
                    dma3_copy32(base + t * TILE_BYTES, c->tiles + t * 8, run * 8);
                    u32 m = (run >= 32) ? 0xFFFFFFFFu : (((1u << run) - 1u) << b0);
                    c->dirty[wi] = d & ~m;
                    bytes += run * TILE_BYTES;
                    budget -= run;
                    chunk_left -= run;
                }
            }
        }
    }

#ifdef TEST_MAILBOX
    u32 vc_end = REG_VCOUNT;
    TC_INC(commit_count);
    if (vc_start < VCOUNT_VBLANK_FIRST || vc_start > VCOUNT_LAST ||
        vc_end < VCOUNT_VBLANK_FIRST || vc_end > VCOUNT_LAST)
        TC_INC(vblank_overrun);
    TC_SET(commit_vcount_start, vc_start);
    TC_SET(commit_vcount_end, vc_end);
    TC_SET(oam_used, g_oam_used);
    TC_MAX(oam_used_max, g_oam_used);
    TC_SET(dma_bytes_last, bytes);
    TC_MAX(dma_bytes_max, bytes);
    TC_SET(dirty_pending, canvas_dirty_count());
#else
    (void)bytes;
#endif
}
