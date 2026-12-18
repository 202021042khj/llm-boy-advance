// LLM Boy Advance - glyph job FIFO + render_step (typewriter path).
#include <tonc_types.h>
#include "text/font.h"
#include "core/test_mailbox.h"

EWRAM_BSS static GlyphJob s_q[TEXTQ_CAP];
static u16 s_head, s_count;
static u8 s_rate = GLYPHS_PER_FRAME;

bool textq_push(const GlyphJob *job)
{
    if (s_count >= TEXTQ_CAP) return false;
    s_q[(s_head + s_count) % TEXTQ_CAP] = *job;
    s_count++;
    return true;
}

u16 textq_pending(void) { return s_count; }

void textq_clear(void)
{
    s_head = 0;
    s_count = 0;
}

void textq_set_rate(u8 per_frame)
{
    if (per_frame < 1) per_frame = 1;
    if (per_frame > GLYPHS_PER_FRAME) per_frame = GLYPHS_PER_FRAME;
    s_rate = per_frame;
}

void render_step(void)
{
    u32 n = 0;
    while (s_count && n < s_rate) {
        const GlyphJob *j = &s_q[s_head];
        TextStyle st = { j->cut, j->fg, j->flags, 0 };
        vwf_blit((CanvasId)j->canvas, j->x, j->y, j->gid, &st);
        s_head = (u16)((s_head + 1) % TEXTQ_CAP);
        s_count--;
        n++;
    }
    TC_SET(glyphs_last, n);
    TC_MAX(glyphs_max, n);
    TC_SET(glyphs_pending, s_count);
}
