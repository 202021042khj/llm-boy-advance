//! Writes bridge/assets/font_metrics.bin from the ROM text code compiled for the host:
//!   cargo run --features romtext --example dump_font_metrics
//! Layout: b"LBAFM\x01", u32 font_hash LE, then 0x10000 records + 1 astral record (cp 0x1F600),
//! 7 bytes each: width for cuts 0..4 (u8), line-break class (u8), flags (u8: b0..1 kinsoku, b7 covered by body font).
#[cfg(feature = "romtext")]
fn main() {
    use lba_bridge::romtext::*;
    let mut out = b"LBAFM\x01".to_vec();
    out.extend_from_slice(&font_hash().to_le_bytes());
    let rec = |cp: u32, out: &mut Vec<u8>| {
        for cut in 0..5u8 { out.push(cp_width(cp, cut).clamp(0, 255) as u8); }
        out.push(class(cp));
        out.push(kinsoku(cp) & 3 | if gid(cp) != 0xFFFF { 0x80 } else { 0 });
    };
    for cp in 0..0x10000u32 { rec(cp, &mut out); }
    rec(0x1F600, &mut out);
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/font_metrics.bin");
    std::fs::write(path, &out).unwrap();
    println!("wrote {path}: {} bytes, font_hash {:#010x}", out.len(), font_hash());
}
#[cfg(not(feature = "romtext"))]
fn main() { eprintln!("build with --features romtext"); }
