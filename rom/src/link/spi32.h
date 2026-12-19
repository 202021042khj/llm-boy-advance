// LLM Boy Advance - spi32_raw backend (spec §8.3.1-8.3.3): NORMAL_32, internal
// clock master, SI handshake, completion IRQ, TM3 one-shot SI retry.
// Inline so the IWRAM ISR does not call through ROM. The host simulator
// (rom/link-host/sim.c) provides the same functions.
#ifndef LBA_LINK_SPI32_H
#define LBA_LINK_SPI32_H

#include "link/link_port.h"
#include "link/lba_proto.h"

#ifdef LBA_HOST_SIM
void spi_init(void);
bool spi_si_ready(void);
bool spi_busy(void);
void spi_start(u32 tx);
u32  spi_read(void);
void spi_retry_arm(void);
void spi_retry_disarm(void);
u32  spi_cycles(void);
#define LW_IRQ_SAVE()      u32 lw_ime_ = 0; (void)lw_ime_
#define LW_IRQ_RESTORE()   ((void)0)
#else
#include <tonc_memmap.h>
#include <tonc_memdef.h>

_Static_assert((SIO_MODE_32BIT | SION_CLK_INT | SIO_IRQ) == LBA_SIOCNT_256K, "SIOCNT 256kHz value");
_Static_assert((SIO_MODE_32BIT | SION_CLK_INT | SION_2MHZ | SIO_IRQ) == LBA_SIOCNT_2M, "SIOCNT 2MHz value");
// spec §8.3.1 calls the Start bit SIO_START; libtonc names it SION_ENABLE (0x0080).
_Static_assert(SION_ENABLE == LBA_SIOCNT_START && R_MODE_NORMAL == LBA_RCNT_NORMAL, "SIO constants");

#define LBA_TM3_SI_RETRY   (65536u - 537u)   // ~32 us at 16.78 MHz, prescaler 1

static inline void spi_init(void)
{
    REG_SIOCNT = 0;
    REG_RCNT = LBA_RCNT_NORMAL;
    REG_SIOCNT = LBA_SIOCNT_256K;
    REG_TM3CNT_H = 0;
    // TM2: free-running cycle counter for the ISR cost measurement (spec M3 #3)
    REG_TM2CNT = 0;
    REG_TM2D = 0;
    REG_TM2CNT = TM_ENABLE;
}
static inline bool spi_si_ready(void) { return (REG_SIOCNT & LBA_SIOCNT_SI) == 0; }
static inline bool spi_busy(void)     { return (REG_SIOCNT & LBA_SIOCNT_START) != 0; }
static inline void spi_start(u32 tx)
{
    REG_SIODATA32 = tx;                              // only while Start == 0
    REG_SIOCNT = LBA_SIOCNT_256K | LBA_SIOCNT_START;
}
static inline u32  spi_read(void)     { return REG_SIODATA32; }
static inline void spi_retry_arm(void)
{
    REG_TM3CNT_H = 0;
    REG_TM3CNT_L = LBA_TM3_SI_RETRY;
    REG_TM3CNT_H = TM_ENABLE | TM_IRQ;
}
static inline void spi_retry_disarm(void) { REG_TM3CNT_H = 0; }
static inline u32  spi_cycles(void)   { return REG_TM2D; }
#define LW_IRQ_SAVE()      u16 lw_ime_ = REG_IME; REG_IME = 0
#define LW_IRQ_RESTORE()   (REG_IME = lw_ime_)
#endif

#endif
