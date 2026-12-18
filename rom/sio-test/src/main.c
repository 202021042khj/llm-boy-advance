// LLM Boy Advance - SIO test ROM (M2-6). Test-only; no M1 code.
//   CAL: TM2 overflow after exactly 2048 cycles through the same path -> K
//   A:   1000 x NORMAL_32 internal 256 kHz, start->IRQ (expect 2048)
//   B:   1000 x NORMAL_32 internal 2 MHz  (expect 256)
//   C:   loopback sequence check at 256 kHz, IRQ driven, forever
// Results: SIOT (fixed EWRAM 0x0203F000), layout in sio_test.h / docs/m2/sio-test-rom.md.
#include <tonc.h>
#include <string.h>
#include "sio_test.h"


// Loopback ISR + VBlank counting live in isr.iwram.c (own IRQ master, no tonc isr_master).
static void t6_phase(volatile T6Res *t, u32 cnt, u32 expected)
{
    u32 sl = 0, dc = 0;
    t->expected = expected;
    t->min = 0xFFFFFFFFu;
    u32 k = SIOT->cal_k;
    u16 ie = REG_IE;
    REG_IME = 0;
    REG_IE = IRQ_SERIAL;
    for (u32 i = 0; i < SIOT_XFERS; i++) {
        u32 early = 0;
        REG_SIOCNT = cnt;                      // mode set, Start=0
        REG_IF = IRQ_SERIAL;
        u32 raw = t6_measure((u32)&REG_SIOCNT, cnt | SION_ENABLE, IRQ_SERIAL,
                             T6_TX_TAG | i, &sl, &dc, &early);
        REG_IF = IRQ_SERIAL;
        u32 v = raw - k;
        int diff = (int)v - (int)expected;
        t->raw_last = raw;
        t->rx_last = REG_SIODATA32;
        if (early) t->early++;
        if (v != expected) t->mismatch++;
        if (v < t->min) t->min = v;
        if (v > t->max) t->max = v;
        if (diff < -8) t->hist_under++;
        else if (diff > 7) t->hist_over++;
        else t->hist[diff + 8]++;
        t->start_low = sl;
        t->data_changed = dc;
        t->done = i + 1;
    }
    REG_IF = IRQ_SERIAL | IRQ_VBLANK;
    REG_IE = ie;
    REG_IME = 1;
}

static u32 calibrate(void)
{
    u32 sl = 0, dc = 0, early = 0, raw = 0;
    u16 ie = REG_IE;
    REG_IME = 0;
    REG_IE = IRQ_TIMER2;
    for (int n = 0; n < 8; n++) {              // all 8 should be identical
        REG_TM2CNT = 0;
        REG_TM2D = (u16)(0x10000 - 2048);
        REG_IF = IRQ_TIMER2;
        raw = t6_measure((u32)&REG_TM2CNT, TM_ENABLE | TM_IRQ, IRQ_TIMER2,
                         0, &sl, &dc, &early);
        REG_TM2CNT = 0;
        REG_IF = IRQ_TIMER2;
    }
    REG_IF = IRQ_VBLANK;
    REG_IE = ie;
    REG_IME = 1;
    return raw;
}

static char g_txt[8][32];

static void fmt(void)
{
    volatile SiotResult *r = SIOT;
    const char *ph[] = { "init", "cal", "T6 A", "T6 B", "loop" };
    siprintf(g_txt[0], "SIO TEST  %-5s f%-8lu", ph[r->phase], r->frame);
    siprintf(g_txt[1], "cal raw %lu K %lu      ", r->cal_raw, r->cal_k);
    siprintf(g_txt[2], "A %4lu mis%-4lu %lu..%lu    ", r->a.done, r->a.mismatch, r->a.min == 0xFFFFFFFFu ? 0 : r->a.min, r->a.max);
    siprintf(g_txt[3], "  sl%lu dc%lu early%lu      ", r->a.start_low, r->a.data_changed, r->a.early);
    siprintf(g_txt[4], "B %4lu mis%-4lu %lu..%lu    ", r->b.done, r->b.mismatch, r->b.min == 0xFFFFFFFFu ? 0 : r->b.min, r->b.max);
    siprintf(g_txt[5], "  sl%lu dc%lu early%lu T6 %s  ", r->b.start_low, r->b.data_changed, r->b.early, r->t6_pass ? "PASS" : "----");
    siprintf(g_txt[6], "C sent%lu ok%lu emp%lu    ", r->c_sent, r->c_ok, r->c_empty);
    siprintf(g_txt[7], "  lost%lu bad%lu det%lu rs%lu  ", r->c_lost, r->c_bad, r->c_detached, r->c_restarts);
}

static void draw(void)
{
    // Called right after VBlankIntrWait: VRAM writes happen in VBlank only.
    for (int i = 0; i < 8; i++) {
        tte_set_pos(0, i * 8 + 8);
        tte_write(g_txt[i]);
    }
}

int main(void)
{
    volatile SiotResult *r = SIOT;
    memset((void*)r, 0, sizeof(SiotResult));
    r->version = SIOT_VERSION;
    r->size = sizeof(SiotResult);
    r->magic = SIOT_MAGIC;

    REG_DISPCNT = DCNT_MODE0 | DCNT_BG0;
    tte_init_se_default(0, BG_CBB(0) | BG_SBB(31));

    REG_IME = 0;
    REG_ISR_MAIN = isr_main;
    REG_DISPSTAT = DSTAT_VBL_IRQ;
    REG_IE = IRQ_VBLANK;
    REG_IME = 1;
    REG_RCNT = 0;                              // normal serial mode
    REG_SIOCNT = CNT32;

    for (int i = 0; i < 30; i++) VBlankIntrWait();   // let the host attach

    r->phase = PH_CAL;
    r->cal_raw = calibrate();
    r->cal_k = r->cal_raw - 2048;

    r->phase = PH_A;
    t6_phase(&r->a, CNT32, 2048);
    r->phase = PH_B;
    t6_phase(&r->b, CNT32 | SION_2MHZ, 256);
    r->t6_pass = r->a.done == SIOT_XFERS && r->b.done == SIOT_XFERS
        && !r->a.mismatch && !r->b.mismatch && !r->a.start_low && !r->b.start_low
        && !r->a.data_changed && !r->b.data_changed && !r->a.early && !r->b.early;

    r->phase = PH_C;
    REG_SIOCNT = C_CNT;
    REG_IME = 0;
    REG_IF = IRQ_SERIAL;
    REG_IE = IRQ_VBLANK | IRQ_SERIAL;
    loop_send();
    REG_IME = 1;

    u32 last_sent = 0, stall = 0;
    for (;;) {
        VBlankIntrWait();
        if ((g_frame & 15) == 0) draw();
        // Watchdog: no SIO IRQ for 3 frames -> abort (Start=0) and restart.
        u32 s = r->c_sent;
        if (s == last_sent && ++stall >= 3) {
            REG_IME = 0;
            r->c_wd_siocnt = REG_SIOCNT;
            REG_SIOCNT = C_CNT;
            r->c_restarts++;
            loop_send();
            REG_IME = 1;
            stall = 0;
        } else if (s != last_sent) stall = 0;
        last_sent = s;
        if ((g_frame & 15) == 1) fmt();       // format outside VBlank-critical part
    }
}
