//! M7: ROM PSG sound effects (rom/src/core/sound.c compiled for the host, feature romtext).
//! Off is silent (PSG powered down, no channel trigger), Quiet plays only approval / error /
//! link restore, the same sound never repeats within 8 frames, errors at most once per 2 s,
//! the approval chime repeats once after 10 s unless the sheet closed.
#![cfg(feature = "romtext")]
use lba_bridge::romtext::*;

const KEY: u8 = 1; const SEND: u8 = 2; const REPLY: u8 = 3; const TOOL: u8 = 4; const APPR: u8 = 5;
const ALLOW: u8 = 6; const DENY: u8 = 7; const EXOK: u8 = 8; const EXBAD: u8 = 9; const ERR: u8 = 10; const LINK: u8 = 11; const JINGLE: u8 = 12;

#[test]
fn sound_levels_rules_and_off_is_silent() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0); snd_level(2); snd_tick(200);
    // Off: master power off, nothing plays, no register triggers
    snd_level(0);
    assert_eq!(snd_reg(0x84), 0, "SNDSTAT off");
    let (_, p0, _, t0) = snd_stats();
    for id in 1..=12u8 { assert!(!snd_play(id)); snd_tick(10); }
    let (_, p1, _, t1) = snd_stats();
    assert_eq!((p1, t1), (p0, t0), "Off: no sound, no channel writes");
    // Quiet: only approval, error, link restore
    snd_level(1);
    assert_eq!(snd_reg(0x84), 0x80);
    assert_eq!(snd_reg(0x82) & 0x0300, 0, "no DirectSound");
    for id in [KEY, SEND, REPLY, TOOL, ALLOW, DENY, EXOK, EXBAD, JINGLE] { assert!(!snd_play(id), "quiet plays {id}"); snd_tick(10); }
    for id in [APPR, ERR, LINK] { assert!(snd_play(id), "quiet blocks {id}"); snd_tick(10); }
    // All: everything; 8-frame rule
    snd_level(2); snd_tick(200);
    for id in [KEY, SEND, REPLY, TOOL, ALLOW, DENY, EXOK, EXBAD, JINGLE, LINK] { assert!(snd_play(id), "all blocks {id}"); }
    assert!(!snd_play(KEY), "same sound within 8 f");
    snd_tick(7); assert!(!snd_play(KEY));
    snd_tick(1); assert!(snd_play(KEY), "after 8 f");
    // error gap 2 s
    snd_tick(200); assert!(snd_play(ERR)); snd_tick(30); assert!(!snd_play(ERR)); snd_tick(90); assert!(snd_play(ERR));
    // the note list ends in silence (envelope 0 on every channel used)
    snd_tick(60);
    for cnt in [0x62u32, 0x68, 0x78] { assert_eq!(snd_reg(cnt) & 0xF000, 0, "channel {cnt:#x} silent at rest"); }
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

// ---- M7+ BGM sequencer (sound_bgm): timing, loop, effect steal / restore ----------------

const FREQ: [u16; 4] = [0x64, 0x6C, 0x74, 0x7C];
const CNT: [u16; 4] = [0x62, 0x68, 0x72, 0x78];
fn rate(midi: i32) -> u16 { (2048.0 - (131072.0 / (440.0 * 2f64.powf((midi - 69) as f64 / 12.0))).round()) as u16 }
fn chan_of(off: u16) -> Option<usize> {
    match off { 0x60 | 0x62 | 0x64 => Some(0), 0x68 | 0x6C => Some(1), 0x70 | 0x72 | 0x74 | 0x90..=0x9F => Some(2), 0x78 | 0x7C => Some(3), _ => None }
}
/// Fresh PSG (level off -> All), start `song`, run `frames` ticks calling `hook(frame)` before
/// each tick; returns the write log with frames relative to the start (0 = sound_bgm call).
fn run(song: u8, frames: u32, mut hook: impl FnMut(u32)) -> Vec<SndWrite> {
    snd_level(0); snd_bgm(0); snd_tick(400);   // also clears every 8-frame / error-gap window
    snd_level(2);
    snd_log_on(true);
    snd_bgm(song);
    let mut log = snd_log_take();
    let base = log.first().map(|w| w.frame).unwrap_or(0);
    for f in 0..frames { hook(f); snd_tick(1); if f % 1024 == 1023 { log.extend(snd_log_take()); } }
    log.extend(snd_log_take());
    snd_log_on(false);
    for w in &mut log { w.frame -= base; }
    log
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

    let log = run(BGM_MAIN, 200, |_| {});
    let trig = |ch: usize| -> Vec<(u32, u16)> { log.iter().filter(|w| w.off == FREQ[ch] && w.val & 0x8000 != 0).map(|w| (w.frame, w.val & 0x7FF)).collect() };
    // lead (ch1): pickup "r2 r8 a4 d5 e5" -> first note A4 at 5 eighths = 120 ticks * 0.4977 f = 60 f
    let lead: Vec<_> = trig(0).into_iter().filter(|&(_, r)| r != 0).collect();
    // (log frame 1 = music time 0: the first sound_tick after sound_bgm)
    assert_eq!(&lead[..4], &[(61, rate(69)), (73, rate(74)), (85, rate(76)), (97, rate(78))], "A4 D5 E5 | F#5 on the eighth grid");
    // gate 0.88: the 12-frame eighth A4 is silenced after round(12 * 0.88) = 11 frames
    assert!(log.iter().any(|w| w.frame == 72 && w.off == CNT[0] && w.val >> 12 == 0), "lead gate rest after 11 frames");
    // drums (ch4) start with the pickup rest: first snare at 4 eighths
    let dr = trig(3);
    assert!(dr.iter().all(|&(f, _)| f <= 1 || f >= 49), "ch4 rests through the first half bar");
    // the loop begins at bar 1 = time 96 on every channel (crash on ch4, arp on ch2, bass on ch3)
    assert!(trig(1).iter().any(|&(f, r)| f == 97 && r == rate(62)), "ch2 arp D4 at the loop start");
    assert!(trig(2).iter().any(|&(f, r)| f == 97 && r == rate(38 + 12)), "ch3 bass D2 (wave: square rate one octave up)");
    assert!(log.iter().any(|w| w.frame == 97 && w.off == 0x78 && w.val >> 8 == 0x96), "ch4 crash at the loop start");
    snd_bgm(0);
}

#[test]
fn bgm_loops_seamlessly() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for song in [BGM_MAIN, BGM_IDLE] {
        let (lp, total, _) = mus_song(song);
        let intro = total - lp;
        let log = run(song, total + lp + 10, |_| {});
        // every register write of the first loop pass repeats exactly one loop later
        let pass = |k: u32| -> Vec<(u32, u16, u16)> {
            // (wave RAM loads happen once, on the first wave note: not part of the pattern)
            log.iter().filter(|w| w.frame >= intro + k * lp + 1 && w.frame < intro + (k + 1) * lp + 1 && !(0x90..=0x9F).contains(&w.off) && w.off != 0x70)
                .map(|w| (w.frame - k * lp, w.off, w.val)).collect()
        };
        let (a, b) = (pass(0), pass(1));
        assert!(a.len() > 100, "song {song}: {} writes per loop", a.len());
        assert_eq!(a, b, "song {song}: second loop pass differs");
        // ~3 to 4 register writes per triggered note: cost stays tiny
        let per_frame = a.len() as f64 / lp as f64;
        assert!(per_frame < 4.0, "song {song}: {per_frame:.2} writes per frame");
    }
    snd_bgm(0);
}

#[test]
fn effects_steal_channels_and_bgm_is_restored() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    const REPLY: u8 = 3; const ERR: u8 = 10;
    let frames = 700;
    let reference = run(BGM_MAIN, frames, |_| {});
    // Reply (ch1 + ch2, 12 frames) during the bar-4 half note A5 (frames 383..425), then error (ch1/2/4, 14 f)
    let (p1, p2) = (390u32, 600u32);
    let test = run(BGM_MAIN, frames, |f| { if f == p1 { assert!(snd_play(REPLY)); } if f == p2 { assert!(snd_play(ERR)); } });
    let on = |log: &[SndWrite], ch: usize, from: u32, to: u32| -> Vec<SndWrite> {
        log.iter().filter(|w| chan_of(w.off) == Some(ch) && w.frame >= from && w.frame < to).copied().collect()
    };
    // ch3 is never used by effects: identical BGM writes all along
    assert_eq!(on(&test, 2, 0, frames + 1), on(&reference, 2, 0, frames + 1), "ch3 untouched");
    // ch4 is untouched by the reply, stolen by the error
    assert_eq!(on(&test, 3, 0, p2), on(&reference, 3, 0, p2), "ch4 untouched before the error");
    for (p, end, chans, sfx_rates) in [(p1, p1 + 12, vec![0usize, 1], vec![rate(86), rate(91), 0]),
                                       (p2, p2 + 14, vec![0, 1], vec![rate(45), (2048 - (131072u32 + 58) / 117) as u16, 0])] {
        for &ch in &chans {
            // while stolen: only the effect's own notes (or its rests) reach the channel
            for w in on(&test, ch, p, end) {
                if w.off == FREQ[ch] { assert!(sfx_rates.contains(&(w.val & 0x7FF)), "ch{} frame {} BGM leaked {:#x}", ch + 1, w.frame, w.val); }
            }
            // after the effect: the BGM stream is back in lockstep with the reference
            assert_eq!(on(&test, ch, end + 1, end + 60), on(&reference, ch, end + 1, end + 60), "ch{} after effect {p}", ch + 1);
            // at the hand-back frame the channel is either silent or re-triggered with the BGM's current note
            let back: Vec<_> = on(&test, ch, end, end + 1).into_iter().filter(|w| w.off == FREQ[ch]).collect();
            let last = back.last().expect("hand-back write");
            let bgm_now = reference.iter().filter(|w| w.off == FREQ[ch] && w.frame <= end).last().map(|w| w.val).unwrap();
            assert!(last.val == 0x8000 || last.val == bgm_now, "ch{} hand-back {:#x}, BGM {:#x}", ch + 1, last.val, bgm_now);
        }
    }
    // the bar-4 lead half note (A5, 48 frames) is long enough to be restored, not left silent
    let back = on(&test, 0, p1 + 12, p1 + 13).into_iter().filter(|w| w.off == FREQ[0]).last().unwrap();
    assert_eq!(back.val, 0x8000 | rate(81), "lead A5 restored after the reply");
    snd_bgm(0);
}

#[test]
fn bgm_follows_level_and_stops_cleanly() {
    let _g = SOUND_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    snd_bgm(0);
    snd_level(0); snd_bgm(BGM_MAIN);
    assert_eq!(snd_bgm_now(), 0, "Sound Off: no BGM");
    snd_level(1); snd_bgm(BGM_MAIN);
    assert_eq!(snd_bgm_now(), BGM_MAIN, "Quiet + Music on: BGM plays");
    assert_eq!(snd_reg(0x80) & 0xFF00, 0xFF00, "all four PSG channels routed L+R");
    snd_tick(300);
    snd_level(0);
    assert_eq!((snd_bgm_now(), snd_reg(0x84)), (0, 0), "Off powers down and stops the BGM");
    snd_level(2); snd_bgm(BGM_IDLE); snd_tick(500);
    snd_bgm(0);
    assert_eq!(snd_reg(0x62) >> 12, 0, "ch1 silent"); assert_eq!(snd_reg(0x68) >> 12, 0, "ch2 silent");
    assert_eq!(snd_reg(0x70) & 0x80, 0, "ch3 off"); assert_eq!(snd_reg(0x78) >> 12, 0, "ch4 silent");
    snd_tick(100);
    assert_eq!(snd_reg(0x70) & 0x80, 0, "stays off");
    snd_level(0);
}
