// LLM Boy Advance - font data, glyph lookup, UTF-8, VWF text API
// (M1 contract, spec 3.5, 3.6, 5.4-5.9).
// Owner of this header: tech lead.
//   Data (rom/gen/font_*.c, font_gen.h): fontconv (tools/fontconv).
//   Code (rom/src/text/*): render-core builder.
//
// gid space: the three body cuts (Galmuri7/9/11) share ONE gid space, so a gid
// line store never needs re-decoding when the text size changes. The two mono
// cuts share a second, small gid space (ASCII + box drawing only).

#ifndef LBA_TEXT_FONT_H
#define LBA_TEXT_FONT_H

#include <tonc_types.h>
#include "core/core.h"
#include "gfx/gfx.h"
#include "font_gen.h"     // generated: GID_* bases, FONT_HASH, FONT_SCRIPTS, per-cut metrics

// ---------------------------------------------------------------------------
// Cuts. Text size setting: TEXT_SIZE_x == FONT_Gx index (0 compact, 1 normal, 2 large).
// ---------------------------------------------------------------------------
typedef enum FontCutId {
    FONT_G7    = 0,   // Galmuri7   compact body + STATUS/HINT/chips at every density
    FONT_G9    = 1,   // Galmuri9   normal body (default)
    FONT_G11   = 2,   // Galmuri11  large body
    FONT_MONO7 = 3,   // GalmuriMono7  code (OUT/diff); CJK falls back to FONT_G7 (2 cells)
    FONT_MONO9 = 4,   // GalmuriMono9  code option;   CJK falls back to FONT_G9 (2 cells)
    FONT_CUT_COUNT = 5
} FontCutId;
#define FONT_BODY_CUT_COUNT 3

#define GID_NONE   0xFFFFu        // unknown code point -> draw the cut's tofu cell
#define UTF8_BAD   0xFFFFFFFFu    // utf8_next() error marker

// Fixed by spec 3.5 (GID_HANGUL/GID_KANJI/GID_COUNT come from font_gen.h).
#define GID_ASCII  0
#define GID_RUNS   95

// ---------------------------------------------------------------------------
// Generated tables (rom/gen/font_tables.c unless noted). All const = ROM.
// ---------------------------------------------------------------------------
// Sorted by `first`, non-overlapping, covering R2-R9 and R12 (body gid space).
typedef struct GlyphRun {
    u32 first;       // first code point
    u16 count;       // code points in run
    u16 gid_base;    // gid of `first`
} GlyphRun;          // 8 bytes, spec 3.5

extern const GlyphRun g_runs[];
extern const u16      g_run_count;
extern const u8       g_run_class[];       // LineBreakClass per run, same index as g_runs
extern const u32      g_kanji_bm[656];     // U+4E00..9FFF presence bitmap, bit (cp-0x4E00)&31 of word >>5
extern const u16      g_kanji_rank[656];   // kanji present before block i
extern const u8       g_kinsoku[];         // 2 bits per body gid, (GID_TOTAL+3)/4 bytes

extern const GlyphRun g_mono_runs[];       // mono gid space runs (box drawing etc.)
extern const u16      g_mono_run_count;

extern const u32      g_font_hash;         // == FONT_HASH
extern const u32      g_font_scripts;      // == FONT_SCRIPTS (spec 5.8.1)

// Per-cut descriptor. Cell format:
//   cell(gid) = cells + gid * cell_bytes; cell_h rows, each row_bytes bytes,
//   row_bytes==2 rows are little-endian u16. Bit 0 = leftmost pixel (pen x),
//   bit i = pixel x+i. Row 0 = cell top; the baseline lies between row
//   (baseline-1) and row baseline. Glyph ink is pre-shifted by its BDF x offset.
//   Cell top is drawn at line_top + cell_y.
typedef struct FontCut {
    const u8 *cells;     // gid_total * cell_bytes, 4-byte aligned
    const u8 *adv;       // advance in px per gid (gid_total entries)
    u16 gid_count;       // real glyphs (body: GID_COUNT, mono: MONO_GID_COUNT)
    u16 gid_tofu;        // == gid_count: tofu box cell (5x7 in G9)
    u16 gid_total;       // gid_count + 1
    u8  row_bytes;       // 1 (cell_w 8) or 2 (cell_w 16)
    u8  cell_w;          // 8 or 16
    u8  cell_h;          // G7 10, G9 12, G11 13 (fontconv asserts >= measured extent)
    u8  cell_bytes;      // row_bytes * cell_h
    u8  baseline;        // rows above baseline inside the cell
    u8  line_px;         // G7 10, G9 12, G11 14, mono 10
    u8  cell_y;          // (line_px - cell_h) >> 1
    u8  cjk_adv;         // hangul/kana/kanji advance (G9 10)
    u8  mono_cw;         // mono cell width (5 or 6), 0 for body cuts
    u8  pair_cut;        // mono: body cut used for CJK 2-cell fallback; body: self
} FontCut;

extern const FontCut g_font_cuts[FONT_CUT_COUNT];   // index = FontCutId

// Kinsoku attributes (spec 5.9), 2 bits per body gid.
#define KINSOKU_NO_START  1u
#define KINSOKU_NO_END    2u

// Line-break class (ROM wrap; Rust wrap uses the same classes).
typedef enum LineBreakClass {
    LBC_LATIN  = 0,   // letters/digits: break only at word boundaries
    LBC_SPACE  = 1,   // break opportunity, collapses at line end
    LBC_HANGUL = 2,   // keep-all: break at spaces, syllables only if word > line
    LBC_CJK    = 3,   // kana/kanji/fullwidth/CJK punct: break anywhere (kinsoku applies)
    LBC_PUNCT  = 4,   // ASCII punctuation: break after `/ . - _ ? &` in paths
    LBC_SYMBOL = 5    // arrows, box drawing, shapes, misc
} LineBreakClass;

// ---------------------------------------------------------------------------
// Glyph lookup (rom/src/text/glyph_lookup.iwram.c, ARM in IWRAM).
// Algorithm (fixed, spec 3.5):
//   cp-0x20   < 95     -> GID_ASCII + (cp-0x20)
//   cp-0xAC00 < 11172  -> GID_HANGUL + (cp-0xAC00)
//   cp-0x4E00 < 0x5200 -> off=cp-0x4E00, blk=off>>5, bit=1<<(off&31), w=g_kanji_bm[blk]
//                         !(w&bit) ? GID_NONE : GID_KANJI + g_kanji_rank[blk] + popcnt(w&(bit-1))
//   else binary search g_runs (first <= cp < first+count) -> gid_base + (cp-first)
//   else GID_NONE
// glyph_lookup_mono: ASCII direct (0..94), else binary search g_mono_runs, else
// GID_NONE (caller then draws the pair_cut body glyph centered in 2 cells).
// ---------------------------------------------------------------------------
LBA_IWRAM_FN u16 glyph_lookup(u32 cp);
LBA_IWRAM_FN u16 glyph_lookup_mono(u32 cp);

static inline const FontCut *font_cut(u8 cut) { return &g_font_cuts[cut]; }

static inline u16 glyph_resolve(const FontCut *fc, u16 gid)
{
    return gid < fc->gid_count ? gid : fc->gid_tofu;
}
static inline u8 glyph_adv(u8 cut, u16 gid)
{
    const FontCut *fc = &g_font_cuts[cut];
    return fc->adv[glyph_resolve(fc, gid)];
}
static inline const u8 *glyph_cell(u8 cut, u16 gid)
{
    const FontCut *fc = &g_font_cuts[cut];
    return fc->cells + (u32)glyph_resolve(fc, gid) * fc->cell_bytes;
}
static inline u8 glyph_kinsoku(u16 gid)   // body gid space only
{
    if (gid >= GID_COUNT) return 0;
    return (g_kinsoku[gid >> 2] >> ((gid & 3) * 2)) & 3u;
}
u8 glyph_class(u16 gid);                  // LineBreakClass, body gid space (kinsoku.c)

// ---------------------------------------------------------------------------
// UTF-8 (rom/src/text/utf8.c). Strict: overlong, surrogates (D800-DFFF),
// > U+10FFFF, bad continuation and a sequence cut by `end` each yield ONE
// UTF8_BAD and advance past the offending bytes (at least 1). Never reads
// at or beyond `end`.
// ---------------------------------------------------------------------------
u32 utf8_next(const u8 **p, const u8 *end);
// Decode to body gids (UTF8_BAD and unknown cps -> GID_NONE). Returns count written.
u32 utf8_to_gids(const u8 *s, u32 len, u16 *out, u32 max);

// ---------------------------------------------------------------------------
// VWF blitter (rom/src/text/vwf.iwram.c, ARM in IWRAM). Draws into the SHADOW
// canvas only (never VRAM) and marks touched tiles dirty.
// Per cell row: expand 1bpp -> 4bpp mask with a 256-entry u32 LUT, shift by
// x&7, then tile = (tile & ~mask) | (mask & PAL_NIBBLE_X8(fg)) (mask-replace,
// so glyphs read correctly on tinted backgrounds).
// ---------------------------------------------------------------------------
// Boot: builds the 1bpp->4bpp LUT (IWRAM) and resets the glyph queue.
// Call once after gfx_init().
void text_init(void);

#define TS_BOLD       0x01u   // 1px double strike, advance + 1
#define TS_UNDERLINE  0x02u   // 1px fg line at baseline + 1

typedef struct TextStyle {
    u8 cut;      // FontCutId
    u8 fg;       // PalRole
    u8 flags;    // TS_*
    u8 pad;
} TextStyle;

// x,y: pen x and line-box top in canvas pixels. gid in the cut's gid space
// (GID_NONE -> tofu). Returns the advance in px.
LBA_IWRAM_FN int vwf_blit(CanvasId cv, int x, int y, u16 gid, const TextStyle *st);

// Immediate helpers (rom/src/text/text.c). For static chrome and screen setup
// only; streaming text goes through the glyph queue below. Draw whole glyphs
// while x + adv <= x0 + max_w (max_w <= 0: unlimited). Return width drawn.
int text_draw(CanvasId cv, int x, int y, const char *utf8, const TextStyle *st, int max_w);
int text_draw_n(CanvasId cv, int x, int y, const char *utf8, u32 len, const TextStyle *st, int max_w);
int text_width(const char *utf8, u8 cut);
// Right-align helper: draws so the text ends at x_right.
int text_draw_right(CanvasId cv, int x_right, int y, const char *utf8, const TextStyle *st);

// ---------------------------------------------------------------------------
// Glyph queue + render_step (rom/src/text/textq.c). Typewriter path.
// render_step() rasterizes at most GLYPHS_PER_FRAME jobs per call, FIFO.
// ---------------------------------------------------------------------------
typedef struct GlyphJob {
    s16 x, y;        // pen x, line-box top (canvas pixels; LOG y wraps)
    u16 gid;         // in the gid space of `cut`
    u8  canvas;      // CanvasId
    u8  cut;         // FontCutId
    u8  fg;          // PalRole
    u8  flags;       // TS_*
} GlyphJob;

bool textq_push(const GlyphJob *job);   // false when TEXTQ_CAP jobs are pending
u16  textq_pending(void);
void textq_clear(void);
void render_step(void);


// ---------------------------------------------------------------------------
// Extensions (render core, M1).
// ---------------------------------------------------------------------------
// Builds the 1bpp->4bpp LUT (vwf.iwram.c); text_init() calls it.
LBA_IWRAM_FN void vwf_init_lut(void);
// Typewriter rate: glyphs per render_step (clamped 1..GLYPHS_PER_FRAME).
void textq_set_rate(u8 per_frame);
// Decode one code point and return its gid in the space of `cut`. For mono
// cuts a GID_NONE result with *fallback_gid != GID_NONE means "draw the
// pair_cut body glyph centered in 2 mono cells". `cp` receives the code point
// (UTF8_BAD on decode error).
u16 text_gid_for(u8 cut, u32 cp, u16 *fallback_gid);
// Draws one code point at pen x (handles the mono CJK 2-cell fallback).
// Returns the advance.
int text_draw_cp(CanvasId cv, int x, int y, u32 cp, const TextStyle *st);
int text_cp_width(u32 cp, u8 cut);
// Nearest-neighbour 2x text (boot wordmark). Returns width drawn.
int text_draw_scaled2(CanvasId cv, int x, int y, const char *utf8, const TextStyle *st);
// Wrapped block: '\n' = hard break, otherwise break at spaces (latin/hangul
// words) or between CJK glyphs, falling back to any glyph. Lines advance by
// the cut's line_px; stops at y0 + max_h. Returns lines drawn.
int text_draw_wrapped(CanvasId cv, int x, int y, int w, int max_h,
                      const u8 *utf8, u32 len, const TextStyle *st);
// Line fitting for wrapped text. Scans from s, fitting glyphs into `avail`
// px. *line_end = end of the text to draw on this line, *next = where the next
// line starts (spaces at a soft break are skipped). If at_break is true the
// start itself is a break opportunity (line already has content), so the
// result may be empty. Returns true when the line ended at a hard '\n'.
bool text_fit_line(const u8 *s, const u8 *end, u8 cut, int avail, bool at_break,
                   const u8 **line_end, const u8 **next);

#endif // LBA_TEXT_FONT_H
