//! Packet layer framing (spec §8.5.1–8.5.2): MAGIC|TYPE|SEQ|LEN|payload|CRC16 split
//! into DATA words, and the reassembler with strict word-structure checks.
use super::consts::*;
use super::crc::{crc16, crc16_update};
use super::word::header;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Packet {
    pub ty: u8,
    pub seq: u8,
    pub payload: Vec<u8>,
}

/// Serialises a packet to bytes.
pub fn encode_bytes(ty: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u16;
    let mut b = Vec::with_capacity(payload.len() + PKT_OVERHEAD);
    b.extend_from_slice(&[MAGIC, ty, seq, len as u8, (len >> 8) as u8]);
    b.extend_from_slice(payload);
    let c = crc16(&b[1..]);
    b.extend_from_slice(&[c as u8, (c >> 8) as u8]);
    b
}

/// Packet bytes -> DATA words (MORE and WSEQ left 0; `word::stamp` sets them).
pub fn bytes_to_words(b: &[u8], out: &mut Vec<u32>) {
    for (i, ch) in b.chunks(3).enumerate() {
        let mut h = (KIND_DATA << 6) | ch.len() as u8;
        if i == 0 {
            h |= H_SOP;
        }
        let p = [ch[0], *ch.get(1).unwrap_or(&0), *ch.get(2).unwrap_or(&0)];
        out.push(u32::from_be_bytes([h, p[0], p[1], p[2]]));
    }
}

pub fn words_for_len(payload_len: usize) -> usize {
    (payload_len + PKT_OVERHEAD).div_ceil(3)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reasm {
    None,
    Packet(Packet),
    /// Bad packet: NAK reason (§8.4.4).
    Error(u8),
}

/// Reassembler for one direction. Besides the spec rules it enforces word
/// structure: every word but the last carries N=3 and the packet ends exactly at
/// a word boundary, so a lost or inserted word is detected deterministically.
pub struct Reassembler {
    buf: Vec<u8>,
    active: bool,
    need: usize,
    max_payload: usize,
}

impl Reassembler {
    pub fn new(max_payload: usize) -> Self {
        Self { buf: Vec::with_capacity(max_payload + PKT_OVERHEAD), active: false, need: 0, max_payload }
    }
    pub fn active(&self) -> bool {
        self.active
    }
    /// Drops a partial packet. Returns true if one was in progress.
    pub fn abort(&mut self) -> bool {
        let was = self.active;
        self.active = false;
        self.buf.clear();
        was
    }
    pub fn feed(&mut self, w: u32) -> Reasm {
        let h = header(w);
        let n = (h & 3) as usize;
        let sop = h & H_SOP != 0;
        if sop {
            self.abort();
            if (w >> 16) as u8 != MAGIC {
                return Reasm::Error(NAK_MAGIC);
            }
            self.active = true;
            self.need = 0;
        } else if !self.active {
            return Reasm::None; // stray non-SOP word outside a packet
        }
        let bytes = [(w >> 16) as u8, (w >> 8) as u8, w as u8];
        for &b in &bytes[..n] {
            self.buf.push(b);
            if self.buf.len() == PKT_HDR {
                let len = u16::from_le_bytes([self.buf[3], self.buf[4]]) as usize;
                if len > self.max_payload {
                    self.abort();
                    return Reasm::Error(NAK_LEN);
                }
                self.need = len + PKT_OVERHEAD;
            }
        }
        let have = self.buf.len();
        let complete = self.need != 0 && have >= self.need;
        if complete {
            if have != self.need {
                // packet ended inside this word: framing broken
                self.abort();
                return Reasm::Error(NAK_LEN);
            }
            let b = std::mem::take(&mut self.buf);
            self.active = false;
            let plen = b.len() - PKT_OVERHEAD;
            let c = crc16_update(CRC_INIT, &b[1..PKT_HDR + plen]);
            let got = u16::from_le_bytes([b[PKT_HDR + plen], b[PKT_HDR + plen + 1]]);
            self.buf = Vec::with_capacity(self.max_payload + PKT_OVERHEAD);
            if c != got {
                return Reasm::Error(NAK_CRC);
            }
            return Reasm::Packet(Packet { ty: b[1], seq: b[2], payload: b[PKT_HDR..PKT_HDR + plen].to_vec() });
        }
        if n != 3 {
            // short word before the end of the packet
            self.abort();
            return Reasm::Error(NAK_LEN);
        }
        Reasm::None
    }
}

/// Serial-number helpers for the 1..255 SEQ space (0 skipped).
pub fn seq_next(s: u8) -> u8 {
    if s == 255 { 1 } else { s + 1 }
}
/// Distance a->b going forward in the 1..255 ring (0..254).
pub fn seq_dist(a: u8, b: u8) -> u8 {
    let (a, b) = (a.max(1) as i32 - 1, b.max(1) as i32 - 1);
    ((b - a).rem_euclid(255)) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::word::stamp;
    fn words(ty: u8, seq: u8, p: &[u8]) -> Vec<u32> {
        let mut w = vec![];
        bytes_to_words(&encode_bytes(ty, seq, p), &mut w);
        w.iter().enumerate().map(|(i, x)| stamp(*x, i as u8, false)).collect()
    }
    #[test]
    fn roundtrip_all_lengths() {
        for len in 0..40 {
            let p: Vec<u8> = (0..len as u8).collect();
            let mut r = Reassembler::new(1024);
            let w = words(6, 9, &p);
            assert_eq!(w.len(), words_for_len(len));
            let mut got = None;
            for x in w {
                match r.feed(x) {
                    Reasm::Packet(k) => got = Some(k),
                    Reasm::None => {}
                    e => panic!("{e:?}"),
                }
            }
            assert_eq!(got, Some(Packet { ty: 6, seq: 9, payload: p }));
        }
    }
    #[test]
    fn missing_word_detected() {
        let p = vec![1u8; 30];
        let mut w = words(6, 1, &p);
        w.remove(3);
        let mut r = Reassembler::new(1024);
        let mut out = vec![];
        for x in w {
            out.push(r.feed(x));
        }
        assert!(!out.iter().any(|x| matches!(x, Reasm::Packet(_))));
        assert!(out.iter().any(|x| matches!(x, Reasm::Error(_)))); // short last word before LEN reached
    }
    #[test]
    fn crc_error() {
        let mut w = words(6, 1, b"hello");
        w[2] ^= 0x0000_0100;
        let mut r = Reassembler::new(1024);
        let last = w.into_iter().map(|x| r.feed(x)).last().unwrap();
        assert_eq!(last, Reasm::Error(NAK_CRC));
    }
    #[test]
    fn seq_math() {
        assert_eq!(seq_next(255), 1);
        assert_eq!(seq_dist(254, 2), 3);
        assert_eq!(seq_dist(5, 5), 0);
    }
}
