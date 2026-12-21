// Sound: PSG effects + BGM (PSG drums + DirectSound sample voices), see sound.h. Effects and
// the sequencer are frame-stepped from sound_tick() (end of the VBlank IRQ via sound_isr,
// nested so the link IRQs still preempt it; the host build calls it directly). PSG register
// writes happen only on note boundaries. The sample voices are mixed once per frame by
// sound_mix (core/mixer.iwram.c) into the half of g_ds_buf that DMA1 plays next frame.
//
// Channel ownership: an effect takes the channels its note list uses (s_ch[ch].ev != 0). The
// BGM sequencer keeps advancing underneath but does not write a stolen channel; when the
// effect ends, the BGM note still sounding there is restored (re-triggered) if at least
// BGM_RESTORE_MIN_F frames remain, otherwise the channel waits silent for the next BGM note.
#include "core/sound.h"
#include "core/mixer.h"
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
// DirectSound: every sound_tick appends the MUS_MIX_N samples it mixed (zeros while the
// DirectSound path is off) so the renderer hears exactly the ROM mixer output.
#define SND_PCM_MAX (MUS_MIX_N * 8192)
s8 g_snd_pcm[SND_PCM_MAX];
u32 g_snd_pcm_n;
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
#define DS_CNT_ON   0x0306u          // PSG 100 %, DS A 100 %, DS A right + left, TM0
#define DS_FIFO_RST 0x0800u
#define R_WAVE      0x90
static const u8 k_cnt[5] = { 0, 0x62, 0x68, 0x72, 0x78 };
static const u8 k_frq[5] = { 0, 0x64, 0x6C, 0x74, 0x7C };

// rate = 2048 - 131072 / Hz (square); noise value = SOUND4CNT_H low byte
#define HZ(f) ((u16)(2048 - (131072 + (f) / 2) / (f)))
enum { A2 = HZ(110), AS2 = HZ(117), B2 = HZ(123), A3 = HZ(220), A3S = HZ(225), C5 = HZ(523), E5 = HZ(659), G5 = HZ(784),
       A5 = HZ(880), B5 = HZ(988), C6 = HZ(1047), D6 = HZ(1175), E6 = HZ(1319), G6 = HZ(1568), A6 = HZ(1760), B6 = HZ(1976),
       C7 = HZ(2093), D7 = HZ(2349), E7 = HZ(2637) };

// Effect note: env = SOUNDxCNT high byte (vol << 4 | up << 3 | step; 0 = rest), duty 0-3
// (12.5/25/50/75 %), sweep = SOUND1CNT_L (ch1 only; 0 = off).
typedef struct Note { u8 ch, frames, env, duty, sweep; u16 val; } Note;
typedef struct Ev { const Note *n; u8 count, level; } Ev;
#define R(c, f) { c, f, 0, 0, 0, 0 }

static const Note n_key[]   = { {4, 2, 0x41, 0, 0, 0x11}, {2, 2, 0x61, 0, 0, G6} };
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
// UI feedback: short, soft, distinct by contour (up = forward, down = back) and timbre
static const Note n_cursor[] = { {2, 2, 0x71, 0, 0, A6} };
static const Note n_select[] = { {1, 2, 0x91, 2, 0, C6}, {1, 5, 0x92, 2, 0, G6} };
static const Note n_back[]   = { {1, 2, 0x71, 1, 0, G6}, {1, 5, 0x72, 1, 0, C6} };
static const Note n_mopen[]  = { {1, 6, 0x82, 2, 0x14, E5}, R(2, 2), {2, 4, 0x41, 1, 0, B6} };
static const Note n_mclose[] = { {1, 6, 0x82, 2, 0x1C, B5} };
static const Note n_page[]   = { {4, 4, 0x32, 0, 0, 0x14}, {2, 1, 0x41, 0, 0, D7} };
static const Note n_tab[]    = { {2, 2, 0x81, 0, 0, E6}, {2, 3, 0x81, 0, 0, A6} };
static const Note n_tick[]   = { {2, 1, 0x31, 0, 0, C7} };
static const Note n_buzz[]   = { {1, 6, 0x92, 2, 0, AS2}, {2, 6, 0x62, 2, 0, B2} };
static const Note n_trans[]  = { {1, 8, 0x62, 0, 0x13, C5}, {4, 6, 0x22, 0, 0, 0x03} };
#define EV(a, l) { a, sizeof a / sizeof a[0], l }
static const Ev k_ev[SND_COUNT] = {
    [SND_KEY] = EV(n_key, 2), [SND_SEND] = EV(n_send, 2), [SND_REPLY] = EV(n_reply, 2), [SND_TOOL] = EV(n_tool, 2),
    [SND_APPROVAL] = EV(n_appr, 1), [SND_ALLOW] = EV(n_allow, 2), [SND_DENY] = EV(n_deny, 2), [SND_EXIT_OK] = EV(n_exok, 2),
    [SND_EXIT_FAIL] = EV(n_exbad, 2), [SND_ERROR] = EV(n_err, 1), [SND_LINK] = EV(n_link, 1), [SND_JINGLE] = EV(n_jing, 2),
    [SND_CURSOR] = EV(n_cursor, 2), [SND_SELECT] = EV(n_select, 2), [SND_BACK] = EV(n_back, 2), [SND_MENU_OPEN] = EV(n_mopen, 2),
    [SND_MENU_CLOSE] = EV(n_mclose, 2), [SND_PAGE] = EV(n_page, 2), [SND_TAB] = EV(n_tab, 2), [SND_TICK] = EV(n_tick, 3),
    [SND_BUZZ] = EV(n_buzz, 2), [SND_TRANSITION] = EV(n_trans, 2),
};

typedef struct Chan { const Ev *ev; u8 idx, left; } Chan;   // idx into ev->n, left = frames of that note
static Chan s_ch[5];
static u32 s_last[SND_COUNT], s_err_last, s_appr_at;
static u8 s_level = 0xFF, s_appr_arm;
static SndStats s_st;

// BGM: one stream reader per channel (ci 0..3 = PSG 1..4, 4..8 = sample voices 0..4), all
// advanced in lockstep.
typedef struct BCh { const u8 *p, *loop; u8 left, inst, note; } BCh;   // note 0 = rest
static BCh s_b[MUS_NCH];
// Sample voice envelope / vibrato (the mixer state itself is g_mixv in core/mixer.iwram.c).
enum { SV_OFF, SV_ATTACK, SV_SUSTAIN, SV_RELEASE };
typedef struct SVoice { const MusSInst *in; u32 base_inc; u16 env; u8 stage, vib_t, vib_ph; } SVoice;
static SVoice s_sv[MUS_SV];
static const s8 k_sin64[64] = {
    0, 12, 25, 37, 49, 60, 71, 81, 90, 98, 106, 112, 117, 122, 125, 126, 127, 126, 125, 122, 117, 112, 106, 98, 90, 81, 71, 60, 49, 37, 25, 12,
    0, -12, -25, -37, -49, -60, -71, -81, -90, -98, -106, -112, -117, -122, -125, -126, -127, -126, -125, -122, -117, -112, -106, -98, -90, -81, -71, -60, -49, -37, -25, -12 };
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

// ---- DirectSound path (TM0 + DMA1 + FIFO A), on only while a song plays -------------------
#ifndef LBA_HOST_TEXT
#define IO16(a) (*(volatile u16 *)(0x04000000u + (a)))
#define IO32(a) (*(volatile u32 *)(0x04000000u + (a)))
#endif
static void ds_start(void)
{
    if (g_ds_on) return;
    for (u32 i = 0; i < 2 * MUS_MIX_N; i++) g_ds_buf[i] = 0;
    for (u32 v = 0; v < MUS_SV; v++) { g_mixv[v].data = 0; s_sv[v].stage = SV_OFF; }
    SNDW(R_DSCNT, DS_CNT_ON | DS_FIFO_RST);
#ifndef LBA_HOST_TEXT
    IO16(0xC6) = 0;                                  // DMA1CNT_H
    IO16(0x102) = 0;                                 // TM0CNT_H
    IO32(0xBC) = (u32)g_ds_buf;                      // DMA1SAD
    IO32(0xC0) = 0x040000A0u;                        // DMA1DAD = FIFO_A
    IO16(0xC6) = 0xB640;                             // on, FIFO timing, 32-bit, repeat, dst fixed
    IO16(0x100) = (u16)(65536u - MUS_MIX_PERIOD);    // TM0 reload: one sample per MUS_MIX_PERIOD cycles
    IO16(0x102) = 0x0080;                            // TM0 on, prescaler 1
#endif
    g_ds_half = 0;
    g_ds_on = 1;
    s_st.ds_on = 1;
}

static void ds_stop(void)
{
    for (u32 v = 0; v < MUS_SV; v++) { g_mixv[v].data = 0; s_sv[v].stage = SV_OFF; }
    if (!g_ds_on) return;
    g_ds_on = 0;
    s_st.ds_on = 0;
#ifndef LBA_HOST_TEXT
    IO16(0x102) = 0;
    IO16(0xC6) = 0;
#endif
    if (s_level && s_level != 0xFF) SNDW(R_DSCNT, 0x0002 | DS_FIFO_RST);   // PSG 100 %, DirectSound off
}

static void sv_note_on(u32 v, u8 inst, u8 note)
{
    SVoice *s = &s_sv[v];
    SndMixV *m = &g_mixv[v];
    const MusSInst *in = &k_mus_sinst[inst];
    const MusSample *sm = &k_mus_smp[in->smp];
    s->in = in;
    s->base_inc = (u32)(((u64)sm->step60 * k_mus_pitch[note & 0x7F]) >> 14);
    s->env = in->atk >= 0xFFFF ? 0xFFFF : 0;
    s->stage = in->atk >= 0xFFFF ? SV_SUSTAIN : SV_ATTACK;
    s->vib_t = 0; s->vib_ph = 0;
    m->data = 0;                                     // mixer skips the voice while it is rewritten
    m->pos = 0; m->inc = s->base_inc;
    m->end = sm->len << 12; m->loop_len = sm->loop_len << 12;
    m->vol = (s32)((s->env >> 8) * in->vol >> 8);
    m->data = sm->data;
}

// Once per frame: envelope + vibrato -> mixer volume / step.
static void sv_update(void)
{
    for (u32 v = 0; v < MUS_SV; v++) {
        SVoice *s = &s_sv[v];
        SndMixV *m = &g_mixv[v];
        if (!m->data) { s->stage = SV_OFF; continue; }
        const MusSInst *in = s->in;
        u32 e = s->env;
        switch (s->stage) {
        case SV_ATTACK:
            e += in->atk;
            if (e >= 0xFFFF) { e = 0xFFFF; s->stage = SV_SUSTAIN; }
            break;
        case SV_SUSTAIN:
            if (in->dmul) { u32 sus = (u32)in->sus << 8 | in->sus; if (e > sus) e = sus + (((e - sus) * in->dmul) >> 8); }
            break;
        case SV_RELEASE:
            e = (e * in->rmul) >> 8;
            if (e < 0x100) { e = 0; m->data = 0; s->stage = SV_OFF; }
            break;
        default: break;
        }
        s->env = (u16)e;
        u32 inc = s->base_inc;
        if (in->vdep) {
            if (s->vib_t < in->vdel) s->vib_t++;
            else { s->vib_ph = (u8)(s->vib_ph + in->vspd); inc += (u32)(((s32)(inc >> 5) * in->vdep * k_sin64[s->vib_ph >> 2]) >> 12); }
        }
        m->inc = inc;
        m->vol = (s32)(((e >> 8) * in->vol) >> 8);
    }
}

// Write the BGM state of one channel to the PSG, unless an effect owns the channel.
static void bgm_out(u32 ci)
{
    if (ci >= 4) {                                   // sample voice: note on, or release on a rest
        BCh *b = &s_b[ci];
        if (!g_ds_on) return;
        if (b->note) sv_note_on(ci - 4, b->inst, b->note);
        else if (s_sv[ci - 4].stage != SV_OFF) s_sv[ci - 4].stage = SV_RELEASE;
        return;
    }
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

static void snd_bgm_impl(u8 song)
{
    if (s_level == 0 || s_level == 0xFF || song >= BGM_COUNT) song = 0;
    if (song == s_song) return;
    s_song = song;
    s_st.bgm = song;
    if (song) { ds_stop(); ds_start(); } else ds_stop();
    for (u32 ci = 0; ci < MUS_NCH; ci++) {
        BCh *b = &s_b[ci];
        b->p = b->loop = song ? k_mus_song[song].ch[ci] : 0;
        b->left = 0; b->note = 0; b->inst = 0;
        if (ci < 4 && !s_ch[ci + 1].ev && s_level && s_level != 0xFF) silence((u8)(ci + 1));
    }
}

static void snd_set_level_impl(u8 level)
{
    if (level == s_level) return;
    s_level = level;
    if (level == 0) {                    // Off: APU master power off, nothing can sound
        for (int c = 0; c < 5; c++) s_ch[c].ev = 0;
        s_appr_arm = 0;
        ds_stop();
        s_song = 0; s_st.bgm = 0; s_wave = 0xFF;
        SNDW(R_SNDSTAT, 0);
        return;
    }
    if (g_ds_on) return;                 // level change while the BGM plays: APU already set up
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
static bool snd_play_impl(u8 id)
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

// ---- main loop <-> VBlank IRQ ---------------------------------------------------------------
// sound_tick runs at the end of the VBlank IRQ (sound_isr, core/irq.iwram.c). The calls below
// come from the main loop and change the same state, so they hold s_lock; a VBlank that
// arrives meanwhile leaves its tick pending and the unlock runs it, still well before the
// next VBlank (DMA1 is then playing the other half).
static volatile u8 s_lock, s_pending;
static void snd_tick_timed(void)
{
#ifndef LBA_HOST_TEXT
    u16 t0 = *(volatile u16 *)0x04000108;    // TM2, free-running CPU clock
    sound_tick();
    sound_note_cycles((u16)(*(volatile u16 *)0x04000108 - t0));
#else
    sound_tick();
#endif
}
static void snd_lock(void) { s_lock++; }
static void snd_unlock(void)
{
    if (--s_lock) return;
    while (s_pending) { s_pending = 0; s_lock = 1; snd_tick_timed(); s_lock = 0; }
}
void sound_isr(void)
{
    if (s_lock) { s_pending = 1; return; }
    s_lock = 1;
    snd_tick_timed();
    s_lock = 0;
}
bool sound_play(u8 id) { snd_lock(); bool r = snd_play_impl(id); snd_unlock(); return r; }
void sound_bgm(u8 song) { snd_lock(); snd_bgm_impl(song); snd_unlock(); }
void sound_set_level(u8 level) { snd_lock(); snd_set_level_impl(level); snd_unlock(); }
void sound_approval_repeat(bool arm) { snd_lock(); s_appr_arm = arm; s_appr_at = s_now + SND_APPR_REPEAT_F; snd_unlock(); }

void sound_tick(void)
{
    s_now++;
    for (u8 ch = 1; ch <= 4; ch++) {
        Chan *c = &s_ch[ch];
        if (!c->ev) continue;
        if (c->left && --c->left) continue;
        ch_start(c, ch, c->idx + 1u);
    }
    if (s_song) for (u32 ci = 0; ci < MUS_NCH; ci++) bgm_step(ci);
    if (s_appr_arm && s_now >= s_appr_at) { s_appr_arm = 0; snd_play_impl(SND_APPROVAL); }
    // DirectSound: mix into the half that DMA1 starts playing at the next VBlank
    s8 *out = 0;
    if (g_ds_on) {
        sv_update();
        out = &g_ds_buf[g_ds_half ? 0 : MUS_MIX_N];
#ifndef LBA_HOST_TEXT
        u16 m0 = *(volatile u16 *)0x04000108;    // TM2 (free-running CPU clock, link/spi32.h)
        u32 n = sound_mix(out);
        u16 mc = (u16)(*(volatile u16 *)0x04000108 - m0);
        if (mc > s_st.mix_max) s_st.mix_max = mc;
#else
        u32 n = sound_mix(out);
#endif
        if (n > s_st.voices_max) s_st.voices_max = (u16)n;
    }
#ifdef LBA_HOST_TEXT
    sound_ds_vblank();                   // host: no IRQ, the next frame plays the other half
    if (g_snd_log_on && g_snd_pcm_n + MUS_MIX_N <= SND_PCM_MAX) {
        for (u32 i = 0; i < MUS_MIX_N; i++) g_snd_pcm[g_snd_pcm_n + i] = out ? out[i] : 0;
        g_snd_pcm_n += MUS_MIX_N;
    }
#endif
}

void sound_note_cycles(u32 cycles)
{
    if (cycles > 0xFFFF) cycles = 0xFFFF;
    if (cycles > s_st.tick_max) { s_st.tick_max = (u16)cycles; pub(true); }
    if (g_ds_on) { s_st.tick_sum += cycles; s_st.tick_n++; }   // average over frames with the BGM playing
}
void sound_reset_cycles(void) { snd_lock(); s_st.tick_max = 0; s_st.tick_sum = 0; s_st.tick_n = 0; s_st.mix_max = 0; pub(true); snd_unlock(); }
