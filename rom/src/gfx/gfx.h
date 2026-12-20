// LLM Boy Advance - graphics core: VRAM layout, shadow canvases, VBlank commit
// (M1 contract, spec 3.1-3.4, 3.6, 3.8).
// Owner of this header: tech lead. Implementation: render-core builder.
//
// HARD RULE (real hardware): VRAM, OAM and palette RAM are written ONLY in
// rom/src/gfx/commit.c (gfx_init under forced blank, gfx_vblank_commit right
// after VBlankIntrWait). Every other file draws into the EWRAM shadow canvases,
// the IWRAM OAM shadow and the register shadow below. A grep check enforces it
// (docs/m1/contracts.md "VRAM write rule").

#ifndef LBA_GFX_GFX_H
#define LBA_GFX_GFX_H

#include <tonc_types.h>
#include <tonc_oam.h>        // OBJ_ATTR
#include "core/budget.h"
#include "gfx/palette_roles.h"

// ---------------------------------------------------------------------------
// Layout (spec 3.1/3.2). Mode 0, all BGs 4bpp 32x32 maps.
// ---------------------------------------------------------------------------
#define GFX_BG_LOG      0     // prio 2, CBB0 SBB28: chat/log/code ring canvas
#define GFX_BG_FIXED    1     // prio 0, CBB2 SBB29: status/input/hint/sheets canvas
#define GFX_BG_CHROME   2     // prio 1, CBB2 SBB30: shared chrome tiles (9-slice, keycaps)
#define GFX_BG_BACK     3     // prio 3, CBB2 SBB31: boot dither / grid, normally off

#define GFX_LOG_CBB     0
#define GFX_LOG_SBB     28
#define GFX_SHARED_CBB  2     // BG1/BG2/BG3 share CBB2
#define GFX_FIXED_SBB   29
#define GFX_CHROME_SBB  30
#define GFX_BACK_SBB    31

#define GFX_LOG_COLS    30    // tiles; map cols 30-31 point at tile 0 (hidden at HOFS 0)
#define GFX_LOG_ROWS    32    // 256px ring, scroll with BG0VOFS only
#define GFX_LOG_W       240
#define GFX_LOG_H       256
#define GFX_FIXED_COLS  30
#define GFX_FIXED_ROWS  20    // map rows 20-31 point at GFX_TILE_CLEAR (OSK slide)
#define GFX_FIXED_W     240
#define GFX_FIXED_H     160

#define GFX_CHROME_TILE_FIRST 600   // CBB2 tiles 600..749
#define GFX_CHROME_TILE_COUNT 150
#define GFX_BACK_TILE_FIRST   750   // CBB2 tiles 750..766
#define GFX_BACK_TILE_COUNT   17
#define GFX_TILE_CLEAR        767   // CBB2 all-zero tile shared by every layer

LBA_STATIC_ASSERT(GFX_LOG_COLS * GFX_LOG_ROWS == VRAM_BG_LOG_TILES, "log canvas tiles");
LBA_STATIC_ASSERT(GFX_FIXED_COLS * GFX_FIXED_ROWS == VRAM_BG_FIXED_TILES, "fixed canvas tiles");
LBA_STATIC_ASSERT(GFX_CHROME_TILE_FIRST == VRAM_BG_FIXED_TILES, "chrome follows fixed canvas");
LBA_STATIC_ASSERT(GFX_TILE_CLEAR == GFX_BACK_TILE_FIRST + GFX_BACK_TILE_COUNT, "clear tile last");

// Screen regions (spec 4.0), Normal density, hints on.
#define UI_STATUS_Y   0
#define UI_STATUS_H   12
#define UI_BODY_Y     12
#define UI_BODY_H     120
#define UI_RULE_Y     132
#define UI_INPUT_Y    133
#define UI_INPUT_H    13
#define UI_HINT_Y     146
#define UI_HINT_H     14
#define UI_TEXT_X     10      // text column x10..231 (222px)
#define UI_TEXT_W     222

// ---------------------------------------------------------------------------
// Shadow canvases (EWRAM). Unique tile per map cell, COLUMN-MAJOR:
//   tile = (x >> 3) * rows + (y >> 3)          rows = 32 (LOG) or 20 (FIXED)
//   word = tiles[tile * 8 + (y & 7)]           one u32 = one 8px row
//   pixel x&7 is nibble (x & 7): bits 4*(x&7) .. 4*(x&7)+3 (low nibble = left)
// Canvas tile t maps to VRAM tile (vram_tile0 + t) in CBB `cbb`.
// LOG y coordinates wrap (y & 255). FIXED clips to 0..159.
// ---------------------------------------------------------------------------
typedef enum CanvasId {
    CANVAS_LOG   = 0,
    CANVAS_FIXED = 1,
    CANVAS_COUNT = 2
} CanvasId;

typedef struct Canvas {
    u32 *tiles;        // shadow pixels, tile_count * 8 words (EWRAM)
    u32 *dirty;        // dirty bitset, 1 bit per tile: word t>>5, bit t&31
    u16 cols, rows;    // in tiles
    u16 width, height; // in pixels
    u16 tile_count;
    u16 vram_tile0;    // first tile index inside the CBB (0 for both canvases)
    u8  cbb;           // 0 (LOG) or 2 (FIXED)
    u8  pad[3];
} Canvas;

extern const Canvas g_canvas[CANVAS_COUNT];

static inline u32 canvas_tile_of(const Canvas *c, u32 x, u32 y)
{
    return (x >> 3) * c->rows + (y >> 3);
}
static inline void canvas_mark_dirty(CanvasId id, u32 tile)
{
    g_canvas[id].dirty[tile >> 5] |= 1u << (tile & 31);
}

// Shadow-only drawing helpers (canvas.c). All mark touched tiles dirty.
void canvas_fill_rect(CanvasId id, int x, int y, int w, int h, u8 role);
void canvas_hline(CanvasId id, int x, int y, int w, u8 role);       // 1px rule / underline
void canvas_clear(CanvasId id, u8 role);                             // whole canvas
void canvas_mark_dirty_rect(CanvasId id, int x, int y, int w, int h);
u32  canvas_dirty_count(void);                                       // tiles waiting for commit

// ---------------------------------------------------------------------------
// Register shadow. Main loop writes it; the VBlank ISR (gfx_isr_vblank) copies
// it to the IO registers. Never write these IO registers directly.
// ---------------------------------------------------------------------------
typedef struct GfxRegs {
    u16 dispcnt;
    u16 bgcnt[4];
    u16 bg_hofs[4];
    u16 bg_vofs[4];
    u16 win0h, win1h, win0v, win1v;
    u16 winin, winout;
    u16 bldcnt, bldalpha, bldy;
    u16 mosaic;
} GfxRegs;

extern GfxRegs g_regs;

// ---------------------------------------------------------------------------
// OAM shadow (IWRAM, 1KB). UI code fills entries [0, g_oam_used); commit copies
// all 128 entries every VBlank. Unused entries must be hidden (ATTR0_HIDE).
// ---------------------------------------------------------------------------
extern OBJ_ATTR g_oam_shadow[OAM_MAX];
extern u8 g_oam_used;
void oam_shadow_reset(void);     // hide all 128, g_oam_used = 0

// ---------------------------------------------------------------------------
// Deferred VRAM work queued for the next commit.
// ---------------------------------------------------------------------------
// Palette: 16 colors (role order) copied to BG bank 0 and OBJ bank 0 at the
// next commit. `pal16` must stay valid until then (use g_theme_pal[] in ROM).
void gfx_palette_set(const u16 *pal16);
// OBJ palette banks 1..3 (boot animation: logo sprites, glint shades). Same lifetime rule.
void gfx_obj_palette_set(u8 bank, const u16 *pal16);

// Tile uploads (OBJ tiles, BG2 chrome tiles, BG3 tiles). `src` must stay valid
// until committed (ROM const or static EWRAM). Returns false if queue is full.
typedef enum GfxUploadDest {
    GFX_DEST_BG_SHARED = 0,   // CBB2 tile index (600..767 only)
    GFX_DEST_OBJ       = 1    // OBJ tile index 0..1023
} GfxUploadDest;
#define GFX_UPLOAD_QUEUE  16
bool gfx_upload_tiles(GfxUploadDest dest, u16 tile_index, const void *src, u16 n_tiles);

// BG2/BG3 map shadows (EWRAM 2KB each). The LOG and FIXED maps are static and
// written once by gfx_init. Mark changed map rows dirty after editing.
extern u16 g_map_chrome[32 * 32];
extern u16 g_map_back[32 * 32];
void gfx_map_dirty_row(u8 bg, u8 row);     // bg = GFX_BG_CHROME or GFX_BG_BACK

// ---------------------------------------------------------------------------
// Commit (rom/src/gfx/commit.c, the ONLY place touching VRAM/OAM/PAL).
// ---------------------------------------------------------------------------
// Boot only. Forced blank, clear VRAM, static LOG/FIXED maps, BGxCNT per
// spec 3.1, palette = Graphite, then fills g_regs (display on) for the ISR.
void gfx_init(void);

// Called by the core VBlank ISR: g_regs -> IO registers (DISPCNT, BGxCNT,
// BGxHOFS/VOFS, WIN0/1, WININ/OUT, BLDCNT/ALPHA/Y, MOSAIC).
void gfx_isr_vblank(void);

// Main loop, immediately after VBlankIntrWait(). In order: OAM (1KB),
// pending palette (64B), dirty BG2/BG3 map rows, queued tile uploads, then
// dirty canvas tiles (<= COMMIT_TILES_MAX, DMA3 32-bit in COMMIT_CHUNK_TILES
// chunks, each chunk only if REG_VCOUNT in [160, VCOUNT_COMMIT_LIMIT)).
// Leftovers stay dirty for the next VBlank. TEST builds update the counters
// in core/test_mailbox.h (vblank_overrun, dma bytes, oam_used, dirty_pending).
void gfx_vblank_commit(void);

#endif // LBA_GFX_GFX_H
