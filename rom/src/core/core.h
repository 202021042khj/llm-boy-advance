// LLM Boy Advance - core services: IRQ, frame counter, keys (M1 contract).
// Owner of this header: tech lead. Implementation: render-core builder (rom/src/core/*.c).

#ifndef LBA_CORE_CORE_H
#define LBA_CORE_CORE_H

#include <tonc_types.h>
#include "core/budget.h"

// Prototype attribute for functions defined in *.iwram.c files (ARM, IWRAM).
// ROM (thumb) callers need long_call because IWRAM is out of BL range.
// The *.iwram.c naming alone places .text in IWRAM (gba_cart.ld) and adds
// -marm -mlong-calls (devkitARM base_rules).
#define LBA_IWRAM_FN __attribute__((long_call))

// Frame counter, incremented once per VBlank by the core VBlank ISR.
extern volatile u32 g_frame;

// Boot: REG_WAITCNT = LBA_WAITCNT, libtonc irq_init(NULL) + own IRQ master
// (core/irq.iwram.c: serial, TM3, VBlank), registers the
// VBlank ISR (g_frame++, then gfx_isr_vblank()). Call first in main().
void core_init(void);

// ---------------------------------------------------------------------------
// Keys (polled once per frame, no keypad IRQ). Masks use libtonc KEY_* bits
// (KEY_A=1<<0 ... KEY_L=1<<9), active-high.
// ---------------------------------------------------------------------------
void key_poll(void);                 // call once per frame after gfx_vblank_commit()
u16  key_held(void);                 // currently down
u16  key_hit(void);                  // went down this frame
u16  key_released(void);             // went up this frame
u16  key_repeat(void);               // hit + auto-repeat (default 16f delay, 4f rate)
u16  key_held_frames(u16 key);       // frames the single key `key` has been held (0 if up)
void key_set_repeat(u8 delay_frames, u8 rate_frames);

#ifdef TEST_MAILBOX
// Test builds: OR `mask` into the polled keys for `frames` frames
// (driven by MB_CMD_KEYS, see core/test_mailbox.h).
void key_inject(u16 mask, u16 frames);
#endif

#endif // LBA_CORE_CORE_H
