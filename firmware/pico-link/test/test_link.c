// Host tests for the link adapter firmware, no hardware needed.
//   1. link_core: USB byte reassembly, queue depth, NULL fill, USB IN encoding.
//   2. gba_spi.pio: the program pioasm assembled (hex, argv[1]) runs in a small PIO
//      interpreter against a model of the GBA master (Normal mode, 32-bit, SC idle high,
//      data out on the falling edge, sampled on the rising edge, bit 31 first, starts only
//      while SI is low).
//   3. Both together: the firmware main loop's feed/drain steps with odd USB packets.
// Build and run: scripts/build-pico.sh (or: cc -Isrc test/test_link.c src/link_core.c).
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "link_core.h"

static int g_fail;
#define CHECK(c, ...) do { if (!(c)) { g_fail++; printf("FAIL %s:%d: ", __FILE__, __LINE__); printf(__VA_ARGS__); printf("\n"); } } while (0)

static uint32_t rnd_state = 0x12345678u;
static uint32_t rnd(void) { uint32_t x = rnd_state; x ^= x << 13; x ^= x >> 17; x ^= x << 5; return rnd_state = x; }

// ------------------------------------------------------------------ PIO interpreter
// Only what gba_spi.pio uses: JMP (always, X--), WAIT pin, IN pins, OUT pins, PUSH/PULL
// block, SET pins/X. Shift direction left (MSB first) on both sides, as main.c configures.
typedef struct {
    uint16_t prog[32];
    int len, pc, x;
    uint32_t osr, isr;
    uint32_t tx[4], rx[4];
    int ntx, nrx;
    int so, sc, si;          // pins: in_base+0 = SO, in_base+1 = SC, out/set = SI
} Pio;

static void fifo_push(uint32_t *f, int *n, uint32_t w) { f[(*n)++] = w; }
static uint32_t fifo_pop(uint32_t *f, int *n) { uint32_t w = f[0]; memmove(f, f + 1, sizeof(uint32_t) * 3); (*n)--; return w; }

static void pio_reset(Pio *p) { p->pc = 0; p->x = 0; p->osr = p->isr = 0; p->ntx = p->nrx = 0; p->si = 1; }

// Executes one instruction; returns 0 if it stalls (pc unchanged).
static int pio_step(Pio *p)
{
    uint16_t i = p->prog[p->pc];
    int op = i >> 13, a = (i >> 5) & 7, idx = i & 31;
    int next = p->pc + 1 == p->len ? 0 : p->pc + 1;      // .wrap = last instruction
    switch (op) {
    case 0: {                                             // JMP
        int take = a == 0 ? 1 : a == 2 ? (p->x-- != 0) : -1;
        if (take < 0) { printf("unsupported JMP cond %d\n", a); exit(2); }
        p->pc = take ? idx : next;
        return 1;
    }
    case 1: {                                             // WAIT pol src idx
        int pol = (i >> 7) & 1, src = (i >> 5) & 3;
        if (src != 1) { printf("unsupported WAIT source %d\n", src); exit(2); }
        int v = idx == 0 ? p->so : idx == 1 ? p->sc : -1;
        if (v < 0) { printf("WAIT pin %d out of range\n", idx); exit(2); }
        if (v != pol) return 0;
        p->pc = next;
        return 1;
    }
    case 2:                                               // IN pins, n
        if (a != 0 || idx != 1) { printf("unsupported IN %d,%d\n", a, idx); exit(2); }
        p->isr = (p->isr << 1) | (uint32_t)p->so;
        p->pc = next;
        return 1;
    case 3:                                               // OUT pins, n
        if (a != 0 || idx != 1) { printf("unsupported OUT %d,%d\n", a, idx); exit(2); }
        p->si = (int)(p->osr >> 31);
        p->osr <<= 1;
        p->pc = next;
        return 1;
    case 4: {                                             // PUSH / PULL (block)
        int pull = (i >> 7) & 1, block = (i >> 5) & 1;
        if (!block) { printf("unsupported non-blocking push/pull\n"); exit(2); }
        if (pull) { if (!p->ntx) return 0; p->osr = fifo_pop(p->tx, &p->ntx); }
        else { if (p->nrx == 4) return 0; fifo_push(p->rx, &p->nrx, p->isr); p->isr = 0; }
        p->pc = next;
        return 1;
    }
    case 7:                                               // SET dest, data
        if (a == 0) p->si = idx & 1;
        else if (a == 1) p->x = idx;
        else { printf("unsupported SET dest %d\n", a); exit(2); }
        p->pc = next;
        return 1;
    default:
        printf("unsupported opcode %d at %d\n", op, p->pc);
        exit(2);
    }
}

static void pio_run(Pio *p) { for (int n = 0; n < 100 && pio_step(p); n++) {} }

// GBA master: one 32-bit transfer. force = clock even if SI is high (the ROM's NODEV probe).
static int gba_xfer(Pio *p, uint32_t out, uint32_t *in, int force)
{
    pio_run(p);
    if (!force && p->si != 0) return 0;                   // slave not ready: no transfer
    uint32_t r = 0;
    for (int b = 31; b >= 0; b--) {
        p->sc = 0; p->so = (int)((out >> b) & 1); pio_run(p);
        p->sc = 1; r = (r << 1) | (uint32_t)p->si; pio_run(p);
    }
    p->so = 1;
    pio_run(p);
    *in = r;
    return 1;
}

static int load_hex(Pio *p, const char *path)
{
    FILE *f = fopen(path, "r");
    if (!f) { perror(path); return 0; }
    char line[64];
    p->len = 0;
    while (fgets(line, sizeof line, f) && p->len < 32)
        if (line[0] != '\n' && line[0] != '#') p->prog[p->len++] = (uint16_t)strtoul(line, NULL, 16);
    fclose(f);
    return p->len > 0;
}

// ------------------------------------------------------------------ tests
static void test_core(void)
{
    static LinkCore c;
    lc_reset(&c);
    CHECK(lc_next_for_gba(&c) == LC_WORD_NULL, "empty queue gives NULL");
    // 200 words in 1..63-byte USB packets: the first 128 fit, the rest overflow
    uint8_t b[800];
    for (int i = 0; i < 200; i++) { uint32_t w = 0xA0000000u + (uint32_t)i; memcpy(b + 4 * i, &w, 4); }
    for (size_t o = 0; o < sizeof b;) { size_t n = 1 + rnd() % 63; if (n > sizeof b - o) n = sizeof b - o; lc_usb_rx(&c, b + o, n); o += n; }
    CHECK(lc_queued(&c) == LC_DEPTH, "queued %u", lc_queued(&c));
    CHECK(c.host_overflow == 200 - LC_DEPTH, "overflow %u", c.host_overflow);
    for (uint32_t i = 0; i < LC_DEPTH; i++) { uint32_t w = lc_next_for_gba(&c); CHECK(w == 0xA0000000u + i, "word %u = %08x", i, w); }
    CHECK(lc_next_for_gba(&c) == LC_WORD_NULL, "drained queue gives NULL");
    // GBA words -> little-endian bytes
    lc_from_gba(&c, 0x11223344u); lc_from_gba(&c, 0xDEADBEEFu);
    uint8_t o[8];
    CHECK(lc_out_take(&c, o, 8) == 8, "two words out");
    CHECK(o[0] == 0x44 && o[3] == 0x11 && o[4] == 0xEF && o[7] == 0xDE, "little endian");
    CHECK(lc_out_pending(&c) == 0, "out drained");
    for (uint32_t i = 0; i < LC_OUT_CAP + 5; i++) lc_from_gba(&c, i);
    CHECK(c.out_overflow == 5, "out overflow %u", c.out_overflow);
    lc_reset(&c);
    CHECK(lc_queued(&c) == 0 && lc_out_pending(&c) == 0 && c.resets == 2, "reset");
}

static void test_pio_basic(const Pio *prog)
{
    Pio p = *prog;
    pio_reset(&p); p.so = 1; p.sc = 1;
    uint32_t in;
    // nothing loaded (no host): SI stays high, a forced probe reads NODEV, nothing pushed
    CHECK(gba_xfer(&p, 0x12345678u, &in, 0) == 0, "no transfer while SI high");
    CHECK(gba_xfer(&p, 0x12345678u, &in, 1) == 1 && in == 0xFFFFFFFFu, "probe reads %08x", in);
    CHECK(p.nrx == 0, "no word pushed without a loaded word");
    // two words each way, in order, with SI high again after each
    p.tx[p.ntx++] = 0xCAFEF00Du;
    CHECK(gba_xfer(&p, 0x80000001u, &in, 0) == 1 && in == 0xCAFEF00Du, "GBA got %08x", in);
    CHECK(p.nrx == 1 && p.rx[0] == 0x80000001u, "host got %08x", p.rx[0]);
    CHECK(p.si == 1, "SI busy after the word");
    p.nrx = 0;
    p.tx[p.ntx++] = 0x00000001u;
    CHECK(gba_xfer(&p, 0xFFFFFFFEu, &in, 0) == 1 && in == 0x00000001u, "GBA got %08x", in);
    CHECK(p.nrx == 1 && p.rx[0] == 0xFFFFFFFEu, "host got %08x", p.rx[0]);
}

static void test_pio_abort(const Pio *prog, int idle_pc)
{
    Pio p = *prog;
    pio_reset(&p); p.so = 1; p.sc = 1;
    p.tx[p.ntx++] = 0x13579BDFu;
    pio_run(&p);
    CHECK(p.pc == idle_pc, "word loaded: waiting at the idle address (%d, want %d)", p.pc, idle_pc);
    // the GBA clocks 10 bits and stops (cable pulled): stuck somewhere else
    for (int b = 0; b < 10; b++) { p.sc = 0; pio_run(&p); p.sc = 1; pio_run(&p); }
    CHECK(p.pc != idle_pc && p.pc != 0, "mid-word stall is visible (pc %d)", p.pc);
    // the firmware watchdog restarts the state machine; the next word is whole again
    pio_reset(&p); p.so = 1; p.sc = 1;
    p.tx[p.ntx++] = 0x2468ACE0u;
    uint32_t in;
    CHECK(gba_xfer(&p, 0x0F0F0F0Fu, &in, 0) == 1 && in == 0x2468ACE0u, "after restart GBA got %08x", in);
    CHECK(p.nrx == 1 && p.rx[0] == 0x0F0F0F0Fu, "after restart host got %08x", p.rx[0]);
}

// The firmware loop (main.c) against the GBA model: host words in odd USB packets, NULL fill,
// every GBA word back to the host in order.
static void test_end_to_end(const Pio *prog)
{
    static LinkCore c;
    Pio p = *prog;
    pio_reset(&p); p.so = 1; p.sc = 1;
    lc_reset(&c);
    enum { HOST = 300, GBA = 700 };
    uint8_t usb[HOST * 4];
    for (int i = 0; i < HOST; i++) { uint32_t w = 0x40000000u | (uint32_t)i; memcpy(usb + 4 * i, &w, 4); }
    size_t usb_off = 0;
    uint32_t host_got[GBA], gba_sent[GBA], gba_got[GBA];
    int nh = 0, ng = 0, sent_host = 0;
    for (int k = 0; k < GBA; k++) {
        // host respects the 128-word credit: words in flight = sent - GBA words seen
        while (usb_off < sizeof usb && (int)(usb_off / 4) - nh < (int)LC_DEPTH) {
            size_t n = 1 + rnd() % 63; if (n > sizeof usb - usb_off) n = sizeof usb - usb_off;
            if ((int)((usb_off + n) / 4) - nh > (int)LC_DEPTH) n = 4;
            lc_usb_rx(&c, usb + usb_off, n); usb_off += n;
        }
        if (p.ntx == 0) p.tx[p.ntx++] = lc_next_for_gba(&c);      // keep one word ready
        gba_sent[k] = rnd();
        if (!gba_xfer(&p, gba_sent[k], &gba_got[k], 0)) { CHECK(0, "SI not ready at word %d", k); return; }
        while (p.nrx) lc_from_gba(&c, fifo_pop(p.rx, &p.nrx));
        uint8_t o[64];
        size_t n = lc_out_take(&c, o, 16);
        for (size_t j = 0; j < n; j += 4) { uint32_t w; memcpy(&w, o + j, 4); host_got[nh++] = w; }
    }
    // the word preloaded before the first transfer was the first host word or NULL; host
    // words arrive in order, NULL only when the queue was empty
    int next = 0;
    for (int k = 0; k < GBA; k++) {
        if (gba_got[k] == LC_WORD_NULL) continue;
        CHECK(gba_got[k] == (0x40000000u | (uint32_t)next), "GBA word %d = %08x, want host %d", k, gba_got[k], next);
        next++;
    }
    sent_host = next;
    CHECK(sent_host == HOST, "all %d host words reached the GBA (%d)", HOST, sent_host);
    CHECK(nh == GBA, "host saw %d of %d GBA words", nh, GBA);
    for (int k = 0; k < nh && k < GBA; k++) CHECK(host_got[k] == gba_sent[k], "GBA word %d to host %08x != %08x", k, host_got[k], gba_sent[k]);
    CHECK(c.host_overflow == 0 && c.out_overflow == 0, "no overflow (%u, %u)", c.host_overflow, c.out_overflow);
}

int main(int argc, char **argv)
{
    test_core();
    if (argc < 2) { printf("usage: %s gba_spi.hex\n", argv[0]); return 2; }
    Pio prog;
    memset(&prog, 0, sizeof prog);
    if (!load_hex(&prog, argv[1])) return 2;
    // the idle address: the unrolled first "wait 0 pin 1" (WAIT, polarity 0, source pin, index 1)
    int idle = -1;
    for (int i = 0; i < prog.len; i++) if (prog.prog[i] == 0x2021) { idle = i; break; }
    CHECK(idle == 3, "idle wait at %d (main.c uses gba_spi_offset_idle)", idle);
    test_pio_basic(&prog);
    test_pio_abort(&prog, idle);
    test_end_to_end(&prog);
    printf("%s: %d instructions, %s\n", argv[1], prog.len, g_fail ? "FAILED" : "all tests passed");
    return g_fail ? 1 : 0;
}
