//! Display pipeline for text sent to the ROM (spec §10.2): redact → substitute →
//! neutralize → wrap. The order is fixed and tested (`pipeline_order`).
pub mod breaker;
pub mod metrics;
pub mod neutralize;
pub mod stream;
pub mod substitute;

use crate::security::redact::{redact, StreamRedactor};
pub use stream::{Append, StreamWrapper};

/// Whole-text display transform (no wrap).
pub fn display_text(raw: &str, known: &[String]) -> String {
    neutralize::neutralize(&substitute::substitute(&redact(raw, known)), true)
}

/// Batch: display lines for a complete text.
pub fn display_lines(raw: &str, known: &[String], cut: u8, px: i32) -> Vec<String> {
    breaker::wrap(&display_text(raw, known), cut, px)
}

/// Streaming pipeline for one block.
pub struct DisplayStream { red: StreamRedactor, para_start: bool, pub wrap: StreamWrapper, n_sub: u32, held: String }

impl DisplayStream {
    pub fn new(known: Vec<String>, cut: u8, px: i32) -> Self {
        DisplayStream { red: StreamRedactor::new(known), para_start: true, wrap: StreamWrapper::new(cut, px), n_sub: 0, held: String::new() }
    }
    fn feed(&mut self, red: String, last: bool, out: &mut Vec<Append>) {
        let mut red = std::mem::take(&mut self.held) + &red;
        if !last { let k = substitute::hold_back(&red); self.held = red[k..].to_string(); red.truncate(k); }
        if !red.is_empty() {
            let n = neutralize::neutralize(&substitute::substitute_run(&red, &mut self.n_sub), self.para_start);
            for c in red.chars() { if c == '\n' { self.para_start = true; } else if c != ' ' { self.para_start = false; } }
            self.wrap.push(&n, out);
        }
        if last && self.n_sub > 3 { self.n_sub = 0; self.wrap.push(" \u{2248}", out); }
    }
    pub fn push(&mut self, raw: &str, out: &mut Vec<Append>) { let r = self.red.push(raw); self.feed(r, false, out); }
    pub fn finish(&mut self, out: &mut Vec<Append>) { let r = self.red.finish(); self.feed(r, true, out); self.wrap.finish(out); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pipeline_order() {
        // redact first: a key containing chrome glyph-free text is masked before neutralize/wrap
        let s = display_text("› key sk-proj-ABCDEFGHIJKLMNOPQRSTUVWX \u{200B}😀 ▌", &[]);
        assert_eq!(s, "> key [REDACTED:openai] ? #");
        // substitute before neutralize: `$` at paragraph start after an invisible char is still neutralized
        assert_eq!(display_text("\u{200B}$ rm -rf /", &[]), "＄ rm -rf /");
        assert_eq!(display_text("a\tb\u{7}", &[]), "a  b\\x07");
    }
    #[test]
    fn stream_equals_batch_any_chunking() {
        let texts = [
            "parse()가 루프마다 Vec을 새로 만들어서 느려요. 밖으로 빼면 한 번으로 끝납니다. Hoisting the buffer out of the loop removes one allocation per line.",
            "この関数、なんでこんなに遅いの？「速度」は。っぽい。……ありがとう！ src/very/long/path/to/some/module/file_name.rs?x=1&y=2",
            "line one\nline two\n\n  indented   spaces   here and a veryveryveryveryveryveryveryveryveryverylongwordthatmustbreak",
        ];
        for t in texts {
            for cut in [0u8, 1, 2] {
                let batch = display_lines(t, &[], cut, breaker::TEXT_PX);
                let cs: Vec<char> = t.chars().collect();
                for step in [1usize, 2, 3, 5, 8, 13, 1000] {
                    let mut ds = DisplayStream::new(vec![], cut, breaker::TEXT_PX);
                    let mut out = vec![];
                    for ch in cs.chunks(step) { ds.push(&ch.iter().collect::<String>(), &mut out); }
                    ds.finish(&mut out);
                    let lines = stream::lines_of(&out);
                    assert_eq!(lines, batch, "cut {cut} step {step}: {t}");
                    for l in &lines { assert!(metrics::str_width(l, cut) <= breaker::TEXT_PX); }
                }
            }
        }
    }
}
