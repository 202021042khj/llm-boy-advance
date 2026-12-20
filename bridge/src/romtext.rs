//! FFI to the host-compiled ROM text code (feature "romtext", rom/text-host/text_host.c).
extern "C" {
    fn th_fit_line(s: *const u8, len: u32, cut: u8, avail: i32, at_break: i32, line_end: *mut u32, next: *mut u32) -> i32;
    fn th_cp_width(cp: u32, cut: u8) -> i32;
    fn th_gid(cp: u32) -> u16;
    fn th_class(cp: u32) -> u8;
    fn th_kinsoku(cp: u32) -> u8;
    fn th_font_hash() -> u32;
}
/// ROM `text_fit_line` on `s` (byte offsets). Returns (line_end, next, hard_break).
pub fn fit_line(s: &[u8], cut: u8, avail: i32, at_break: bool) -> (usize, usize, bool) {
    let (mut le, mut nx) = (0u32, 0u32);
    let hard = unsafe { th_fit_line(s.as_ptr(), s.len() as u32, cut, avail, at_break as i32, &mut le, &mut nx) };
    (le as usize, nx as usize, hard != 0)
}
pub fn cp_width(cp: u32, cut: u8) -> i32 { unsafe { th_cp_width(cp, cut) } }
pub fn gid(cp: u32) -> u16 { unsafe { th_gid(cp) } }
pub fn class(cp: u32) -> u8 { unsafe { th_class(cp) } }
pub fn kinsoku(cp: u32) -> u8 { unsafe { th_kinsoku(cp) } }
pub fn font_hash() -> u32 { unsafe { th_font_hash() } }

extern "C" {
    fn th_hangul_type(keys: *const u32, n: i32, out: *mut u8) -> i32;
    fn th_kana_modify(cp: u32, m: u8) -> u32;
}
/// ROM 두벌식 automaton: type `keys` (jamo chars; '\u{8}' = backspace), return the text.
pub fn hangul_type(keys: &str) -> String {
    let k: Vec<u32> = keys.chars().map(|c| c as u32).collect();
    let mut out = vec![0u8; k.len() * 4 + 8];
    let n = unsafe { th_hangul_type(k.as_ptr(), k.len() as i32, out.as_mut_ptr()) };
    String::from_utf8(out[..n as usize].to_vec()).unwrap()
}
pub fn kana_modify(c: char, m: u8) -> char { char::from_u32(unsafe { th_kana_modify(c as u32, m) }).unwrap() }

// ---- M7 ROM sound effects (rom/src/core/sound.c, host registers)
extern "C" {
    fn th_snd_level(l: u8);
    fn th_snd_play(id: u8) -> i32;
    fn th_snd_tick(n: u32);
    fn th_snd_approval_repeat(arm: i32);
    fn th_snd_stats(out: *mut u16);
    fn th_snd_reg(addr: u32) -> u16;
}
/// The ROM sound module is one global state machine: callers serialize through this lock.
pub static SOUND_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
pub fn snd_level(l: u8) { unsafe { th_snd_level(l) } }
pub fn snd_play(id: u8) -> bool { unsafe { th_snd_play(id) != 0 } }
pub fn snd_tick(n: u32) { unsafe { th_snd_tick(n) } }
pub fn snd_approval_repeat(arm: bool) { unsafe { th_snd_approval_repeat(arm as i32) } }
/// (last_id, played, suppressed, register triggers)
pub fn snd_stats() -> (u16, u16, u16, u16) { let mut o = [0u16; 4]; unsafe { th_snd_stats(o.as_mut_ptr()) }; (o[0], o[1], o[2], o[3]) }
pub fn snd_reg(addr: u32) -> u16 { unsafe { th_snd_reg(addr) } }

// ---- M7+ BGM sequencer + PSG register write log
extern "C" {
    fn th_snd_bgm(song: u8);
    fn th_snd_bgm_now() -> u32;
    fn th_snd_log_on(on: i32);
    fn th_snd_log_take(frame: *mut u32, off: *mut u16, val: *mut u16, max: u32) -> u32;
    fn th_mus_song(id: u32, loop_f: *mut u32, total_f: *mut u32) -> u32;
}
/// BGM ids (rom/gen/music_data.h, file order of assets/music/*.mml).
pub const BGM_IDLE: u8 = 1;
pub const BGM_MAIN: u8 = 2;
pub fn snd_bgm(song: u8) { unsafe { th_snd_bgm(song) } }
pub fn snd_bgm_now() -> u8 { unsafe { th_snd_bgm_now() as u8 } }
/// Start (or stop) logging every PSG register write; clears the log.
pub fn snd_log_on(on: bool) { unsafe { th_snd_log_on(on as i32); th_snd_pcm_clear() } }
/// One logged register write: frame number (sound_tick count), offset from 0x04000000, value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SndWrite { pub frame: u32, pub off: u16, pub val: u16 }
/// Drain the write log (call at least every ~4000 frames while logging).
pub fn snd_log_take() -> Vec<SndWrite> {
    let max = 65536usize;
    let (mut f, mut o, mut v) = (vec![0u32; max], vec![0u16; max], vec![0u16; max]);
    let n = unsafe { th_snd_log_take(f.as_mut_ptr(), o.as_mut_ptr(), v.as_mut_ptr(), max as u32) } as usize;
    (0..n).map(|i| SndWrite { frame: f[i], off: o[i], val: v[i] }).collect()
}
// ---- M7+ DirectSound BGM mixer output
extern "C" {
    fn th_snd_pcm_clear();
    fn th_snd_pcm_take(out: *mut i8, max: u32) -> u32;
    fn th_snd_ds_info(out: *mut u32);
}
/// Drop the logged mixer output (it is collected only while `snd_log_on(true)`).
pub fn snd_pcm_clear() { unsafe { th_snd_pcm_clear() } }
/// Drain the logged DirectSound mixer output: `samples_per_frame` 8-bit samples per sound_tick
/// (zeros while the DirectSound path is off). Call at least every ~8000 frames.
pub fn snd_pcm_take() -> Vec<i8> {
    let mut v = vec![0i8; 224 * 8192];
    let n = unsafe { th_snd_pcm_take(v.as_mut_ptr(), v.len() as u32) } as usize;
    v.truncate(n);
    v
}
/// DirectSound facts: (mix rate Hz, samples per frame, sample voices, DirectSound on, voices max).
pub fn snd_ds_info() -> (u32, u32, u32, bool, u32) { let mut o = [0u32; 5]; unsafe { th_snd_ds_info(o.as_mut_ptr()) }; (o[0], o[1], o[2], o[3] != 0, o[4]) }
/// (loop frames, total frames) of a BGM song, and the BGM_COUNT.
pub fn mus_song(id: u8) -> (u32, u32, u32) { let (mut l, mut t) = (0u32, 0u32); let c = unsafe { th_mus_song(id as u32, &mut l, &mut t) }; (l, t, c) }
