// LLM Boy Advance — toolchain smoke test (M0).
// Boots, draws text with libtonc's TTE, and blinks a cursor in VBlank.
// Replaced by the real app loop in M1.

#include <tonc.h>

int main(void)
{
    irq_init(NULL);
    irq_enable(II_VBLANK);

    REG_DISPCNT = DCNT_MODE0 | DCNT_BG0;
    tte_init_se_default(0, BG_CBB(0) | BG_SBB(31));

    tte_write("#{P:16,24}LLM BOY ADVANCE");
    tte_write("#{P:16,40}toolchain ok");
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
