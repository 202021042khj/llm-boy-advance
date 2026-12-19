//! M4 app-layer payloads (spec §8.8.3, §8.8.4, §8.8.5, §8.8.6, §8.8.10). LE, str8 = u8 len + UTF-8.
fn u16le(b: &[u8], o: usize) -> Option<u16> { Some(u16::from_le_bytes([*b.get(o)?, *b.get(o + 1)?])) }
fn u32le(b: &[u8], o: usize) -> Option<u32> { Some(u32::from_le_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?])) }

#[derive(Default)]
pub struct W(pub Vec<u8>);
impl W {
    pub fn u8(mut self, v: u8) -> Self { self.0.push(v); self }
    pub fn u16(mut self, v: u16) -> Self { self.0.extend_from_slice(&v.to_le_bytes()); self }
    pub fn u32(mut self, v: u32) -> Self { self.0.extend_from_slice(&v.to_le_bytes()); self }
    /// str8, truncated at a UTF-8 boundary to `max` bytes (≤255).
    pub fn str8(mut self, s: &str) -> Self { let s = trunc(s, 255); self.0.push(s.len() as u8); self.0.extend_from_slice(s.as_bytes()); self }
    pub fn str16(mut self, s: &str) -> Self { self.0.extend_from_slice(&(s.len() as u16).to_le_bytes()); self.0.extend_from_slice(s.as_bytes()); self }
    pub fn done(self) -> Vec<u8> { self.0 }
}
pub fn trunc(s: &str, max: usize) -> &str {
    if s.len() <= max { return s; }
    let mut n = max; while !s.is_char_boundary(n) { n -= 1; } &s[..n]
}

pub mod role { pub const MODEL: u8 = 0; pub const USER: u8 = 1; pub const SYSTEM: u8 = 2; pub const CODE: u8 = 3; pub const ERROR: u8 = 7; pub const NOTICE: u8 = 9; }
pub mod kind { pub const USER: u8 = 0; pub const MODEL: u8 = 1; pub const SYSTEM: u8 = 2; pub const ERROR_ANCHOR: u8 = 5; }
pub mod turn_state { pub const IDLE: u8 = 0; pub const CONNECTING: u8 = 1; pub const THINKING: u8 = 2; pub const STREAMING: u8 = 3; pub const STOPPING: u8 = 7; pub const DONE: u8 = 8; pub const ERROR: u8 = 9; pub const OFFLINE: u8 = 10; }
pub mod turn_end { pub const COMPLETE: u8 = 0; pub const LENGTH: u8 = 1; pub const STOPPED: u8 = 2; pub const INTERRUPTED: u8 = 3; pub const ERROR: u8 = 4; }
pub mod runtime { pub const OLLAMA: u8 = 0; pub const LMSTUDIO: u8 = 1; pub const LLAMACPP: u8 = 2; pub const VLLM: u8 = 3; pub const MLX: u8 = 4; pub const KOBOLD: u8 = 6; pub const OTHER: u8 = 7; pub const ANTHROPIC: u8 = 16; pub const OPENAI: u8 = 17; pub const GEMINI: u8 = 18; }

#[derive(Debug, Clone, PartialEq)]
pub struct ModelItem { pub idx: u16, pub total: u16, pub list_gen: u16, pub model_id: u32, pub flags: u8, pub runtime: u8, pub ctx_k: u16, pub name: String, pub detail: String, pub endpoint: String,
    /// Provider address ("127.0.0.1:8000"), trailing optional str8 (ROM design pass 2). Empty for cloud.
    pub addr: String }
impl ModelItem {
    pub fn encode(&self) -> Vec<u8> {
        W::default().u16(self.idx).u16(self.total).u16(self.list_gen).u32(self.model_id).u8(self.flags).u8(self.runtime).u16(self.ctx_k)
            .str8(&self.name).str8(&self.detail).str8(&self.endpoint).str8(&self.addr).done()
    }
}
pub fn model_list_end(total: u16, list_gen: u16, scanning: bool) -> Vec<u8> { W::default().u16(total).u16(list_gen).u8(scanning as u8).done() }
pub fn model_selected(status: u8, model_id: u32, mode: u8, short: &str) -> Vec<u8> { W::default().u8(status).u32(model_id).u8(mode).str8(short).done() }

pub fn block_begin(conv: u16, block: u16, turn: u16, kind: u8, flags: u8) -> Vec<u8> { W::default().u16(conv).u16(block).u16(turn).u8(kind).u8(flags).u16(0).done() }
pub fn line_put(conv: u16, block: u16, line: u16, role: u8, flags: u8, text: &str) -> Vec<u8> {
    W::default().u16(conv).u16(block).u16(line).u8(role).u8(flags).u8(0).u8(0).str8(text).done()
}
pub fn stream_append(conv: u16, block: u16, line: u16, byte_off: u8, flags: u8, text: &str) -> Vec<u8> {
    W::default().u16(conv).u16(block).u16(line).u8(byte_off).u8(flags).u8(0).str8(text).done()
}
pub fn block_end(conv: u16, block: u16, n_lines: u16, flags: u8) -> Vec<u8> { W::default().u16(conv).u16(block).u16(n_lines).u8(flags).done() }
pub fn turn_end(turn: u16, reason: u8, tokens_out: u32, ctx_pct: u8, dur_s: u16) -> Vec<u8> { W::default().u16(turn).u8(reason).u32(tokens_out).u8(ctx_pct).u8(1).u16(dur_s).done() }
pub fn hist_done(conv: u16, first: u16, last: u16, more: bool) -> Vec<u8> { W::default().u16(conv).u16(first).u16(last).u8(more as u8).done() }
pub fn conv_reset(conv: u16, reason: u8) -> Vec<u8> { W::default().u16(conv).u8(reason).done() }
pub fn status(turn: u16, state: u8, elapsed_s: u16, tps_x10: u16, flags: u8, activity: &str) -> Vec<u8> {
    W::default().u16(turn).u8(state).u16(elapsed_s).u8(0).u8(0).u16(tps_x10).u8(0).u8(flags).str8(activity).done()
}
pub fn heartbeat(turn: u16, elapsed_s: u16, since_tok_s: u16, state: u8) -> Vec<u8> { W::default().u16(turn).u16(elapsed_s).u16(since_tok_s).u8(state).done() }
pub fn input_commit(seq: u16, text: &str) -> Vec<u8> { W::default().u16(seq).u8(0).u16(0).str8(text).done() }
pub fn input_compose(seq: u16, caret: u8, preedit: &str) -> Vec<u8> { W::default().u16(seq).u8(caret).str8(preedit).done() }
pub fn key(code: u8, mods: u8) -> Vec<u8> { vec![code, mods, 0] }
pub fn error(err_id: u16, code: u8, turn: u16, actions: u8, source: &str, text: &str, detail: &str) -> Vec<u8> {
    W::default().u16(err_id).u8(code).u8(0).u16(turn).u8(actions).u8(0).u8(0).str8(source).str8(text).str16(detail).done()
}
pub fn toast(kind: u8, text: &str) -> Vec<u8> { W::default().u8(kind).u8(45).str8(text).done() }
pub fn caps_ack(wrap_mode: u8, rewrap: bool) -> Vec<u8> { vec![wrap_mode, rewrap as u8] }

pub mod err { pub const TIMEOUT: u8 = 1; pub const STALL: u8 = 2; pub const CTX_FULL: u8 = 3; pub const AUTH: u8 = 4; pub const RATE: u8 = 5; pub const NO_MODEL: u8 = 7; pub const PROVIDER: u8 = 8; pub const NETWORK: u8 = 0x0E; }

// ---------------------------------------------------------------- R->H decoders
#[derive(Debug, Clone, PartialEq)] pub struct ModelListReq { pub offset: u16, pub count: u8 }
impl ModelListReq { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { offset: u16le(b, 0)?, count: *b.get(2)? }) } }
#[derive(Debug, Clone, PartialEq)] pub struct ModelSelect { pub model_id: u32, pub list_gen: u16, pub mode: u8 }
impl ModelSelect { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { model_id: u32le(b, 0)?, list_gen: u16le(b, 4)?, mode: *b.get(6)? }) } }
#[derive(Debug, Clone, PartialEq)] pub struct Stop { pub turn_id: u16, pub kind: u8 }
impl Stop { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { turn_id: u16le(b, 0)?, kind: *b.get(2)? }) } }
#[derive(Debug, Clone, PartialEq)] pub struct HistReq { pub conv_id: u16, pub before_block: u16, pub max_lines: u16, pub flags: u8 }
impl HistReq { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { conv_id: u16le(b, 0)?, before_block: u16le(b, 2)?, max_lines: u16le(b, 4)?, flags: *b.get(6)? }) } }
#[derive(Debug, Clone, PartialEq)] pub struct Focus { pub focus: u8, pub screen: u8, pub layer: u8, pub flags: u8 }
impl Focus { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { focus: *b.first()?, screen: *b.get(1)?, layer: *b.get(2)?, flags: *b.get(3)? }) } }
/// CAPS_UPDATE = HELLO bytes 14..39: text_px u16 at 0, font_id at 11.
#[derive(Debug, Clone, PartialEq)] pub struct Caps { pub text_px: u16, pub font_id: u8, pub ui_lang: u8 }
impl Caps { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { text_px: u16le(b, 0)?, font_id: *b.get(11)?, ui_lang: *b.get(20)? }) } }
