// LLM Boy Advance - main loop (contracts.md 2).
#include <tonc_types.h>
#include <tonc_bios.h>
#include "app/app.h"

int main(void)
{
    core_init();
    gfx_init();
    text_init();
    test_mailbox_init();
    app_init();
    for (;;) {
        VBlankIntrWait();
        gfx_vblank_commit();
        key_poll();
        test_mailbox_poll();
        app_update();
        render_step();
    }
}
