// LLM Boy Advance - IRQ master (ARM, IWRAM, non-nested). Replaces tonc's
// isr_master: with it the M2 SIO test lost serial IRQs (docs/m2/sio-test-rom.md).
// Order: serial (restart the next word first), TM3 SI retry, VBlank (+ link kick).
#include <tonc_types.h>
#include <tonc_memmap.h>
#include <tonc_memdef.h>
#include "core/core.h"
#include "link/link_internal.h"

LBA_IWRAM_FN void core_isr_vblank(void);
LBA_IWRAM_FN void lba_isr_master(void);

void lba_isr_master(void)
{
    u16 f = REG_IE & REG_IF;
    REG_IF = f;
    REG_IFBIOS |= f;                 // VBlankIntrWait
    if (f & IRQ_SERIAL) lw_serial_isr();
    if (f & IRQ_TIMER3) lw_timer_isr();
    if (f & IRQ_VBLANK) {
        core_isr_vblank();
        lw_kick();                   // end of the VBlank ISR (spec 8.3.2 #4)
    }
}
