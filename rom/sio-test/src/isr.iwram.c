// IRQ master + loopback (Phase C) handler. ARM in IWRAM, non-nested.
// tonc's isr_master is not used: with it Phase C lost SIO IRQs (IF cleared
// without the handler's restart running; seen as watchdog restarts, M2-6 smoke).
#include <tonc.h>
#include "sio_test.h"

volatile u32 g_frame;
static u32 g_seq;               // next loopback TX seq

static inline void loop_check(u32 rx)
{
    volatile SiotResult *r = SIOT;
    r->c_last_rx = rx;
    if (rx == 0) { r->c_empty++; return; }
    if (rx == 0xFFFFFFFFu) { r->c_detached++; return; }
    if ((rx & ~SIOT_SEQ_MASK) == T6_TX_TAG) { r->c_t6_echo++; return; }
    if ((rx & ~SIOT_SEQ_MASK) != SIOT_SEQ_TAG) { r->c_bad++; return; }
    u32 s = rx & SIOT_SEQ_MASK;
    u32 d = (s - r->c_expect) & SIOT_SEQ_MASK;
    if (d == 0) { r->c_ok++; r->c_expect = (s + 1) & SIOT_SEQ_MASK; }
    else if (d < 0x800000u) { r->c_lost += d; r->c_ok++; r->c_expect = (s + 1) & SIOT_SEQ_MASK; }
    else r->c_bad++;            // older than expected: duplicate / out of order
}

void loop_send(void)
{
    REG_SIODATA32 = SIOT_SEQ_TAG | (g_seq & SIOT_SEQ_MASK);
    g_seq++;
    REG_SIOCNT = C_CNT | SION_ENABLE;
}

void isr_main(void)
{
    u16 f = REG_IE & REG_IF;
    REG_IF = f;                 // ack first; a new SIO IRQ can't come before the restart below completes
    REG_IFBIOS |= f;            // for VBlankIntrWait
    if (f & IRQ_SERIAL) {
        loop_check(REG_SIODATA32);
        SIOT->c_sent++;
        loop_send();
    }
    if (f & IRQ_VBLANK) {
        u32 n = g_frame + 1;
        g_frame = n;
        SIOT->frame = n;
    }
}
