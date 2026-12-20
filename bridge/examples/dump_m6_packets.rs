//! M6 golden fixtures: KANJI_CANDIDATES packets from the real converter (hex per line:
//! `<type> <hex payload>`). Usage: dump_m6_packets <qid> <reading> [seg] [page]
use lba_bridge::ime_ja::{dict::JaDict, ImeJa};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let qid: u8 = a[1].parse().unwrap();
    let reading = &a[2];
    let seg: u8 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let page: u8 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
    let d = JaDict::load(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ja_dict.bin"))).unwrap();
    let mut ime = ImeJa::with_dict(d, None);
    let mut q = vec![qid, if seg > 0 { 2 } else { 0 }, seg, page]; q.extend_from_slice(reading.as_bytes());
    for (t, b) in ime.on_query(&q) {
        let (.., c) = lba_bridge::ime_ja::decode_candidates(&b).unwrap();
        eprintln!("{:?}", c.iter().map(|x| format!("{}({})", x.surface, x.consumed)).collect::<Vec<_>>());
        println!("{t} {}", b.iter().map(|x| format!("{x:02x}")).collect::<String>());
    }
}
