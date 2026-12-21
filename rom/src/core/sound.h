// LLM Boy Advance - sound (spec §4 "사운드").
// Effects: PSG channels 1/2/4, frame-stepped note lists. The same effect never twice within
// 8 frames. Levels: Settings > Sound (g_set.sound) 0 Off, 1 Quiet (approval, error, link
// restore), 2 Normal (default: + UI feedback and chat events), 3 All (+ streaming text tick).
// BGM: Settings > Sound > Music (g_set.bgm, default off); plays only while Sound is not Off.
//   PSG channel 4 plays the drums; the melody, harmony and bass are DirectSound sample voices
//   (MUS_SV voices of original synthesized instruments, rom/gen/music_data.c) mixed in software
//   at MUS_MIX_RATE into FIFO A: TM0 = sample clock, DMA1 = FIFO refill (special timing),
//   double buffer of MUS_MIX_N samples swapped in the VBlank ISR (sound_ds_vblank), mixing at
//   the end of the VBlank IRQ (sound_isr -> sound_tick -> sound_mix, ARM code in IWRAM), run
//   nested in System mode with the VBlank IRQ masked (core/irq_nest.s): the SIO and TM3 ISRs
//   are never blocked, and a main loop that overruns a frame no longer slows the music.
//   TM1 stays free/reserved.
// Effects take priority on the PSG: they steal the channels they use, the BGM drum is restored
// afterwards. Effects never touch the sample voices.
#ifndef LBA_CORE_SOUND_H
#define LBA_CORE_SOUND_H
#include <tonc_types.h>

typedef enum SndId {
    SND_KEY = 1,        // Normal: OSK key: ch4 tick 2f + ch2 G6 2f (fresh press only)
    SND_SEND,           // Normal: ch1 E6 (sweep up)→B6, ch2 soft B6 echo 3f later
    SND_REPLY,          // Normal: ch2 D6→G6, ch1 D6 under it
    SND_TOOL,           // Normal: ch4 tick 2f + ch2 C7 blip
    SND_APPROVAL,       // Quiet:  ch2 A5 6f, rest 4f, A5 12f + ch1 E6 (again after 10 s if unanswered)
    SND_ALLOW,          // Normal: ch1 C6→G6→C7 rising, ch2 E6
    SND_DENY,           // Normal: ch1 G5→C5 (sweep down) + ch4 thud
    SND_EXIT_OK,        // Normal: ch1 C6-E6-G6 2f each →C7, ch2 G6
    SND_EXIT_FAIL,      // Normal: ch1 A3 12f sweeping down + ch2 detuned A3 (beating)
    SND_ERROR,          // Quiet:  ch4 noise 8f + ch2 A2 + ch1 A#2 sweep down; at most once per 2 s
    SND_LINK,           // Quiet:  two-note chime E6→A6 + ch1 E7 sparkle
    SND_JINGLE,         // Normal: C6-E6-G6-C7 jingle in thirds (turn longer than 10 s)
    // UI feedback (M7+, RPG-style): every interaction makes a short sound at Normal
    SND_CURSOR,         // Normal: ch2 A6 12.5 % 2f (cursor / focus move)
    SND_SELECT,         // Normal: ch1 C6→G6 (confirm / open an item)
    SND_BACK,           // Normal: ch1 G6→C6, softer (back / cancel)
    SND_MENU_OPEN,      // Normal: ch1 E5 sweep up + ch2 B6 echo
    SND_MENU_CLOSE,     // Normal: ch1 B5 sweep down
    SND_PAGE,           // Normal: ch4 soft swish + ch2 D7 tick (page turn, scroll by page)
    SND_TAB,            // Normal: ch2 E6→A6 quick (tab / layer switch with L/R/SELECT)
    SND_TICK,           // All:    ch2 C7 1f very soft (streaming text; 8f rule = at most 7.5/s)
    SND_BUZZ,           // Normal: ch1 A#2 + ch2 B2 6f (invalid action: locked row, list end)
    SND_TRANSITION,     // Normal: ch1 C5 sweep up 12.5 % + ch4 air (screen change)
    SND_COUNT
} SndId;

enum { SND_LV_OFF = 0, SND_LV_QUIET = 1, SND_LV_NORMAL = 2, SND_LV_ALL = 3, SND_LV_COUNT = 4 };

#define SND_NO_REPEAT_F   8
#define SND_ERROR_GAP_F   120
#define SND_APPR_REPEAT_F 600

void sound_set_level(u8 level);     // SND_LV_*: 0 powers the APU down (PSG + DirectSound)
bool sound_play(u8 id);             // false = filtered (level, 8f rule, error gap)
void sound_tick(void);              // once per frame: effects, BGM, sample mixing (host tests call it)
void sound_isr(void);               // end of the VBlank IRQ: sound_tick unless the main loop holds the lock
void sound_approval_repeat(bool arm);   // arm after the chime; disarm when the sheet closes
void sound_bgm(u8 song);            // BGM_* (rom/gen/music_data.h), 0 stops; same song = no-op
void sound_note_cycles(u32 cycles); // CPU cycles sound_tick took (TM2 delta, from sound_isr)
void sound_reset_cycles(void);

// Test/host view. tick_*: sound_tick cost in CPU cycles (max, sum over tick_n frames);
// mix_*: the sample mixer alone (inside sound_tick).
typedef struct SndStats {
    u16 last_id; u16 played; u16 suppressed; u16 triggers; u16 bgm; u16 tick_max; u32 tick_sum, tick_n;
    u16 voices_max; u16 ds_on; u16 mix_max, pad;
} SndStats;
const SndStats *sound_stats(void);
#endif
