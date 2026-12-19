// LLM Boy Advance - VBlank ISR (ARM, IWRAM). Called by lba_isr_master (core/irq.iwram.c).
#include <tonc_types.h>
#include "core/core.h"
#include "core/test_mailbox.h"
#include "gfx/gfx.h"

LBA_IWRAM_FN void core_isr_vblank(void);

void core_isr_vblank(void)
{
    u32 f = g_frame + 1;
    g_frame = f;
    TC_SET(frame, f);
    gfx_isr_vblank();   // register shadow -> IO (commit.c)
}
