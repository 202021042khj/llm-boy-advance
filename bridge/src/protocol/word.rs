//! Word layer (spec §8.4): header byte encode/decode and the per-direction WSEQ check.
use super::consts::*;

#[inline]
pub fn header(w: u32) -> u8 {
    (w >> 24) as u8
}
#[inline]
pub fn kind(h: u8) -> u8 {
    h >> 6
}
#[inline]
pub fn wseq(h: u8) -> u8 {
    (h >> 3) & 3
}
#[inline]
pub fn p0(w: u32) -> u8 {
    (w >> 16) as u8
}
#[inline]
pub fn p1(w: u32) -> u8 {
    (w >> 8) as u8
}
#[inline]
pub fn p2(w: u32) -> u8 {
    w as u8
}

/// A LINK word body without MORE/WSEQ (filled at send time).
pub fn link_word(ltype: u8, p0: u8, p1: u8, p2: u8) -> u32 {
    let h = (KIND_LINK << 6) | (ltype & 7);
    u32::from_be_bytes([h, p0, p1, p2])
}

pub fn status_word(ack: u8, limit: u16) -> u32 {
    link_word(LT_STATUS, ack, limit as u8, (limit >> 8) as u8)
}

/// Sets MORE and WSEQ on a non-NULL word.
#[inline]
pub fn stamp(w: u32, wseq: u8, more: bool) -> u32 {
    let mut h = header(w) & !(H_MORE | 0x18);
    h |= (wseq & 3) << 3;
    if more {
        h |= H_MORE;
    }
    (w & 0x00FF_FFFF) | ((h as u32) << 24)
}

/// Classification of one received word after the WSEQ rule (§8.4.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RxWord {
    Null,
    /// KIND=11 or a non-zero word with KIND=00. `nodev` = 0xFFFFFFFF.
    Invalid { nodev: bool },
    /// Same WSEQ as the previous non-NULL word: slave reload failure, dropped.
    Duplicate,
    /// Accepted word; `gap` = words were lost before it (abort reassembly + NAK).
    Data { w: u32, gap: bool },
    Link { w: u32, gap: bool },
}

#[derive(Default, Debug, Clone)]
pub struct WseqRx {
    last: Option<u8>,
}

impl WseqRx {
    pub fn reset(&mut self) {
        self.last = None;
    }
    pub fn classify(&mut self, w: u32) -> RxWord {
        if w == WORD_NULL {
            return RxWord::Null;
        }
        let h = header(w);
        let k = kind(h);
        if k == KIND_INVALID || k == KIND_NULL {
            return RxWord::Invalid { nodev: w == WORD_NODEV };
        }
        if k == KIND_DATA && h & 3 == 0 {
            return RxWord::Invalid { nodev: false };
        }
        let s = wseq(h);
        let gap = match self.last {
            Some(l) if l == s => return RxWord::Duplicate,
            Some(l) => s != (l + 1) & 3,
            None => false,
        };
        self.last = Some(s);
        if k == KIND_DATA {
            RxWord::Data { w, gap }
        } else {
            RxWord::Link { w, gap }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stamp_and_classify() {
        let w = stamp(status_word(7, 0x1234), 1, false);
        assert_eq!(header(w), 0x88);
        assert_eq!((p0(w), p1(w), p2(w)), (7, 0x34, 0x12));
        let mut rx = WseqRx::default();
        assert_eq!(rx.classify(w), RxWord::Link { w, gap: false });
        assert_eq!(rx.classify(w), RxWord::Duplicate);
        let w3 = stamp(w, 3, false);
        assert_eq!(rx.classify(w3), RxWord::Link { w: w3, gap: true });
        assert_eq!(rx.classify(0), RxWord::Null);
        assert_eq!(rx.classify(0xFFFF_FFFF), RxWord::Invalid { nodev: true });
        assert_eq!(rx.classify(0x0000_0001), RxWord::Invalid { nodev: false });
    }
}
