// LLM Boy Advance link adapter: the hardware-independent part of the firmware.
// Mirrors the bridge's adapter model (bridge/src/transport/serial_port.rs, MockRp2040):
//   USB OUT bytes -> little-endian u32 words -> host queue (ADAPTER_DEPTH = 128)
//   every word the GBA clocks takes one queued host word, or NULL when the queue is empty
//   every GBA word goes up to the host as-is (the host counts them to return credit)
// Built for the RP2040 and for the host unit tests (test/test_core.c).
#ifndef LBA_LINK_CORE_H
#define LBA_LINK_CORE_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#define LC_DEPTH     128u     // must match ADAPTER_DEPTH in the bridge
#define LC_OUT_CAP   2048u    // GBA words waiting for USB IN (8 KB)
#define LC_WORD_NULL 0x00000000u

typedef struct {
    uint32_t q[LC_DEPTH];        // host -> GBA
    uint32_t q_head, q_tail;
    uint8_t  part[4];            // bytes of a host word cut across USB packets
    uint32_t npart;
    uint32_t out[LC_OUT_CAP];    // GBA -> host
    uint32_t out_head, out_tail;
    // counters (reported over nothing yet; kept for debugging with a probe)
    uint32_t host_words, host_overflow, nulls_sent, gba_words, out_overflow, resets;
} LinkCore;

void     lc_reset(LinkCore *c);
// Host bytes from USB OUT, any length.
void     lc_usb_rx(LinkCore *c, const uint8_t *b, size_t n);
// The next word to load for the GBA: a host word, or NULL when the queue is empty.
uint32_t lc_next_for_gba(LinkCore *c);
// A word the GBA sent. Returns false (and counts it) when the USB IN queue is full.
bool     lc_from_gba(LinkCore *c, uint32_t w);
// Words waiting for USB IN, and taking them as little-endian bytes (max_words at most).
uint32_t lc_out_pending(const LinkCore *c);
size_t   lc_out_take(LinkCore *c, uint8_t *dst, uint32_t max_words);
uint32_t lc_queued(const LinkCore *c);

#endif
