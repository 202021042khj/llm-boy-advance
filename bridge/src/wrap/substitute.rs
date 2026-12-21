//! Display substitution (spec §5.8.2). Applied to the display copy only; the raw text stays
//! in history. Per character, after NFC:
//!   1 NFC  2 drop invisible/format chars, tab → 2 spaces, C0/C1/DEL → `\xNN`
//!   3 covered → as is
//!   4 NFKC fallback (per character) when every resulting char is covered (ｶﾞ → ガ, ① → 1, ㈱ → (株))
//!   5 kanji variant table (𠮟→叱, 塡→填, 剝→剥, 頰→頬 + Unihan kSemanticVariant/kZVariant)
//!   6 ui_lang = ko and a Unihan kHangul reading → the Hangul reading; else `〓`
//!   7 emoji → `?`
//!   8 conjoining jamo that did not compose → compatibility jamo, else `〓`
//!   9 anything else → `〓`; more than 3 substitutions in one line append ` ≈` (loss marker)
use super::metrics::covered;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;
use unicode_normalization::UnicodeNormalization;

pub const GETA: char = '\u{3013}';
pub const LOSS: char = '\u{2248}';
/// ROM UI language for step 6 (0 ko, 1 en, 2 ja). Set from CAPS by the chat engine.
pub static UI_LANG: AtomicU8 = AtomicU8::new(1);
pub fn set_ui_lang(l: u8) { UI_LANG.store(l, Ordering::Relaxed); #[cfg(test)] TEST_LANG.with(|c| c.set(Some(l))); }
// Unit tests run on parallel threads in one process and several set the language; a
// thread-local copy keeps each test's setting its own.
#[cfg(test)] thread_local! { static TEST_LANG: std::cell::Cell<Option<u8>> = const { std::cell::Cell::new(None) }; }
fn ui_lang() -> u8 {
    #[cfg(test)] if let Some(l) = TEST_LANG.with(|c| c.get()) { return l; }
    UI_LANG.load(Ordering::Relaxed)
}

struct Tables { var: HashMap<u32, char>, han: HashMap<u32, String>, jamo: HashMap<char, char> }
fn tables() -> &'static Tables {
    static T: OnceLock<Tables> = OnceLock::new();
    T.get_or_init(|| {
        let mut var = HashMap::new(); let mut han = HashMap::new();
        for l in include_str!("../../assets/unihan_subst.tsv").lines() {
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 3 { continue; }
            let Ok(s) = u32::from_str_radix(c[1], 16) else { continue };
            match c[0] {
                "V" => if let Some(d) = u32::from_str_radix(c[2], 16).ok().and_then(char::from_u32) { var.insert(s, d); },
                "H" => { han.insert(s, c[2].to_string()); }
                _ => {}
            }
        }
        // conjoining jamo → compatibility jamo (inverse of the compatibility jamo NFKC)
        let mut jamo = HashMap::new();
        for cj in 0x3131u32..=0x318E { let c = char::from_u32(cj).unwrap(); let d: Vec<char> = c.to_string().nfkc().collect(); if d.len() == 1 { jamo.entry(d[0]).or_insert(c); } }
        Tables { var, han, jamo }
    })
}

fn invisible(c: char) -> bool {
    matches!(c as u32, 0x200B..=0x200F | 0xFEFF | 0xFE00..=0xFE0F | 0xE0100..=0xE01EF | 0x202A..=0x202E | 0x2066..=0x2069)
}
fn emoji(c: char) -> bool { matches!(c as u32, 0x1F000..=0x1FAFF | 0x2600..=0x27BF) }
fn cjk(c: char) -> bool { matches!(c as u32, 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0x20000..=0x3FFFF) }

/// Returns true when the character was substituted (lossy).
pub fn substitute_char(c: char, out: &mut String) -> bool {
    if c == '\n' { out.push('\n'); return false; }
    if c == '\t' { out.push_str("  "); return false; }
    if c == '\r' || invisible(c) { return false; }
    if (c as u32) < 0x20 || (0x7F..=0x9F).contains(&(c as u32)) { out.push_str(&format!("\\x{:02X}", c as u32)); return false; }
    if covered(c as u32) { out.push(c); return false; }
    // 4 NFKC per character (recomposed: ｶﾞ → ガ)
    let k: String = c.to_string().nfkc().collect();
    if !k.is_empty() && k != c.to_string() && k.chars().all(|x| covered(x as u32) && x != '\n') { out.push_str(&k); return false; }
    let t = tables();
    // 5 variants
    if let Some(&d) = t.var.get(&(c as u32)) { out.push(d); return false; }
    // 6 kHangul (ko only)
    if cjk(c) {
        if ui_lang() == 0 { if let Some(h) = t.han.get(&(c as u32)) { out.push_str(h); return true; } }
        out.push(GETA); return true;
    }
    // 7 emoji
    if emoji(c) { out.push('?'); return true; }
    // 8 conjoining jamo
    if (0x1100..=0x11FF).contains(&(c as u32)) || (0xA960..=0xA97F).contains(&(c as u32)) || (0xD7B0..=0xD7FF).contains(&(c as u32)) {
        if let Some(&j) = t.jamo.get(&c) { if covered(j as u32) { out.push(j); return true; } }
    }
    out.push(GETA);
    true
}

pub fn substitute(s: &str) -> String {
    let mut n_sub = 0;
    let mut o = substitute_run(s, &mut n_sub);
    if n_sub > 3 { o.push(' '); o.push(LOSS); }
    o
}

fn halfwidth_kana(c: char) -> bool { (0xFF61..=0xFF9F).contains(&(c as u32)) }

/// Streaming form: `n_sub` carries the substitution count of the open line across calls; the
/// ` ≈` marker is emitted at each '\n' (and by the caller at the end) when a line had > 3.
pub fn substitute_run(s: &str, n_sub: &mut u32) -> String {
    let mut o = String::with_capacity(s.len());
    // 4 (run level): halfwidth katakana + ﾞ/ﾟ must be NFKC'd together, then recomposed (ｶﾞ → ガ)
    let pre: String = if s.chars().any(halfwidth_kana) {
        let mut t = String::with_capacity(s.len());
        let mut run = String::new();
        for c in s.chars() {
            if halfwidth_kana(c) { run.push(c); continue; }
            if !run.is_empty() { t.extend(run.nfkc().nfc()); run.clear(); }
            t.push(c);
        }
        if !run.is_empty() { t.extend(run.nfkc().nfc()); }
        t
    } else { s.to_string() };
    for c in pre.nfc() {
        if c == '\n' { if *n_sub > 3 { o.push(' '); o.push(LOSS); } *n_sub = 0; }
        if substitute_char(c, &mut o) { *n_sub += 1; }
    }
    o
}

/// Split point for streaming: chunk text that may still combine with what follows (a trailing
/// halfwidth-kana run, or a trailing char that NFC could compose with the next one) is held back.
pub fn hold_back(s: &str) -> usize {
    let mut cut = s.len();
    for (i, c) in s.char_indices().rev() {
        if halfwidth_kana(c) || (0x1100..=0x11FF).contains(&(c as u32)) { cut = i; } else { break; }
    }
    cut
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn steps() {
        set_ui_lang(1);
        assert_eq!(substitute("ｶﾞｷﾞ"), "ガギ");                       // 4 NFKC + recomposition
        assert_eq!(substitute("①"), "1");
        assert_eq!(substitute("㈱"), "(株)");
        assert_eq!(substitute("ﬁ"), "fi");
        assert_eq!(substitute("𠮟る"), "叱る");                         // 5 variants
        assert_eq!(substitute("塡剝頰"), "填剥頬");
        assert_eq!(substitute("a\u{200B}b"), "ab");                     // 2 invisible
        assert_eq!(substitute("x\u{1F600}"), "x?");                      // 7 emoji
        assert_eq!(substitute("\u{1100}"), "ㄱ");                        // 8 lone conjoining jamo
        assert_eq!(substitute("\u{1100}\u{1161}"), "가");                // NFC composes
        assert_eq!(substitute("café"), "café");                          // NFC, covered
        assert_eq!(substitute("हिन्दी"), "〓〓〓〓〓〓 ≈");                 // 9 + loss marker
    }
    #[test]
    fn khangul_only_for_ko() {
        // find an uncovered ideograph that has a kHangul reading in the table
        let t = tables();
        // HashMap order is random per run: pick, deterministically, the lowest code point that is
        // not already resolved by an earlier step (e.g. a compatibility ideograph whose NFKC form is
        // a covered kanji), so the test really exercises step 6.
        let mut cps: Vec<u32> = t.han.keys().copied().collect(); cps.sort();
        let cp = cps.into_iter().find(|&cp| { let c = char::from_u32(cp).unwrap();
            !covered(cp) && c.to_string().nfkc().collect::<String>() == c.to_string() }).expect("kHangul rows");
        let (c, h) = (char::from_u32(cp).unwrap(), &t.han[&cp]);
        set_ui_lang(0); let ko = substitute(&c.to_string());
        set_ui_lang(2); let ja = substitute(&c.to_string());
        set_ui_lang(1);
        assert_eq!(&ko, h);
        assert_eq!(ja, "〓");
    }
}
