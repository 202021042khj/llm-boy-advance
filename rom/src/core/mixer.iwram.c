// LLM Boy Advance - DirectSound sample mixer (ARM, IWRAM). See core/sound.h for the design.
// Cost per frame ~ voices x MUS_MIX_N x ~12 cycles + a clip pass; measured with TM2 around
// sound_tick (docs/sound/directsound-report.md). Runs at the end of the VBlank IRQ, nested with IRQs enabled,
// so the SIO ISR (20 us/word) preempts it at any time.
#include "core/mixer.h"

SndMixV g_mixv[MUS_SV];
s8 g_ds_buf[2 * MUS_MIX_N] __attribute__((aligned(4)));
volatile u8 g_ds_half;
u8 g_ds_on;
static s32 s_acc[MUS_MIX_N];

// Voices are mixed in pairs: one accumulator read/write per sample serves two voices (the
// accumulator traffic is a third of the per-sample cost). Runs are unchecked: the caller
// counts how many samples stay inside the sample data first (safe_n).
typedef struct MixV { const s8 *d; u32 pos, inc, end, ll; s32 vol; } MixV;

#define MIX1(k) acc[k] += a[pa >> 12] * va, pa += ia
#define MIX2(k) acc[k] += a[pa >> 12] * va + b[pb >> 12] * vb, pa += ia, pb += ib
static inline u32 run1(s32 *acc, const s8 *a, u32 pa, u32 ia, s32 va, u32 n)
{
    for (; n >= 8; n -= 8, acc += 8) { MIX1(0); MIX1(1); MIX1(2); MIX1(3); MIX1(4); MIX1(5); MIX1(6); MIX1(7); }
    for (; n; n--, acc++) MIX1(0);
    return pa;
}
static inline void run2(s32 *acc, MixV *x, MixV *y, u32 n)
{
    const s8 *a = x->d, *b = y->d;
    u32 pa = x->pos, ia = x->inc, pb = y->pos, ib = y->inc;
    s32 va = x->vol, vb = y->vol;
    for (; n >= 4; n -= 4, acc += 4) { MIX2(0); MIX2(1); MIX2(2); MIX2(3); }
    for (; n; n--, acc++) MIX2(0);
    x->pos = pa; y->pos = pb;
}

static inline u32 safe_n(const MixV *v, u32 left)
{
    u32 n = 0, pos = v->pos, inc = v->inc, end = v->end;
    while (n + 8 <= left && pos + (n + 7) * inc < end) n += 8;
    while (n < left && pos + n * inc < end) n++;
    return n;
}
// At / past the end: loop back (true), or the one-shot is over (false).
static inline bool rewind(MixV *v)
{
    if (v->pos < v->end) return true;
    if (!v->ll) { v->d = 0; return false; }
    do v->pos -= v->ll; while (v->pos >= v->end);
    return true;
}

static void mix_one(s32 *acc, MixV *v, u32 i)
{
    while (i < MUS_MIX_N && rewind(v)) {
        u32 n = safe_n(v, MUS_MIX_N - i);
        v->pos = run1(acc + i, v->d, v->pos, v->inc, v->vol, n);
        i += n;
    }
}

static void mix_two(s32 *acc, MixV *x, MixV *y)
{
    u32 i = 0;
    while (i < MUS_MIX_N) {
        if (!rewind(x)) { mix_one(acc, y, i); return; }
        if (!rewind(y)) { mix_one(acc, x, i); return; }
        u32 left = MUS_MIX_N - i, n = safe_n(x, left), m = safe_n(y, n);
        run2(acc + i, x, y, m);
        i += m;
    }
}

__attribute__((optimize("no-tree-loop-distribute-patterns")))
u32 sound_mix(s8 *out)
{
    s32 *acc = s_acc;
    for (u32 i = 0; i < MUS_MIX_N; i += 8) { acc[i] = 0; acc[i + 1] = 0; acc[i + 2] = 0; acc[i + 3] = 0; acc[i + 4] = 0; acc[i + 5] = 0; acc[i + 6] = 0; acc[i + 7] = 0; }
    MixV v[MUS_SV];
    u32 used = 0;
    for (u32 k = 0; k < MUS_SV; k++) {
        const SndMixV *m = &g_mixv[k];
        if (!m->data || m->vol <= 0) continue;
        MixV *t = &v[used++];
        t->d = m->data; t->pos = m->pos; t->inc = m->inc; t->end = m->end; t->ll = m->loop_len; t->vol = m->vol;
    }
    u32 k = 0;
    for (; k + 1 < used; k += 2) mix_two(acc, &v[k], &v[k + 1]);
    if (k < used) mix_one(acc, &v[k], 0);
    // write the voice positions back (and retire finished one-shots)
    for (u32 j = 0, q = 0; j < MUS_SV; j++) {
        SndMixV *m = &g_mixv[j];
        if (!m->data || m->vol <= 0) continue;
        MixV *t = &v[q++];
        m->pos = t->pos;
        if (!t->d) m->data = 0;
    }
    for (u32 i = 0; i < MUS_MIX_N; i++) {
        s32 x = acc[i] >> 8;
        if ((u32)(x + 128) > 255) x = (x >> 31) ^ 127;   // clip to -128..127
        out[i] = (s8)x;
    }
    return used;
}

#ifndef LBA_HOST_TEXT
#define REG16(a) (*(volatile u16 *)(a))
#define REG32(a) (*(volatile u32 *)(a))
void sound_ds_vblank(void)
{
    if (!g_ds_on) return;
    if (g_ds_half) {
        REG16(0x040000C6) = 0;                       // DMA1CNT_H off
        REG32(0x040000BC) = (u32)g_ds_buf;           // DMA1SAD
        REG16(0x040000C6) = 0xB640;                  // on, FIFO timing, 32-bit, repeat, dst fixed
        g_ds_half = 0;
    } else g_ds_half = 1;
}
#else
void sound_ds_vblank(void) { g_ds_half ^= 1; }
#endif
