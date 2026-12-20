//! M6 criterion 1: top-1 accuracy on tests/m6/ja_standard50.tsv and conversion latency.
//! cargo run --release --example ime_eval [-- dict tsv]
use lba_bridge::ime_ja::{dict::JaDict, Converter, UserDict};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let dp = a.get(1).cloned().unwrap_or_else(|| format!("{root}/bridge/assets/ja_dict.bin"));
    let tp = a.get(2).cloned().unwrap_or_else(|| format!("{root}/tests/m6/ja_standard50.tsv"));
    let t0 = std::time::Instant::now();
    let d = JaDict::load(std::path::Path::new(&dp)).expect("dict");
    println!("dict {} B, {} entries, load {:.1} ms", d.size(), d.n_entries, t0.elapsed().as_secs_f64() * 1e3);
    let c = Converter { dict: d, user: UserDict::default() };
    let rows: Vec<(String, String)> = std::fs::read_to_string(&tp).unwrap().lines().filter(|l| !l.starts_with('#') && !l.is_empty()).map(|l| { let (a, b) = l.split_once('\t').unwrap(); (a.into(), b.into()) }).collect();
    let (mut ok, mut lat) = (0, vec![]);
    for (r, want) in &rows {
        let t = std::time::Instant::now();
        let (cands, auto) = c.candidates(r, 0, false);
        lat.push(t.elapsed().as_secs_f64() * 1e3);
        let top = cands.first().map(|c| c.surface.clone()).unwrap_or_default();
        let hit = &top == want; if hit { ok += 1; }
        println!("{} {r} → {top}{} (seg {auto})", if hit { "OK " } else { "NG " }, if hit { String::new() } else { format!("   want {want}") });
    }
    // latency over many readings (each standard reading + its prefixes)
    for (r, _) in &rows { let ch: Vec<char> = r.chars().collect(); for k in 1..=ch.len() { let s: String = ch[..k].iter().collect(); let t = std::time::Instant::now(); let _ = c.candidates(&s, 0, false); lat.push(t.elapsed().as_secs_f64() * 1e3); } }
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let p = |q: f64| lat[((lat.len() as f64 - 1.0) * q) as usize];
    println!("top1 {ok}/{} = {:.0}%  latency n={} p50 {:.2} ms p95 {:.2} ms max {:.2} ms", rows.len(), ok as f64 * 100.0 / rows.len() as f64, lat.len(), p(0.5), p(0.95), lat[lat.len() - 1]);
}
