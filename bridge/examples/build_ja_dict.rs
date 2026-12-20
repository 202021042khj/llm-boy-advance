//! Build bridge/assets/ja_dict.bin from a Mozc dictionary_oss checkout (spec §5.10.3).
//! Usage: cargo run --release --example build_ja_dict -- <mozc dictionary_oss dir> [out]
use lba_bridge::ime_ja::build::{build, BuildOpts};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(a.get(1).cloned().unwrap_or_else(|| "../tools/mozc-dict".into()));
    let out = std::path::PathBuf::from(a.get(2).cloned().unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ja_dict.bin").into()));
    let t = std::time::Instant::now();
    let mut o = BuildOpts::default();
    if let Some(v) = std::env::var("LBA_DICT_MAX_COST").ok().and_then(|v| v.parse().ok()) { o.max_cost = v; }
    if let Some(v) = std::env::var("LBA_DICT_MAX_READING").ok().and_then(|v| v.parse().ok()) { o.max_reading_chars = v; }
    if let Some(v) = std::env::var("LBA_DICT_MAX_PER").ok().and_then(|v| v.parse().ok()) { o.max_per_reading = v; }
    if let Some(v) = std::env::var("LBA_DICT_KATA_MIN").ok().and_then(|v| v.parse().ok()) { o.drop_kata_only_min = v; }
    println!("opts: max_cost {} max_reading {} max_per {} qstep {}", o.max_cost, o.max_reading_chars, o.max_per_reading, o.qstep);
    match build(&dir, &o) {
        Ok((bytes, rep)) => {
            std::fs::write(&out, &bytes).expect("write");
            println!("{rep:?}\nwrote {} ({:.2} MB) in {:.1}s", out.display(), bytes.len() as f64 / 1048576.0, t.elapsed().as_secs_f64());
        }
        Err(e) => { eprintln!("build_ja_dict: {e}"); std::process::exit(1); }
    }
}
