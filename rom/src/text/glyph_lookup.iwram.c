// LLM Boy Advance - code point -> gid (spec 3.5). ARM, IWRAM.
#include <tonc_types.h>
#include "text/font.h"

static inline u32 popcnt32(u32 v)
{
    v = v - ((v >> 1) & 0x55555555u);
    v = (v & 0x33333333u) + ((v >> 2) & 0x33333333u);
    return (((v + (v >> 4)) & 0x0F0F0F0Fu) * 0x01010101u) >> 24;
}

static u16 run_search(const GlyphRun *runs, u32 n, u32 cp)
{
    u32 lo = 0, hi = n;
    while (lo < hi) {
        u32 mid = (lo + hi) >> 1;
        const GlyphRun *r = &runs[mid];
        if (cp < r->first) hi = mid;
        else if (cp - r->first >= r->count) lo = mid + 1;
        else return (u16)(r->gid_base + (cp - r->first));
    }
    return GID_NONE;
}

u16 glyph_lookup(u32 cp)
{
    u32 o = cp - 0x20u;
    if (o < 95u) return (u16)(GID_ASCII + o);
    o = cp - 0xAC00u;
    if (o < 11172u) return (u16)(GID_HANGUL + o);
    o = cp - 0x4E00u;
    if (o < 0x5200u) {
        u32 blk = o >> 5, bit = 1u << (o & 31);
        u32 w = g_kanji_bm[blk];
        if (!(w & bit)) return GID_NONE;
        return (u16)(GID_KANJI + g_kanji_rank[blk] + popcnt32(w & (bit - 1u)));
    }
    return run_search(g_runs, g_run_count, cp);
}

u16 glyph_lookup_mono(u32 cp)
{
    u32 o = cp - 0x20u;
    if (o < 95u) return (u16)o;
    return run_search(g_mono_runs, g_mono_run_count, cp);
}
