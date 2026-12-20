// LLM Boy Advance - PSG sound effects (spec §4 "사운드"): PSG channels 1/2/4 only, no
// DirectSound, the same sound never twice within 8 frames. Levels: Settings > Sound
// (g_set.sound, CAPS byte 39) 0 Off, 1 Quiet (approval, error, link restore), 2 All.
// Timers: TM0/TM1 stay reserved for sound (DirectSound sample timers in the spec); the PSG
// sequencer needs no timer and runs on the frame tick (sound_tick, main loop).
#ifndef LBA_CORE_SOUND_H
#define LBA_CORE_SOUND_H
#include <tonc_types.h>

typedef enum SndId {
    SND_KEY = 1,        // All:   ch4 noise 2f, vol 3 (fresh press only, not auto-repeat)
    SND_SEND,           // All:   ch1 E6→B6 3f+3f
    SND_REPLY,          // All:   ch2 G6 4f
    SND_TOOL,           // All:   ch4 tick 1f
    SND_APPROVAL,       // Quiet: ch2 A5 6f, rest 4f, A5 6f (again after 10 s if unanswered)
    SND_ALLOW,          // All:   ch1 C6→G6
    SND_DENY,           // All:   ch1 G5→C5
    SND_EXIT_OK,        // All:   ch1 C6-E6-G6 2f each
    SND_EXIT_FAIL,      // All:   ch1 A3 8f
    SND_ERROR,          // Quiet: ch4 noise 5f + ch2 A2 square; at most once per 2 s
    SND_LINK,           // Quiet: two-note chime
    SND_JINGLE,         // All:   three-note jingle (turn longer than 10 s)
    SND_COUNT
} SndId;

#define SND_NO_REPEAT_F   8
#define SND_ERROR_GAP_F   120
#define SND_APPR_REPEAT_F 600

void sound_set_level(u8 level);     // 0 off (PSG master off), 1 quiet, 2 all
bool sound_play(u8 id);             // false = filtered (level, 8f rule, error gap)
void sound_tick(void);              // once per frame
void sound_approval_repeat(bool arm);   // arm after the chime; disarm when the sheet closes

// Test/host view
typedef struct SndStats { u16 last_id; u16 played; u16 suppressed; u16 triggers; } SndStats;
const SndStats *sound_stats(void);
#endif
