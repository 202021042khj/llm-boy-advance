// T6 single-transfer measurement (ARM in IWRAM: fixed, short instruction path).
// Caller: IME=0, IE=irq, IF cleared, SIOCNT mode already NORMAL_32 (Start=0).
// The SIO run and the TM2 calibration run go through this same code; only the
// store address/value differ, so the fixed path overhead K cancels.
#include <tonc.h>
#include "sio_test.h"

u32 t6_measure(u32 reg, u32 val, u32 irq, u32 tx,
               u32 *start_low, u32 *data_changed, u32 *early)
{
    REG_TM0CNT = 0; REG_TM1CNT = 0;
    REG_TM0D = 0;   REG_TM1D = 0;             // reload values
    REG_TM1CNT = TM_CASCADE | TM_ENABLE;
    REG_SIODATA32 = tx;
    REG_TM0CNT = TM_ENABLE;                    // prescaler 1 (1 cycle/tick)
    *(vu16*)reg = (u16)val;                    // start the measured event

    u32 sl = 0, dc = 0;
    for (u32 i = 0; i < SIOT_POLLS; i++) {
        u16 c = REG_SIOCNT;
        u32 d = REG_SIODATA32;
        if (REG_IF & irq) break;               // only count polls before the IRQ
        // Unconditional (also in calibration) so both runs take the same path.
        if (!(c & SION_ENABLE)) sl++;
        if (d != tx) dc++;
    }
    if (REG_IF & irq) *early = 1;
    Halt();                                    // IME=0: wakes on IE&IF, no ISR
    u32 lo = REG_TM0D, hi = REG_TM1D, lo2 = REG_TM0D;
    if (lo2 < lo) hi = REG_TM1D;               // TM0 wrapped between reads
    REG_TM0CNT = 0; REG_TM1CNT = 0;
    *start_low += sl;
    *data_changed += dc;
    return (hi << 16) | lo;
}
