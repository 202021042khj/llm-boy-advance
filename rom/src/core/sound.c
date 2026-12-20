// PSG sound: effects + chiptune BGM (see sound.h). Both are frame-stepped from sound_tick()
// (main loop, once per VBlank). Register writes happen only on note boundaries (a few per
// frame at most), so the cost stays tiny next to the SIO ISR; no timer, no DMA, no IRQ.
//
// Channel ownership: an effect takes the channels its note list uses (s_ch[ch].ev != 0). The
// BGM sequencer keeps advancing underneath but does not write a stolen channel; when the
// effect ends, the BGM note still sounding there is restored (re-triggered) if at least
// BGM_RESTORE_MIN_F frames remain, otherwise the channel waits silent for the next BGM note.
#include "core/sound.h"
#include "core/test_mailbox.h"
#include "music_data.h"

#ifdef LBA_HOST_TEXT
// Host build (bridge feature romtext): registers are an array, every write is also logged
// with its frame number so tests and the WAV renderer see exactly what the GBA would get.
u16 g_snd_host_regs[0x50];          // 0x04000060..0x040000AF
typedef struct SndLogW { u32 frame; u16 off, val; } SndLogW;
#define SND_LOG_MAX 65536
SndLogW g_snd_log[SND_LOG_MAX];
u32 g_snd_log_n;
u8 g_snd_log_on;
static u32 s_now;
static void sndw(u32 o, u16 v)
{
    g_snd_host_regs[(o - 0x60) >> 1] = v;
    if (g_snd_log_on && g_snd_log_n < SND_LOG_MAX) { SndLogW *w = &g_snd_log[g_snd_log_n++]; w->frame = s_now; w->off = (u16)o; w->val = v; }
}
#define SNDW(o, v) sndw((o), (u16)(v))
#else
static u32 s_now;
#define SNDW(o, v) (*(volatile u16 *)(0x04000000u + (o)) = (u16)(v))
#endif
#define R_SND1SWEEP 0x60
#define R_SND3SEL   0x70
#define R_SND3CNT   0x72
#define R_SND3FREQ  0x74
#define R_DMGCNT    0x80
#define R_DSCNT     0x82
#define R_SNDSTAT   0x84
#define R_WAVE      0x90
static const u8 k_cnt[5] = { 0, 0x62, 0x68, 0x72, 0x78 };
static const u8 k_frq[5] = { 0, 0x64, 0x6C, 0x74, 0x7C };

// rate = 2048 - 131072 / Hz (square); noise value = SOUND4CNT_H low byte
#define HZ(f) ((u16)(2048 - (131072 + (f) / 2) / (f)))
enum { A2 = HZ(110), AS2 = HZ(117), A3 = HZ(220), A3S = HZ(225), C5 = HZ(523), G5 = HZ(784), A5 = HZ(880),
       C6 = HZ(1047), D6 = HZ(1175), E6 = HZ(1319), G6 = HZ(1568), A6 = HZ(1760), B6 = HZ(1976),
       C7 = HZ(2093), E7 = HZ(2637) };

// Effect note: env = SOUNDxCNT high byte (vol << 4 | up << 3 | step; 0 = rest), duty 0-3
// (12.5/25/50/75 %), sweep = SOUND1CNT_L (ch1 only; 0 = off).
typedef struct Note { u8 ch, frames, env, duty, sweep; u16 val; } Note;
typedef struct Ev { const Note *n; u8 count, level; } Ev;
#define R(c, f) { c, f, 0, 0, 0, 0 }

static const Note n_key[]   = { {4, 3, 0x41, 0, 0, 0x21} };
static const Note n_send[]  = { {1, 4, 0xB2, 2, 0x13, E6}, {1, 6, 0x93, 2, 0, B6},
                                R(2, 3), {2, 7, 0x52, 1, 0, B6} };
static const Note n_reply[] = { {2, 3, 0xA1, 2, 0, D6}, {2, 9, 0xA3, 2, 0, G6},
                                R(1, 3), {1, 9, 0x53, 1, 0, D6} };
static const Note n_tool[]  = { {4, 2, 0x61, 0, 0, 0x11}, {2, 2, 0x51, 0, 0, C7} };
static const Note n_appr[]  = { {2, 6, 0xC2, 2, 0, A5}, R(2, 4), {2, 12, 0xC3, 2, 0, A5},
                                R(1, 10), {1, 12, 0x83, 1, 0, E6} };
static const Note n_allow[] = { {1, 3, 0xB2, 2, 0, C6}, {1, 3, 0xB2, 2, 0, G6}, {1, 8, 0xB3, 2, 0, C7},
                                R(2, 3), {2, 11, 0x63, 1, 0, E6} };
static const Note n_deny[]  = { {1, 4, 0xB2, 1, 0, G5}, {1, 10, 0xB3, 1, 0x1B, C5},
                                R(4, 4), {4, 4, 0x71, 0, 0, 0x53} };
static const Note n_exok[]  = { {1, 2, 0xA2, 2, 0, C6}, {1, 2, 0xA2, 2, 0, E6}, {1, 2, 0xA2, 2, 0, G6}, {1, 8, 0xA3, 2, 0, C7},
                                R(2, 6), {2, 8, 0x53, 1, 0, G6} };
static const Note n_exbad[] = { {1, 12, 0xB4, 0, 0x2E, A3}, {2, 12, 0x73, 0, 0, A3S} };
static const Note n_err[]   = { {4, 8, 0xB2, 0, 0, 0x53}, {2, 14, 0xA3, 2, 0, A2}, {1, 14, 0x93, 0, 0x2E, AS2} };
static const Note n_link[]  = { {2, 4, 0xA2, 2, 0, E6}, {2, 12, 0xA4, 2, 0, A6},
                                R(1, 4), {1, 12, 0x54, 1, 0, E7} };
static const Note n_jing[]  = { {2, 4, 0xA2, 2, 0, C6}, {2, 4, 0xA2, 2, 0, E6}, {2, 4, 0xA2, 2, 0, G6}, {2, 14, 0xA4, 2, 0, C7},
                                R(1, 4), {1, 4, 0x62, 1, 0, C6}, {1, 4, 0x62, 1, 0, E6}, {1, 14, 0x64, 1, 0, G6} };
#define EV(a, l) { a, sizeof a / sizeof a[0], l }
static const Ev k_ev[SND_COUNT] = {
    [SND_KEY] = EV(n_key, 2), [SND_SEND] = EV(n_send, 2), [SND_REPLY] = EV(n_reply, 2), [SND_TOOL] = EV(n_tool, 2),
    [SND_APPROVAL] = EV(n_appr, 1), [SND_ALLOW] = EV(n_allow, 2), [SND_DENY] = EV(n_deny, 2), [SND_EXIT_OK] = EV(n_exok, 2),
    [SND_EXIT_FAIL] = EV(n_exbad, 2), [SND_ERROR] = EV(n_err, 1), [SND_LINK] = EV(n_link, 1), [SND_JINGLE] = EV(n_jing, 2),
};

typedef struct Chan { const Ev *ev; u8 idx, left; } Chan;   // idx into ev->n, left = frames of that note
static Chan s_ch[5];
static u32 s_last[SND_COUNT], s_err_last, s_appr_at;
static u8 s_level = 0xFF, s_appr_arm;
static SndStats s_st;

// BGM: one stream reader per channel (ci 0..3 = PSG 1..4), all advanced in lockstep.
typedef struct BCh { const u8 *p, *loop; u8 left, inst, note; } BCh;   // note 0 = rest
static BCh s_b[4];
static u8 s_song, s_wave = 0xFF;
#define BGM_RESTORE_MIN_F 4

const SndStats *sound_stats(void) { return &s_st; }

static void psg_note(u8 ch, u8 env, u8 duty, u8 sweep, u16 val)   // ch 1, 2, 4; env 0 = silence
{
    s_st.triggers++;
    if (ch == 1) SNDW(R_SND1SWEEP, sweep ? sweep : 0x08);
    SNDW(k_cnt[ch], (u16)(env << 8 | (ch < 4 ? duty << 6 : 0)));
    SNDW(k_frq[ch], 0x8000u | val);
}

static void silence(u8 ch)
{
    if (ch == 3) { s_st.triggers++; SNDW(R_SND3CNT, 0); SNDW(R_SND3SEL, 0); }
    else psg_note(ch, 0, 0, 0, 0);
}

static void wave_load(u8 w)
{
    const u8 *s = k_mus_wave[w];
    SNDW(R_SND3SEL, 0x40);                       // play bank 1, CPU writes go to bank 0
    for (u32 i = 0; i < 16; i += 2) SNDW(R_WAVE + i, (u16)(s[i] | s[i + 1] << 8));
    SNDW(R_SND3SEL, 0x00);
    s_wave = w;
}

// Write the BGM state of one channel to the PSG, unless an effect owns the channel.
static void bgm_out(u32 ci)
{
    u8 ch = (u8)(ci + 1);
    const BCh *b = &s_b[ci];
    if (s_ch[ch].ev) return;
    if (!b->note) { silence(ch); return; }
    const MusInst *in = &k_mus_inst[b->inst];
    if (ch == 3) {
        if (in->aux != s_wave) wave_load(in->aux);
        s_st.triggers++;
        SNDW(R_SND3SEL, 0x80);
        SNDW(R_SND3CNT, (u16)(in->duty << 13));
        SNDW(R_SND3FREQ, 0x8000u | k_mus_rate[b->note + 12]);   // wave: 65536 / (2048 - n) = square rate one octave up
    } else if (ch == 4) {
        const MusDrum *d = &k_mus_drum[b->note - 1];
        psg_note(4, d->env, 0, 0, d->nfreq);
    } else psg_note(ch, in->env, in->duty, in->aux, k_mus_rate[b->note]);
}

static void bgm_step(u32 ci)
{
    BCh *b = &s_b[ci];
    if (b->left && --b->left) return;
    for (;;) {
        u8 c = *b->p++;
        if (c == 0xFF) { b->p = b->loop; continue; }
        if (c == 0xFE) { b->loop = b->p; continue; }
        if (c == 0xFD) { b->left = *b->p++; return; }          // hold: same note, no retrigger
        if (c & 0x80) { b->inst = c & 0x7F; continue; }
        b->note = c; b->left = *b->p++;
        bgm_out(ci);
        return;
    }
}

void sound_bgm(u8 song)
{
    if (s_level == 0 || s_level == 0xFF || song >= BGM_COUNT) song = 0;
    if (song == s_song) return;
    s_song = song;
    s_st.bgm = song;
    for (u32 ci = 0; ci < 4; ci++) {
        BCh *b = &s_b[ci];
        b->p = b->loop = song ? k_mus_song[song].ch[ci] : 0;
        b->left = 0; b->note = 0; b->inst = 0;
        if (!s_ch[ci + 1].ev && s_level && s_level != 0xFF) silence((u8)(ci + 1));
    }
}

void sound_set_level(u8 level)
{
    if (level == s_level) return;
    s_level = level;
    if (level == 0) {                    // Off: PSG master power off, nothing can sound
        for (int c = 0; c < 5; c++) s_ch[c].ev = 0;
        s_appr_arm = 0;
        s_song = 0; s_st.bgm = 0; s_wave = 0xFF;
        SNDW(R_SNDSTAT, 0);
        return;
    }
    SNDW(R_SNDSTAT, 0x0080);
    SNDW(R_DMGCNT, 0x0077 | (0xF << 8) | (0xF << 12));   // ch1-4 both sides, PSG vol 7
    SNDW(R_DSCNT, 0x0002);                                // PSG 100 %, no DirectSound
}

static void ch_start(Chan *c, u8 ch, u32 from)
{
    for (u32 i = from; i < c->ev->count; i++) {
        const Note *n = &c->ev->n[i];
        if (n->ch == ch) { c->idx = (u8)i; c->left = n->frames; psg_note(ch, n->env, n->duty, n->sweep, n->env ? n->val : 0); return; }
    }
    c->ev = 0;                           // list done: give the channel back
    if (s_song && s_b[ch - 1].note && s_b[ch - 1].left >= BGM_RESTORE_MIN_F) bgm_out(ch - 1u);
    else silence(ch);
}

static bool pub(bool r)
{
    TC_SET(reserved[0], (u32)s_st.last_id | (u32)s_st.played << 16);
    TC_SET(reserved[1], (u32)s_st.suppressed | (u32)s_st.tick_max << 16);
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
    if (s_song) for (u32 ci = 0; ci < 4; ci++) bgm_step(ci);
    if (s_appr_arm && s_now >= s_appr_at) { s_appr_arm = 0; sound_play(SND_APPROVAL); }
}

void sound_note_cycles(u32 cycles)
{
    if (cycles > 0xFFFF) cycles = 0xFFFF;
    if (cycles > s_st.tick_max) { s_st.tick_max = (u16)cycles; pub(true); }
    s_st.tick_sum += cycles; s_st.tick_n++;
}
void sound_reset_cycles(void) { s_st.tick_max = 0; s_st.tick_sum = 0; s_st.tick_n = 0; pub(true); }
