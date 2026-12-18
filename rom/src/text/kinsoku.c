// LLM Boy Advance - line-break class per body gid.
#include <tonc_types.h>
#include "text/font.h"

u8 glyph_class(u16 gid)
{
    if (gid < GID_RUNS) {
        u32 c = 0x20u + gid;
        if (c == ' ') return LBC_SPACE;
        if ((c >= '0' && c <= '9') || (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z')) return LBC_LATIN;
        return LBC_PUNCT;
    }
    if (gid < GID_HANGUL) {
        u32 lo = 0, hi = g_run_count;
        while (lo < hi) {
            u32 mid = (lo + hi) >> 1;
            const GlyphRun *r = &g_runs[mid];
            if (gid < r->gid_base) hi = mid;
            else if ((u32)(gid - r->gid_base) >= r->count) lo = mid + 1;
            else return g_run_class[mid];
        }
        return LBC_SYMBOL;
    }
    if (gid < GID_KANJI) return LBC_HANGUL;
    if (gid < GID_COUNT) return LBC_CJK;
    return LBC_SYMBOL;
}
