// LLM Boy Advance - key polling (once per frame, no keypad IRQ).
#include <tonc_types.h>
#include <tonc_memmap.h>
#include "core/core.h"

#define KEY_COUNT 10
#define KEY_MASK_ALL 0x03FFu

static u16 s_cur, s_prev, s_repeat;
static u16 s_held_frames[KEY_COUNT];
static u8  s_rep_delay = 16, s_rep_rate = 4;
#ifdef TEST_MAILBOX
static u16 s_inj_mask, s_inj_frames;
#endif

void key_poll(void)
{
    u16 k = (u16)(~REG_KEYINPUT & KEY_MASK_ALL);
#ifdef TEST_MAILBOX
    if (s_inj_frames) {
        k |= s_inj_mask;
        s_inj_frames--;
    }
#endif
    s_prev = s_cur;
    s_cur = k;
    u16 rep = (u16)(s_cur & ~s_prev);
    for (int i = 0; i < KEY_COUNT; i++) {
        if (k & (1u << i)) {
            u16 h = s_held_frames[i];
            if (h < 0xFFFF) h++;
            s_held_frames[i] = h;
            if (h > s_rep_delay && s_rep_rate && ((h - s_rep_delay) % s_rep_rate) == 0)
                rep |= (u16)(1u << i);
        } else {
            s_held_frames[i] = 0;
        }
    }
    s_repeat = rep;
}

u16 key_held(void)     { return s_cur; }
u16 key_hit(void)      { return (u16)(s_cur & ~s_prev); }
u16 key_released(void) { return (u16)(~s_cur & s_prev); }
u16 key_repeat(void)   { return s_repeat; }

u16 key_held_frames(u16 key)
{
    for (int i = 0; i < KEY_COUNT; i++)
        if (key == (1u << i)) return s_held_frames[i];
    return 0;
}

void key_set_repeat(u8 delay_frames, u8 rate_frames)
{
    s_rep_delay = delay_frames;
    s_rep_rate = rate_frames;
}

#ifdef TEST_MAILBOX
void key_inject(u16 mask, u16 frames)
{
    s_inj_mask = (u16)(mask & KEY_MASK_ALL);
    s_inj_frames = frames ? frames : 1;
}
#endif
