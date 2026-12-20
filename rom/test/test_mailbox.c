// LLM Boy Advance - TEST_MAILBOX storage + command dispatch (contracts.md 6).
#ifdef TEST_MAILBOX
#include "app/app.h"
#include "link/link.h"
#include "core/sound.h"

EWRAM_BSS volatile LbaTestMailbox  lba_test_mailbox;
EWRAM_BSS volatile LbaTestCounters lba_test_counters;

static u8 s_payload[LBA_MB_PAYLOAD_MAX];

void test_mailbox_init(void)
{
    volatile u8 *m = (volatile u8 *)&lba_test_mailbox;
    volatile u8 *c = (volatile u8 *)&lba_test_counters;
    for (u32 i = 0; i < sizeof(LbaTestMailbox); i++) m[i] = 0;
    for (u32 i = 0; i < sizeof(LbaTestCounters); i++) c[i] = 0;
    lba_test_mailbox.version = LBA_MB_VERSION;
    lba_test_mailbox.size = (u16)sizeof(LbaTestMailbox);
    lba_test_counters.magic = LBA_TC_MAGIC;
    lba_test_counters.vram_bg_bytes = VRAM_BG_BYTES_USED;
    lba_test_mailbox.magic = LBA_MB_MAGIC;
}

static u8 run(u8 cmd, u32 a0, u32 a1, const u8 *pl, u32 len)
{
    switch (cmd) {
    case MB_CMD_SET_SCENE:
        if (a0 <= SCENE_NONE || a0 >= SCENE_COUNT) return MB_ST_BAD_ARG;
        app_set_scene((u8)a0);
        return MB_ST_OK;
    case MB_CMD_LOG_CLEAR:
        chatlog_clear();
        return MB_ST_OK;
    case MB_CMD_LOG_APPEND:
        return (u8)chatlog_append((u8)a0, (u8)a1, pl, len);
    case MB_CMD_SET_THEME:
        if (a0 >= THEME_COUNT || a1 >= GAMMA_COUNT) return MB_ST_BAD_ARG;
        app_set_theme((u8)a0, (u8)a1);
        if (app_scene() == SCENE_SETTINGS) app_set_scene(SCENE_SETTINGS);
        return MB_ST_OK;
    case MB_CMD_SET_CUT:
        if (a0 >= FONT_BODY_CUT_COUNT) return MB_ST_BAD_ARG;
        app_set_cut((u8)a0);
        if (app_scene() == SCENE_SETTINGS) app_set_scene(SCENE_SETTINGS);
        return MB_ST_OK;
    case MB_CMD_KEYS:
        key_inject((u16)a0, (u16)(a1 ? a1 : 1));
        return MB_ST_OK;
    case MB_CMD_SNAPSHOT: {
        volatile u8 *d = (volatile u8 *)&lba_test_mailbox.snap;
        volatile u8 *s = (volatile u8 *)&lba_test_counters;
        for (u32 i = 0; i < sizeof(LbaTestCounters); i++) d[i] = s[i];
        lba_test_mailbox.snap_seq = lba_test_mailbox.seq;
        return MB_ST_OK;
    }
    case MB_CMD_RESET_COUNTERS:
        lba_test_counters.vblank_overrun = 0;
        lba_test_counters.oam_used_max = 0;
        lba_test_counters.dma_bytes_max = 0;
        lba_test_counters.glyphs_max = 0;
        return MB_ST_OK;
    case MB_CMD_SET_LANG:
        if (a0 >= UI_LANG_COUNT) return MB_ST_BAD_ARG;
        app_set_lang((u8)a0);
        if (app_scene() == SCENE_SETTINGS) app_set_scene(SCENE_SETTINGS);
        return MB_ST_OK;
    case MB_CMD_SET_TITLE:
        app_set_title(pl, len);
        return MB_ST_OK;
    case MB_CMD_SET_SPEED:
        if (a0 > 2) return MB_ST_BAD_ARG;
        app_set_speed((u8)a0);
        return MB_ST_OK;
    case MB_CMD_TEXT_PAGE:
        if (app_scene() != SCENE_TEXT_PAGE) return MB_ST_WRONG_SCENE;
        if (a0 >= FONT_CUT_COUNT || a1 >= PAL_ROLE_COUNT) return MB_ST_BAD_ARG;
        textpage_draw(pl, len, (u8)a0, (u8)a1);
        return MB_ST_OK;
    case MB_CMD_LINK_PACKET:
        if (a0 > 0xFF) return MB_ST_BAD_ARG;
        link_app_on_packet((u8)a0, pl, (u16)len);
        return MB_ST_OK;
    case MB_CMD_SOUND:
        // M7: arg1 bits 0-1 = Settings > Sound level (0 off, 1 quiet, 2 normal, 3 all), arg0 = SndId to
        // play (0 none). Result in counters reserved[0] (last id | played << 16) and reserved[1]
        // (suppressed | tick max << 16).
        // M7+: arg1 bit 2 = BGM on (Settings > Sound > Music), bit 3 = reset the sound_tick cycle stats.
        if (a1 > 15 || a0 >= SND_COUNT) return MB_ST_BAD_ARG;
        g_set.sound = (u8)(a1 & 3); g_set.bgm = (u8)((a1 >> 2) & 1); sound_set_level((u8)(a1 & 3));
        if (a1 & 8) sound_reset_cycles();
        if (a0) sound_play((u8)a0);
        return MB_ST_OK;
    case MB_CMD_BOOT_ANIM:
        if (a0 > 2) return MB_ST_BAD_ARG;
        boot_anim_test((u8)a0, a1);
        return MB_ST_OK;
    case MB_CMD_PREVIEW:
        // M6: 3 offline look (boot + chat banner), 4 kanji sheet "online" (no link: the next
        // LINK_PACKET KANJI_CANDIDATES with qid 1 fills it), 5 both off
        if (a0 == 3) { g_boot_offline_preview = 1; chat_preview_offline(true); return MB_ST_OK; }
        if (a0 == 4) { g_kanji_test_online = 1; return MB_ST_OK; }
        if (a0 == 5) { g_boot_offline_preview = 0; g_kanji_test_online = 0; chat_preview_offline(false); return MB_ST_OK; }
        if (a0 > 2) return MB_ST_BAD_ARG;
        if (a0 == 2) { if (app_scene() != SCENE_CHAT) return MB_ST_WRONG_SCENE; chat_preview_m5(); }
        else settings_preview_m5(a0 == 1);
        return MB_ST_OK;
    default:
        return MB_ST_UNKNOWN_CMD;
    }
}

void test_mailbox_poll(void)
{
    volatile LbaTestMailbox *mb = &lba_test_mailbox;
    if (!mb->ready) mb->ready = 1;
    u8 cmd = mb->cmd;
    if (cmd != MB_CMD_NONE) {
        u32 len = mb->len;
        if (len > LBA_MB_PAYLOAD_MAX) len = LBA_MB_PAYLOAD_MAX;
        for (u32 i = 0; i < len; i++) s_payload[i] = mb->payload[i];
        u8 st = run(cmd, mb->arg0, mb->arg1, s_payload, len);
        mb->status = st;
        mb->ack_seq = mb->seq;
        mb->cmd = MB_CMD_NONE;
    }
    TC_SET(busy, 0);
}
#endif // TEST_MAILBOX
