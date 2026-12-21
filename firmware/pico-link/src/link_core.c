#include "link_core.h"

#include <string.h>

void lc_reset(LinkCore *c)
{
    uint32_t resets = c->resets;
    memset(c, 0, sizeof *c);
    c->resets = resets + 1;
}

uint32_t lc_queued(const LinkCore *c) { return c->q_head - c->q_tail; }

void lc_usb_rx(LinkCore *c, const uint8_t *b, size_t n)
{
    for (size_t i = 0; i < n; i++) {
        c->part[c->npart++] = b[i];
        if (c->npart < 4) continue;
        c->npart = 0;
        uint32_t w = (uint32_t)c->part[0] | (uint32_t)c->part[1] << 8 | (uint32_t)c->part[2] << 16 | (uint32_t)c->part[3] << 24;
        if (lc_queued(c) >= LC_DEPTH) { c->host_overflow++; continue; }   // host broke the credit rule
        c->q[c->q_head % LC_DEPTH] = w;
        c->q_head++;
        c->host_words++;
    }
}

uint32_t lc_next_for_gba(LinkCore *c)
{
    if (c->q_head == c->q_tail) { c->nulls_sent++; return LC_WORD_NULL; }
    uint32_t w = c->q[c->q_tail % LC_DEPTH];
    c->q_tail++;
    return w;
}

bool lc_from_gba(LinkCore *c, uint32_t w)
{
    c->gba_words++;
    if (c->out_head - c->out_tail >= LC_OUT_CAP) { c->out_overflow++; return false; }
    c->out[c->out_head % LC_OUT_CAP] = w;
    c->out_head++;
    return true;
}

uint32_t lc_out_pending(const LinkCore *c) { return c->out_head - c->out_tail; }

size_t lc_out_take(LinkCore *c, uint8_t *dst, uint32_t max_words)
{
    uint32_t n = lc_out_pending(c);
    if (n > max_words) n = max_words;
    for (uint32_t i = 0; i < n; i++) {
        uint32_t w = c->out[c->out_tail % LC_OUT_CAP];
        c->out_tail++;
        dst[4 * i + 0] = (uint8_t)w;
        dst[4 * i + 1] = (uint8_t)(w >> 8);
        dst[4 * i + 2] = (uint8_t)(w >> 16);
        dst[4 * i + 3] = (uint8_t)(w >> 24);
    }
    return (size_t)n * 4;
}
