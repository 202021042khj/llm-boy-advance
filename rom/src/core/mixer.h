// LLM Boy Advance - DirectSound sample mixer (internal to core/sound.c, see core/sound.h).
#ifndef LBA_CORE_MIXER_H
#define LBA_CORE_MIXER_H
#include <tonc_types.h>
#include "music_data.h"

#ifdef LBA_HOST_TEXT
#define SND_IWRAM_FN
#else
#define SND_IWRAM_FN __attribute__((long_call))
#endif

// One playing sample. pos/inc/end/loop_len: 20.12 fixed point sample positions.
// data == 0: voice silent. loop_len == 0: one-shot (the mixer clears data at the end).
typedef struct SndMixV { const s8 *data; u32 pos, inc, end, loop_len; s32 vol; } SndMixV;   // vol 0-255

extern SndMixV g_mixv[MUS_SV];
extern s8 g_ds_buf[2 * MUS_MIX_N];      // the two halves DMA1 plays (FIFO A)
extern volatile u8 g_ds_half;           // half playing now (set by sound_ds_vblank)
extern u8 g_ds_on;                      // TM0 + DMA1 running

// Mixes every active voice into out[0..MUS_MIX_N) (8-bit signed, clipped). Returns the number
// of voices that sounded.
SND_IWRAM_FN u32 sound_mix(s8 *out);
// VBlank ISR hook: every second VBlank, restart DMA1 at the first half.
SND_IWRAM_FN void sound_ds_vblank(void);
#endif
