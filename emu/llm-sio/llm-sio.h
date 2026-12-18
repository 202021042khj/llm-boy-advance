/* llm-sio: NORMAL_32 serial driver for the mGBA WASM core (LLM Boy Advance).
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/.
 *
 * Shared-memory layout used by the JS pump. All fields are little-endian
 * uint32 in the (shared) WASM heap. See docs/m2/llm-sio.md.
 */
#ifndef LLM_SIO_H
#define LLM_SIO_H

#include <stdint.h>

#define LLM_SIO_MAGIC 0x4F49534Cu /* "LSIO" */
#define LLM_SIO_VERSION 1u

#define LLM_SIO_TX_CAP 65536u /* GBA -> host words (power of two) */
#define LLM_SIO_RX_CAP 4096u  /* host -> GBA words (power of two); JS keeps depth <= 128 */

/* 30 frames of 280896 cycles: detach window after a load-state (spec M2). */
#define LLM_SIO_FRAME_CYCLES 280896u
#define LLM_SIO_LOADSTATE_DETACH_FRAMES 30u

enum LlmSioProfile {
	LLM_SIO_PROFILE_OFF = 0,
	LLM_SIO_PROFILE_RP2040 = 1,     /* SI high 2us after each word */
	LLM_SIO_PROFILE_SLOW_SLAVE = 2, /* SI high 0..200us (seeded) after each word */
	LLM_SIO_PROFILE_NOISY = 3,      /* flip one RX bit with p = 1e-4 (seeded) */
	LLM_SIO_PROFILE_STALE = 4,      /* p = 1/500 resend previous RX word (seeded) */
	LLM_SIO_PROFILE_UNPLUG = 5,     /* arg frames of 0xFFFFFFFF + SI high */
	LLM_SIO_PROFILE_HOST_STALL = 6, /* JS-only (pump pause); no effect in C */
	LLM_SIO_PROFILE_COUNT
};

/* SPSC ring. head = next write index (producer only), tail = next read
 * index (consumer only). Both free-running u32; slot = index & (cap - 1).
 * count = head - tail. Producer: write data, then store head (release).
 * Consumer: load head (acquire), read data, then store tail (release). */
struct LlmRing {
	uint32_t head;    /* +0 */
	uint32_t tail;    /* +4 */
	uint32_t cap;     /* +8, constant */
	uint32_t overrun; /* +12, words dropped by the producer because the ring was full */
	/* uint32_t data[cap] follows at +16 */
};

struct LlmSioStats {
	uint32_t words;         /* completed NORMAL_32 transfers delivered while attached */
	uint32_t txOverrun;     /* TX words dropped (ring full) */
	uint32_t rxUnderrun;    /* transfers that found the RX ring empty (sent idle 0) */
	uint32_t lastLatency;   /* cycles from start to finishNormal32 of the last word */
	uint32_t aborted;       /* transfers cancelled by writing Start=0 mid-transfer */
	uint32_t extClockStall; /* external-clock starts (never complete, by design) */
	uint32_t detachedXfers; /* transfers completed while detached (got 0xFFFFFFFF) */
	uint32_t noisyFlips;
	uint32_t staleRepeats;
	uint32_t loadDetaches;  /* load-state detach windows started */
};

/* Header returned by llmSioAttach(). Word offsets in brackets. */
struct LlmSioShared {
	uint32_t magic;        /* [0] LLM_SIO_MAGIC */
	uint32_t version;      /* [1] */
	uint32_t txRing;       /* [2] byte pointer to struct LlmRing (GBA -> host) */
	uint32_t rxRing;       /* [3] byte pointer to struct LlmRing (host -> GBA) */
	/* host -> emu control (written by JS/main thread, read by emu thread) */
	uint32_t hostAttached; /* [4] 1 = host present */
	uint32_t profileId;    /* [5] enum LlmSioProfile */
	uint32_t profileArg;   /* [6] seed, or frames for unplug */
	uint32_t profileGen;   /* [7] bump after writing [5],[6] */
	/* emu -> host status (written by emu thread) */
	uint32_t installed;    /* [8] driver is bound to a GBA SIO */
	uint32_t detachedNow;  /* [9] effective detached state at last evaluation */
	uint32_t siHigh;       /* [10] SI level last published to SIOCNT bit2 */
	uint32_t emuFrames;    /* [11] emulated time / 280896 (updated every SI event, 2048 cycles) */
	uint32_t reserved[4];  /* [12..15] */
	struct LlmSioStats stats; /* [16..25] */
};

#endif
