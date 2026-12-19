//! Chat engine (M4): CHAT_SEND → provider stream → wrapped STREAM_APPEND lines to the
//! ROM, TURN_END, STOP, model list/select, history (HIST_REQ), PC input passthrough.
//! Sync API driven from the link pump (`on_packet`, `poll`); provider I/O runs on an
//! owned tokio runtime and comes back through channels.
pub mod config;
pub mod models;

use crate::protocol::appmsg::{self as am, kind, role, turn_end, turn_state};
use crate::protocol::consts::*;
use crate::protocol::msg::{ChatSend, Hello};
use crate::providers::errors::ProviderError;
use crate::providers::types::*;
use crate::security::secrets::{self, SecretStore};
use crate::wrap::{self, DisplayStream};
use config::BridgeConfig;
use futures::StreamExt;
use models::ModelEntry;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

pub type Out = Vec<(u8, Vec<u8>)>;
const CONV: u16 = 1;
const APPEND_FLUSH: Duration = Duration::from_millis(50);
pub const SYSTEM_PROMPT: &str = "You are a helpful assistant shown on a small handheld screen. Answer concisely in the user's language. Use plain text; avoid tables and wide code.";

enum TurnMsg { Ev(StreamEvent), Err(ProviderError), End }

struct StoredBlock { block_id: u16, turn_id: u16, kind: u8, lines: Vec<(u8, String)> }

struct Turn {
    turn_id: u16,
    block_id: Option<u16>,
    rx: Receiver<TurnMsg>,
    cancel: CancellationToken,
    stream: DisplayStream,
    raw: String,
    started: Instant,
    last_token: Instant,
    last_hb: Instant,
    last_flush: Instant,
    pending: Vec<wrap::Append>,
    stop_requested: bool,
    tokens: u32,
    first: bool,
    lines: Vec<String>,
    stop: Option<StopReason>,
    usage_out: Option<u32>,
    error: Option<ProviderError>,
}

/// Snapshot for tests and LBA_STATUS (no text content of keys, ever).
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct EngineStats {
    pub turns_started: u32, pub turns_ended: u32, pub last_turn_end: Option<u8>, pub stops: u32,
    pub appends_sent: u32, pub lines_sent: u32, pub errors: u32, pub hist_reqs: u32, pub models: u32,
    pub selected: Option<String>, pub last_reply_chars: u32, pub last_reply_head: String,
    pub inputs_forwarded: u32, pub focus: u8,
}

struct Inner {
    cfg: BridgeConfig,
    models: Vec<ModelEntry>,
    list_gen: u16,
    scanning: bool,
    scan_rx: Option<Receiver<Vec<ModelEntry>>>,
    pending_list: Option<(u16, u8)>,
    selected: Option<ModelEntry>,
    history: Vec<Message>,
    blocks: Vec<StoredBlock>,
    next_block: u16,
    next_turn: u16,
    accepted: BTreeSet<u16>,
    turn: Option<Turn>,
    cut: u8,
    text_px: i32,
    focus: u8,
    input_seq: u16,
    err_id: u16,
    out: Out,
    stats: EngineStats,
    known: Vec<String>,
}

pub struct ChatEngine {
    inner: Mutex<Inner>,
    rt: tokio::runtime::Runtime,
    secrets: Arc<dyn SecretStore>,
    cfg_path: Option<PathBuf>,
    /// Test hook: fixed model list instead of discovery.
    fixed_models: Option<Vec<ModelEntry>>,
}

impl ChatEngine {
    pub fn new(secrets: Arc<dyn SecretStore>, cfg_path: Option<PathBuf>) -> Arc<Self> {
        Self::build(secrets, cfg_path, None)
    }
    pub fn with_models(secrets: Arc<dyn SecretStore>, models: Vec<ModelEntry>) -> Arc<Self> { Self::build(secrets, None, Some(models)) }
    fn build(secrets: Arc<dyn SecretStore>, cfg_path: Option<PathBuf>, fixed: Option<Vec<ModelEntry>>) -> Arc<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().thread_name("lba-providers").build().expect("tokio");
        let cfg = BridgeConfig::load(&cfg_path);
        Arc::new(ChatEngine { inner: Mutex::new(Inner { cfg, models: vec![], list_gen: 0, scanning: false, scan_rx: None, pending_list: None,
            selected: None, history: vec![], blocks: vec![], next_block: 1, next_turn: 1, accepted: BTreeSet::new(), turn: None,
            cut: wrap::metrics::FONT_G9, text_px: wrap::breaker::TEXT_PX, focus: 0, input_seq: 0, err_id: 0, out: vec![], stats: EngineStats::default(), known: vec![] }),
            rt, secrets, cfg_path, fixed_models: fixed })
    }

    pub fn secrets(&self) -> Arc<dyn SecretStore> { self.secrets.clone() }
    pub fn stats(&self) -> EngineStats { self.inner.lock().unwrap().stats.clone() }
    pub fn config(&self) -> BridgeConfig { self.inner.lock().unwrap().cfg.clone() }
    pub fn set_config(&self, cfg: BridgeConfig) { cfg.save(&self.cfg_path); self.inner.lock().unwrap().cfg = cfg; }

    pub fn on_session(&self, hello: &Hello) {
        let mut g = self.inner.lock().unwrap();
        g.cut = hello.font_id.min(2);
        g.text_px = if hello.text_px == 0 { wrap::breaker::TEXT_PX } else { hello.text_px as i32 };
        g.focus = 0;
    }

    /// Start a rescan (discovery + endpoints + cloud keys).
    pub fn rescan(&self) {
        let mut g = self.inner.lock().unwrap();
        self.start_scan(&mut g);
    }
    fn start_scan(&self, g: &mut Inner) {
        if g.scanning { return; }
        g.scanning = true;
        let (tx, rx) = channel();
        g.scan_rx = Some(rx);
        if let Some(f) = &self.fixed_models { let _ = tx.send(f.clone()); return; }
        let cfg = g.cfg.clone();
        let sec = self.secrets.clone();
        self.rt.spawn(async move { let _ = tx.send(models::scan(&cfg, sec).await); });
    }

    /// Model list rows for the desktop settings window (no keys).
    pub fn model_rows(&self) -> Vec<(u32, String, String, u8)> {
        self.inner.lock().unwrap().models.iter().map(|m| (m.model_id, m.name.clone(), m.endpoint.clone(), m.flags)).collect()
    }

    pub fn on_packet(&self, ty: u8, p: &[u8]) -> bool {
        let mut g = self.inner.lock().unwrap();
        match ty {
            T_MODEL_LIST_REQ => if let Some(r) = am::ModelListReq::decode(p) {
                g.pending_list = Some((r.offset, r.count.clamp(1, 16)));
                if g.models.is_empty() || g.list_gen == 0 { self.start_scan(&mut g); }
                if g.scanning { let (n, gen) = (g.models.len() as u16, g.list_gen); g.out.push((T_MODEL_LIST_END, am::model_list_end(n, gen, true))); }
                else { send_list(&mut g); }
            },
            T_MODEL_RESCAN => { g.list_gen = g.list_gen.wrapping_add(0); self.start_scan(&mut g); let gen = g.list_gen; g.out.push((T_MODEL_LIST_END, am::model_list_end(0, gen, true))); }
            T_MODEL_SELECT => if let Some(s) = am::ModelSelect::decode(p) {
                let m = g.models.iter().find(|m| m.model_id == s.model_id).cloned();
                let (st, short) = match &m {
                    None => (1u8, String::new()),
                    _ if s.list_gen != g.list_gen => (4, String::new()),
                    Some(m) if m.flags & models::F_NO_KEY != 0 => (3, m.name.clone()),
                    Some(m) if m.provider.is_none() => (2, m.name.clone()),
                    Some(m) => (0, m.name.clone()),
                };
                if st == 0 { g.selected = m; g.stats.selected = Some(short.clone()); }
                g.out.push((T_MODEL_SELECTED, am::model_selected(st, s.model_id, s.mode, &short)));
            },
            T_CHAT_SEND => if let Some(c) = ChatSend::decode(p) { self.on_chat(&mut g, c); },
            T_STOP => if let Some(s) = am::Stop::decode(p) {
                g.stats.stops += 1;
                if let Some(t) = g.turn.as_mut() { if s.turn_id == 0 || s.turn_id == t.turn_id { t.stop_requested = true; t.cancel.cancel(); } }
                let tid = g.turn.as_ref().map(|t| t.turn_id).unwrap_or(0);
                if tid != 0 { g.out.push((T_STATUS, am::status(tid, turn_state::STOPPING, 0, 0, 0, ""))); }
            },
            T_HIST_REQ => if let Some(h) = am::HistReq::decode(p) { g.stats.hist_reqs += 1; send_hist(&mut g, h); },
            T_FOCUS => if let Some(f) = am::Focus::decode(p) { g.focus = f.focus; g.stats.focus = f.focus; },
            T_CAPS_UPDATE => if let Some(c) = am::Caps::decode(p) {
                g.cut = c.font_id.min(2); if c.text_px != 0 { g.text_px = c.text_px as i32; }
                g.out.push((T_CAPS_ACK, am::caps_ack(0, false)));
            },
            _ => return false,
        }
        true
    }

    fn on_chat(&self, g: &mut Inner, c: ChatSend) {
        let text = String::from_utf8_lossy(&c.text).into_owned();
        if !g.accepted.insert(c.msg_id) {
            g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 3, 0, 0)));
            return;
        }
        let Some(model) = g.selected.clone().filter(|m| m.provider.is_some()) else {
            g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 2, 0, 0)));
            g.err_id += 1; let id = g.err_id;
            g.out.push((T_ERROR, am::error(id, am::err::NO_MODEL, 0, 0x02 | 0x40, "bridge", "No model selected", "")));
            return;
        };
        if g.turn.is_some() {
            g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 1, 0, 0)));
            return;
        }
        let turn_id = g.next_turn; g.next_turn += 1;
        let ub = g.next_block; g.next_block += 1;
        g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 0, turn_id, ub)));
        // user block replaces the ROM's local echo
        g.known = secrets::known_values(self.secrets.as_ref());
        let lines = wrap::display_lines(&text, &g.known, g.cut, g.text_px);
        g.out.push((T_BLOCK_BEGIN, am::block_begin(CONV, ub, turn_id, kind::USER, 0x04)));
        for (i, l) in lines.iter().enumerate() {
            let last = if i + 1 == lines.len() { 0x10 } else { 0 };
            g.out.push((T_LINE_PUT, am::line_put(CONV, ub, i as u16, role::USER, last, l)));
        }
        g.out.push((T_BLOCK_END, am::block_end(CONV, ub, lines.len() as u16, 0)));
        g.blocks.push(StoredBlock { block_id: ub, turn_id, kind: kind::USER, lines: lines.iter().map(|l| (role::USER, l.clone())).collect() });
        // this app's keys never enter the model context
        let ctx_text = crate::security::redact::redact(&text, &g.known);
        g.history.push(Message::text(Role::User, ctx_text));
        g.out.push((T_STATUS, am::status(turn_id, turn_state::THINKING, 0, 0, 0x04 | if model.local { 0x02 } else { 0 }, "")));
        // start the provider stream
        let (tx, rx) = channel();
        let cancel = CancellationToken::new();
        let req = ChatRequest { model: model.name.clone(), system: Some(SYSTEM_PROMPT.into()), messages: g.history.clone(), max_tokens: Some(4096), temperature: Some(0.7), num_ctx: Some(8192) };
        let p = model.provider.clone().unwrap();
        let ct = cancel.clone();
        self.rt.spawn(run_stream(p, req, ct, tx));
        let now = Instant::now();
        let ds = DisplayStream::new(g.known.clone(), g.cut, g.text_px);
        g.turn = Some(Turn { turn_id, block_id: None, rx, cancel, stream: ds, raw: String::new(), started: now, last_token: now, last_hb: now, last_flush: now,
            pending: vec![], stop_requested: false, tokens: 0, first: true, lines: vec![], stop: None, usage_out: None, error: None });
        g.stats.turns_started += 1;
    }

    /// PC keyboard / OS IME passthrough (spec §8.8.6): only while the ROM focus is text input or OSK.
    pub fn ime_commit(&self, text: &str) -> bool {
        let mut g = self.inner.lock().unwrap();
        if !(g.focus == 1 || g.focus == 2) { return false; }
        g.input_seq += 1; let s = g.input_seq;
        let t = wrap::substitute::substitute(&text.replace('\n', " "));
        g.out.push((T_INPUT_COMMIT, am::input_commit(s, am::trunc(&t, 240))));
        g.stats.inputs_forwarded += 1;
        true
    }
    pub fn ime_compose(&self, preedit: &str) -> bool {
        let mut g = self.inner.lock().unwrap();
        if !(g.focus == 1 || g.focus == 2) { return false; }
        g.input_seq += 1; let s = g.input_seq;
        let t = wrap::substitute::substitute(preedit);
        let t = am::trunc(&t, 60).to_string();
        g.out.push((T_INPUT_COMPOSE, am::input_compose(s, t.len() as u8, &t)));
        true
    }
    pub fn key(&self, code: u8) -> bool {
        let mut g = self.inner.lock().unwrap();
        if !(g.focus == 1 || g.focus == 2) { return false; }
        g.out.push((T_KEY, am::key(code, 0)));
        true
    }

    /// Drive async results; returns packets for the ROM.
    pub fn poll(&self) -> Out {
        let mut g = self.inner.lock().unwrap();
        if let Some(rx) = &g.scan_rx {
            if let Ok(ms) = rx.try_recv() {
                g.models = ms; g.scanning = false; g.scan_rx = None; g.list_gen = g.list_gen.wrapping_add(1).max(1);
                g.stats.models = g.models.len() as u32;
                if let Some(sel) = g.selected.clone() { g.selected = g.models.iter().find(|m| m.name == sel.name && m.endpoint == sel.endpoint).cloned().or(Some(sel)); }
                send_list(&mut g);
            }
        }
        poll_turn(&mut g);
        std::mem::take(&mut g.out)
    }
}

async fn run_stream(p: Arc<dyn crate::providers::ChatProvider>, req: ChatRequest, cancel: CancellationToken, tx: Sender<TurnMsg>) {
    match p.stream(req, cancel.clone()).await {
        Err(e) => { let _ = tx.send(TurnMsg::Err(e)); }
        Ok(mut s) => {
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => { let _ = tx.send(TurnMsg::Ev(StreamEvent::Done(StopReason::Cancelled))); break; }
                    ev = s.next() => match ev {
                        None => break,
                        Some(Ok(e)) => { let done = matches!(e, StreamEvent::Done(_)); if tx.send(TurnMsg::Ev(e)).is_err() || done { break; } }
                        Some(Err(e)) => { let _ = tx.send(TurnMsg::Err(e)); break; }
                    }
                }
            }
        }
    }
    let _ = tx.send(TurnMsg::End);
}

fn send_list(g: &mut Inner) {
    let Some((off, count)) = g.pending_list.take() else { return };
    let total = g.models.len() as u16;
    let sel = g.selected.as_ref().map(|s| (s.name.clone(), s.endpoint.clone()));
    for (i, m) in g.models.iter().enumerate().skip(off as usize).take(count as usize) {
        let mut flags = m.flags;
        if sel.as_ref() == Some(&(m.name.clone(), m.endpoint.clone())) { flags |= 0x40; }
        let it = am::ModelItem { idx: i as u16, total, list_gen: g.list_gen, model_id: m.model_id, flags, runtime: m.runtime, ctx_k: 0,
            name: m.name.clone(), detail: m.detail.clone(), endpoint: m.endpoint.clone(), addr: m.addr.clone() };
        g.out.push((T_MODEL_ITEM, it.encode()));
    }
    let gen = g.list_gen;
    g.out.push((T_MODEL_LIST_END, am::model_list_end(total, gen, false)));
}

fn send_hist(g: &mut Inner, h: am::HistReq) {
    let before = if h.before_block == 0 { u16::MAX } else { h.before_block };
    let mut budget = h.max_lines.max(1) as usize;
    let mut picked: Vec<usize> = vec![];
    for (i, b) in g.blocks.iter().enumerate().rev() {
        if b.block_id >= before { continue; }
        if h.flags & 1 != 0 && b.block_id != h.before_block { continue; }
        if budget == 0 { break; }
        budget = budget.saturating_sub(b.lines.len().max(1));
        picked.push(i);
    }
    picked.reverse();
    let (first, last) = (picked.first().map(|&i| g.blocks[i].block_id).unwrap_or(0), picked.last().map(|&i| g.blocks[i].block_id).unwrap_or(0));
    let more = picked.first().map(|&i| i > 0).unwrap_or(false);
    let mut out = vec![];
    for &i in &picked {
        let b = &g.blocks[i];
        out.push((T_BLOCK_BEGIN, am::block_begin(CONV, b.block_id, b.turn_id, b.kind, 0x01)));
        for (k, (r, l)) in b.lines.iter().enumerate() {
            let last = if k + 1 == b.lines.len() { 0x10 } else { 0 };
            out.push((T_LINE_PUT, am::line_put(CONV, b.block_id, k as u16, *r, 0x01 | last, l)));
        }
        out.push((T_BLOCK_END, am::block_end(CONV, b.block_id, b.lines.len() as u16, 0)));
    }
    out.push((T_HIST_DONE, am::hist_done(CONV, first, last, more)));
    g.out.extend(out);
}

fn flush_appends(g: &mut Inner, force: bool) {
    let Some(t) = g.turn.as_mut() else { return };
    if t.pending.is_empty() || (!force && t.last_flush.elapsed() < APPEND_FLUSH && !t.pending.iter().any(|a| a.complete)) { return; }
    let bid = t.block_id.unwrap();
    // merge consecutive appends of the same line
    let mut merged: Vec<wrap::Append> = vec![];
    for a in t.pending.drain(..) {
        if let Some(l) = merged.last_mut() { if l.line_idx == a.line_idx && !l.complete { l.text.push_str(&a.text); l.complete = a.complete; continue; } }
        merged.push(a);
    }
    for a in merged {
        while t.lines.len() <= a.line_idx as usize { t.lines.push(String::new()); }
        t.lines[a.line_idx as usize].push_str(&a.text);
        let flags = if a.complete { 0x01 } else { 0 } | 0x02;
        // split into ≤255-byte str8 pieces at char boundaries
        let mut off = a.byte_off as usize; let mut rest = a.text.as_str();
        loop {
            let piece = am::trunc(rest, 200);
            let last_piece = piece.len() == rest.len();
            let f = if last_piece { flags } else { 0x02 };
            g.out.push((T_STREAM_APPEND, am::stream_append(CONV, bid, a.line_idx, off.min(255) as u8, f, piece)));
            g.stats.appends_sent += 1;
            off += piece.len(); rest = &rest[piece.len()..];
            if last_piece { break; }
        }
        if a.complete { g.stats.lines_sent += 1; }
    }
    t.last_flush = Instant::now();
}

fn poll_turn(g: &mut Inner) {
    let Some(t) = g.turn.as_mut() else { return };
    let mut ended = false;
    loop {
        match t.rx.try_recv() {
            Ok(TurnMsg::Ev(StreamEvent::TextDelta(s))) => {
                if t.block_id.is_none() {
                    let b = g.next_block; g.next_block += 1; t.block_id = Some(b);
                    g.out.push((T_BLOCK_BEGIN, am::block_begin(CONV, b, t.turn_id, kind::MODEL, 0x02)));
                }
                if t.first { t.first = false; }
                t.tokens += 1; t.last_token = Instant::now();
                t.raw.push_str(&s);
                let mut v = vec![]; t.stream.push(&s, &mut v); t.pending.extend(v);
            }
            Ok(TurnMsg::Ev(StreamEvent::Done(r))) => { t.stop = Some(r); }
            Ok(TurnMsg::Ev(StreamEvent::Usage { output, .. })) => { if output.is_some() { t.usage_out = output; } }
            Ok(TurnMsg::Ev(_)) => {}
            Ok(TurnMsg::Err(e)) => { t.error = Some(e); }
            Ok(TurnMsg::End) | Err(std::sync::mpsc::TryRecvError::Disconnected) => { ended = true; break; }
            Err(std::sync::mpsc::TryRecvError::Empty) => break,
        }
    }
    let t = g.turn.as_mut().unwrap();
    if t.last_hb.elapsed() >= Duration::from_secs(1) && !ended {
        t.last_hb = Instant::now();
        let st = if t.first { turn_state::THINKING } else { turn_state::STREAMING };
        let el = t.started.elapsed().as_secs() as u16;
        let tps = if el > 0 { (t.tokens * 10 / el as u32) as u16 } else { 0 };
        let (tid, since) = (t.turn_id, t.last_token.elapsed().as_secs() as u16);
        g.out.push((T_HEARTBEAT, am::heartbeat(tid, el, since, st)));
        g.out.push((T_STATUS, am::status(tid, st, el, tps, if st == turn_state::THINKING { 0x04 } else { 0 }, "")));
    }
    if !ended { flush_appends(g, false); return; }
    // finish the turn
    let t = g.turn.as_mut().unwrap();
    let stopped = t.stop_requested || t.stop == Some(StopReason::Cancelled);
    // A reasoning model can spend the whole budget thinking and end with no answer text.
    // Never end such a turn silently: put a visible note in the log instead.
    if t.raw.is_empty() && !stopped && t.error.is_none() {
        let note = if t.stop == Some(StopReason::MaxTokens) { "(no answer: reasoning used the token limit)" } else { "(no answer from model)" };
        let b = g.next_block; g.next_block += 1; t.block_id = Some(b);
        g.out.push((T_BLOCK_BEGIN, am::block_begin(CONV, b, t.turn_id, kind::MODEL, 0x02)));
        let mut v = vec![]; t.stream.push(note, &mut v); t.pending.extend(v);
    }
    let mut v = vec![]; t.stream.finish(&mut v); t.pending.extend(v);
    if t.block_id.is_some() { flush_appends(g, true); }
    let t = g.turn.take().unwrap();
    let (reason, bflags) = if stopped { (turn_end::STOPPED, 0x01) }
        else if t.error.is_some() { (turn_end::ERROR, 0x04) }
        else if t.stop == Some(StopReason::MaxTokens) { (turn_end::LENGTH, 0) }
        else { (turn_end::COMPLETE, 0) };
    if let Some(e) = &t.error {
        if !stopped {
            g.err_id += 1; let id = g.err_id;
            let (code, text) = match e { ProviderError::Timeout => (am::err::TIMEOUT, "No response from model"), ProviderError::Stall => (am::err::STALL, "Model stopped responding"),
                ProviderError::Auth => (am::err::AUTH, "Key rejected"), ProviderError::NoKey => (am::err::AUTH, "Add a key on desktop"), ProviderError::Rate => (am::err::RATE, "Rate limited"),
                ProviderError::Connect(_) => (am::err::NETWORK, "Cannot reach model"), _ => (am::err::PROVIDER, "Provider error") };
            let src = g.selected.as_ref().map(|m| m.endpoint.clone()).unwrap_or_default();
            let detail = crate::security::redact::redact(&e.to_string(), &g.known);
            g.out.push((T_ERROR, am::error(id, code, t.turn_id, 0x01 | 0x40, &src, text, &detail)));
            g.stats.errors += 1;
        }
    }
    if let Some(b) = t.block_id {
        g.out.push((T_BLOCK_END, am::block_end(CONV, b, t.lines.len() as u16, bflags)));
        g.blocks.push(StoredBlock { block_id: b, turn_id: t.turn_id, kind: kind::MODEL, lines: t.lines.iter().map(|l| (role::MODEL, l.clone())).collect() });
    }
    let mut reply = t.raw.clone();
    if stopped { reply.push_str(" [interrupted]"); }
    // keep user/assistant alternation even when the model gave no text
    g.history.push(Message::text(Role::Assistant, if t.raw.is_empty() { "[no answer]".into() } else { reply }));
    let dur = t.started.elapsed().as_secs() as u16;
    g.out.push((T_TURN_END, am::turn_end(t.turn_id, reason, t.usage_out.unwrap_or(t.tokens), 0, dur)));
    g.out.push((T_STATUS, am::status(t.turn_id, turn_state::IDLE, dur, 0, 0, "")));
    g.stats.turns_ended += 1; g.stats.last_turn_end = Some(reason);
    g.stats.last_reply_chars = t.raw.chars().count() as u32;
    g.stats.last_reply_head = crate::security::redact::redact(&t.raw.chars().take(80).collect::<String>(), &g.known);
}
