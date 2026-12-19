//! M4 criterion 2 (T4): line-break equivalence. Rust `wrap::breaker` vs the ROM's own
//! `text_fit_line` (rom/src/text/text.c, kinsoku.c, glyph tables) compiled for the host.
//! Run: cargo test --features romtext --test wrap_t4
#![cfg(feature = "romtext")]
use lba_bridge::romtext;
use lba_bridge::wrap::{self, breaker, metrics};

/// The ROM chat-log layout of a fresh block: repeated text_fit_line from the text column.
fn rom_wrap(s: &str, cut: u8, px: i32) -> Vec<String> {
    let b = s.as_bytes();
    let mut out = vec![];
    let mut p = 0;
    while p < b.len() {
        let (le, nx, hard) = romtext::fit_line(&b[p..], cut, px, false);
        out.push(String::from_utf8(b[p..p + le].to_vec()).unwrap());
        if nx == 0 { break; }
        p += nx;
        if hard && p == b.len() { out.push(String::new()); }
    }
    out
}

fn fixtures() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/wrap");
    let mut v: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    v.sort();
    v.into_iter().map(|p| (p.file_name().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap())).collect()
}

#[test]
fn metrics_table_matches_rom() {
    assert_eq!(metrics::font_hash(), romtext::font_hash(), "font_metrics.bin is stale: cargo run --features romtext --example dump_font_metrics");
    let mut bad = 0;
    for cp in (0..0x10000u32).filter(|c| !(0xD800..0xE000).contains(c)) {
        for cut in 0..5u8 { if metrics::width(cp, cut) != romtext::cp_width(cp, cut) { bad += 1; } }
        if metrics::class(cp) != romtext::class(cp) || metrics::kinsoku(cp) != (romtext::kinsoku(cp) & 3) { bad += 1; }
    }
    assert_eq!(bad, 0);
}

#[test]
fn t4_line_break_equivalence() {
    let mut cases = 0; let mut lines = 0;
    for (name, raw) in fixtures() {
        let text = wrap::display_text(raw.trim_end_matches('\n'), &[]);
        for cut in [metrics::FONT_G7, metrics::FONT_G9, metrics::FONT_G11] {
            for px in [breaker::TEXT_PX, 160, 101, 57, 23] {
                let r = breaker::wrap(&text, cut, px);
                let c = rom_wrap(&text, cut, px);
                assert_eq!(r, c, "{name} cut {cut} px {px}");
                cases += 1; lines += r.len();
            }
        }
    }
    eprintln!("T4: {cases} fixture×cut×width cases, {lines} lines, all equal");
}

#[test]
fn t4_kinsoku_examples() {
    // 」。っ never start a line (push-out), unless the no-break run is longer than the line (forced break, spec 5.9)
    let text = "あいうえおかきくけこさしすせそたちつてとなにぬねのはひふへほまみむめもやゆよ「らりるれろ」。っわをん";
    for px in 40..=222 {
        for cut in [0u8, 1, 2] {
            let l = breaker::wrap(text, cut, px);
            assert_eq!(l, rom_wrap(text, cut, px));
            for line in &l[1..] {
                let f = line.chars().next().unwrap();
                assert!(!"」。っ".contains(f) || line.chars().count() == 1 || px < 64, "px {px} cut {cut}: line starts with {f}: {l:?}");
            }
        }
    }
}

#[test]
fn t4_streaming_equivalence_with_rom() {
    use wrap::DisplayStream;
    for (name, raw) in fixtures() {
        let text = raw.trim_end_matches('\n');
        let rom = rom_wrap(&wrap::display_text(text, &[]), 1, breaker::TEXT_PX);
        let cs: Vec<char> = text.chars().collect();
        for step in [1usize, 4, 7, 31] {
            let mut ds = DisplayStream::new(vec![], 1, breaker::TEXT_PX);
            let mut out = vec![];
            for ch in cs.chunks(step) { ds.push(&ch.iter().collect::<String>(), &mut out); }
            ds.finish(&mut out);
            assert_eq!(wrap::stream::lines_of(&out), rom, "{name} step {step}");
        }
    }
}
