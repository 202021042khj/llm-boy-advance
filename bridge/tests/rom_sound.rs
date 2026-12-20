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
    snd_level(2); snd_tick(200);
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
    snd_level(1); snd_tick(700);
    let p = |_: ()| snd_stats().1;
    assert!(snd_play(APPR)); snd_approval_repeat(true);
    let a = p(()); snd_tick(599); assert_eq!(p(()), a); snd_tick(2); assert_eq!(p(()), a + 1, "repeat at 10 s");
    snd_tick(1200); assert_eq!(p(()), a + 1, "only once");
    snd_tick(20); assert!(snd_play(APPR)); snd_approval_repeat(true); snd_tick(100); snd_approval_repeat(false);
    let b = p(()); snd_tick(800); assert_eq!(p(()), b, "closed sheet: no repeat");
}
