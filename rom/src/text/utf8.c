// LLM Boy Advance - strict UTF-8 decoder.
#include <tonc_types.h>
#include "text/font.h"

u32 utf8_next(const u8 **pp, const u8 *end)
{
    const u8 *p = *pp;
    if (p >= end) return UTF8_BAD;
    u32 c = *p++;
    if (c < 0x80) { *pp = p; return c; }
    u32 need, min;
    if ((c & 0xE0) == 0xC0)      { need = 1; min = 0x80;    c &= 0x1F; }
    else if ((c & 0xF0) == 0xE0) { need = 2; min = 0x800;   c &= 0x0F; }
    else if ((c & 0xF8) == 0xF0) { need = 3; min = 0x10000; c &= 0x07; }
    else { *pp = p; return UTF8_BAD; }           // stray continuation or 0xF8+
    for (u32 i = 0; i < need; i++) {
        if (p >= end || (*p & 0xC0) != 0x80) { *pp = p; return UTF8_BAD; }
        c = (c << 6) | (*p++ & 0x3F);
    }
    *pp = p;
    if (c < min || c > 0x10FFFF || (c >= 0xD800 && c <= 0xDFFF)) return UTF8_BAD;
    return c;
}

u32 utf8_to_gids(const u8 *s, u32 len, u16 *out, u32 max)
{
    const u8 *p = s, *end = s + len;
    u32 n = 0;
    while (p < end && n < max) {
        u32 cp = utf8_next(&p, end);
        out[n++] = (cp == UTF8_BAD) ? GID_NONE : glyph_lookup(cp);
    }
    return n;
}
