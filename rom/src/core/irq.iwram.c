// LLM Boy Advance - IRQ master (ARM, IWRAM, non-nested except the VBlank sound work). Replaces tonc's
// isr_master: with it the M2 SIO test lost serial IRQs (docs/m2/sio-test-rom.md).
// Order: serial (restart the next word first), TM3 SI retry, VBlank (+ link kick).
#include <tonc_types.h>
#include <tonc_memmap.h>
#include <tonc_memdef.h>
#include "core/core.h"
#include "link/link_internal.h"

LBA_IWRAM_FN void core_isr_vblank(void);
LBA_IWRAM_FN void lba_isr_master(void);
void lba_nest_call(void (*fn)(void));   // core/irq_nest.s
void sound_isr(void);                   // core/sound.c

// Sound runs at the end of the VBlank IRQ, like a cartridge sound driver: music keeps its
// tempo even when the main loop overruns a frame (the on-GBA model). It runs nested, with
// the VBlank IRQ masked, so serial and TM3 IRQs still interrupt it at once.
static volatile u8 s_snd_in;
static void vblank_sound(void)
{
    if (s_snd_in) return;
    s_snd_in = 1;
    REG_IE &= (u16)~IRQ_VBLANK;
    lba_nest_call(sound_isr);
    REG_IE |= IRQ_VBLANK;
    s_snd_in = 0;
}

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
        vblank_sound();              // nested: SIO / TM3 may interrupt it
    }
}
