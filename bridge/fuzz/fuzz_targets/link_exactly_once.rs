//! T5 (spec §11.6, M3 criterion 1): the host-compiled ROM link layer (C) against the
//! Rust host, with fuzzer-chosen traffic and faults (bit flips, word deletion and
//! duplication, 0xFFFFFFFF bursts). Invariant: every delivered message is intact,
//! delivered exactly once and in order; without a session reset all are delivered.
//! Any violation panics (libFuzzer reports it as a crash).
#![no_main]
use lba_bridge::romsim::{exactly_once, ByteSrc};
use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    if data.len() < 4 {
        return;
    }
    let seed = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    let rest = &data[4..];
    let frames = (rest.len() as u32 * 2).clamp(60, 900);
    let mut src = ByteSrc::Data(rest, 0);
    if let Err(e) = exactly_once(&mut src, seed, frames, 48) {
        panic!("invariant violated: {e}");
    }
});
