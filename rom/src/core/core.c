// LLM Boy Advance - core boot: wait states, IRQ, VBlank ISR registration.
#include <tonc_types.h>
#include <tonc_memmap.h>
#include <tonc_irq.h>
#include <tonc_memdef.h>
#include "core/core.h"

volatile u32 g_frame;

// core/irq.iwram.c
LBA_IWRAM_FN void lba_isr_master(void);

void core_init(void)
{
    REG_WAITCNT = LBA_WAITCNT;
    g_frame = 0;
    irq_init(NULL);                  // tonc IRQ setup (IME, BIOS vector) ...
    REG_IME = 0;
    REG_ISR_MAIN = lba_isr_master;   // ... but our own non-nested master (core/irq.iwram.c)
    REG_DISPSTAT |= DSTAT_VBL_IRQ;
    REG_IE = IRQ_VBLANK | IRQ_SERIAL | IRQ_TIMER3;   // SIO/TM3 raise IRQs only when their CNT bit14 is set
    REG_IME = 1;
}
