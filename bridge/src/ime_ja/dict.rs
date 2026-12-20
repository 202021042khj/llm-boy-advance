//! `ja_dict.bin`: Mozc `dictionary_oss` compiled for the kana→kanji converter (spec §5.10.3).
//!
//! Layout (little endian):
//! ```text
//! 0   "LBAJD\x01"
//! 6   u16 n            connection matrix dimension (POS ids)
//! 8   u16 noun_id      id used for unknown single-kana nodes
//! 10  u16 qstep        matrix quantisation step (cost = q * qstep)
//! 12  u32 n_chars      surface character table length
//! 16  u32 fst_len
//! 20  u32 blob_len
//! 24  u32 n_entries    (informational)
//! 28  chars            n_chars × u32 code points, most frequent first
//!     func             ceil(n/8) bytes: bit set = function POS (助詞/助動詞/接尾/非自立)
//!     fst              fst::Map, hiragana reading (UTF-8) → byte offset into blob
//!     blob             groups: varint count, then entries sorted by cost:
//!                      u8 flags (b0 rid==lid, b1 surface==reading, b2 surface==katakana(reading)),
//!                      varint lid, [varint rid], varint cost, [varint nchars, varint char_idx…]
//!     matrix           n × n u8, index = left_rid * n + right_lid, saturating at 255
//! ```
use fst::raw::Output;

pub const MAGIC: &[u8; 6] = b"LBAJD\x01";
pub const HDR: usize = 28;

pub struct JaDict {
    data: Vec<u8>,
    pub n: usize,
    pub noun_id: u16,
    qstep: i32,
    chars: Vec<char>,
    func_off: usize,
    fst: fst::Map<Vec<u8>>,
    blob_off: usize,
    matrix_off: usize,
    pub n_entries: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry { pub lid: u16, pub rid: u16, pub cost: i32, pub surface: String }

fn rd16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
pub fn varint(b: &[u8], o: &mut usize) -> Option<u32> {
    let mut v = 0u32; let mut sh = 0;
    loop {
        let x = *b.get(*o)?; *o += 1;
        v |= ((x & 0x7F) as u32) << sh;
        if x & 0x80 == 0 { return Some(v); }
        sh += 7; if sh > 28 { return None; }
    }
}
pub fn put_varint(o: &mut Vec<u8>, mut v: u32) {
    loop { let b = (v & 0x7F) as u8; v >>= 7; if v == 0 { o.push(b); break; } o.push(b | 0x80); }
}

pub fn to_kata(s: &str) -> String { s.chars().map(|c| if ('\u{3041}'..='\u{3096}').contains(&c) { char::from_u32(c as u32 + 0x60).unwrap() } else { c }).collect() }
pub fn to_hira(s: &str) -> String { s.chars().map(|c| if ('\u{30A1}'..='\u{30F6}').contains(&c) { char::from_u32(c as u32 - 0x60).unwrap() } else { c }).collect() }

impl JaDict {
    pub fn from_bytes(data: Vec<u8>) -> Result<Self, String> {
        if data.len() < HDR || &data[..6] != MAGIC { return Err("not a ja_dict.bin (magic)".into()); }
        let n = rd16(&data, 6) as usize;
        let noun_id = rd16(&data, 8);
        let qstep = rd16(&data, 10) as i32;
        let n_chars = rd32(&data, 12) as usize;
        let fst_len = rd32(&data, 16) as usize;
        let blob_len = rd32(&data, 20) as usize;
        let n_entries = rd32(&data, 24);
        let chars_off = HDR;
        let func_off = chars_off + n_chars * 4;
        let fst_off = func_off + n.div_ceil(8);
        let blob_off = fst_off + fst_len;
        let matrix_off = blob_off + blob_len;
        if matrix_off + n * n != data.len() { return Err(format!("ja_dict.bin size mismatch ({} != {})", matrix_off + n * n, data.len())); }
        let chars = (0..n_chars).map(|i| char::from_u32(rd32(&data, chars_off + i * 4)).unwrap_or('\u{3013}')).collect();
        let fst = fst::Map::new(data[fst_off..blob_off].to_vec()).map_err(|e| format!("fst: {e}"))?;
        Ok(JaDict { data, n, noun_id, qstep, chars, func_off, fst, blob_off, matrix_off, n_entries })
    }
    pub fn load(path: &std::path::Path) -> Result<Self, String> {
        Self::from_bytes(std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?)
    }
    pub fn size(&self) -> usize { self.data.len() }

    #[inline]
    pub fn conn(&self, left_rid: u16, right_lid: u16) -> i32 {
        let (l, r) = (left_rid as usize, right_lid as usize);
        if l >= self.n || r >= self.n { return 255 * self.qstep; }
        self.data[self.matrix_off + l * self.n + r] as i32 * self.qstep
    }
    pub fn is_func(&self, id: u16) -> bool {
        let i = id as usize; i < self.n && self.data[self.func_off + i / 8] & (1 << (i % 8)) != 0
    }

    /// Entries of one blob group (reading `reading`), at most `max`.
    fn group(&self, off: usize, reading: &str, max: usize) -> Vec<Entry> {
        let b = &self.data[self.blob_off..self.matrix_off];
        let mut o = off;
        let Some(count) = varint(b, &mut o) else { return vec![] };
        let mut v = Vec::with_capacity((count as usize).min(max));
        for _ in 0..count {
            if v.len() >= max { break; }
            let Some(&fl) = b.get(o) else { break }; o += 1;
            let lid = varint(b, &mut o).unwrap_or(0) as u16;
            let rid = if fl & 1 != 0 { lid } else { varint(b, &mut o).unwrap_or(0) as u16 };
            let cost = varint(b, &mut o).unwrap_or(0) as i32;
            let surface = if fl & 2 != 0 { reading.to_string() } else if fl & 4 != 0 { to_kata(reading) } else {
                let k = varint(b, &mut o).unwrap_or(0);
                let mut s = String::new();
                for _ in 0..k { let ci = varint(b, &mut o).unwrap_or(0) as usize; s.push(*self.chars.get(ci).unwrap_or(&'\u{3013}')); }
                s
            };
            v.push(Entry { lid, rid, cost, surface });
        }
        v
    }

    /// Exact reading lookup.
    pub fn lookup(&self, reading: &str, max: usize) -> Vec<Entry> {
        match self.fst.get(reading) { Some(off) => self.group(off as usize, reading, max), None => vec![] }
    }

    /// Every dictionary reading that is a prefix of `s` (char lengths ≥ 1): (char_len, entries).
    pub fn prefixes(&self, s: &str, max_per: usize) -> Vec<(usize, Vec<Entry>)> {
        let f = self.fst.as_fst();
        let mut node = f.root();
        let mut out = Output::zero();
        let mut res = vec![];
        let bytes = s.as_bytes();
        let mut nch = 0;
        for (i, &b) in bytes.iter().enumerate() {
            let Some(ti) = node.find_input(b) else { break };
            let t = node.transition(ti);
            out = out.cat(t.out);
            node = f.node(t.addr);
            let boundary = i + 1 == bytes.len() || (bytes[i + 1] & 0xC0) != 0x80;
            if boundary {
                nch += 1;
                if node.is_final() {
                    let off = out.cat(node.final_output()).value() as usize;
                    res.push((nch, self.group(off, &s[..i + 1], max_per)));
                }
            }
        }
        res
    }
}
