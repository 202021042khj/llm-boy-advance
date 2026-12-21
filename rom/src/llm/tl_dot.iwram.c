// tinyllm hot loops. On the GBA this file is ARM code in IWRAM (devkitARM *.iwram.c
// rule): 32-bit fetches with no wait states, and smull/smlal for the 64-bit products
// that cost a library call each in Thumb code. Plain C, so the host test runs it too.
#include <stdint.h>
#include <string.h>

// e^x for x <= 0, Q16 in and out.
int32_t tl_exp_neg(int32_t xv)
{
    if (xv > 0) xv = 0;
    if (xv < -(16 << 16)) return 0;
    const int32_t LN2 = 45426;
    int k = (int)(((int64_t)(-xv) * 94548) >> 32);   // * 1/ln2 (Q16): no divide
    int32_t r = xv + k * LN2;                          // (-ln2, 0]
    while (r <= -LN2) { r += LN2; k++; }
    while (r > 0) { r -= LN2; k--; }
    int32_t r2 = (r * r) >> 16;                        // |r| < 45426: fits in 32 bits
    int32_t r3 = (int32_t)(((int64_t)r2 * r) >> 16);
    int32_t r4 = (r2 * r2) >> 16;
    int32_t e = 65536 + r + (r2 >> 1) + (r3 * 10923 >> 16) + (r4 * 2731 >> 16);   // /2 /6 /24
    return e >> k;
}

// o[r] = (W[r] . xq) * ws[r] * xs, r < rows. W rows are n int8 (n % 4 == 0, 4-aligned),
// ws Q24 per row, xs the activation scale from quant_vec. Result Q16.
void tl_matvec(int32_t *o, const int8_t *w, const int8_t *xq, const int32_t *ws, int n, int rows, int32_t xs)
{
    for (int r = 0; r < rows; r++) {
        const uint32_t *a = (const uint32_t *)(const void *)(w + r * n);
        const uint32_t *b = (const uint32_t *)(const void *)xq;
        int32_t acc = 0;
        for (int i = 0; i < n; i += 4) {
            uint32_t u = *a++, v = *b++;
            acc += (int32_t)(int8_t)u * (int8_t)v
                 + (int32_t)(int8_t)(u >> 8) * (int8_t)(v >> 8)
                 + (int32_t)(int8_t)(u >> 16) * (int8_t)(v >> 16)
                 + ((int32_t)u >> 24) * ((int32_t)v >> 24);
        }
        int64_t t = ((int64_t)acc * ws[r]) >> 12;
        o[r] = (int32_t)((t * xs) >> 20);
    }
}

// One attention head over positions 0..npos-1. qh: HS query values (Q16). k/v: cache rows
// (int16 Q10) for this head, stride int16s apart. att: npos scratch. out: HS values (Q16).
void tl_attn_head(const int32_t *qh, const int16_t *k, const int16_t *v, int stride, int npos,
                  int hs, int32_t inv_sqrt_hs, int32_t *att, int32_t *out)
{
    int32_t mx = INT32_MIN;
    for (int t = 0; t < npos; t++) {
        const int16_t *kt = k + t * stride;
        int64_t d = 0;
        for (int i = 0; i < hs; i++) d += (int64_t)qh[i] * kt[i];      // Q16*Q10
        int32_t sc = (int32_t)(((d >> 10) * inv_sqrt_hs) >> 16);
        att[t] = sc;
        if (sc > mx) mx = sc;
    }
    uint32_t sum = 0;                         // >= 65536 (the max term is e^0)
    for (int t = 0; t < npos; t++) { att[t] = tl_exp_neg(att[t] - mx); sum += (uint32_t)att[t]; }
    uint32_t inv = 0xFFFFFFFFu / sum;         // ~ 2^32 / sum
    int64_t acc[16];
    for (int i = 0; i < hs; i++) acc[i] = 0;
    for (int t = 0; t < npos; t++) {
        const int16_t *vt = v + t * stride;
        int32_t a = (int32_t)(((uint64_t)(uint32_t)att[t] * inv) >> 16);   // probability, Q16
        for (int i = 0; i < hs; i++) acc[i] += (int64_t)a * vt[i];      // Q16*Q10
    }
    for (int i = 0; i < hs; i++) out[i] = (int32_t)(acc[i] >> 10);
}

// Copy n bytes (n % 4 == 0, both 4-byte aligned). On the GBA this is DMA3 in 32-bit
// units: sequential cartridge reads, much cheaper than the CPU's scattered word loads,
// so matmul stages weight rows in EWRAM first.
#if defined(__arm__)
void tl_copy32(void *dst, const void *src, int n)
{
    *(volatile uint32_t *)0x040000D4 = (uint32_t)src;
    *(volatile uint32_t *)0x040000D8 = (uint32_t)dst;
    *(volatile uint32_t *)0x040000DC = (uint32_t)(n >> 2) | 0x84000000u;   // enable, 32-bit, now
}
#else
void tl_copy32(void *dst, const void *src, int n) { memcpy(dst, src, (size_t)n); }
#endif
