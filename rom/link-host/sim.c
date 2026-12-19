// LLM Boy Advance - host simulator for the ROM link layer (M3, spec T5 "ROM packet
// C compiled for the host"). Runs rom/src/link/{word.iwram.c,packet.c,session.c,
// crc16.c} unchanged with LBA_HOST_SIM, replacing spi32.h with a model of the GBA
// SIO + the llm-sio driver contract (§9.4):
//   - a transfer takes 2048 cycles (256 kHz); its RX word is latched at start from a
//     host->ROM queue (idle 0x00000000 when empty, 0xFFFFFFFF when detached);
//   - ROM words reach the host only at completion and only while attached;
//   - SI profiles: rp2040 (34 cycles High after each word), slow-slave (0..3355),
//     stuck-high; external-clock misconfiguration (transfers never complete).
// One frame = 280896 cycles: VBlank kick at cycle 0, then the main loop
// (link_update + sim app), then serial/TM3 events until the end of the frame.
// Not thread-safe: one simulator per process (Rust serialises access).
#include <string.h>
#include "link/link_internal.h"
#include "link/spi32.h"
#include "sim.h"

#define FRAME_CYCLES 280896u
#define XFER_CYCLES  2048u
#define ISR_CYCLES   320u          // serial ISR + IRQ entry (~318 cycles measured in mGBA, M3)
#define TM3_CYCLES   537u
#define RXQ_CAP      4096u
#define INBOX_CAP    64u

static struct {
    u32 now;                       // cycle within the frame
    u32 rxq[RXQ_CAP]; u32 rxq_head, rxq_tail;
    u32 *out; u32 out_n, out_cap;
    int attached, extclock, si_profile; u32 si_arg;
    int main_stall;                // frames to skip link_update (slow main loop)
    u32 rng;
    // transfer
    int xfer; u32 xfer_end; u32 xfer_tx, xfer_rx; u32 data;
    int timer; u32 timer_end;
    u32 si_high_until; int si_high_pending;   // relative to `now`
    // stats
    SimHwStats hw;
    // app inbox
    struct { u8 type; u16 len; u8 p[1100]; } inbox[INBOX_CAP];
    u32 in_head, in_tail;
    u32 inbox_overflow;
} S;

extern u8 g_sim_sram[0x8000];

static u32 rnd(void) { S.rng ^= S.rng << 13; S.rng ^= S.rng >> 17; S.rng ^= S.rng << 5; return S.rng; }

// ---------------------------------------------------------------- spi32 model
void spi_init(void) { S.xfer = 0; S.timer = 0; S.hw.spi_inits++; }
bool spi_si_ready(void)
{
    if (!S.attached || S.si_profile == SIM_SI_STUCK) return false;
    return !(S.si_high_pending && S.now < S.si_high_until);
}
bool spi_busy(void) { return S.xfer != 0; }
void spi_start(u32 tx)
{
    if (S.xfer) { S.hw.start_overlap++; return; }
    S.hw.starts++;
    if (!spi_si_ready()) S.hw.start_si_high++;
    S.xfer = 1;
    S.xfer_tx = tx;
    if (!S.attached) S.xfer_rx = 0xFFFFFFFFu;
    else if (S.rxq_head == S.rxq_tail) { S.xfer_rx = 0; S.hw.rx_underrun++; }
    else { S.xfer_rx = S.rxq[S.rxq_tail % RXQ_CAP]; S.rxq_tail++; }
    S.xfer_end = S.extclock ? 0xFFFFFFFFu : S.now + XFER_CYCLES;
    if (S.extclock) S.hw.ext_stalls++;
}
u32 spi_read(void) { return S.data; }
void spi_retry_arm(void) { S.timer = 1; S.timer_end = S.now + TM3_CYCLES; }
void spi_retry_disarm(void) { S.timer = 0; }
u32 spi_cycles(void) { return S.now; }

static void finish_xfer(void)
{
    S.xfer = 0;
    S.data = S.xfer_rx;
    if (S.attached) {
        if (S.out_n < S.out_cap) S.out[S.out_n++] = S.xfer_tx;
        else S.hw.tx_dropped++;
    }
    S.hw.words++;
    if (S.si_profile == SIM_SI_RP2040) { S.si_high_pending = 1; S.si_high_until = S.now + 34; }
    else if (S.si_profile == SIM_SI_SLOW) { S.si_high_pending = 1; S.si_high_until = S.now + rnd() % 3356u; }
}

// ---------------------------------------------------------------- app hook
void link_app_on_packet(u8 type, const u8 *payload, u16 len)
{
    if (S.in_head - S.in_tail >= INBOX_CAP || len > sizeof S.inbox[0].p) { S.inbox_overflow++; return; }
    u32 i = S.in_head % INBOX_CAP;
    S.inbox[i].type = type; S.inbox[i].len = len;
    memcpy(S.inbox[i].p, payload, len);
    S.in_head++;
}

// ---------------------------------------------------------------- API
void sim_reset(u32 seed, int keep_sram)
{
    if (!keep_sram) memset(g_sim_sram, 0xFF, sizeof g_sim_sram);
    memset(&S, 0, sizeof S);
    S.rng = seed ? seed : 0x1234567u;
    S.attached = 1;
    link_init((u16)(seed * 2654435761u >> 16), true);
}

void sim_set_attached(int a) { S.attached = a; }
void sim_set_extclock(int e) { S.extclock = e; }
void sim_set_main_stall(int frames) { S.main_stall = frames; }
void sim_set_si_profile(int p, u32 arg) { S.si_profile = p; S.si_arg = arg; }

int sim_push_rx(const u32 *w, int n)
{
    int k = 0;
    while (k < n && S.rxq_head - S.rxq_tail < RXQ_CAP) S.rxq[S.rxq_head++ % RXQ_CAP] = w[k++];
    return k;
}
int sim_rx_depth(void) { return (int)(S.rxq_head - S.rxq_tail); }

int sim_run_frame(u32 *out, int cap)
{
    S.out = out; S.out_n = 0; S.out_cap = (u32)cap;
    S.now = 0;
    // VBlank ISR: kick. Then the main loop.
    lw_kick();
    if (S.main_stall > 0) S.main_stall--;
    else link_update();
    for (;;) {
        u32 t = 0xFFFFFFFFu; int ev = 0;
        if (S.xfer && S.xfer_end < t) { t = S.xfer_end; ev = 1; }
        if (S.timer && S.timer_end < t) { t = S.timer_end; ev = 2; }
        if (!ev || t >= FRAME_CYCLES) break;
        if (t > S.now) S.now = t;
        if (ev == 1) { finish_xfer(); S.now += ISR_CYCLES / 2; lw_serial_isr(); S.now += ISR_CYCLES / 2; S.hw.isr_cycles += ISR_CYCLES; }
        else { lw_timer_isr(); S.now += 40; }
    }
    // carry pending events into the next frame
    if (S.xfer && S.xfer_end != 0xFFFFFFFFu) S.xfer_end = S.xfer_end > FRAME_CYCLES ? S.xfer_end - FRAME_CYCLES : 0;
    if (S.timer) S.timer_end = S.timer_end > FRAME_CYCLES ? S.timer_end - FRAME_CYCLES : 0;
    if (S.si_high_pending) {
        if (S.si_high_until > FRAME_CYCLES) S.si_high_until -= FRAME_CYCLES; else S.si_high_pending = 0;
    }
    S.hw.frames++;
    return (int)S.out_n;
}

int sim_send(u8 type, const u8 *p, u16 len) { return link_send(type, p, len); }
int sim_can_send(void) { return link_can_send(); }
int sim_chat_send(const u8 *p, u32 len) { return link_chat_send(p, len); }
void sim_set_waiting(int w) { link_set_waiting(w != 0); }

int sim_recv(u8 *type, u8 *p, int cap)
{
    if (S.in_tail == S.in_head) return -1;
    u32 i = S.in_tail % INBOX_CAP;
    int n = S.inbox[i].len;
    if (n > cap) n = cap;
    *type = S.inbox[i].type;
    memcpy(p, S.inbox[i].p, (size_t)n);
    S.in_tail++;
    return n;
}

void sim_stats(LinkStats *ls, SimHwStats *hw)
{
    if (ls) *ls = *link_stats();
    if (hw) { *hw = S.hw; hw->inbox_overflow = S.inbox_overflow; hw->unacked = pk_unacked(); }
}
