// LLM Boy Advance - main loop (contracts.md 2).
#include <tonc_types.h>
#include <tonc_bios.h>
#include <tonc_memmap.h>
#include "app/app.h"
#include "link/link.h"

int main(void)
{
    core_init();
    link_init((u16)(REG_VCOUNT * 2654435761u >> 8), true);
    gfx_init();
    text_init();
    test_mailbox_init();
    app_init();
    for (;;) {
        VBlankIntrWait();
        gfx_vblank_commit();
        key_poll();
        test_mailbox_poll();
        link_update();
        app_update();
        chat_net_update();
        linktest_publish();
        chat_publish();
        render_step();
    }
}
