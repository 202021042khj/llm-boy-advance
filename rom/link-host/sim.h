// LLM Boy Advance - host simulator API (rom/link-host/sim.c). Mirrored in
// bridge/src/romsim.rs (repr(C) structs, same field order).
#ifndef LBA_LINK_HOST_SIM_H
#define LBA_LINK_HOST_SIM_H
#include "link/link.h"

enum { SIM_SI_NONE = 0, SIM_SI_RP2040 = 1, SIM_SI_SLOW = 2, SIM_SI_STUCK = 7 };

typedef struct SimHwStats {
    u32 frames, words, starts, start_overlap, start_si_high, rx_underrun, tx_dropped;
    u32 ext_stalls, spi_inits, isr_cycles, inbox_overflow, unacked;
} SimHwStats;

void sim_reset(u32 seed, int keep_sram);
void sim_set_attached(int a);
void sim_set_extclock(int e);
void sim_set_main_stall(int frames);
void sim_set_si_profile(int p, u32 arg);
int  sim_push_rx(const u32 *w, int n);
int  sim_rx_depth(void);
int  sim_run_frame(u32 *out, int cap);
int  sim_send(u8 type, const u8 *p, u16 len);
int  sim_can_send(void);
int  sim_chat_send(const u8 *p, u32 len);
void sim_set_waiting(int w);
int  sim_recv(u8 *type, u8 *p, int cap);
void sim_stats(LinkStats *ls, SimHwStats *hw);
#endif
