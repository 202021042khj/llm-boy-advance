//! Replays fuzzer findings (tests/fuzz-regressions/*) through the same scenario as the
//! cargo-fuzz target `link_exactly_once`.
// Needs the host-compiled C link layer (feature "romsim", a C compiler): skipped otherwise.
#![cfg(feature = "romsim")]
use lba_bridge::romsim::{exactly_once, ByteSrc};

#[test]
fn replay_fuzz_regressions() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fuzz-regressions");
    let mut n = 0;
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let data = std::fs::read(&p).unwrap();
        if data.len() < 4 {
            continue;
        }
        let seed = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let rest = &data[4..];
        let frames = (rest.len() as u32 * 2).clamp(60, 900);
        let mut src = ByteSrc::Data(rest, 0);
        if let Err(e) = exactly_once(&mut src, seed, frames, 48) {
            panic!("{}: {e}", p.display());
        }
        n += 1;
    }
    println!("replayed {n} inputs");
}
