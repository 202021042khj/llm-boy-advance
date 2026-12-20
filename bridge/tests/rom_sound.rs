//! M7: ROM sound (rom/src/core/sound.c + mixer.iwram.c compiled for the host, feature romtext).
//! Levels: Off is silent (APU powered down, no channel trigger), Quiet plays only approval /
//! error / link restore, Normal (default) adds the UI feedback and chat events, All adds the
//! streaming text tick. The same sound never repeats within 8 frames, errors at most once per
//! 2 s, the approval chime repeats once after 10 s unless the sheet closed.
#![cfg(feature = "romtext")]
use lba_bridge::romtext::*;

const KEY: u8 = 1; const SEND: u8 = 2; const REPLY: u8 = 3; const TOOL: u8 = 4; const APPR: u8 = 5;
const ALLOW: u8 = 6; const DENY: u8 = 7; const EXOK: u8 = 8; const EXBAD: u8 = 9; const ERR: u8 = 10; const LINK: u8 = 11; const JINGLE: u8 = 12;
const CURSOR: u8 = 13; const SELECT: u8 = 14; const BACK: u8 = 15; const MOPEN: u8 = 16; const MCLOSE: u8 = 17; const PAGE: u8 = 18;
const TAB: u8 = 19; const TICK: u8 = 20; const BUZZ: u8 = 21; const TRANS: u8 = 22;
const UI: [u8; 9] = [CURSOR, SELECT, BACK, MOPEN, MCLOSE, PAGE, TAB, BUZZ, TRANS];

#[test]
fn sound_levels_rules_and_off_is_silent() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0); snd_level(3); snd_tick(200);
    // Off: master power off, nothing plays, no register triggers
    snd_level(0);
    assert_eq!(snd_reg(0x84), 0, "SNDSTAT off");
    let (_, p0, _, t0) = snd_stats();
    for id in 1..=22u8 { assert!(!snd_play(id)); snd_tick(10); }
    let (_, p1, _, t1) = snd_stats();
    assert_eq!((p1, t1), (p0, t0), "Off: no sound, no channel writes");
    // Quiet: only approval, error, link restore
    snd_level(1);
    assert_eq!(snd_reg(0x84), 0x80);
    assert_eq!(snd_reg(0x82) & 0x0300, 0, "no DirectSound without the BGM");
    for id in [KEY, SEND, REPLY, TOOL, ALLOW, DENY, EXOK, EXBAD, JINGLE, TICK].into_iter().chain(UI) { assert!(!snd_play(id), "quiet plays {id}"); snd_tick(10); }
    for id in [APPR, ERR, LINK] { assert!(snd_play(id), "quiet blocks {id}"); snd_tick(10); }
    // Normal (default): every UI and chat sound, not the streaming tick
    snd_level(2); snd_tick(200);
    for id in [KEY, SEND, REPLY, TOOL, ALLOW, DENY, EXOK, EXBAD, JINGLE, LINK].into_iter().chain(UI) { assert!(snd_play(id), "normal blocks {id}"); snd_tick(2); }
    assert!(!snd_play(TICK), "normal: no text tick");
    // All: + the text tick; 8-frame rule (also rate-limits the tick to 7.5 per second)
    snd_level(3); snd_tick(200);
    assert!(snd_play(TICK));
    let mut ticks = 0; for _ in 0..60 { if snd_play(TICK) { ticks += 1; } snd_tick(1); }
    assert!((7..=8).contains(&ticks), "text tick rate {ticks}/s");
    assert!(snd_play(KEY)); assert!(!snd_play(KEY), "same sound within 8 f");
    snd_tick(7); assert!(!snd_play(KEY));
    snd_tick(1); assert!(snd_play(KEY), "after 8 f");
    // held cursor (auto-repeat every 4 f) sounds at most every 8 f
    snd_tick(20); let mut n = 0; for f in 0..64 { if f % 4 == 0 && snd_play(CURSOR) { n += 1; } snd_tick(1); }
    assert_eq!(n, 8, "auto-repeat cursor: every second repeat");
    // error gap 2 s
    snd_tick(200); assert!(snd_play(ERR)); snd_tick(30); assert!(!snd_play(ERR)); snd_tick(90); assert!(snd_play(ERR));
    // the note list ends in silence (envelope 0 on every channel used)
    snd_tick(60);
    for cnt in [0x62u32, 0x68, 0x78] { assert_eq!(snd_reg(cnt) & 0xF000, 0, "channel {cnt:#x} silent at rest"); }
}

#[test]
fn ui_sounds_are_short_and_distinct() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0); snd_level(0); snd_tick(30); snd_level(3); snd_tick(400);
    let mut seen = std::collections::HashSet::new();
    for id in UI.into_iter().chain([KEY, TICK]) {
        snd_log_on(true);
        assert!(snd_play(id));
        let mut log = snd_log_take();
        snd_tick(40);
        log.extend(snd_log_take());
        snd_log_on(false);
        let f0 = log.first().unwrap().frame;
        // every UI sound is done (its channels silent again) within 12 frames
        let last = log.iter().map(|w| w.frame - f0).max().unwrap();
        assert!(last <= 12, "sound {id} lasts {last} frames");
        // fingerprint: (offset, value) of the triggers -> all different
        let fp: Vec<(u16, u16)> = log.iter().filter(|w| w.val & 0x8000 != 0 || w.off == 0x60).map(|w| (w.off, w.val)).collect();
        assert!(seen.insert(fp), "sound {id} sounds like another one");
        snd_tick(20);
    }
}

// ---- M7+ BGM: PSG drums (ch4) + DirectSound sample voices (rom/src/core/mixer.iwram.c) --------

const FREQ: [u16; 4] = [0x64, 0x6C, 0x74, 0x7C];
const CNT: [u16; 4] = [0x62, 0x68, 0x72, 0x78];
const N: usize = 176;   // MUS_MIX_N
fn chan_of(off: u16) -> Option<usize> {
    match off { 0x60 | 0x62 | 0x64 => Some(0), 0x68 | 0x6C => Some(1), 0x70 | 0x72 | 0x74 | 0x90..=0x9F => Some(2), 0x78 | 0x7C => Some(3), _ => None }
}
/// Fresh APU (level off -> All), start `song`, run `frames` ticks calling `hook(frame)` before
/// each tick; returns the write log with frames relative to the start (0 = sound_bgm call) and
/// the mixer output (block k = tick k, N samples each).
fn run(song: u8, frames: u32, mut hook: impl FnMut(u32)) -> (Vec<SndWrite>, Vec<i8>) {
    snd_level(0); snd_bgm(0); snd_tick(400);   // also clears every 8-frame / error-gap window
    snd_level(3);
    snd_log_on(true);
    snd_bgm(song);
    let mut log = snd_log_take();
    let mut pcm = Vec::new();
    let base = log.first().map(|w| w.frame).unwrap_or(0);
    for f in 0..frames { hook(f); snd_tick(1); if f % 1024 == 1023 { log.extend(snd_log_take()); pcm.extend(snd_pcm_take()); } }
    log.extend(snd_log_take());
    pcm.extend(snd_pcm_take());
    snd_log_on(false);
    for w in &mut log { w.frame -= base; }
    (log, pcm)
}
fn block_rms(pcm: &[i8], k: usize) -> f64 { let b = &pcm[k * N..(k + 1) * N]; (b.iter().map(|&s| (s as f64).powi(2)).sum::<f64>() / N as f64).sqrt() }
/// Fundamental (Hz) of the mixer output over blocks [a, b) by autocorrelation (60-1200 Hz).
fn pitch(pcm: &[i8], a: usize, b: usize, rate: f64) -> f64 {
    let x: Vec<f64> = pcm[a * N..b * N].iter().map(|&s| s as f64).collect();
    let (lo, hi) = ((rate / 1200.0) as usize, (rate / 60.0) as usize);
    let ac = |l: usize| (0..x.len() - hi).map(|i| x[i] * x[i + l]).sum::<f64>();
    let acs: Vec<f64> = (lo..hi).map(ac).collect();
    let max = acs.iter().cloned().fold(f64::MIN, f64::max);
    // the first peak close to the maximum (avoids octave errors at 2x, 3x the period)
    let i = (1..acs.len() - 1).find(|&i| acs[i] >= 0.9 * max && acs[i] >= acs[i - 1] && acs[i] >= acs[i + 1]).unwrap();
    rate / (lo + i) as f64
}

#[test]
fn bgm_note_timing_follows_the_score() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (lp, total, count) = mus_song(BGM_MAIN);
    assert_eq!(count, 3, "two songs + none");
    // 150 BPM: loop 16 bars = 25.6 s, total 17 bars (1-bar pickup)
    assert!((lp as f64 / 59.7275 - 25.6).abs() < 0.05, "main loop {lp} f");
    assert!((total as f64 / 59.7275 - 27.2).abs() < 0.05, "main total {total} f");
    let (il, it, _) = mus_song(BGM_IDLE);
    assert_eq!(il, it, "idle loops from the start");
    assert!((il as f64 / 59.7275 - 36.0).abs() < 0.05, "idle loop {il} f");
    let (rate, n, voices, _, _) = snd_ds_info();
    assert_eq!((n as usize, voices), (N, 5));
    assert!((rate as f64 - 16777216.0 / (280896.0 / N as f64)).abs() < 1.0, "mix rate {rate}");

    let (log, pcm) = run(BGM_MAIN, 200, |_| {});
    // DirectSound path on: DS A full volume, both sides, TM0
    assert_eq!(snd_reg(0x82) & 0x0307, 0x0306, "SOUNDCNT_H DS A on");
    // PSG 1-3 stay free for the effects: no BGM writes there
    // (only silence: envelope 0, frequency 0, sweep off)
    assert!(log.iter().filter(|w| matches!(chan_of(w.off), Some(0..=2))).all(|w| match w.off { 0x64 | 0x6C | 0x74 => w.val & 0x7FF == 0, 0x60 => w.val == 0x08, _ => w.val >> 12 == 0 && w.val & 0x80 == 0 }), "BGM notes on PSG 1-3");
    // lead (flute, sample voice 0): pickup "r2 r8 a4 d5 e5" -> first note A4 at 5 eighths = 60 f;
    // the mixer output is silent before it (every sample voice rests in the pickup bar)
    let first = (0..200).find(|&k| block_rms(&pcm, k) > 1.0).unwrap();
    assert_eq!(first, 60, "first sample note in tick 60 (log frame 61)");
    let f0 = pitch(&pcm, 62, 72, rate as f64);
    assert!((f0 / 440.0 - 1.0).abs() < 0.03, "A4 flute at {f0:.1} Hz");
    let f1 = pitch(&pcm, 74, 84, rate as f64);
    assert!((f1 / 587.33 - 1.0).abs() < 0.03, "D5 at {f1:.1} Hz");
    // drums (ch4) start with the pickup rest: first snare at 4 eighths
    let dr: Vec<u32> = log.iter().filter(|w| w.off == FREQ[3] && w.val & 0x8000 != 0).map(|w| w.frame).collect();
    assert!(dr.iter().all(|&f| f <= 1 || f >= 49), "ch4 rests through the first half bar");
    assert!(log.iter().any(|w| w.frame == 97 && w.off == 0x78 && (w.val >> 8) & 0x0F == 0x06 && w.val >> 12 > 0), "ch4 crash (envelope step 6) at the loop start");
    // from the loop start every voice plays: louder than the pickup
    let pick = (62..90).map(|k| block_rms(&pcm, k)).sum::<f64>() / 28.0;
    let full = (100..190).map(|k| block_rms(&pcm, k)).sum::<f64>() / 90.0;
    assert!(full > pick * 1.3, "full band {full:.1} vs pickup {pick:.1}");
    // (the mixer counts voices with a level above 0: run through the first loop pass)
    let _ = run(BGM_MAIN, total, |_| {});
    assert_eq!(snd_ds_info().4, 5, "all 5 sample voices sounded together");
    snd_bgm(0);
}

#[test]
fn bgm_loops_seamlessly_and_never_clips_much() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for song in [BGM_MAIN, BGM_IDLE] {
        let (lp, total, _) = mus_song(song);
        let intro = total - lp;
        let (log, pcm) = run(song, total + lp + 10, |_| {});
        // every PSG register write of the first loop pass repeats exactly one loop later
        let pass = |k: u32| -> Vec<(u32, u16, u16)> {
            log.iter().filter(|w| w.frame >= intro + k * lp + 1 && w.frame < intro + (k + 1) * lp + 1 && !(0x90..=0x9F).contains(&w.off) && w.off != 0x70 && w.off != 0x82)
                .map(|w| (w.frame - k * lp, w.off, w.val)).collect()
        };
        let (a, b) = (pass(0), pass(1));
        assert!(a.len() > 20, "song {song}: {} writes per loop", a.len());
        assert_eq!(a, b, "song {song}: second loop pass differs");
        // the sample voices restart the same notes: same loudness per bar (release tails from the
        // end of the loop may differ for a few frames at the seam, and two looped voices beat a
        // little differently when their phases differ: 10 %)
        let bar = (lp / 16).max(60) as usize;
        for k in 1..(lp as usize / bar) {
            let r = |p: u32| (0..bar).map(|i| block_rms(&pcm, (intro + p * lp) as usize + k * bar + i)).sum::<f64>();
            let (x, y) = (r(0), r(1));
            assert!((x - y).abs() <= 0.10 * x.max(1.0), "song {song} bar-block {k}: {x:.0} vs {y:.0}");
        }
        // 8-bit output: clipping stays rare
        let clip = pcm.iter().filter(|&&s| s == 127 || s == -128).count() as f64 / pcm.len() as f64;
        assert!(clip < 0.002, "song {song}: {:.3} % clipped", clip * 100.0);
        // no PSG write storm: drums only
        let per_frame = a.len() as f64 / lp as f64;
        assert!(per_frame < 2.0, "song {song}: {per_frame:.2} writes per frame");
    }
    snd_bgm(0);
}

#[test]
fn effects_steal_the_drum_channel_and_never_touch_the_music() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let frames = 700;
    let (reference, ref_pcm) = run(BGM_MAIN, frames, |_| {});
    // reply (ch1 + ch2), error (ch1/2/4, 14 f), a burst of UI sounds (ch1/2/4)
    let (p1, p2, p3) = (390u32, 600u32, 640u32);
    let (test, pcm) = run(BGM_MAIN, frames, |f| {
        if f == p1 { assert!(snd_play(REPLY)); }
        if f == p2 { assert!(snd_play(ERR)); }
        if f >= p3 && f < p3 + 40 && f % 4 == 0 { snd_play([CURSOR, PAGE, SELECT, TRANS, BACK][(f / 4 % 5) as usize]); }
    });
    assert_eq!(pcm, ref_pcm, "the sample voices are not affected by effects");
    let on = |log: &[SndWrite], ch: usize, from: u32, to: u32| -> Vec<SndWrite> {
        log.iter().filter(|w| chan_of(w.off) == Some(ch) && w.frame >= from && w.frame < to).copied().collect()
    };
    assert_eq!(on(&test, 3, 0, p2), on(&reference, 3, 0, p2), "ch4 drums untouched before the error");
    // the error steals ch4 for 8 frames; afterwards the drum stream is back in lockstep
    let end = p2 + 8;
    for w in on(&test, 3, p2 + 1, end) { if w.off == FREQ[3] { assert_eq!(w.val & 0xFF, 0x53, "only the error's noise on ch4"); } }
    assert_eq!(on(&test, 3, end + 1, p3), on(&reference, 3, end + 1, p3), "ch4 after the error");
    snd_bgm(0);
}

#[test]
fn bgm_follows_level_and_stops_cleanly() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0);
    snd_level(0); snd_bgm(BGM_MAIN);
    assert_eq!(snd_bgm_now(), 0, "Sound Off: no BGM");
    assert_eq!(snd_reg(0x82) & 0x0300, 0, "Off: no DirectSound");
    snd_level(1); snd_bgm(BGM_MAIN);
    assert_eq!(snd_bgm_now(), BGM_MAIN, "Quiet + Music on: BGM plays");
    assert_eq!(snd_reg(0x82) & 0x0300, 0x0300, "DirectSound A on while the BGM plays");
    assert_eq!(snd_reg(0x80) & 0xFF00, 0xFF00, "all four PSG channels routed L+R");
    snd_tick(300);
    snd_level(2); snd_tick(10);
    assert_eq!(snd_reg(0x82) & 0x0300, 0x0300, "level change keeps the BGM path");
    snd_level(0);
    assert_eq!((snd_bgm_now(), snd_reg(0x84)), (0, 0), "Off powers down and stops the BGM");
    snd_level(2); snd_bgm(BGM_IDLE); snd_tick(500);
    snd_bgm(0);
    assert_eq!(snd_reg(0x82) & 0x0300, 0, "BGM off: DirectSound off");
    snd_log_on(true); snd_tick(5); let pcm = snd_pcm_take(); snd_log_on(false);
    assert!(pcm.iter().all(|&s| s == 0), "no mixer output after the stop");
    assert_eq!(snd_reg(0x62) >> 12, 0, "ch1 silent"); assert_eq!(snd_reg(0x68) >> 12, 0, "ch2 silent");
    assert_eq!(snd_reg(0x70) & 0x80, 0, "ch3 off"); assert_eq!(snd_reg(0x78) >> 12, 0, "ch4 silent");
    snd_level(0);
}
#[test]
fn approval_chime_repeats_once_after_10s_unless_closed() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0); snd_level(1); snd_tick(700);
    let p = |_: ()| snd_stats().1;
    assert!(snd_play(APPR)); snd_approval_repeat(true);
    let a = p(()); snd_tick(599); assert_eq!(p(()), a); snd_tick(2); assert_eq!(p(()), a + 1, "repeat at 10 s");
    snd_tick(1200); assert_eq!(p(()), a + 1, "only once");
    snd_tick(20); assert!(snd_play(APPR)); snd_approval_repeat(true); snd_tick(100); snd_approval_repeat(false);
    let b = p(()); snd_tick(800); assert_eq!(p(()), b, "closed sheet: no repeat");
}
