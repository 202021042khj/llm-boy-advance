/* llm-sio: NORMAL_32 serial driver for the mGBA WASM core (LLM Boy Advance).
 *
 * This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at http://mozilla.org/MPL/2.0/.
 *
 * Built into mgba.js from outside the submodule (emu/llm-sio/inject.cmake).
 * Installation hooks use linker wrapping (-Wl,--wrap=...) so that
 * third_party/mgba stays unmodified. See docs/m2/llm-sio.md.
 *
 * Threading: every GBASIODriver callback and timing event runs on the
 * emulator pthread. The EMSCRIPTEN_KEEPALIVE exports run on whichever thread
 * calls them (the browser main thread) and only touch shared atomics.
 * Nothing here calls into JS.
 */
#include "llm-sio.h"

#include <mgba/core/timing.h>
#include <mgba/internal/gba/gba.h>
#include <mgba/internal/gba/io.h>
#include <mgba/internal/gba/serialize.h>
#include <mgba/internal/gba/sio.h>
#include <mgba/internal/gba/video.h>

#include <emscripten.h>

#define LD(p) __atomic_load_n((p), __ATOMIC_ACQUIRE)
#define ST(p, v) __atomic_store_n((p), (v), __ATOMIC_RELEASE)
#define STAT_INC(f) __atomic_store_n(&gShared.stats.f, gShared.stats.f + 1, __ATOMIC_RELAXED)

#define SI_POLL_CYCLES 2048       /* SI refresh period while idle (~122us) */
#define RP2040_RELOAD_CYCLES 34   /* 2us at 16.78MHz */
#define SLOW_SLAVE_MAX_CYCLES 3355 /* 200us */

struct LlmTxStorage {
	struct LlmRing r;
	uint32_t data[LLM_SIO_TX_CAP];
};
struct LlmRxStorage {
	struct LlmRing r;
	uint32_t data[LLM_SIO_RX_CAP];
};

_Static_assert(sizeof(struct LlmRing) == 16, "ring header");
_Static_assert(__builtin_offsetof(struct LlmTxStorage, data) == 16, "tx data at +16");
_Static_assert(__builtin_offsetof(struct LlmRxStorage, data) == 16, "rx data at +16");

static struct LlmTxStorage gTx __attribute__((aligned(16))) = { .r = { .cap = LLM_SIO_TX_CAP } };
static struct LlmRxStorage gRx __attribute__((aligned(16))) = { .r = { .cap = LLM_SIO_RX_CAP } };
static struct LlmSioShared gShared __attribute__((aligned(16)));

struct LlmSioDriver {
	struct GBASIODriver d;
	struct GBASIO* bound;      /* SIO we are installed on, NULL if none */
	struct mTimingEvent siEvent;
	uint32_t txLatch;
	uint32_t pendingRx;
	uint32_t lastRx;
	uint64_t startCycle;
	uint64_t clock;       /* our own 64-bit emulated-cycle clock (see _now) */
	uint32_t clockLast;   /* mTimingCurrentTime at the last _now() */
	uint64_t loadDetachUntil;
	uint64_t unplugUntil;
	uint32_t seenProfileGen;
	uint32_t profile;
	uint32_t rng;
	bool busy;          /* NORMAL_32 transfer in flight */
	bool justStarted;   /* start() ran, writeSIOCNT not yet seen */
	bool xferDetached;  /* the in-flight transfer started detached */
	bool reloadPending; /* rp2040/slow-slave: SI held high after a word */
};

static struct LlmSioDriver gDrv;

/* ---------- helpers ---------- */

static struct mTiming* _timing(void) {
	return &gDrv.bound->p->timing;
}

/* mTimingGlobalTime() only advances in ENABLE_DEBUGGERS builds (gba.c), which the
 * WASM build is not. Keep our own 64-bit clock from the u32 masterCycles-based
 * mTimingCurrentTime(). The SI event runs every 2048 cycles, so the u32 delta
 * never wraps between calls. _clockResync() after anything that rewinds timing
 * (reset/mTimingClear, load-state). */
static uint64_t _now(void) {
	uint32_t cur = (uint32_t) mTimingCurrentTime(_timing());
	gDrv.clock += (uint32_t) (cur - gDrv.clockLast);
	gDrv.clockLast = cur;
	return gDrv.clock;
}

static void _clockResync(void) {
	gDrv.clockLast = (uint32_t) mTimingCurrentTime(_timing());
}

static uint32_t _rand(void) {
	uint32_t x = gDrv.rng;
	x ^= x << 13;
	x ^= x >> 17;
	x ^= x << 5;
	gDrv.rng = x;
	return x;
}

static void _syncProfile(void) {
	uint32_t gen = LD(&gShared.profileGen);
	if (gen == gDrv.seenProfileGen) {
		return;
	}
	gDrv.seenProfileGen = gen;
	uint32_t id = LD(&gShared.profileId);
	uint32_t arg = LD(&gShared.profileArg);
	gDrv.profile = id < LLM_SIO_PROFILE_COUNT ? id : LLM_SIO_PROFILE_OFF;
	gDrv.rng = arg ? arg : 0x9E3779B9u;
	gDrv.unplugUntil = 0;
	if (gDrv.profile == LLM_SIO_PROFILE_UNPLUG) {
		gDrv.unplugUntil = _now() + (uint64_t) arg * LLM_SIO_FRAME_CYCLES;
	}
}

static bool _detached(void) {
	_syncProfile();
	uint64_t now = _now();
	bool detached = !LD(&gShared.hostAttached) || now < gDrv.loadDetachUntil || now < gDrv.unplugUntil;
	__atomic_store_n(&gShared.detachedNow, detached, __ATOMIC_RELAXED);
	return detached;
}

static bool _siHigh(void) {
	return _detached() || gDrv.reloadPending;
}

static uint16_t _applySi(uint16_t siocnt) {
	bool hi = _siHigh();
	__atomic_store_n(&gShared.siHigh, hi, __ATOMIC_RELAXED);
	return hi ? GBASIONormalFillSi(siocnt) : GBASIONormalClearSi(siocnt);
}

static void _scheduleSi(int32_t cycles) {
	mTimingDeschedule(_timing(), &gDrv.siEvent);
	mTimingSchedule(_timing(), &gDrv.siEvent, cycles);
}

/* Time-driven SI: lets SI change while the ROM only polls SIOCNT. */
static void _siEventCb(struct mTiming* timing, void* user, uint32_t cyclesLate) {
	UNUSED(timing);
	UNUSED(user);
	UNUSED(cyclesLate);
	if (!gDrv.bound) {
		return;
	}
	gDrv.reloadPending = false;
	/* Emulated-frame clock for the host's fps meter (no main-thread callback needed). */
	__atomic_store_n(&gShared.emuFrames, (uint32_t) (_now() / LLM_SIO_FRAME_CYCLES), __ATOMIC_RELAXED);
	struct GBASIO* sio = gDrv.bound;
	if (sio->mode == GBA_SIO_NORMAL_32 || sio->mode == GBA_SIO_NORMAL_8) {
		sio->siocnt = _applySi(sio->siocnt);
	}
	_scheduleSi(SI_POLL_CYCLES);
}

static bool _rxPop(uint32_t* out) {
	uint32_t tail = gRx.r.tail;
	if (LD(&gRx.r.head) == tail) {
		return false;
	}
	*out = gRx.data[tail & (LLM_SIO_RX_CAP - 1)];
	ST(&gRx.r.tail, tail + 1);
	return true;
}

static void _txPush(uint32_t word) {
	uint32_t head = gTx.r.head;
	if (head - LD(&gTx.r.tail) >= LLM_SIO_TX_CAP) {
		__atomic_store_n(&gTx.r.overrun, gTx.r.overrun + 1, __ATOMIC_RELAXED);
		STAT_INC(txOverrun);
		return;
	}
	gTx.data[head & (LLM_SIO_TX_CAP - 1)] = word;
	ST(&gTx.r.head, head + 1);
}

static void _resetState(void) {
	gDrv.txLatch = 0;
	gDrv.pendingRx = 0;
	gDrv.lastRx = 0;
	gDrv.busy = false;
	gDrv.justStarted = false;
	gDrv.xferDetached = false;
	gDrv.reloadPending = false;
}

/* ---------- GBASIODriver ---------- */

static bool _init(struct GBASIODriver* driver) {
	gDrv.bound = driver->p;
	_clockResync();
	_resetState();
	__atomic_store_n(&gShared.installed, 1, __ATOMIC_RELAXED);
	_scheduleSi(SI_POLL_CYCLES);
	return true;
}

static void _deinit(struct GBASIODriver* driver) {
	UNUSED(driver);
	/* The SI event may still sit in the old core's timing list; its callback
	 * is a no-op once unbound. */
	gDrv.bound = NULL;
	__atomic_store_n(&gShared.installed, 0, __ATOMIC_RELAXED);
}

static void _reset(struct GBASIODriver* driver) {
	gDrv.bound = driver->p;
	_clockResync();
	_resetState();
	_scheduleSi(SI_POLL_CYCLES);
}

static bool _handlesMode(struct GBASIODriver* driver, enum GBASIOMode mode) {
	UNUSED(driver);
	return mode == GBA_SIO_NORMAL_32 || mode == GBA_SIO_NORMAL_8;
}

static int _connectedDevices(struct GBASIODriver* driver) {
	UNUSED(driver);
	return _detached() ? 0 : 1;
}

/* Called by _startTransfer BEFORE sio->siocnt holds the new value. mGBA then
 * schedules completeEvent from the *old* SIOCNT clock bits; writeSIOCNT below
 * corrects the schedule with the new value. */
static bool _start(struct GBASIODriver* driver) {
	if (driver->p->mode == GBA_SIO_NORMAL_32) {
		gDrv.justStarted = true;
	}
	return true;
}

static uint16_t _writeSIOCNT(struct GBASIODriver* driver, uint16_t value) {
	struct GBASIO* sio = driver->p;
	if (sio->mode == GBA_SIO_NORMAL_32) {
		if (gDrv.justStarted) {
			gDrv.justStarted = false;
			if (!GBASIONormalIsSc(value)) {
				/* External clock: no master drives SC, transfer never completes. */
				mTimingDeschedule(_timing(), &sio->completeEvent);
				gDrv.busy = false;
				STAT_INC(extClockStall);
			} else {
				int32_t cycles = GBASIOTransferCycles(sio->mode, value, _connectedDevices(driver));
				mTimingDeschedule(_timing(), &sio->completeEvent);
				mTimingSchedule(_timing(), &sio->completeEvent, cycles);
				gDrv.busy = true;
				gDrv.startCycle = _now();
				gDrv.txLatch = sio->p->memory.io[GBA_REG(SIODATA32_LO)] |
				    ((uint32_t) sio->p->memory.io[GBA_REG(SIODATA32_HI)] << 16);
				/* Latch the RX word now (slave loads its shift register before the
				 * clock). Words arriving later are only visible to the next start. */
				gDrv.xferDetached = _detached();
				if (gDrv.xferDetached) {
					gDrv.pendingRx = 0xFFFFFFFFu;
				} else if (gDrv.profile == LLM_SIO_PROFILE_STALE && _rand() % 500 == 0) {
					gDrv.pendingRx = gDrv.lastRx;
					STAT_INC(staleRepeats);
				} else {
					uint32_t w;
					if (_rxPop(&w)) {
						if (gDrv.profile == LLM_SIO_PROFILE_NOISY && _rand() % 10000 == 0) {
							w ^= 1u << (_rand() & 31);
							STAT_INC(noisyFlips);
						}
						gDrv.pendingRx = w;
					} else {
						gDrv.pendingRx = 0;
						STAT_INC(rxUnderrun);
					}
					gDrv.lastRx = gDrv.pendingRx;
				}
			}
		} else if (gDrv.busy && !GBASIONormalIsStart(value)) {
			/* Start cleared mid-transfer (watchdog reinit): cancel. */
			mTimingDeschedule(_timing(), &sio->completeEvent);
			gDrv.busy = false;
			STAT_INC(aborted);
		}
	}
	return _applySi(value);
}

static uint32_t _finishNormal32(struct GBASIODriver* driver) {
	struct GBASIO* sio = driver->p;
	if (!gDrv.busy) {
		/* e.g. a transfer restored from a save state: we hold no latch. */
		return 0xFFFFFFFFu;
	}
	gDrv.busy = false;
	__atomic_store_n(&gShared.stats.lastLatency, (uint32_t) (_now() - gDrv.startCycle), __ATOMIC_RELAXED);
	if (gDrv.xferDetached || _detached()) {
		STAT_INC(detachedXfers);
		return 0xFFFFFFFFu;
	}
	_txPush(gDrv.txLatch);
	STAT_INC(words);
	int32_t reload = 0;
	if (gDrv.profile == LLM_SIO_PROFILE_RP2040) {
		reload = RP2040_RELOAD_CYCLES;
	} else if (gDrv.profile == LLM_SIO_PROFILE_SLOW_SLAVE) {
		reload = (int32_t) (_rand() % (SLOW_SLAVE_MAX_CYCLES + 1));
	}
	if (reload > 0) {
		/* GBASIONormal32FinishTransfer only clears Start, so SI set here sticks
		 * until the SI event fires. */
		gDrv.reloadPending = true;
		sio->siocnt = GBASIONormalFillSi(sio->siocnt);
		__atomic_store_n(&gShared.siHigh, 1, __ATOMIC_RELAXED);
		_scheduleSi(reload);
	}
	return gDrv.pendingRx;
}

static uint8_t _finishNormal8(struct GBASIODriver* driver) {
	UNUSED(driver);
	return 0xFF;
}

static struct LlmSioDriver gDrv = {
	.d = {
		.init = _init,
		.deinit = _deinit,
		.reset = _reset,
		.handlesMode = _handlesMode,
		.connectedDevices = _connectedDevices,
		.writeSIOCNT = _writeSIOCNT,
		.start = _start,
		.finishNormal8 = _finishNormal8,
		.finishNormal32 = _finishNormal32,
	},
	.siEvent = {
		.context = NULL,
		.callback = _siEventCb,
		.name = "LLM SIO SI",
		.priority = 0x81,
	},
};

/* ---------- installation hooks (linker --wrap) ---------- */

void __real_GBASIOReset(struct GBASIO* sio);
void __wrap_GBASIOReset(struct GBASIO* sio);
void __real_GBAIODeserialize(struct GBA* gba, const struct GBASerializedState* state);
void __wrap_GBAIODeserialize(struct GBA* gba, const struct GBASerializedState* state);

/* GBAReset -> GBASIOReset runs on the emu thread after mTimingClear. Install
 * on the first free SIO (never displaces lockstep or other drivers). */
void __wrap_GBASIOReset(struct GBASIO* sio) {
	__real_GBASIOReset(sio);
	if (!sio->driver && !gDrv.bound) {
		GBASIOSetDriver(sio, &gDrv.d);
	}
}

/* Load-state: detach for 30 frames so the ROM resyncs (spec M2). Timing was
 * cleared and globalCycles restored before GBAIODeserialize. */
void __wrap_GBAIODeserialize(struct GBA* gba, const struct GBASerializedState* state) {
	__real_GBAIODeserialize(gba, state);
	if (gba->sio.driver != &gDrv.d || !gDrv.bound) {
		return;
	}
	_clockResync();
	_resetState();
	gDrv.loadDetachUntil = _now() + (uint64_t) LLM_SIO_LOADSTATE_DETACH_FRAMES * LLM_SIO_FRAME_CYCLES;
	gDrv.unplugUntil = 0;
	STAT_INC(loadDetaches);
	gba->sio.siocnt = _applySi(gba->sio.siocnt);
	_scheduleSi(SI_POLL_CYCLES);
}

/* ---------- exports (main thread) ---------- */

static void _initShared(void) {
	if (gShared.magic == LLM_SIO_MAGIC) {
		return;
	}
	gShared.version = LLM_SIO_VERSION;
	gShared.txRing = (uint32_t) (uintptr_t) &gTx.r;
	gShared.rxRing = (uint32_t) (uintptr_t) &gRx.r;
	ST(&gShared.magic, LLM_SIO_MAGIC);
}

/* Marks the host present and returns the shared header pointer. Rings are
 * never reset here (the emu thread may be using them); JS starts reading at
 * the current tail/head. */
EMSCRIPTEN_KEEPALIVE uint32_t llmSioAttach(void) {
	_initShared();
	ST(&gShared.hostAttached, 1);
	return (uint32_t) (uintptr_t) &gShared;
}

EMSCRIPTEN_KEEPALIVE void llmSioDetach(void) {
	ST(&gShared.hostAttached, 0);
}

EMSCRIPTEN_KEEPALIVE void llmSioSetAttached(int attached) {
	_initShared();
	ST(&gShared.hostAttached, attached ? 1 : 0);
}

EMSCRIPTEN_KEEPALIVE uint32_t llmSioTxRingPtr(void) {
	return (uint32_t) (uintptr_t) &gTx.r;
}

EMSCRIPTEN_KEEPALIVE uint32_t llmSioRxRingPtr(void) {
	return (uint32_t) (uintptr_t) &gRx.r;
}

EMSCRIPTEN_KEEPALIVE uint32_t llmSioStatsPtr(void) {
	return (uint32_t) (uintptr_t) &gShared.stats;
}

/* Test hook (M2-6): byte pointer of the bound core's EWRAM (GBA 0x02000000),
 * or 0 if no core is bound. Read-only use from JS (sio-test result struct). */
EMSCRIPTEN_KEEPALIVE uint32_t llmSioEwramPtr(void) {
	struct GBASIO* sio = gDrv.bound;
	return sio ? (uint32_t) (uintptr_t) sio->p->memory.wram : 0;
}

EMSCRIPTEN_KEEPALIVE void llmSioSetProfile(int id, int arg) {
	ST(&gShared.profileId, (uint32_t) id);
	ST(&gShared.profileArg, (uint32_t) arg);
	__atomic_fetch_add(&gShared.profileGen, 1, __ATOMIC_ACQ_REL);
}
