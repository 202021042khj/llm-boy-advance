// LLM Boy Advance - main (M1 STUB).
//
// TEMPORARY: keeps scripts/smoke-rom.ps1 passing while M1 is built. It still
// uses libtonc TTE, which writes VRAM outside rom/src/gfx/commit.c. The
// app/screens builder replaces this file with the real loop (contracts.md
// "Main loop"); the VRAM-write grep check must pass only after that.

#include <tonc.h>

int main(void)
{
    irq_init(NULL);
    irq_enable(II_VBLANK);

    REG_DISPCNT = DCNT_MODE0 | DCNT_BG0;
    tte_init_se_default(0, BG_CBB(0) | BG_SBB(31));

    tte_write("#{P:16,24}LLM BOY ADVANCE");
    tte_write("#{P:16,40}M1 skeleton");
    tte_write("#{P:16,56}devkitARM + libtonc");

    u32 frame = 0;
    while (1) {
        VBlankIntrWait();
        // VRAM is only touched here, right after VBlank starts.
        tte_set_pos(16, 72);
        tte_write((frame >> 5) & 1 ? "_" : " ");
        frame++;
    }
}
