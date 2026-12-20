// LLM Boy Advance - hardware budgets and static-assert helpers (M1 contract).
// Owner: tech lead (docs/m1/contracts.md). Builders read, do not edit.
//
// Every number here comes from spec sections 3.2-3.8 and M1 done criteria.
// Change a budget only together with the spec.

#ifndef LBA_CORE_BUDGET_H
#define LBA_CORE_BUDGET_H

#include <stddef.h>

// ---------------------------------------------------------------------------
// Static asserts
// ---------------------------------------------------------------------------
#define LBA_STATIC_ASSERT(cond, msg) _Static_assert((cond), msg)
// Struct layout pinning (shared with Lua / generators, never rely on packing).
#define LBA_ASSERT_OFFSET(type, field, off) \
    _Static_assert(offsetof(type, field) == (off), #type "." #field " must be at offset " #off)
#define LBA_ASSERT_SIZE(type, size) \
    _Static_assert(sizeof(type) == (size), "sizeof(" #type ") must be " #size)
#define LBA_ASSERT_MAX_SIZE(type, max) \
    _Static_assert(sizeof(type) <= (max), "sizeof(" #type ") exceeds budget " #max)

// ---------------------------------------------------------------------------
// Timing (spec 3.6, 3.8)
// ---------------------------------------------------------------------------
#define CYCLES_PER_LINE        1232
#define CYCLES_PER_FRAME       280896        // 228 lines
#define VBLANK_CYCLES          83776         // 68 lines
#define VCOUNT_VBLANK_FIRST    160           // first VBlank line
#define VCOUNT_LAST            227
#define VCOUNT_COMMIT_LIMIT    225           // start a new DMA chunk only if VCOUNT in [160,225)

// ---------------------------------------------------------------------------
// Render budgets (spec 3.6, M1 criterion 3/4)
// ---------------------------------------------------------------------------
#define GLYPHS_PER_FRAME       20            // render_step() rasterizes at most this many
#define COMMIT_TILES_MAX       128           // dirty canvas tiles copied per VBlank (4KB)
#define COMMIT_CHUNK_TILES     32            // one DMA3 burst = 1KB, VCOUNT checked per chunk
#define COMMIT_DMA_BYTES_MAX   8192          // all VRAM/OAM/PAL bytes per VBlank commit (M1 #4)
#define TILE_BYTES             32            // 4bpp 8x8

LBA_STATIC_ASSERT(COMMIT_TILES_MAX % COMMIT_CHUNK_TILES == 0, "commit chunks must divide max");
// OAM 1KB + palette 64B + tiles must fit in the per-VBlank DMA budget.
LBA_STATIC_ASSERT(1024 + 64 + COMMIT_TILES_MAX * TILE_BYTES <= COMMIT_DMA_BYTES_MAX,
                  "commit budget exceeds 8KB per VBlank");

// ---------------------------------------------------------------------------
// OAM / OBJ (spec 3.4)
// ---------------------------------------------------------------------------
#define OAM_MAX                128
#define OAM_BUDGET             32            // design target ~24; hard cap OAM_MAX
#define OBJ_VRAM_BYTES         32768         // OBJ char block (Mode 0: all 32KB usable)
#define OBJ_TILES_MAX          (OBJ_VRAM_BYTES / TILE_BYTES)   // 1024
#define OBJ_TILES_BUDGET       256           // spec 3.4: UI ~3KB; the boot logo animation uses
                                             // 205 tiles (6.4KB) on the boot screen only (8KB budget)
LBA_STATIC_ASSERT(OAM_BUDGET <= OAM_MAX, "OAM budget above hardware");
LBA_STATIC_ASSERT(OBJ_TILES_BUDGET <= OBJ_TILES_MAX, "OBJ tile budget above hardware");

// ---------------------------------------------------------------------------
// BG VRAM (spec 3.2). Layout constants are repeated in gfx/gfx.h by name.
// ---------------------------------------------------------------------------
#define VRAM_BG_BYTES_HW       65536
#define VRAM_BG_LOG_TILES      960           // CBB0 tiles 0..959 (30x32, column-major)
#define VRAM_BG_FIXED_TILES    600           // CBB2 tiles 0..599 (30x20, column-major)
#define VRAM_BG_CHROME_TILES   150           // CBB2 tiles 600..749
#define VRAM_BG_BACK_TILES     18            // CBB2 tiles 750..767 (767 = shared clear tile)
#define VRAM_BG_MAP_BYTES      (4 * 2048)    // SBB28..31
#define VRAM_BG_BYTES_USED ( \
    (VRAM_BG_LOG_TILES + VRAM_BG_FIXED_TILES + VRAM_BG_CHROME_TILES + VRAM_BG_BACK_TILES) * TILE_BYTES \
    + VRAM_BG_MAP_BYTES)
LBA_STATIC_ASSERT(VRAM_BG_BYTES_USED == 63488, "BG VRAM layout drifted from spec 3.2 (63,488B)");
LBA_STATIC_ASSERT(VRAM_BG_BYTES_USED <= 62 * 1024, "BG VRAM above M1 target 62KB");
// CBB0 log canvas must end before CBB2; CBB2 tiles 0..767 must end exactly at SBB28.
LBA_STATIC_ASSERT(VRAM_BG_LOG_TILES * TILE_BYTES <= 0x8000, "log canvas overlaps CBB2");
LBA_STATIC_ASSERT(0x8000 + (VRAM_BG_FIXED_TILES + VRAM_BG_CHROME_TILES + VRAM_BG_BACK_TILES) * TILE_BYTES
                  <= 28 * 0x800, "CBB2 tiles overlap SBB28");

// ---------------------------------------------------------------------------
// Memory (spec 3.7)
// ---------------------------------------------------------------------------
#define SHADOW_LOG_BYTES       (VRAM_BG_LOG_TILES * TILE_BYTES)     // 30,720 EWRAM
#define SHADOW_FIXED_BYTES     (VRAM_BG_FIXED_TILES * TILE_BYTES)   // 19,200 EWRAM
LBA_STATIC_ASSERT(SHADOW_LOG_BYTES + SHADOW_FIXED_BYTES == 49920, "shadow canvases 48.75KB");
#define IWRAM_CODE_BUDGET      (8 * 1024)    // blitter, utf8, glyph_lookup, ISRs + M7 sample mixer (~2KB)
#define OAM_SHADOW_BYTES       1024
#define TEXTQ_CAP              512           // pending glyph jobs (typewriter queue)

// ---------------------------------------------------------------------------
// System
// ---------------------------------------------------------------------------
#ifdef WAITCNT_SAFE
#define LBA_WAITCNT            0x4314        // WS0 4/2
#else
#define LBA_WAITCNT            0x4317        // SRAM 8, WS0 3/1, WS2 8/8, prefetch
#endif
#define ROM_BYTES_MAX          (4u * 1024u * 1024u)

#endif // LBA_CORE_BUDGET_H
