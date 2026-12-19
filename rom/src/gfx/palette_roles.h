// LLM Boy Advance - palette roles and theme ids (M1 contract, spec 5.1).
// Owner: tech lead. palgen output (rom/gen/palettes.h) must match these ids.
//
// BG bank 0 and OBJ bank 0 hold the same 16 role colors. A 4bpp nibble value
// IS the role index, so glyphs are colored by passing a role as fg.
// Nibble 0 on BG layers is transparent and shows the backdrop = pal[0] (paper),
// so "fill with paper" means "fill with 0". OBJ idx 0 is always transparent.

#ifndef LBA_GFX_PALETTE_ROLES_H
#define LBA_GFX_PALETTE_ROLES_H

typedef enum PalRole {
    PAL_PAPER      = 0,   // "paper"       backdrop
    PAL_PAPER2     = 1,   // "paper-2"     status bar, sheets, cards, keycaps
    PAL_PAPER3     = 2,   // "paper-3"     selection, pressed key
    PAL_RULE       = 3,   // "rule"
    PAL_INK_DIM    = 4,   // "ink-dim"     meta, hints, done
    PAL_INK        = 5,   // "ink"         body text, model turns
    PAL_INK_HI     = 6,   // "ink-hi"      user turns, titles, focus, IME preedit
    PAL_ACCENT     = 7,   // "accent"      amber
    PAL_ACCENT_DIM = 8,   // "accent-dim"  progress line
    PAL_ADD        = 9,   // "add"
    PAL_ADD_BG     = 10,  // "add-bg"
    PAL_DEL        = 11,  // "del"         error, deny
    PAL_DEL_BG     = 12,  // "del-bg"
    PAL_STDERR     = 13,  // "stderr"
    PAL_CODE_DIM   = 14,  // "code-dim"    context rows
    PAL_RESERVED   = 15,  // "reserved"    per theme, must still be defined
    PAL_ROLE_COUNT = 16
} PalRole;

// Theme ids: order of g_theme_pal[] in rom/gen/palettes.c.
// File names: assets/themes/<file>.json, "index" field must equal the id.
typedef enum ThemeId {
    THEME_GRAPHITE      = 0,  // graphite.json
    THEME_PAPER         = 1,  // paper.json
    THEME_PHOSPHOR      = 2,  // phosphor.json
    THEME_HIGH_CONTRAST = 3,  // high-contrast.json
    THEME_POCKET        = 4,  // pocket.json (default, design renewal 2026-12)
    THEME_COUNT         = 5
} ThemeId;

// LCD gamma variant (Settings-lite "LCD gamma"). HARDWARE = c' = round(31*(c/31)^0.6).
typedef enum GammaId {
    GAMMA_EMULATOR = 0,
    GAMMA_HARDWARE = 1,
    GAMMA_COUNT    = 2
} GammaId;

// Replicate a role nibble across a u32 (8 pixels of one 4bpp tile row).
#define PAL_NIBBLE_X8(role) ((u32)(role) * 0x11111111u)

#endif // LBA_GFX_PALETTE_ROLES_H
