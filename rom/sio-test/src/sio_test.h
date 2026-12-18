// LLM Boy Advance - SIO test ROM (M2-6, spec 11.6 T6 + M2 criteria 2/3).
// Result struct layout: docs/m2/sio-test-rom.md. All fields u32 LE.
// Placed at a FIXED EWRAM address (SIOT_RESULT_ADDR) so the app can read it
// without the .map file. Nothing else in this ROM uses the top 4 KiB of EWRAM.
#ifndef SIO_TEST_H
#define SIO_TEST_H

#include <tonc_types.h>
#include <stddef.h>

#define SIOT_RESULT_ADDR  0x0203F000u
#define SIOT_MAGIC        0x544F4953u   // "SIOT"
#define SIOT_VERSION      1
#define SIOT_XFERS        1000          // per T6 phase (M2 criterion 2)
#define SIOT_POLLS        3             // SIOCNT/SIODATA32 polls between start and IRQ
#define SIOT_HIST_BINS    16            // calibrated - expected, -8..+7
#define SIOT_SEQ_TAG      0xA5000000u   // loopback word = TAG | (seq & 0xFFFFFF)
#define SIOT_SEQ_MASK     0x00FFFFFFu

enum { PH_INIT = 0, PH_CAL = 1, PH_A = 2, PH_B = 3, PH_C = 4 };

typedef struct T6Res {
    u32 expected;      // +0x00 2048 or 256
    u32 done;          // +0x04 transfers measured
    u32 mismatch;      // +0x08 calibrated != expected
    u32 min;           // +0x0C calibrated min
    u32 max;           // +0x10 calibrated max
    u32 start_low;     // +0x14 polls that saw SIOCNT Start=0 before the IRQ
    u32 data_changed;  // +0x18 polls that saw SIODATA32 != TX value before the IRQ
    u32 early;         // +0x1C IF already set before Halt (measurement invalid)
    u32 hist_under;    // +0x20 diff < -8
    u32 hist_over;     // +0x24 diff > +7
    u32 raw_last;      // +0x28 last raw timer value
    u32 rx_last;       // +0x2C last SIODATA32 after IRQ
    u32 hist[SIOT_HIST_BINS]; // +0x30 hist[i] = count of diff == i-8
} T6Res;               // 0x70

typedef struct SiotResult {
    u32 magic;         // 0x00 SIOT_MAGIC (written last by init)
    u32 version;       // 0x04
    u32 size;          // 0x08 sizeof(SiotResult)
    u32 phase;         // 0x0C PH_*
    u32 frame;         // 0x10 VBlank count
    u32 cal_raw;       // 0x14 raw timer for the TM2 calibration (true delay 2048)
    u32 cal_k;         // 0x18 fixed overhead K = cal_raw - 2048 (subtracted from raw)
    u32 t6_pass;       // 0x1C 1 if A and B: done==1000, mismatch/start_low/data_changed/early==0
    T6Res a;           // 0x20 Phase A 256 kHz
    T6Res b;           // 0x90 Phase B 2 MHz
    // Phase C loopback (256 kHz, IRQ driven, runs forever)
    u32 c_sent;        // 0x100 transfers completed
    u32 c_ok;          // 0x104 received == expected echo
    u32 c_empty;       // 0x108 received 0x00000000 (RX ring empty / underrun)
    u32 c_detached;    // 0x10C received 0xFFFFFFFF
    u32 c_lost;        // 0x110 sequence gap (words skipped)
    u32 c_bad;         // 0x114 non-empty word that is not TAG|seq>=expected (garbage / reorder)
    u32 c_expect;      // 0x118 next expected echoed seq
    u32 c_last_rx;     // 0x11C
    u32 c_restarts;    // 0x120 watchdog restarts (no IRQ for >2 frames)
    u32 c_t6_echo;     // 0x124 echoes of Phase A/B words (tag 0x5A) drained at C start
    u32 c_wd_siocnt;   // 0x128 SIOCNT seen by the last watchdog restart (diagnostic)
    u32 reserved;      // 0x12C
} SiotResult;          // 0x130

_Static_assert(offsetof(SiotResult, a) == 0x20, "a");
_Static_assert(offsetof(SiotResult, b) == 0x90, "b");
_Static_assert(offsetof(SiotResult, c_sent) == 0x100, "c");
_Static_assert(offsetof(SiotResult, c_restarts) == 0x120, "c_restarts");
_Static_assert(sizeof(SiotResult) == 0x130, "size");

#define SIOT ((volatile SiotResult*)SIOT_RESULT_ADDR)

// t6.iwram.c (ARM, IWRAM). Raw timer cycles from the timer-start write to the
// wake from Halt. reg/val: the 16-bit IO store that starts the measured event
// (SIOCNT start, or TM2CNT for calibration). irq: IE bit that ends it.
// Polls (Start bit / SIODATA32 vs tx) are counted into *start_low / *data_changed;
// *early is set if the IRQ was already pending before Halt.
u32 t6_measure(u32 reg, u32 val, u32 irq, u32 tx,
               u32 *start_low, u32 *data_changed, u32 *early) IWRAM_CODE;


// isr.iwram.c
#define CNT32      (SIO_MODE_32BIT | SION_CLK_INT | SIO_IRQ)
#define C_CNT      CNT32            // loopback at 256 kHz
#define T6_TX_TAG  0x5A000000u      // Phase A/B TX words: T6_TX_TAG | i
extern volatile u32 g_frame;
void isr_main(void) IWRAM_CODE;     // REG_ISR_MAIN target (ARM)
void loop_send(void) IWRAM_CODE;    // write next seq to SIODATA32 + Start (call with IME=0 outside the ISR)

#endif
