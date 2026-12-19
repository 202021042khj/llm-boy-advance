//! ROM font metrics (bridge/assets/font_metrics.bin, exported from the ROM text code by
//! `examples/dump_font_metrics.rs`). Same font as rom/gen (checked by font_hash).
pub const FONT_G7: u8 = 0;
pub const FONT_G9: u8 = 1;
pub const FONT_G11: u8 = 2;
pub const FONT_MONO7: u8 = 3;
pub const FONT_MONO9: u8 = 4;

pub const LBC_LATIN: u8 = 0;
pub const LBC_SPACE: u8 = 1;
pub const LBC_HANGUL: u8 = 2;
pub const LBC_CJK: u8 = 3;
pub const LBC_PUNCT: u8 = 4;
pub const LBC_SYMBOL: u8 = 5;
pub const KINSOKU_NO_START: u8 = 1;
pub const KINSOKU_NO_END: u8 = 2;

static BIN: &[u8] = include_bytes!("../../assets/font_metrics.bin");
const HDR: usize = 10;
const REC: usize = 7;

pub fn font_hash() -> u32 { u32::from_le_bytes([BIN[6], BIN[7], BIN[8], BIN[9]]) }

#[inline]
fn rec(cp: u32) -> &'static [u8] {
    let i = if cp < 0x10000 { cp as usize } else { 0x10000 };
    &BIN[HDR + i * REC..HDR + (i + 1) * REC]
}
/// Advance in px (control chars 0, unknown cps = tofu width), like ROM `text_cp_width`.
pub fn width(cp: u32, cut: u8) -> i32 { rec(cp)[cut as usize] as i32 }
pub fn class(cp: u32) -> u8 { rec(cp)[5] }
pub fn kinsoku(cp: u32) -> u8 { rec(cp)[6] & 3 }
/// The body font has a glyph for `cp` (otherwise the ROM draws tofu).
pub fn covered(cp: u32) -> bool { cp == '\n' as u32 || rec(cp)[6] & 0x80 != 0 }

pub fn str_width(s: &str, cut: u8) -> i32 { s.chars().map(|c| width(c as u32, cut)).sum() }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_and_sample() {
        assert_eq!(&BIN[..6], b"LBAFM\x01");
        assert_eq!(BIN.len(), HDR + 0x10001 * REC);
        assert_eq!(width(0xAC00, FONT_G9), 10);
        assert!(covered('A' as u32) && covered(0x3042) && !covered(0x1F600));
    }
}
