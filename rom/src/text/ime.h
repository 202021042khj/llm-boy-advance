// LLM Boy Advance - on-device input methods (spec M4): 두벌식 Hangul automaton and
// kana preedit transforms. Pure logic (no drawing); host-tested via rom/text-host.
#ifndef LBA_TEXT_IME_H
#define LBA_TEXT_IME_H
#include <tonc_types.h>

// ---- Hangul (두벌식). Keys are compatibility jamo U+3131..U+3163.
#define HANGUL_UNIT_MAX 8
typedef struct HangulState { u16 keys[HANGUL_UNIT_MAX]; u8 n; u8 pad; } HangulState;

void hangul_reset(HangulState *h);
// Feeds one jamo. Writes newly committed UTF-8 to `commit` (<= 12 bytes) and returns its length.
// *preedit = code point of the syllable/jamo still composing (0 = none).
int  hangul_input(HangulState *h, u32 jamo, u8 *commit, u32 *preedit);
// Removes the last jamo of the composing unit. Returns 0 if nothing was composing.
int  hangul_backspace(HangulState *h, u32 *preedit);
// Commits the composing unit (returns UTF-8 length written to `commit`, <= 4).
int  hangul_flush(HangulState *h, u8 *commit);
u32  hangul_preedit(const HangulState *h);

// ---- Kana
#define KANA_MOD_DAKUTEN    1
#define KANA_MOD_HANDAKUTEN 2
#define KANA_MOD_SMALL      3
u32 kana_modify(u32 cp, u8 mod);    // toggles the modifier; returns cp unchanged if impossible
u32 kana_to_kata(u32 cp);           // hiragana -> katakana (others unchanged)
u32 kana_to_hira(u32 cp);

int utf8_put(u8 *out, u32 cp);      // encodes cp, returns bytes (1..4)

#endif
