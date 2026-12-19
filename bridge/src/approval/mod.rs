//! Approval integrity (spec §8.8.7, §8.11, §10.9). Rust is the only party that can turn an
//! APPROVAL_DECISION packet from the ROM into permission. There is no other input path:
//! no Tauri command, no desktop button (checked at build time by app/src-tauri/build.rs).
use crate::policy::{Risk, ToolKind};
use crate::protocol::appmsg::W;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::time::{Duration, Instant};

pub const MIN_FRAMES: u16 = 18;
pub const MIN_DELAY: Duration = Duration::from_millis(300); // 18 ticks at 60 Hz
pub const HOLD_FRAMES_HIGH: u16 = 30;

pub mod flag { pub const ALWAYS: u8 = 1; pub const OUTSIDE_WS: u8 = 2; pub const SRC_WEB: u8 = 4; pub const MUST_VIEW_FULL: u8 = 8; pub const HOLD: u8 = 16; }
pub mod field { pub const TARGET: u8 = 0; pub const PREVIEW: u8 = 1; pub const FACT: u8 = 2; pub const REASON: u8 = 3; }
pub mod pkind { pub const CTX: u8 = 0; pub const ADD: u8 = 1; pub const DEL: u8 = 2; pub const CMD: u8 = 3; }
pub mod result { pub const ACCEPTED: u8 = 0; pub const UNKNOWN_OR_USED: u8 = 1; pub const HASH_MISMATCH: u8 = 2; pub const CRC_MISMATCH: u8 = 3; pub const POLICY_REFUSED: u8 = 4; pub const TOO_EARLY: u8 = 5; pub const CANCELLED: u8 = 6; }

/// Frozen approval subject (§10.9.2). Execution uses these values, never the model's args.
#[derive(Debug, Clone)]
pub struct Subject {
    pub call_id: String,
    pub tool: ToolKind,
    pub risk: Risk,
    pub reasons: Vec<String>,
    pub title: String,
    /// full path / command / URL, never truncated
    pub target: String,
    pub cwd: String,
    pub workspace_root: String,
    pub args: serde_json::Value,
    pub diff: String,
    pub preview: Vec<(u8, String)>,
    pub facts: Vec<String>,
    pub scope: Option<String>,
    pub flags: u8,
    pub base_hash: Option<[u8; 32]>,
    pub card_id: u16,
    pub view_ref: u16,
    pub truncated: bool,
}

impl Subject {
    /// SHA-256 over canonical JSON {tool, args, cwd, workspace_root, diff_bytes, scope, flags, base}, first 8 bytes.
    pub fn content_hash(&self) -> [u8; 8] {
        let v = serde_json::json!({
            "tool": self.tool.name(), "args": self.args, "cwd": self.cwd, "workspace_root": self.workspace_root,
            "diff_bytes": self.diff, "scope": self.scope, "flags": self.flags, "risk": self.risk as u8,
            "base": self.base_hash.map(hex),
        });
        let mut h = Sha256::new(); h.update(serde_json::to_vec(&v).unwrap()); // serde_json::Map is a BTreeMap → sorted keys
        let d = h.finalize(); let mut o = [0u8; 8]; o.copy_from_slice(&d[..8]); o
    }
}

pub fn hex(b: [u8; 32]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }

/// CRC-32/ISO-HDLC (check("123456789") = 0xCBF43926).
pub fn crc32(data: &[u8]) -> u32 {
    let mut c = 0xFFFF_FFFFu32;
    for &b in data { c ^= b as u32; for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; } }
    !c
}

/// Make hidden characters visible (§4.7 display integrity). Returns (text, had_hidden).
pub fn visible(s: &str) -> (String, bool) {
    let mut out = String::with_capacity(s.len()); let mut hid = false;
    for c in s.chars() {
        let bad = (c.is_control() && c != '\n' && c != '\t') || matches!(c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF | 0x00AD | 0x034F | 0x180E | 0xE0000..=0xE007F);
        if bad { hid = true; out.push_str(&format!("\u{27E8}U+{:04X}\u{27E9}", c as u32)); } else { out.push(c); }
    }
    (out, hid)
}

/// Encoded APPROVAL_REQ + APPROVAL_PARTs for one subject.
pub struct Encoded { pub req: Vec<u8>, pub parts: Vec<Vec<u8>>, pub crc: u32, pub hash: [u8; 8] }

/// Split long text at char boundaries into ≤`max`-byte pieces.
fn pieces(s: &str, max: usize) -> Vec<String> {
    let mut v = vec![]; let mut rest = s;
    while rest.len() > max { let mut n = max; while !rest.is_char_boundary(n) { n -= 1; } v.push(rest[..n].to_string()); rest = &rest[n..]; }
    v.push(rest.to_string()); v
}

pub fn encode(s: &Subject, req_id: u32, queue_pos: u8, queue_len: u8) -> Encoded {
    let hash = s.content_hash();
    let mut parts_txt: Vec<(u8, u8, String)> = vec![];
    for p in pieces(&visible(&s.target).0, 900) { parts_txt.push((field::TARGET, pkind::CMD, p)); }
    for (k, l) in s.preview.iter().take(6) { parts_txt.push((field::PREVIEW, *k, visible(l).0)); }
    for f in &s.facts { parts_txt.push((field::FACT, 0, f.clone())); }
    for r in s.reasons.iter().take(3) { parts_txt.push((field::REASON, 0, r.clone())); }
    let parts: Vec<Vec<u8>> = parts_txt.iter().enumerate().map(|(i, (f, k, t))| W::default().u32(req_id).u8(i as u8).u8(*f).u8(*k).str16(t).done()).collect();
    let risk = match s.risk { Risk::R0 | Risk::R1 => 1, Risk::R2 => 2, _ => 3 };
    let scope = s.scope.clone().unwrap_or_default();
    let req = W::default().u32(req_id).0.into_iter().chain(hash).collect::<Vec<u8>>();
    let req = W(req).u8(s.tool.wire_kind()).u8(risk).u8(s.flags).u8(queue_pos).u8(queue_len).u16(s.card_id).u16(s.view_ref).u8(parts.len() as u8)
        .str8(&s.title).str8(&scope).done();
    let mut all = req.clone(); for p in &parts { all.extend_from_slice(p); }
    Encoded { crc: crc32(&all), req, parts, hash }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decision { pub req_id: u32, pub hash: [u8; 8], pub crc: u32, pub decision: u8, pub flags: u8, pub hold_frames: u16, pub frames_since_open: u16 }
impl Decision {
    pub fn decode(b: &[u8]) -> Option<Self> {
        if b.len() < 22 { return None; }
        let mut h = [0u8; 8]; h.copy_from_slice(&b[4..12]);
        Some(Decision { req_id: u32::from_le_bytes(b[0..4].try_into().ok()?), hash: h, crc: u32::from_le_bytes(b[12..16].try_into().ok()?),
            decision: b[16], flags: b[17], hold_frames: u16::from_le_bytes([b[18], b[19]]), frames_since_open: u16::from_le_bytes([b[20], b[21]]) })
    }
    pub fn encode(&self) -> Vec<u8> {
        let mut v = self.req_id.to_le_bytes().to_vec(); v.extend_from_slice(&self.hash);
        W(v).u32(self.crc).u8(self.decision).u8(self.flags).u16(self.hold_frames).u16(self.frames_since_open).done()
    }
}
pub fn result_msg(req_id: u32, result: u8, note: &str) -> Vec<u8> { W::default().u32(req_id).u8(result).str8(note).done() }
pub fn cancel_msg(req_id: u32, reason: u8) -> Vec<u8> { W::default().u32(req_id).u8(reason).done() }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome { AllowOnce, AllowSession, Deny }

#[derive(Debug)]
pub struct Pending { pub req_id: u32, pub hash: [u8; 8], pub crc: u32, pub risk: Risk, pub always: bool, pub must_view_full: bool, pub sent_at: Instant, pub sent_tick: Option<u64>, pub injected: bool }

/// The verifier. One open request at a time (FIFO is kept by the caller).
#[derive(Debug)]
pub struct Gate { pub pending: Option<Pending>, used: HashSet<u32>, seed: u32 }

impl Default for Gate { fn default() -> Self { Gate::new() } }

impl Gate {
    pub fn new() -> Self {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos() ^ (d.as_secs() as u32)).unwrap_or(0x9E37_79B9);
        Gate { pending: None, used: HashSet::new(), seed: t | 1 }
    }
    /// Non-zero single-use random req_id (xorshift over a time seed; never reused).
    pub fn next_id(&mut self) -> u32 {
        loop {
            let mut x = self.seed; x ^= x << 13; x ^= x >> 17; x ^= x << 5; self.seed = x;
            if x != 0 && !self.used.contains(&x) { return x; }
        }
    }
    pub fn open(&mut self, e: &Encoded, req_id: u32, s: &Subject, now: Instant, tick: Option<u64>) {
        self.pending = Some(Pending { req_id, hash: e.hash, crc: e.crc, risk: s.risk, always: s.flags & flag::ALWAYS != 0,
            must_view_full: s.flags & flag::MUST_VIEW_FULL != 0, sent_at: now, sent_tick: tick, injected: false });
    }
    /// Desktop input guard saw injected/synthetic input while the sheet was open.
    pub fn report_injected(&mut self) { if let Some(p) = self.pending.as_mut() { p.injected = true; } }

    /// Verify a decision. Returns (result code for APPROVAL_RESULT, outcome for the open
    /// request if it is closed by this packet). Any failed check closes the request as Deny.
    pub fn verify(&mut self, d: &Decision, now: Instant, tick: Option<u64>) -> (u8, Option<Outcome>) {
        let Some(p) = self.pending.as_ref() else { return (result::UNKNOWN_OR_USED, None) };
        if d.req_id != p.req_id || self.used.contains(&d.req_id) { return (result::UNKNOWN_OR_USED, None); }
        let p = self.pending.take().unwrap();
        self.used.insert(p.req_id);
        if d.decision == 0 { return (result::ACCEPTED, Some(Outcome::Deny)); } // deny is always taken at once
        let code = if d.hash != p.hash { result::HASH_MISMATCH }
            else if d.crc != p.crc { result::CRC_MISMATCH }
            else if now.duration_since(p.sent_at) < MIN_DELAY || d.frames_since_open < MIN_FRAMES
                || matches!((p.sent_tick, tick), (Some(a), Some(b)) if b.saturating_sub(a) < MIN_FRAMES as u64) { result::TOO_EARLY }
            else if p.injected { result::POLICY_REFUSED }
            else if p.must_view_full && d.flags & 1 == 0 { result::POLICY_REFUSED }
            else if d.decision == 2 && (!p.always || p.risk >= Risk::R3) { result::POLICY_REFUSED }
            else if p.risk >= Risk::R3 && d.hold_frames < HOLD_FRAMES_HIGH { result::POLICY_REFUSED }
            else if d.decision > 2 { result::POLICY_REFUSED }
            else { result::ACCEPTED };
        if code != result::ACCEPTED { return (code, Some(Outcome::Deny)); }
        (code, Some(if d.decision == 2 { Outcome::AllowSession } else { Outcome::AllowOnce }))
    }
    /// Link lost / epoch change / STOP: the open request is closed as Deny and never revived.
    pub fn close_deny(&mut self) -> Option<u32> { let p = self.pending.take()?; self.used.insert(p.req_id); Some(p.req_id) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn crc_check() { assert_eq!(crc32(b"123456789"), 0xCBF4_3926); }
    #[test]
    fn visible_escapes() {
        let (s, h) = visible("a\u{202E}b\u{200B}c");
        assert!(h); assert_eq!(s, "a\u{27E8}U+202E\u{27E9}b\u{27E8}U+200B\u{27E9}c");
    }
}
