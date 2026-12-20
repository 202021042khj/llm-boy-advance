// PSG sound effects (see sound.h). Frame-stepped note lists per channel; register writes
// only on note boundaries (a few per event), so the cost is negligible next to the SIO ISR.
#include "core/sound.h"
#include "core/test_mailbox.h"

#ifdef LBA_HOST_TEXT
u16 g_snd_host_regs[0x50];          // 0x04000060..0x040000AF, host tests (bridge romtext)
#define SNDREG(o) g_snd_host_regs[((o) - 0x60) >> 1]
#else
#define SNDREG(o) (*(volatile u16 *)(0x04000000u + (o)))
#endif
#define R_SND1SWEEP 0x60
#define R_SND1CNT   0x62
#define R_SND1FREQ  0x64
#define R_SND2CNT   0x68
#define R_SND2FREQ  0x6C
#define R_SND4CNT   0x78
#define R_SND4FREQ  0x7C
#define R_DMGCNT    0x80
#define R_DSCNT     0x82
#define R_SNDSTAT   0x84

// rate = 2048 - 131072 / Hz
#define HZ(f) ((u16)(2048 - (131072 + (f) / 2) / (f)))
enum { A2 = HZ(110), A3 = HZ(220), C5 = HZ(523), G5 = HZ(784), A5 = HZ(880),
       C6 = HZ(1047), E6 = HZ(1319), G6 = HZ(1568), A6 = HZ(1760), B6 = HZ(1976) };

typedef struct Note { u8 ch, frames, vol; u16 val; } Note;   // vol 0 = rest; ch4 val = noise param
typedef struct Ev { const Note *n; u8 count, level; } Ev;

static const Note n_key[]   = { {4, 2, 3, 0x0031} };
static const Note n_send[]  = { {1, 3, 10, E6}, {1, 3, 10, B6} };
static const Note n_reply[] = { {2, 4, 10, G6} };
static const Note n_tool[]  = { {4, 1, 6, 0x0021} };
static const Note n_appr[]  = { {2, 6, 12, A5}, {2, 4, 0, A5}, {2, 6, 12, A5} };
static const Note n_allow[] = { {1, 3, 10, C6}, {1, 3, 10, G6} };
static const Note n_deny[]  = { {1, 3, 10, G5}, {1, 3, 10, C5} };
static const Note n_exok[]  = { {1, 2, 10, C6}, {1, 2, 10, E6}, {1, 2, 10, G6} };
static const Note n_exbad[] = { {1, 8, 10, A3} };
static const Note n_err[]   = { {4, 5, 10, 0x0053}, {2, 5, 10, A2} };
static const Note n_link[]  = { {2, 4, 10, E6}, {2, 6, 10, A6} };
static const Note n_jing[]  = { {2, 4, 10, C6}, {2, 4, 10, E6}, {2, 8, 10, G6} };
#define EV(a, l) { a, sizeof a / sizeof a[0], l }
static const Ev k_ev[SND_COUNT] = {
    [SND_KEY] = EV(n_key, 2), [SND_SEND] = EV(n_send, 2), [SND_REPLY] = EV(n_reply, 2), [SND_TOOL] = EV(n_tool, 2),
    [SND_APPROVAL] = EV(n_appr, 1), [SND_ALLOW] = EV(n_allow, 2), [SND_DENY] = EV(n_deny, 2), [SND_EXIT_OK] = EV(n_exok, 2),
    [SND_EXIT_FAIL] = EV(n_exbad, 2), [SND_ERROR] = EV(n_err, 1), [SND_LINK] = EV(n_link, 1), [SND_JINGLE] = EV(n_jing, 2),
};

typedef struct Chan { const Ev *ev; u8 idx, left; } Chan;   // idx into ev->n, left = frames of that note
static Chan s_ch[5];
static u32 s_now, s_last[SND_COUNT], s_err_last, s_appr_at;
static u8 s_level = 0xFF, s_appr_arm;
static SndStats s_st;

const SndStats *sound_stats(void) { return &s_st; }

static void ch_write(u8 ch, const Note *n)
{
    u16 env = (u16)((n ? n->vol : 0) << 12);
    s_st.triggers++;
    if (ch == 1) { SNDREG(R_SND1SWEEP) = 0x0008; SNDREG(R_SND1CNT) = env | 0x0080; SNDREG(R_SND1FREQ) = 0x8000 | (n ? n->val : 0); }
    else if (ch == 2) { SNDREG(R_SND2CNT) = env | 0x0080; SNDREG(R_SND2FREQ) = 0x8000 | (n ? n->val : 0); }
    else { SNDREG(R_SND4CNT) = env; SNDREG(R_SND4FREQ) = 0x8000 | (n ? n->val : 0); }
}

void sound_set_level(u8 level)
{
    if (level == s_level) return;
    s_level = level;
    if (level == 0) {                    // Off: PSG master power off, nothing can sound
        for (int c = 0; c < 5; c++) s_ch[c].ev = 0;
        s_appr_arm = 0;
        SNDREG(R_SNDSTAT) = 0;
        return;
    }
    SNDREG(R_SNDSTAT) = 0x0080;
    SNDREG(R_DMGCNT) = 0x0077 | (0xB << 8) | (0xB << 12);   // ch1/2/4 both sides, PSG vol 7
    SNDREG(R_DSCNT) = 0x0002;                                // PSG 100 %, no DirectSound
}

static void ch_start(Chan *c, u8 ch, u32 from)
{
    for (u32 i = from; i < c->ev->count; i++)
        if (c->ev->n[i].ch == ch) { c->idx = (u8)i; c->left = c->ev->n[i].frames; ch_write(ch, &c->ev->n[i]); return; }
    c->ev = 0; ch_write(ch, 0);          // list done: silence
}

static bool pub(bool r)
{
    TC_SET(reserved[0], (u32)s_st.last_id | (u32)s_st.played << 16);
    TC_SET(reserved[1], s_st.suppressed);
    return r;
}
#define SUPPRESS() do { s_st.suppressed++; return pub(false); } while (0)
bool sound_play(u8 id)
{
    if (id == 0 || id >= SND_COUNT || s_level == 0 || s_level == 0xFF) SUPPRESS();
    const Ev *e = &k_ev[id];
    if (e->level > s_level) SUPPRESS();
    if (s_last[id] && s_now - s_last[id] < SND_NO_REPEAT_F) SUPPRESS();
    if (id == SND_ERROR && s_err_last && s_now - s_err_last < SND_ERROR_GAP_F) SUPPRESS();
    s_last[id] = s_now ? s_now : 1;
    if (id == SND_ERROR) s_err_last = s_last[id];
    u8 used = 0;
    for (u32 i = 0; i < e->count; i++) used |= (u8)(1 << e->n[i].ch);
    for (u8 ch = 1; ch <= 4; ch++) if (used & (1 << ch)) { s_ch[ch].ev = e; ch_start(&s_ch[ch], ch, 0); }
    s_st.last_id = id; s_st.played++;
    return pub(true);
}

void sound_approval_repeat(bool arm) { s_appr_arm = arm; s_appr_at = s_now + SND_APPR_REPEAT_F; }

void sound_tick(void)
{
    s_now++;
    for (u8 ch = 1; ch <= 4; ch++) {
        Chan *c = &s_ch[ch];
        if (!c->ev) continue;
        if (c->left && --c->left) continue;
        ch_start(c, ch, c->idx + 1u);
    }
    if (s_appr_arm && s_now >= s_appr_at) { s_appr_arm = 0; sound_play(SND_APPROVAL); }
}
