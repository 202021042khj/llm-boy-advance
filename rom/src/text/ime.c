// LLM Boy Advance - 두벌식 automaton + kana transforms (see ime.h).
#include "text/ime.h"

int utf8_put(u8 *o, u32 c)
{
    if (c < 0x80) { o[0] = (u8)c; return 1; }
    if (c < 0x800) { o[0] = (u8)(0xC0 | c >> 6); o[1] = (u8)(0x80 | (c & 63)); return 2; }
    if (c < 0x10000) { o[0] = (u8)(0xE0 | c >> 12); o[1] = (u8)(0x80 | ((c >> 6) & 63)); o[2] = (u8)(0x80 | (c & 63)); return 3; }
    o[0] = (u8)(0xF0 | c >> 18); o[1] = (u8)(0x80 | ((c >> 12) & 63)); o[2] = (u8)(0x80 | ((c >> 6) & 63)); o[3] = (u8)(0x80 | (c & 63));
    return 4;
}

// ---------------------------------------------------------------- Hangul
static const u16 k_cho[19] = { 0x3131,0x3132,0x3134,0x3137,0x3138,0x3139,0x3141,0x3142,0x3143,0x3145,0x3146,0x3147,0x3148,0x3149,0x314A,0x314B,0x314C,0x314D,0x314E };
static const u16 k_jong[28] = { 0, 0x3131,0x3132,0x3133,0x3134,0x3135,0x3136,0x3137,0x3139,0x313A,0x313B,0x313C,0x313D,0x313E,0x313F,0x3140,0x3141,0x3142,0x3144,0x3145,0x3146,0x3147,0x3148,0x314A,0x314B,0x314C,0x314D,0x314E };
static const u16 k_vcomp[7][3] = { {0x3157,0x314F,0x3158},{0x3157,0x3150,0x3159},{0x3157,0x3163,0x315A},{0x315C,0x3153,0x315D},{0x315C,0x3154,0x315E},{0x315C,0x3163,0x315F},{0x3161,0x3163,0x3162} };
static const u16 k_ccomp[11][3] = { {0x3131,0x3145,0x3133},{0x3134,0x3148,0x3135},{0x3134,0x314E,0x3136},{0x3139,0x3131,0x313A},{0x3139,0x3141,0x313B},{0x3139,0x3142,0x313C},
                                    {0x3139,0x3145,0x313D},{0x3139,0x314C,0x313E},{0x3139,0x314D,0x313F},{0x3139,0x314E,0x3140},{0x3142,0x3145,0x3144} };

static bool is_vowel(u32 c) { return c >= 0x314F && c <= 0x3163; }
static int cho_idx(u32 c) { for (int i = 0; i < 19; i++) if (k_cho[i] == c) return i; return -1; }
static int jong_idx(u32 c) { for (int i = 1; i < 28; i++) if (k_jong[i] == c) return i; return -1; }
static u32 vcomp(u32 a, u32 b) { for (int i = 0; i < 7; i++) if (k_vcomp[i][0] == a && k_vcomp[i][1] == b) return k_vcomp[i][2]; return 0; }
static u32 ccomp(u32 a, u32 b) { for (int i = 0; i < 11; i++) if (k_ccomp[i][0] == a && k_ccomp[i][1] == b) return k_ccomp[i][2]; return 0; }

typedef struct Syl { u32 cho, jung, jong, jong1; bool vc; } Syl;

static u32 syl_cp(const Syl *s)
{
    if (s->cho && s->jung) return 0xAC00u + (u32)((cho_idx(s->cho) * 21 + (int)(s->jung - 0x314F)) * 28 + (s->jong ? jong_idx(s->jong) : 0));
    if (s->cho) return s->cho;
    if (s->jung) return s->jung;
    return 0;
}

// Runs keys[0..n) from an empty state. Commits go to `commit`; returns the index where the
// final composing unit starts; *len = committed bytes; *pre = composing cp.
static int run(const u16 *keys, int n, u8 *commit, int *len, u32 *pre)
{
    Syl s = { 0, 0, 0, 0, false };
    int start = 0, o = 0;
#define COMMIT() do { u32 c_ = syl_cp(&s); if (c_) o += utf8_put(commit + o, c_); s.cho = s.jung = s.jong = s.jong1 = 0; s.vc = false; } while (0)
    for (int i = 0; i < n; i++) {
        u32 k = keys[i];
        if (!is_vowel(k)) {
            if (!s.cho && !s.jung) { s.cho = k; start = i; }
            else if (s.cho && !s.jung) { COMMIT(); s.cho = k; start = i; }
            else if (!s.cho) { COMMIT(); s.cho = k; start = i; }
            else if (!s.jong) {
                if (jong_idx(k) > 0) { s.jong = k; }
                else { COMMIT(); s.cho = k; start = i; }
            } else {
                u32 cc = s.jong1 ? 0 : ccomp(s.jong, k);
                if (cc) { s.jong1 = s.jong; s.jong = cc; }
                else { COMMIT(); s.cho = k; start = i; }
            }
        } else {
            if (!s.cho && !s.jung) { s.jung = k; start = i; }
            else if (s.cho && !s.jung) { s.jung = k; }
            else if (!s.jong) {
                u32 vv = s.vc ? 0 : vcomp(s.jung, k);
                if (vv) { s.jung = vv; s.vc = true; }
                else { COMMIT(); s.jung = k; start = i; }
            } else {
                // jong moves to the next syllable (compound: only its second part)
                u32 moved;
                if (s.jong1) { moved = keys[i - 1]; s.jong = s.jong1; s.jong1 = 0; }
                else { moved = s.jong; s.jong = 0; }
                COMMIT();
                s.cho = moved; s.jung = k; start = i - 1;
            }
        }
    }
    *pre = syl_cp(&s);
    *len = o;
#undef COMMIT
    return start;
}

void hangul_reset(HangulState *h) { h->n = 0; }

u32 hangul_preedit(const HangulState *h)
{
    u8 tmp[48]; int len; u32 pre;
    run(h->keys, h->n, tmp, &len, &pre);
    return pre;
}

int hangul_input(HangulState *h, u32 jamo, u8 *commit, u32 *preedit)
{
    if (h->n >= HANGUL_UNIT_MAX) { int l = hangul_flush(h, commit); u32 p; int l2 = hangul_input(h, jamo, commit + l, &p); *preedit = p; return l + l2; }
    h->keys[h->n++] = (u16)jamo;
    u8 tmp[48]; int len; u32 pre;
    int start = run(h->keys, h->n, tmp, &len, &pre);
    // keys before `start` belong to committed syllables. The previous call already committed
    // the syllables before the old unit start (always 0 here), so everything in tmp is new.
    for (int i = 0; i < len; i++) commit[i] = tmp[i];
    for (int i = start; i < h->n; i++) h->keys[i - start] = h->keys[i];
    h->n = (u8)(h->n - start);
    *preedit = pre;
    return len;
}

int hangul_backspace(HangulState *h, u32 *preedit)
{
    if (!h->n) { *preedit = 0; return 0; }
    h->n--;
    *preedit = hangul_preedit(h);
    return 1;
}

int hangul_flush(HangulState *h, u8 *commit)
{
    u32 p = hangul_preedit(h);
    h->n = 0;
    return p ? utf8_put(commit, p) : 0;
}

// ---------------------------------------------------------------- Kana
u32 kana_to_kata(u32 c) { return (c >= 0x3041 && c <= 0x3096) ? c + 0x60 : c; }
u32 kana_to_hira(u32 c) { return (c >= 0x30A1 && c <= 0x30F6) ? c - 0x60 : c; }

u32 kana_modify(u32 cp, u8 mod)
{
    bool kata = cp >= 0x30A1 && cp <= 0x30F6;
    u32 c = kana_to_hira(cp), r = c;
    if (mod == KANA_MOD_DAKUTEN) {
        if (c == 0x3046) r = 0x3094;                       // う -> ゔ
        else if (c == 0x3094) r = 0x3046;
        else if (c >= 0x304B && c <= 0x3062) r = ((c - 0x304B) & 1) ? c - 1 : c + 1;   // か..ぢ pairs
        else if (c >= 0x3064 && c <= 0x3069) r = (c == 0x3064 || c == 0x3066 || c == 0x3068) ? c + 1 : c - 1; // つづてでとど
        else if (c >= 0x306F && c <= 0x307D) { u32 k = (c - 0x306F) % 3; r = k == 1 ? c - 1 : (k == 0 ? c + 1 : c - 1); }  // は ば ぱ
        else if (c == 0x3063) r = 0x3065;                  // っ -> づ
    } else if (mod == KANA_MOD_HANDAKUTEN) {
        if (c >= 0x306F && c <= 0x307D) { u32 k = (c - 0x306F) % 3; r = k == 2 ? c - 2 : (k == 0 ? c + 2 : c + 1); }
    } else if (mod == KANA_MOD_SMALL) {
        if (c >= 0x3041 && c <= 0x304A) r = ((c - 0x3041) & 1) ? c - 1 : c + 1;   // ぁあぃい...
        else if (c == 0x3064) r = 0x3063; else if (c == 0x3063) r = 0x3064;
        else if (c == 0x3065) r = 0x3063;
        else if (c >= 0x3083 && c <= 0x3088) r = ((c - 0x3083) & 1) ? c - 1 : c + 1;   // ゃやゅゆょよ
        else if (c == 0x308F) r = 0x308E; else if (c == 0x308E) r = 0x308F;
        else if (kata && (c == 0x304B || c == 0x3051)) r = c == 0x304B ? 0x3095 : 0x3096;  // ヵヶ
    }
    return kata ? kana_to_kata(r) : r;
}
