//! Display substitution (spec §5.8.2, M4 subset). Applied to the display copy only;
//! the raw text stays in history. NFKC fallback, variant tables and kHangul readings
//! are M6 scope; here: strip invisible/format chars, tabs, controls, then
//! uncovered glyphs -> `?` (emoji) or `〓`.
use super::metrics::covered;

pub const GETA: char = '\u{3013}';

fn invisible(c: char) -> bool {
    matches!(c as u32, 0x200B..=0x200F | 0xFEFF | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x202A..=0x202E | 0x2066..=0x2069)
}
fn emoji(c: char) -> bool { matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF) }

pub fn substitute_char(c: char, out: &mut String) {
    if c == '\n' { out.push('\n'); return; }
    if c == '\t' { out.push_str("  "); return; }
    if invisible(c) { return; }
    if (c as u32) < 0x20 || (0x7F..=0x9F).contains(&(c as u32)) { out.push_str(&format!("\\x{:02X}", c as u32)); return; }
    if covered(c as u32) { out.push(c); return; }
    if c == '\r' { return; }
    out.push(if emoji(c) { '?' } else { GETA });
}

pub fn substitute(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() { if c != '\r' { substitute_char(c, &mut o); } }
    o
}
