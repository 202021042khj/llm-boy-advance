// LLM Boy Advance - main loop (contracts.md 2).
#include <tonc_types.h>
#include <tonc_bios.h>
#include <tonc_memmap.h>
#include "app/app.h"
#include "link/link.h"
#include "core/sound.h"
#include "music_data.h"

u32 g_frames_late;   // main-loop passes that started more than one VBlank after the previous one

int main(void)
{
    core_init();
    link_init((u16)(REG_VCOUNT * 2654435761u >> 8), true);
    gfx_init();
    text_init();
    test_mailbox_init();
    app_init();
    u32 last = g_frame;
    for (;;) {
        VBlankIntrWait();
        if (g_frame - last > 1) g_frames_late++;
        last = g_frame;
        gfx_vblank_commit();
        key_poll();
        test_mailbox_poll();
        sound_set_level(g_set.sound);   // M7: Settings > Sound (0 off powers the PSG down)
        // BGM (Settings > Sound > Music): the calm loop on the chat screen, the main theme elsewhere
        sound_bgm(g_set.bgm ? (app_scene() == SCENE_CHAT ? BGM_IDLE : BGM_MAIN) : BGM_NONE);
        link_update();
        app_update();
        chat_net_update();
        // M7+: sound after the link and UI work, so the sample mixer (~1.5 ms with the BGM on)
        // never delays link_update; the mix only has to be done before the next VBlank.
        u16 t0 = REG_TM2D;              // TM2 free-runs at 16.78 MHz (link/spi32.h)
        sound_tick();
        sound_note_cycles((u16)(REG_TM2D - t0));
        linktest_publish();
        chat_publish();
        render_step();
    }
}
