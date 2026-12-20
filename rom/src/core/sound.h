// LLM Boy Advance - PSG sound (spec §4 "사운드"): effects on PSG channels 1/2/4 and a
// chiptune BGM sequencer on channels 1-4 (tables: tools/musgen from assets/music/*.mml).
// No DirectSound, no samples. The same effect never twice within 8 frames. Levels: Settings >
// Sound (g_set.sound, CAPS byte 39) 0 Off, 1 Quiet (approval, error, link restore), 2 All.
// BGM: Settings > Sound > Music (g_set.bgm, default off); plays only while Sound is not Off.
// Effects take priority: they steal the channels they use, the BGM is restored afterwards.
// Timers: TM0/TM1 stay reserved for sound (DirectSound sample timers in the spec); the PSG
// sequencer needs no timer and runs on the frame tick (sound_tick, main loop).
#ifndef LBA_CORE_SOUND_H
#define LBA_CORE_SOUND_H
#include <tonc_types.h>

typedef enum SndId {
    SND_KEY = 1,        // All:   ch4 noise 3f, vol 4 decaying (fresh press only, not auto-repeat)
    SND_SEND,           // All:   ch1 E6 (sweep up)→B6, ch2 soft B6 echo 3f later
    SND_REPLY,          // All:   ch2 D6→G6, ch1 D6 under it
    SND_TOOL,           // All:   ch4 tick 2f + ch2 C7 blip
    SND_APPROVAL,       // Quiet: ch2 A5 6f, rest 4f, A5 12f + ch1 E6 (again after 10 s if unanswered)
    SND_ALLOW,          // All:   ch1 C6→G6→C7 rising, ch2 E6
    SND_DENY,           // All:   ch1 G5→C5 (sweep down) + ch4 thud
    SND_EXIT_OK,        // All:   ch1 C6-E6-G6 2f each →C7, ch2 G6
    SND_EXIT_FAIL,      // All:   ch1 A3 12f sweeping down + ch2 detuned A3 (beating)
    SND_ERROR,          // Quiet: ch4 noise 8f + ch2 A2 + ch1 A#2 sweep down; at most once per 2 s
    SND_LINK,           // Quiet: two-note chime E6→A6 + ch1 E7 sparkle
    SND_JINGLE,         // All:   C6-E6-G6-C7 jingle in thirds (turn longer than 10 s)
    SND_COUNT
} SndId;

#define SND_NO_REPEAT_F   8
#define SND_ERROR_GAP_F   120
#define SND_APPR_REPEAT_F 600

void sound_set_level(u8 level);     // 0 off (PSG master off), 1 quiet, 2 all
bool sound_play(u8 id);             // false = filtered (level, 8f rule, error gap)
void sound_tick(void);              // once per frame
void sound_approval_repeat(bool arm);   // arm after the chime; disarm when the sheet closes
void sound_bgm(u8 song);            // BGM_* (rom/gen/music_data.h), 0 stops; same song = no-op
void sound_note_cycles(u32 cycles); // main loop: CPU cycles sound_tick took (TM2 delta)
void sound_reset_cycles(void);

// Test/host view. tick_*: sound_tick cost in CPU cycles (max, sum over tick_n frames).
typedef struct SndStats { u16 last_id; u16 played; u16 suppressed; u16 triggers; u16 bgm; u16 tick_max; u32 tick_sum, tick_n; } SndStats;
const SndStats *sound_stats(void);
#endif
