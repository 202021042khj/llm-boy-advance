//! Streaming wrapper (spec §8.8.4 "스트리밍 줄바꿈"): text after the last break
//! opportunity of the open line is held until it is decided, so text already sent is
//! never moved to the next line. Output lines are identical to `breaker::wrap` on the
//! concatenated text, for any chunking (tests).
use super::breaker::fit_line;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Append { pub line_idx: u16, pub byte_off: u8, pub text: String, pub complete: bool }

#[derive(Debug, Clone)]
pub struct StreamWrapper { cut: u8, px: i32, line_idx: u16, sent: String, pending: String, skip_spaces: bool, any: bool }

impl StreamWrapper {
    pub fn new(cut: u8, px: i32) -> Self { StreamWrapper { cut, px, line_idx: 0, sent: String::new(), pending: String::new(), skip_spaces: false, any: false } }
    pub fn line_idx(&self) -> u16 { self.line_idx }
    pub fn lines_started(&self) -> u16 { self.line_idx + if self.sent.is_empty() && self.pending.is_empty() { 0 } else { 1 } }

    pub fn push(&mut self, text: &str, out: &mut Vec<Append>) {
        let mut t = text;
        if self.skip_spaces { t = t.trim_start_matches(' '); if t.is_empty() { return; } self.skip_spaces = false; }
        self.pending.push_str(t);
        self.any = true;
        self.run(false, out);
    }

    pub fn finish(&mut self, out: &mut Vec<Append>) {
        self.run(true, out);
        self.pending.clear();
    }

    fn run(&mut self, last: bool, out: &mut Vec<Append>) {
        loop {
            let cur = format!("{}{}", self.sent, self.pending);
            if cur.is_empty() { return; }
            let f = fit_line(&cur, self.cut, self.px, false);
            let off = self.sent.len();
            if !f.open {
                debug_assert!(f.line_end >= off, "sent text would move");
                out.push(Append { line_idx: self.line_idx, byte_off: off as u8, text: cur[off..f.line_end].to_string(), complete: true });
                self.line_idx += 1;
                self.sent.clear();
                self.pending = cur[f.next..].to_string();
                self.skip_spaces = !f.hard && self.pending.is_empty();
                if f.hard && self.pending.is_empty() && last { return; }
                continue;
            }
            let to = if last { cur.len() } else { f.last_break.unwrap_or(0).max(off) };
            if to > off || last {
                out.push(Append { line_idx: self.line_idx, byte_off: off as u8, text: cur[off..to].to_string(), complete: last });
                if last { self.line_idx += 1; self.sent.clear(); self.pending.clear(); return; }
                self.sent = cur[..to].to_string();
                self.pending = cur[to..].to_string();
            }
            return;
        }
    }
}

/// Collapse appends into whole lines (tests, HIST storage).
pub fn lines_of(apps: &[Append]) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for a in apps {
        while v.len() <= a.line_idx as usize { v.push(String::new()); }
        let l = &mut v[a.line_idx as usize];
        assert_eq!(l.len(), a.byte_off as usize, "byte_off mismatch");
        l.push_str(&a.text);
    }
    v
}
