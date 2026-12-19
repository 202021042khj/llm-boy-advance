//! Chrome-lookalike neutralization (spec §10.9.5 #5, E-13). The ROM draws sheets and
//! status glyphs only from message types; text that imitates them is rewritten:
//! block elements U+2580–259F and `▌ ◆ ◌ ⏸ ◼ ›` anywhere, `$ ! ±` at a paragraph start.
fn map(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{2580}'..='\u{259F}' => "#",
        '◆' => "*", '◌' => "o", '⏸' => "||", '◼' => "#", '›' => ">",
        _ => return None,
    })
}

/// `at_para_start`: true when `s` begins a paragraph (start of block or after '\n').
pub fn neutralize(s: &str, mut at_para_start: bool) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        if at_para_start && c != ' ' {
            match c { '$' => { o.push('＄'); at_para_start = false; continue; } '!' => { o.push('！'); at_para_start = false; continue; }
                '±' => { o.push_str("+-"); at_para_start = false; continue; } _ => {} }
        }
        if let Some(r) = map(c) { o.push_str(r); } else { o.push(c); }
        if c == '\n' { at_para_start = true; } else if c != ' ' { at_para_start = false; }
    }
    o
}
