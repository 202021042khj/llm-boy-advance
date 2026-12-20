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

pub mod role { pub const MODEL: u8 = 0; pub const USER: u8 = 1; pub const SYSTEM: u8 = 2; pub const CODE: u8 = 3; pub const CARD_BODY: u8 = 6; pub const ERROR: u8 = 7; pub const THOUGHT: u8 = 8; pub const NOTICE: u8 = 9; }
pub mod kind { pub const USER: u8 = 0; pub const MODEL: u8 = 1; pub const SYSTEM: u8 = 2; pub const THOUGHT: u8 = 3; pub const CARD_ANCHOR: u8 = 4; pub const ERROR_ANCHOR: u8 = 5; }
pub mod turn_state { pub const IDLE: u8 = 0; pub const CONNECTING: u8 = 1; pub const THINKING: u8 = 2; pub const STREAMING: u8 = 3; pub const STOPPING: u8 = 7; pub const DONE: u8 = 8; pub const ERROR: u8 = 9; pub const OFFLINE: u8 = 10; }
pub mod turn_end { pub const COMPLETE: u8 = 0; pub const LENGTH: u8 = 1; pub const STOPPED: u8 = 2; pub const INTERRUPTED: u8 = 3; pub const ERROR: u8 = 4; pub const STEP_LIMIT: u8 = 5; pub const LOOP_DETECTED: u8 = 6; }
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
/// M6 CAPS_ACK: + u8 ime_ja (0 full, 1 kana_only, 2 off), u8 ui_lang_hint (0 ko, 1 en, 2 ja).
pub fn caps_ack_m6(wrap_mode: u8, rewrap: bool, ime_ja: u8, ui_lang_hint: u8) -> Vec<u8> { vec![wrap_mode, rewrap as u8, ime_ja, ui_lang_hint] }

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

// ---------------------------------------------------------------- M5 agent messages
pub fn block_begin_ref(conv: u16, block: u16, turn: u16, kind: u8, flags: u8, card_or_err: u16) -> Vec<u8> { W::default().u16(conv).u16(block).u16(turn).u8(kind).u8(flags).u16(card_or_err).done() }
pub fn status_step(turn: u16, state: u8, elapsed_s: u16, step: u8, total: u8, flags: u8, activity: &str) -> Vec<u8> {
    W::default().u16(turn).u8(state).u16(elapsed_s).u8(step).u8(total).u16(0).u8(0).u8(flags).str8(activity).done()
}
/// 0x42 CARD_UPSERT
pub fn card_upsert(card: u16, block: u16, step: u16, tool: u8, status: u8, risk: u8, flags: u8, elapsed_ds: u16, ref_id: u16, arg: &str, summary: &str) -> Vec<u8> {
    W::default().u16(card).u16(block).u16(step).u8(tool).u8(status).u8(risk).u8(flags).u16(elapsed_ds).u16(ref_id).u8(0).str8(arg).str8(summary).done()
}
/// 0x43 CARD_PREVIEW
pub fn card_preview(card: u16, idx: u8, total: u8, kind: u8, text: &str) -> Vec<u8> { W::default().u16(card).u8(idx).u8(total).u8(kind).str8(text).done() }
pub fn plan_reset(plan: u16, n: u8, done: u8, flags: u8, goal: &str) -> Vec<u8> { W::default().u16(plan).u8(n).u8(done).u8(flags).str16(goal).done() }
pub fn plan_item(plan: u16, idx: u8, state: u8, text: &str) -> Vec<u8> { W::default().u16(plan).u8(idx).u8(state).u8(0).u16(0).u16(0).str8(text).done() }
/// 0x1B RULE_ITEM (M5 layout): idx, total, rule_id, kind (0 write, 1 run, 2 fetch), label
pub fn rule_item(idx: u8, total: u8, id: u16, kind: u8, label: &str) -> Vec<u8> { W::default().u8(idx).u8(total).u16(id).u8(kind).str8(label).done() }
/// 0x61 VIEW_INFO
pub fn view_info(view: u8, total_rows: u16, add: u16, del: u16, flags: u8, title: &str) -> Vec<u8> { W::default().u8(view).u16(total_rows).u8(0).u8(1).u16(add).u16(del).u8(flags).str8(title).done() }
/// 0x64 TEXT_ROWS: view, first_row, n, {kind, str8}×n
pub fn text_rows(view: u8, first: u16, rows: &[(u8, String)]) -> Vec<u8> {
    let mut w = W::default().u8(view).u16(first).u8(rows.len() as u8);
    for (k, t) in rows { w = w.u8(*k).str8(t); }
    w.done()
}
#[derive(Debug, Clone, PartialEq)] pub struct AgentControl { pub op: u8, pub arg: u32 }
impl AgentControl { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { op: *b.first()?, arg: u32le(b, 1).unwrap_or(0) }) } }
pub mod agent_op { pub const NEW_CHAT: u8 = 0; pub const UNDO_LAST: u8 = 1; pub const APPROVE_PLAN: u8 = 2; pub const COMPACT: u8 = 3; pub const RETRY: u8 = 4; pub const ASK_WHY: u8 = 5; }
#[derive(Debug, Clone, PartialEq)] pub struct ViewOpen { pub view: u8, pub kind: u8, pub ref_id: u16 }
impl ViewOpen { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { view: *b.first()?, kind: *b.get(1)?, ref_id: u16le(b, 2)? }) } }
#[derive(Debug, Clone, PartialEq)] pub struct PageReq { pub view: u8, pub row_off: u16, pub rows: u8 }
impl PageReq { pub fn decode(b: &[u8]) -> Option<Self> { Some(Self { view: *b.first()?, row_off: u16le(b, 1)?, rows: *b.get(3)? }) } }
