// LLM Boy Advance - core boot: wait states, IRQ, VBlank ISR registration.
#include <tonc_types.h>
#include <tonc_memmap.h>
#include <tonc_irq.h>
#include "core/core.h"

volatile u32 g_frame;

// core/isr.iwram.c
LBA_IWRAM_FN void core_isr_vblank(void);

void core_init(void)
{
    REG_WAITCNT = LBA_WAITCNT;
    g_frame = 0;
    irq_init(NULL);
    irq_add(II_VBLANK, core_isr_vblank);
}
