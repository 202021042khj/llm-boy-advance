//! Line breaker: exact port of ROM `text_fit_line` / `can_break_between`
//! (rom/src/text/text.c). Equivalence is enforced by the T4 tests against the ROM
//! C code compiled for the host (tests/wrap_t4.rs, feature "romtext").
use super::metrics::*;

/// Chat text width in px (ROM design pass 2 bubbles; the ROM also sends it in HELLO/CAPS).
pub const TEXT_PX: i32 = 198;

pub fn can_break_between(a: char, b: char) -> bool {
    if a == ' ' { return true; }
    let (ca, cb) = (class(a as u32), class(b as u32));
    if ca != LBC_CJK && cb != LBC_CJK { return a == '/' && cb != LBC_SPACE; }
    if kinsoku(b as u32) & KINSOKU_NO_START != 0 { return false; }
    if kinsoku(a as u32) & KINSOKU_NO_END != 0 { return false; }
    if b == ' ' { return false; }
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fit {
    /// End of the drawn part (byte offset into the slice).
    pub line_end: usize,
    /// Where the next line starts.
    pub next: usize,
    /// Ended at '\n'.
    pub hard: bool,
    /// Slice ended before the line overflowed (no break decided).
    pub open: bool,
    /// Last break opportunity seen (byte offset), if any.
    pub last_break: Option<usize>,
    /// Pixel width of s[..line_end] when `open`.
    pub width: i32,
}

/// Port of `text_fit_line(s, end, cut, avail, at_break)`.
pub fn fit_line(s: &str, cut: u8, avail: i32, at_break: bool) -> Fit {
    let mut last_break: Option<usize> = if at_break { Some(0) } else { None };
    let mut prev = '\0';
    let mut w = 0;
    for (p, cp) in s.char_indices() {
        let q = p + cp.len_utf8();
        if cp == '\n' { return Fit { line_end: p, next: q, hard: true, open: false, last_break, width: w }; }
        if p > 0 && can_break_between(prev, cp) { last_break = Some(p); }
        let cw = width(cp as u32, cut);
        if w + cw > avail && (p > 0 || at_break) {
            let mut brk = last_break.unwrap_or(p);
            if brk == 0 && !at_break { brk = p; }
            let line_end = brk;
            let b = s.as_bytes();
            while brk < b.len() && b[brk] == b' ' { brk += 1; }
            return Fit { line_end, next: brk, hard: false, open: false, last_break, width: w };
        }
        w += cw;
        prev = cp;
    }
    Fit { line_end: s.len(), next: s.len(), hard: false, open: true, last_break, width: w }
}

/// Batch wrap of a paragraph block into lines, the way the ROM chat log lays out a
/// fresh block (each line starts at the text column, at_break = false).
pub fn wrap(s: &str, cut: u8, px: i32) -> Vec<String> {
    let mut out = Vec::new();
    let mut p = 0;
    if s.is_empty() { return out; }
    while p < s.len() {
        let f = fit_line(&s[p..], cut, px, false);
        out.push(s[p..p + f.line_end].to_string());
        if f.next == 0 { break; }
        p += f.next;
        if f.hard && p == s.len() { out.push(String::new()); }
    }
    out
}
