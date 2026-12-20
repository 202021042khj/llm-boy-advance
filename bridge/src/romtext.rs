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
