//! Chat engine (M4/M5): CHAT_SEND → agent runner (Chat mode = one step, no tools) →
//! wrapped STREAM_APPEND lines, thought blocks, tool cards, plan and approval sheets to the
//! ROM; TURN_END, STOP, model list/select, history (HIST_REQ), PC input passthrough, New
//! chat, session rules and the approval verifier (APPROVAL_DECISION is the only approval input).
//! Sync API driven from the link pump (`on_packet`, `poll`); provider I/O runs on an
//! owned tokio runtime and comes back through channels.
pub mod config;
pub mod convs;
pub mod l10n;
pub mod models;

use crate::protocol::appmsg::{self as am, kind, role, turn_end, turn_state};
use crate::protocol::consts::*;
use crate::protocol::msg::{ChatSend, Hello};
use crate::providers::errors::ProviderError;
use crate::providers::types::*;
use crate::security::secrets::{self, SecretStore};
use crate::wrap::{self, DisplayStream};
use config::BridgeConfig;
use models::ModelEntry;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::collections::VecDeque;
use crate::agent::{self, AgentEvent, AgentSession, CardUpdate, EndReason};
use crate::approval::{self, Gate, Outcome, Subject};
use crate::policy::{Mode, sandbox::Workspace};
use crate::security::audit::Audit;
use crate::tools::ToolEnv;
use tokio::sync::{mpsc as tmpsc, oneshot};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio_util::sync::CancellationToken;

pub type Out = Vec<(u8, Vec<u8>)>;
const APPEND_FLUSH: Duration = Duration::from_millis(50);
pub const SYSTEM_PROMPT: &str = "You are a helpful assistant shown on a small handheld screen. Answer concisely in the user's language. Use plain text; avoid tables and wide code.";


use convs::{Conv, ConvStore, SavedBlock as StoredBlock};
use crate::ime_ja::ImeJa;
use l10n::{l10n, Msg};

struct Turn {
    turn_id: u16,
    block_id: Option<u16>,
    rx: tmpsc::UnboundedReceiver<AgentEvent>,
    cancel: CancellationToken,
    soft: Arc<std::sync::atomic::AtomicBool>,
    steer: Arc<Mutex<Vec<String>>>,
    reason: Option<EndReason>,
    any_text: bool,
    step: u32,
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
    #[allow(dead_code)]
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
    pub cards: u32, pub approvals_sent: u32, pub approvals_accepted: u32, pub approvals_rejected: u32, pub thoughts: u32,
    pub conv: u16, pub new_chats: u32, pub mode: u8, pub last_step: u32,
    pub kanji_queries: u32, pub kanji_commits: u32, pub conv_opens: u32, pub conv_lists: u32, pub ui_lang: u8,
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
    conv: u16,
    mode: Mode,
    agent: Arc<Mutex<AgentSession>>,
    env: Arc<ToolEnv>,
    gate: Gate,
    appr_q: VecDeque<(Subject, oneshot::Sender<Outcome>)>,
    appr_open: Option<(Subject, oneshot::Sender<Outcome>, u32)>,
    views: Vec<(u16, String, Vec<(u8, String)>)>,
    open_views: Vec<(u8, u16)>,
    card_blocks: Vec<(u16, u16)>,
    tick: Option<u64>,
    text_tools: Vec<String>,
    // M6
    convs: ConvStore,
    conv_title: String,
    conv_title_user: bool,
    conv_created: u64,
    conv_model: Option<(String, String)>,
    ime: ImeJa,
    ui_lang: u8,
    ui_lang_hint: u8,
}

pub struct ChatEngine {
    inner: Mutex<Inner>,
    rt: tokio::runtime::Runtime,
    secrets: Arc<dyn SecretStore>,
    cfg_path: Option<PathBuf>,
    /// Test hook: fixed model list instead of discovery.
    fixed_models: Option<Vec<ModelEntry>>,
    audit: Arc<Audit>,
}

impl ChatEngine {
    pub fn new(secrets: Arc<dyn SecretStore>, cfg_path: Option<PathBuf>) -> Arc<Self> {
        // W4: start the pwsh AST helper early so its cold start is over before the first command
        #[cfg(windows)]
        std::thread::spawn(crate::policy::pwsh_ast::warm_up);
        Self::build(secrets, cfg_path, None)
    }
    pub fn with_models(secrets: Arc<dyn SecretStore>, models: Vec<ModelEntry>) -> Arc<Self> { Self::build(secrets, None, Some(models)) }
    /// Test hook: fixed models plus an app data dir (config, conversations, IME learning).
    pub fn with_models_in(secrets: Arc<dyn SecretStore>, models: Vec<ModelEntry>, cfg_path: PathBuf) -> Arc<Self> { Self::build(secrets, Some(cfg_path), Some(models)) }
    /// Test hook: replace the IME (e.g. a missing dictionary).
    pub fn set_ime(&self, ime: ImeJa) { self.inner.lock().unwrap().ime = ime; }
    fn build(secrets: Arc<dyn SecretStore>, cfg_path: Option<PathBuf>, fixed: Option<Vec<ModelEntry>>) -> Arc<Self> {
        let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().thread_name("lba-providers").build().expect("tokio");
        let cfg = BridgeConfig::load(&cfg_path);
        let e = Arc::new(ChatEngine { inner: Mutex::new(Inner { cfg, models: vec![], list_gen: 0, scanning: false, scan_rx: None, pending_list: None,
            selected: None, history: vec![], blocks: vec![], next_block: 1, next_turn: 1, accepted: BTreeSet::new(), turn: None,
            cut: wrap::metrics::FONT_G9, text_px: wrap::breaker::TEXT_PX, focus: 0, input_seq: 0, err_id: 0, out: vec![], stats: EngineStats::default(), known: vec![],
            conv: 1, mode: Mode::Chat, agent: Arc::new(Mutex::new(AgentSession { mode: Mode::Chat, ..Default::default() })), env: Arc::new(ToolEnv::new(None)), gate: Gate::new(),
            appr_q: VecDeque::new(), appr_open: None, views: vec![], open_views: vec![], card_blocks: vec![], tick: None, text_tools: vec![],
            convs: ConvStore::open(cfg_path.as_ref().map(|p| p.with_file_name("conversations"))), conv_title: String::new(), conv_title_user: false, conv_created: 0, conv_model: None,
            ime: ImeJa::new(cfg_path.as_ref().and_then(|p| p.parent())), ui_lang: 1, ui_lang_hint: locale_hint() }),
            audit: Arc::new(Audit::new(cfg_path.as_ref().map(|p| p.with_file_name("audit.jsonl")))),
            rt, secrets, cfg_path, fixed_models: fixed });
        {
            let mut g = e.inner.lock().unwrap();
            let first = g.convs.list.first().cloned();
            match first { Some(c) => load_conv(&mut g, c), None => { let id = g.convs.next_id(); g.conv = id; g.stats.conv = id; } }
        }
        e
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
                g.pending_list = Some((r.offset, r.count.clamp(1, 80)));   // ROM models.c MAX_ITEMS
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
                if st == 0 { g.conv_model = m.as_ref().map(|m| (m.name.clone(), m.endpoint.clone())); g.selected = m; g.stats.selected = Some(short.clone()); if s.mode <= 3 && s.mode != 0 { let m = rom_mode(&mut g, s.mode); g.mode = m; g.stats.mode = m.wire(); } }
                g.out.push((T_MODEL_SELECTED, am::model_selected(st, s.model_id, s.mode, &short)));
            },
            T_CHAT_SEND => if let Some(c) = ChatSend::decode(p) { self.on_chat(&mut g, c); },
            T_STOP => if let Some(s) = am::Stop::decode(p) {
                g.stats.stops += 1;
                let soft = s.kind == 1;
                if let Some(t) = g.turn.as_mut() {
                    if s.turn_id == 0 || s.turn_id == t.turn_id {
                        if soft { t.soft.store(true, std::sync::atomic::Ordering::SeqCst); } else { t.stop_requested = true; t.cancel.cancel(); }
                    }
                }
                if !soft { deny_all_approvals(&mut g, &self.audit, 0, "stop"); }
                let tid = g.turn.as_ref().map(|t| t.turn_id).unwrap_or(0);
                if tid != 0 { g.out.push((T_STATUS, am::status(tid, turn_state::STOPPING, 0, 0, 0, ""))); }
            },
            T_APPROVAL_DECISION => if let Some(d) = approval::Decision::decode(p) {
                let tick = g.tick; let (code, outcome) = g.gate.verify(&d, Instant::now(), tick);
                let note = match code { approval::result::ACCEPTED => "", approval::result::HASH_MISMATCH => "request changed", approval::result::CRC_MISMATCH => "screen did not match",
                    approval::result::TOO_EARLY => "too early", approval::result::POLICY_REFUSED => "not allowed", _ => "unknown request" };
                g.out.push((T_APPROVAL_RESULT, approval::result_msg(d.req_id, code, note)));
                self.audit.log("approval_decision", serde_json::json!({"req": d.req_id, "decision": d.decision, "result": code, "hold": d.hold_frames, "frames": d.frames_since_open, "viewed_full": d.flags & 1}));
                if let Some(o) = outcome {
                    if code == approval::result::ACCEPTED && o != Outcome::Deny { g.stats.approvals_accepted += 1; } else if code != approval::result::ACCEPTED { g.stats.approvals_rejected += 1; }
                    if let Some((_, tx, _)) = g.appr_open.take() { let _ = tx.send(o); }
                    if g.focus == 3 { g.focus = 0; g.stats.focus = 0; }
                    open_next_approval(&mut g, &self.audit);
                }
            },
            T_APPROVAL_ASK_WHY => {
                if let Some(t) = g.turn.as_ref() { t.steer.lock().unwrap().push("The user asks: why do you need this? Explain briefly.".into()); }
                { let t = am::toast(0, &l10n::toast(g.ui_lang, "Asked the agent why")); g.out.push((T_TOAST, t)); }
            },
            T_AGENT_CONTROL => if let Some(c) = am::AgentControl::decode(p) { self.agent_control(&mut g, c.op, c.arg); },
            T_CONV_NEW => { if let Some(&m) = p.first() { if m <= 3 { g.mode = rom_mode(&mut g, m); } } self.agent_control(&mut g, am::agent_op::NEW_CHAT, 0); },
            T_SETTINGS_SET => if p.len() >= 2 {
                match p[0] {
                    1 => { let m = rom_mode(&mut g, p[1]); g.mode = m; g.stats.mode = m.wire(); g.agent.lock().unwrap().mode = m; }
                    2 => { g.agent.lock().unwrap().ask_all = p[1] != 0; }
                    _ => {}
                }
            },
            T_RULE_LIST_REQ => send_rules(&mut g),
            T_RULE_REVOKE => if p.len() >= 2 {
                let id = u16::from_le_bytes([p[0], p[1]]);
                let ok = g.agent.lock().unwrap().rules.revoke(id);
                if ok { { let t = am::toast(0, &l10n::toast(g.ui_lang, "Rule revoked")); g.out.push((T_TOAST, t)); } self.audit.log("rule_revoke", serde_json::json!({"id": id})); }
                send_rules(&mut g);
            },
            T_VIEW_OPEN => if let Some(v) = am::ViewOpen::decode(p) {
                let (title, rows) = g.views.iter().find(|x| x.0 == v.ref_id).map(|x| (x.1.clone(), x.2.clone())).unwrap_or_else(|| ("(not available)".into(), vec![]));
                let add = rows.iter().filter(|r| r.0 == 1).count() as u16; let del = rows.iter().filter(|r| r.0 == 2).count() as u16;
                g.open_views.retain(|x| x.0 != v.view); g.open_views.push((v.view, v.ref_id));
                g.out.push((T_VIEW_INFO, am::view_info(v.view, rows.len() as u16, add, del, 0, &title)));
            },
            T_PAGE_REQ => if let Some(r) = am::PageReq::decode(p) {
                if let Some(&(_, rf)) = g.open_views.iter().find(|x| x.0 == r.view) {
                    let rows: Vec<(u8, String)> = g.views.iter().find(|x| x.0 == rf).map(|x| x.2.iter().skip(r.row_off as usize).take(r.rows.min(26) as usize).map(|(k, t)| (*k, am::trunc(t, 120).to_string())).collect()).unwrap_or_default();
                    // ≤ ~900 bytes per packet
                    let mut first = r.row_off; let mut chunk: Vec<(u8, String)> = vec![]; let mut bytes = 0;
                    for row in rows { if bytes + row.1.len() + 2 > 900 && !chunk.is_empty() { g.out.push((T_TEXT_ROWS, am::text_rows(r.view, first, &chunk))); first += chunk.len() as u16; chunk.clear(); bytes = 0; } bytes += row.1.len() + 2; chunk.push(row); }
                    g.out.push((T_TEXT_ROWS, am::text_rows(r.view, first, &chunk)));
                }
            },
            T_HIST_REQ => if let Some(h) = am::HistReq::decode(p) { g.stats.hist_reqs += 1; send_hist(&mut g, h); },
            T_FOCUS => if let Some(f) = am::Focus::decode(p) { g.focus = f.focus; g.stats.focus = f.focus; },
            T_CAPS_UPDATE => if let Some(c) = am::Caps::decode(p) {
                g.cut = c.font_id.min(2); if c.text_px != 0 { g.text_px = c.text_px as i32; }
                if c.ui_lang <= 2 { g.ui_lang = c.ui_lang; g.stats.ui_lang = c.ui_lang; wrap::substitute::set_ui_lang(c.ui_lang); }
                let st = g.ime.status(); let hint = g.ui_lang_hint;
                g.out.push((T_CAPS_ACK, am::caps_ack_m6(0, false, st, hint)));
            },
            T_KANJI_QUERY => { g.stats.kanji_queries += 1; let o = g.ime.on_query(p); g.out.extend(o); },
            T_KANJI_COMMIT => { g.stats.kanji_commits += 1; g.ime.on_commit(p); },
            T_KANJI_CANCEL => g.ime.on_cancel(p),
            T_CONV_LIST_REQ => { g.stats.conv_lists += 1; let (off, n) = (p.first().copied().unwrap_or(0), p.get(1).copied().unwrap_or(16).clamp(1, 32)); send_conv_list(&mut g, off, n); },
            T_CONV_OPEN => if p.len() >= 2 { let id = u16::from_le_bytes([p[0], p[1]]); self.open_conv(&mut g, id); },
            T_CONV_RENAME => if p.len() >= 3 && p.len() >= 3 + p[2] as usize {
                let id = u16::from_le_bytes([p[0], p[1]]);
                self.rename_conv(&mut g, id, &String::from_utf8_lossy(&p[3..3 + p[2] as usize]));
            },
            T_CONV_DELETE => if p.len() >= 2 { let id = u16::from_le_bytes([p[0], p[1]]); self.delete_conv(&mut g, id); },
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
            g.out.push((T_ERROR, am::error(id, am::err::NO_MODEL, 0, 0x02 | 0x40, "bridge", &l10n(g.ui_lang, Msg::NoModel), "")));
            return;
        };
        if g.turn.is_some() {
            g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 1, 0, 0)));
            return;
        }
        let turn_id = g.next_turn; g.next_turn += 1;
        let ub = g.next_block; g.next_block += 1;
        if g.conv_title.is_empty() && !g.conv_title_user { g.conv_title = convs::title_of(&wrap::display_text(&text, &secrets::known_values(self.secrets.as_ref()))); g.conv_created = convs::now_unix(); }
        g.conv_model = Some((model.name.clone(), model.endpoint.clone()));
        g.out.push((T_CHAT_ACCEPT, crate::protocol::msg::chat_accept(c.msg_id, 0, turn_id, ub)));
        // user block replaces the ROM's local echo
        g.known = secrets::known_values(self.secrets.as_ref());
        let lines = wrap::display_lines(&text, &g.known, g.cut, g.text_px);
        g.out.push((T_BLOCK_BEGIN, am::block_begin(g.conv, ub, turn_id, kind::USER, 0x04)));
        for (i, l) in lines.iter().enumerate() {
            let last = if i + 1 == lines.len() { 0x10 } else { 0 };
            g.out.push((T_LINE_PUT, am::line_put(g.conv, ub, i as u16, role::USER, last, l)));
        }
        g.out.push((T_BLOCK_END, am::block_end(g.conv, ub, lines.len() as u16, 0)));
        g.blocks.push(StoredBlock { block_id: ub, turn_id, kind: kind::USER, lines: lines.iter().map(|l| (role::USER, l.clone())).collect() });
        // this app's keys never enter the model context
        let ctx_text = crate::security::redact::redact(&text, &g.known);
        g.history.push(Message::text(Role::User, ctx_text));
        g.out.push((T_STATUS, am::status(turn_id, turn_state::THINKING, 0, 0, 0x04 | if model.local { 0x02 } else { 0 }, "")));
        // start the agent runner (Chat mode = one step, no tools)
        let (tx, rx) = tmpsc::unbounded_channel();
        let ctl = agent::Controls::default();
        let (cancel, soft, steer) = (ctl.cancel.clone(), ctl.soft.clone(), ctl.steer.clone());
        g.agent.lock().unwrap().mode = g.mode;
        let text_tools = g.text_tools.iter().any(|m| *m == model.name);
        let cfg = agent::RunCfg { provider: model.provider.clone().unwrap(), model: model.name.clone(), local: model.local, text_tools,
            max_steps: if model.local { 16 } else { 25 }, small: false, max_tokens: 4096, known_secrets: g.known.clone() };
        self.rt.spawn(agent::run_turn(cfg, g.history.clone(), g.agent.clone(), g.env.clone(), ctl, tx));
        let now = Instant::now();
        let ds = DisplayStream::new(g.known.clone(), g.cut, g.text_px);
        g.turn = Some(Turn { turn_id, block_id: None, rx, cancel, soft, steer, reason: None, any_text: false, step: 0, stream: ds, raw: String::new(), started: now, last_token: now, last_hb: now, last_flush: now,
            pending: vec![], stop_requested: false, tokens: 0, first: true, lines: vec![], stop: None, usage_out: None, error: None });
        g.stats.turns_started += 1;
    }

    /// CONV_OPEN: save the current conversation, load the chosen one, reselect its model when
    /// it is still listed, then CONV_RESET{open} → recent blocks → HIST_DONE.
    fn open_conv(&self, g: &mut Inner, id: u16) {
        if g.turn.is_some() { g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::StopFirst)))); return; }
        g.stats.conv_opens += 1;
        if id != g.conv {
            let Some(c) = g.convs.get(id).cloned() else { g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::ChatNotFound)))); return; };
            deny_all_approvals(g, &self.audit, 3, "conversation switch");
            persist(g);
            load_conv(g, c);
            g.convs.set_current(g.conv);
            g.agent.lock().unwrap().reset();
            let m = g.mode; g.agent.lock().unwrap().mode = m;
            self.audit.log("conv_open", serde_json::json!({"conv": id}));
        }
        g.out.push((T_CONV_RESET, am::conv_reset(g.conv, 0)));
        g.out.push((T_PLAN_RESET, am::plan_reset(1, 0, 0, 0, "")));
        // remembered model
        if let Some((name, ep)) = g.conv_model.clone() {
            let found = g.models.iter().find(|m| m.name == name && m.endpoint == ep && m.provider.is_some()).cloned();
            match found {
                Some(m) => {
                    let changed = g.selected.as_ref().map(|s| s.name != m.name || s.endpoint != m.endpoint).unwrap_or(true);
                    g.stats.selected = Some(m.name.clone());
                    g.out.push((T_MODEL_SELECTED, am::model_selected(0, m.model_id, g.mode.wire(), &m.name)));
                    g.selected = Some(m);
                    if changed { g.out.push((T_TOAST, am::toast(0, am::trunc(&format!("{}: {}", l10n(g.ui_lang, Msg::ModelRestored), name), 80)))); }
                }
                None if g.selected.as_ref().map(|s| s.name != name).unwrap_or(true) => {
                    g.out.push((T_TOAST, am::toast(0, am::trunc(&format!("{}: {}", l10n(g.ui_lang, Msg::ModelMissing), name), 80))));
                }
                None => {}
            }
        }
        let h = am::HistReq { conv_id: g.conv, before_block: 0, max_lines: 60, flags: 0 };
        send_hist(g, h);
    }

    /// CONV_RENAME: user title (≤ 24 chars). Sets the user-title flag so auto-titling never
    /// replaces it. Empty (after cleaning) is ignored.
    fn rename_conv(&self, g: &mut Inner, id: u16, text: &str) {
        let t = convs::clean_user_title(text);
        if t.is_empty() { return; }
        if id == g.conv {
            g.conv_title = t; g.conv_title_user = true;
            persist(g);
        } else if !g.convs.rename(id, &t) { g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::ChatNotFound)))); return; }
        self.audit.log("conv_rename", serde_json::json!({"conv": id}));
        g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::ChatRenamed))));
    }

    /// CONV_DELETE: remove the file and its history. Deleting the open conversation switches to
    /// the most recent remaining one (CONV_RESET{open} + history), or to a new empty one
    /// (CONV_RESET{new}) when none remain. The ROM asks for the list again afterwards.
    fn delete_conv(&self, g: &mut Inner, id: u16) {
        if id == g.conv {
            if g.turn.is_some() { g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::StopFirst)))); return; }
            deny_all_approvals(g, &self.audit, 3, "conversation delete");
            g.convs.remove(id);
            // forget the in-memory copy first: the switch below must not save it back
            g.history.clear(); g.blocks.clear(); g.card_blocks.clear(); g.views.clear();
            g.conv_title.clear(); g.conv_title_user = false;
            match g.convs.most_recent().map(|c| c.id) {
                Some(next) => { g.conv = 0; self.open_conv(g, next); }
                None => self.agent_control(g, am::agent_op::NEW_CHAT, 0),
            }
        } else {
            if g.convs.get(id).is_none() { g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::ChatNotFound)))); return; }
            g.convs.remove(id);
        }
        self.audit.log("conv_delete", serde_json::json!({"conv": id}));
        g.out.push((T_TOAST, am::toast(0, &l10n(g.ui_lang, Msg::ChatDeleted))));
    }

    /// Desktop: OS/webview locale → CAPS_ACK ui_lang_hint.
    pub fn set_ui_lang_hint(&self, lang: &str) { self.inner.lock().unwrap().ui_lang_hint = lang_code(lang); }
    pub fn ime_clear_learning(&self) { self.inner.lock().unwrap().ime.clear_learning(); }
    pub fn ime_import_skk(&self, text: &str) -> usize { self.inner.lock().unwrap().ime.import_skk(text) }
    pub fn ime_status(&self) -> u8 { self.inner.lock().unwrap().ime.status() }
    /// Conversation summaries (id, title, model, updated) for the desktop.
    pub fn conversations(&self) -> Vec<(u16, String, String, u64)> {
        let g = self.inner.lock().unwrap();
        g.convs.list.iter().map(|c| (c.id, c.title.clone(), c.model.as_ref().map(|m| m.0.clone()).unwrap_or_default(), c.updated)).collect()
    }
    pub fn current_conv_id(&self) -> u16 { self.inner.lock().unwrap().conv }

    fn agent_control(&self, g: &mut Inner, op: u8, arg: u32) {
        use am::agent_op::*;
        match op {
            NEW_CHAT => {
                if g.turn.is_some() { { let t = l10n(g.ui_lang, Msg::StopFirst); g.out.push((T_TOAST, am::toast(0, &t))); } return; }
                deny_all_approvals(g, &self.audit, 3, "new chat");
                persist(g);
                g.history.clear(); g.blocks.clear(); g.card_blocks.clear(); g.views.clear();
                g.agent.lock().unwrap().reset();
                let m = g.mode; g.agent.lock().unwrap().mode = m;
                g.conv_title.clear(); g.conv_title_user = false; g.conv_created = 0; g.next_block = 1; g.next_turn = 1;
                g.conv = g.convs.next_id().max(g.conv.wrapping_add(1)).max(1);
                g.stats.conv = g.conv; g.stats.new_chats += 1;
                g.out.push((T_CONV_RESET, am::conv_reset(g.conv, 1)));
                g.out.push((T_PLAN_RESET, am::plan_reset(1, 0, 0, 0, "")));
                self.audit.log("new_chat", serde_json::json!({"conv": g.conv}));
            }
            UNDO_LAST => {
                if g.turn.is_some() { { let t = l10n(g.ui_lang, Msg::StopFirst); g.out.push((T_TOAST, am::toast(0, &t))); } return; }
                let r = { let mut a = g.agent.lock().unwrap(); crate::tools::undo_last(&g.env, &mut a.tools) };
                let msg = match r { Ok((step, n)) => format!("Reverted {n} file(s) from step {step}"), Err(e) => e };
                self.audit.log("undo", serde_json::json!({"result": msg}));
                g.out.push((T_TOAST, am::toast(0, am::trunc(&msg, 80))));
            }
            APPROVE_PLAN => {
                if g.mode == Mode::Plan { g.mode = Mode::Agent; g.agent.lock().unwrap().mode = Mode::Agent; g.stats.mode = 1; { let t = am::toast(0, &l10n::toast(g.ui_lang, "Plan approved: Agent mode")); g.out.push((T_TOAST, t)); } }
            }
            ASK_WHY => {
                if let Some(t) = g.turn.as_ref() { t.steer.lock().unwrap().push("The user asks: why do you need this? Explain briefly.".into()); }
                { let t = am::toast(0, &l10n::toast(g.ui_lang, "Asked the agent why")); g.out.push((T_TOAST, t)); }
            }
            COMPACT => g.out.push((T_TOAST, am::toast(0, &l10n::toast(g.ui_lang, "Context is small; nothing to compact")))),
            _ => { let _ = arg; }
        }
    }

    /// Agent workspace (desktop settings). Rules, taint and read-set are dropped (§10.8.6).
    pub fn set_workspace(&self, path: Option<&std::path::Path>, app_dirs: &[PathBuf]) -> Result<String, String> {
        let ws = match path { Some(p) => Some(Arc::new(Workspace::open(p, app_dirs).map_err(|e| e.to_string())?)), None => None };
        let mut g = self.inner.lock().unwrap();
        let root = ws.as_ref().map(|w| w.root.to_string_lossy().into_owned()).unwrap_or_default();
        let mut env = ToolEnv::new(ws);
        env.session_dir = self.cfg_path.as_ref().map(|p| p.with_file_name("sessions").join("current"));
        if let Some(d) = &self.cfg_path { env.app_markers.push(d.parent().map(|x| x.to_string_lossy().into_owned()).unwrap_or_default()); }
        g.env = Arc::new(env);
        g.agent.lock().unwrap().reset();
        self.audit.log("workspace", serde_json::json!({"root": root}));
        Ok(root)
    }
    /// Test hook / desktop: replace the tool environment (web policy, resolver, env source).
    pub fn set_tool_env(&self, env: ToolEnv) { let mut g = self.inner.lock().unwrap(); g.env = Arc::new(env); g.agent.lock().unwrap().reset(); }
    pub fn set_mode(&self, m: Mode) { let mut g = self.inner.lock().unwrap(); g.mode = m; g.stats.mode = m.wire(); g.agent.lock().unwrap().mode = m; }
    /// Models (by name) that must use the text tool protocol.
    pub fn set_text_tools(&self, names: Vec<String>) { self.inner.lock().unwrap().text_tools = names; }
    /// Link tick source (ROM STATUS words seen by the host link).
    pub fn set_tick(&self, t: u64) { self.inner.lock().unwrap().tick = Some(t); }
    /// LINK_LOST / epoch change: open approvals close as Deny and are never revived.
    pub fn link_lost(&self) { let mut g = self.inner.lock().unwrap(); deny_all_approvals(&mut g, &self.audit, 0, "link lost"); }
    /// Desktop input guard saw synthetic input while a sheet was open: invalidate and re-issue.
    pub fn report_injected_input(&self, source: &str) {
        let mut g = self.inner.lock().unwrap();
        self.audit.log("injected_input", serde_json::json!({"source": source}));
        if let Some((subj, tx, _)) = g.appr_open.take() {
            if let Some(req) = g.gate.close_deny() { g.out.push((T_APPROVAL_CANCEL, approval::cancel_msg(req, 1))); }
            g.appr_q.push_front((subj, tx));
            { let t = am::toast(0, &l10n::toast(g.ui_lang, "synthetic input detected")); g.out.push((T_TOAST, t)); }
            open_next_approval(&mut g, &self.audit);
        }
    }
    /// An approval sheet is open on the ROM (desktop input guard: W3 keyboard hook).
    pub fn approval_open(&self) -> bool { self.inner.lock().unwrap().appr_open.is_some() }
    pub fn rules(&self) -> Vec<String> { self.inner.lock().unwrap().agent.lock().unwrap().rules.list.iter().map(|r| r.label()).collect() }
    pub fn revoke_rule(&self, id: u16) -> bool { let g = self.inner.lock().unwrap(); let ok = g.agent.lock().unwrap().rules.revoke(id); ok }
    pub fn audit_events(&self) -> Vec<String> { self.audit.events() }
    pub fn history(&self) -> Vec<Message> { self.inner.lock().unwrap().history.clone() }
    pub fn tainted(&self) -> bool { self.inner.lock().unwrap().agent.lock().unwrap().taint.on }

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
        poll_turn(&mut g, &self.audit);
        std::mem::take(&mut g.out)
    }
}

/// Mode requested by the ROM. Agent-Edit needs the desktop opt-in; otherwise Agent + toast.
fn rom_mode(g: &mut Inner, m: u8) -> Mode {
    let want = Mode::from_wire(m);
    if want == Mode::AgentEdit && !g.cfg.agent_edit_enabled {
        { let t = am::toast(0, &l10n::toast(g.ui_lang, "Agent-Edit: set on desktop")); g.out.push((T_TOAST, t)); }
        return Mode::Agent;
    }
    want
}

/// Desktop OS locale → ui_lang hint (0 ko, 1 en, 2 ja; others en). The app may override it
/// with `set_ui_lang_hint` (webview `navigator.language`).
pub fn locale_hint() -> u8 {
    for k in ["LC_ALL", "LC_MESSAGES", "LANG"] {
        if let Ok(v) = std::env::var(k) { if !v.is_empty() { return lang_code(&v); } }
    }
    1
}
pub fn lang_code(v: &str) -> u8 { let v = v.to_ascii_lowercase(); if v.starts_with("ko") { 0 } else if v.starts_with("ja") { 2 } else { 1 } }

fn current_conv(g: &Inner) -> Conv {
    Conv { id: g.conv, title: g.conv_title.clone(), title_user: g.conv_title_user, created: g.conv_created, updated: convs::now_unix(), agent: g.mode != Mode::Chat,
        model: g.conv_model.clone(), history: g.history.clone(), blocks: g.blocks.clone(), next_block: g.next_block, next_turn: g.next_turn }
}
fn persist(g: &mut Inner) {
    if g.history.is_empty() && g.blocks.is_empty() { return; }
    let c = current_conv(g);
    g.convs.save(c);
    g.convs.set_current(g.conv);
}
fn load_conv(g: &mut Inner, c: Conv) {
    g.conv = c.id; g.stats.conv = c.id;
    g.history = c.history; g.blocks = c.blocks;
    g.next_block = c.next_block.max(g.blocks.iter().map(|b| b.block_id).max().unwrap_or(0).wrapping_add(1)).max(1);
    g.next_turn = c.next_turn.max(1);
    g.conv_title = c.title; g.conv_title_user = c.title_user; g.conv_created = c.created; g.conv_model = c.model;
    g.card_blocks.clear(); g.views.clear(); g.accepted.clear();
}

/// CONV_ITEM (0x2B): u8 idx, u8 total, u16 conv_id, u32 updated_unix, u8 flags (b0 agent,
/// b1 current), str8 title, + M6 trailing str8 model name. The current conversation is always
/// listed first (even when it is still empty: "New chat").
fn send_conv_list(g: &mut Inner, off: u8, n: u8) {
    let mut rows: Vec<Conv> = vec![];
    let cur = current_conv(g);
    rows.push(cur);
    for c in g.convs.list.iter() { if c.id != g.conv { rows.push(c.clone()); } }
    let total = rows.len().min(255) as u8;
    for (i, c) in rows.iter().enumerate().skip(off as usize).take(n as usize) {
        let flags = (c.agent as u8) | if c.id == g.conv { 2 } else { 0 };
        let model = c.model.as_ref().map(|m| m.0.clone()).unwrap_or_default();
        let title = if c.title.is_empty() { String::new() } else { c.title.clone() };
        g.out.push((T_CONV_ITEM, am::W::default().u8(i as u8).u8(total).u16(c.id).u32(c.updated as u32).u8(flags).str8(am::trunc(&title, 96)).str8(am::trunc(&model, 40)).done()));
    }
    if (off as usize) >= rows.len() { g.out.push((T_CONV_ITEM, am::W::default().u8(off).u8(total).u16(0).u32(0).u8(0).str8("").str8("").done())); }
}

fn send_rules(g: &mut Inner) {
    let list = g.agent.lock().unwrap().rules.list.clone();
    let total = list.len().min(255) as u8;
    if list.is_empty() { g.out.push((T_RULE_ITEM, am::rule_item(0, 0, 0, 0, ""))); return; }
    for (i, r) in list.iter().enumerate().take(32) {
        let k = match r.kind { crate::policy::rules::RuleKind::Write => 0, crate::policy::rules::RuleKind::Run => 1, crate::policy::rules::RuleKind::Fetch => 2 };
        g.out.push((T_RULE_ITEM, am::rule_item(i as u8, total, r.id, k, am::trunc(&r.label(), 120))));
    }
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
        out.push((T_BLOCK_BEGIN, am::block_begin(g.conv, b.block_id, b.turn_id, b.kind, 0x01)));
        for (k, (r, l)) in b.lines.iter().enumerate() {
            let last = if k + 1 == b.lines.len() { 0x10 } else { 0 };
            out.push((T_LINE_PUT, am::line_put(g.conv, b.block_id, k as u16, *r, 0x01 | last, l)));
        }
        out.push((T_BLOCK_END, am::block_end(g.conv, b.block_id, b.lines.len() as u16, 0)));
    }
    out.push((T_HIST_DONE, am::hist_done(g.conv, first, last, more)));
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
            g.out.push((T_STREAM_APPEND, am::stream_append(g.conv, bid, a.line_idx, off.min(255) as u8, f, piece)));
            g.stats.appends_sent += 1;
            off += piece.len(); rest = &rest[piece.len()..];
            if last_piece { break; }
        }
        if a.complete { g.stats.lines_sent += 1; }
    }
    t.last_flush = Instant::now();
}

/// Close the open model text block (a card, thought or the end of the turn follows).
fn close_text_block(g: &mut Inner, bflags: u8) {
    let Some(t) = g.turn.as_mut() else { return };
    if t.block_id.is_none() { return; }
    let mut v = vec![]; t.stream.finish(&mut v); t.pending.extend(v);
    flush_appends(g, true);
    let t = g.turn.as_mut().unwrap();
    let b = t.block_id.take().unwrap();
    let lines = std::mem::take(&mut t.lines);
    let tid = t.turn_id;
    t.stream = DisplayStream::new(g.known.clone(), g.cut, g.text_px);
    g.out.push((T_BLOCK_END, am::block_end(g.conv, b, lines.len() as u16, bflags)));
    g.blocks.push(StoredBlock { block_id: b, turn_id: tid, kind: kind::MODEL, lines: lines.into_iter().map(|l| (role::MODEL, l)).collect() });
}

fn new_block(g: &mut Inner) -> u16 { let b = g.next_block; g.next_block += 1; b }

fn emit_thought(g: &mut Inner, secs: u32, text: &str) {
    close_text_block(g, 0);
    let tid = g.turn.as_ref().map(|t| t.turn_id).unwrap_or(0);
    let b = new_block(g);
    // line 0 = collapsed summary; lines 1..=6 = first redacted lines (shown when A expands)
    let mut lines = vec![format!("thought for {secs}s")];
    for l in wrap::display_lines(text, &g.known, g.cut, g.text_px).into_iter().filter(|l| !l.trim().is_empty()).take(6) { lines.push(l); }
    g.out.push((T_BLOCK_BEGIN, am::block_begin(g.conv, b, tid, kind::THOUGHT, 0)));
    for (i, l) in lines.iter().enumerate() {
        let last = if i + 1 == lines.len() { 0x10 } else { 0 };
        g.out.push((T_LINE_PUT, am::line_put(g.conv, b, i as u16, role::THOUGHT, last, l)));
    }
    g.out.push((T_BLOCK_END, am::block_end(g.conv, b, lines.len() as u16, 0)));
    g.blocks.push(StoredBlock { block_id: b, turn_id: tid, kind: kind::THOUGHT, lines: lines.into_iter().map(|l| (role::THOUGHT, l)).collect() });
    g.stats.thoughts += 1;
}

const VERBS: [&str; 8] = ["READ", "LIST", "SEARCH", "WRITE", "EDIT", "RUN", "FETCH", "PLAN"];
const STATUS_WORDS: [&str; 9] = ["queued", "wait", "running", "ok", "error", "denied", "blocked", "skipped", "stopped"];

fn emit_card(g: &mut Inner, c: &CardUpdate) {
    close_text_block(g, 0);
    let tid = g.turn.as_ref().map(|t| t.turn_id).unwrap_or(0);
    let arg = crate::security::redact::redact(&c.arg, &g.known);
    let summary = crate::security::redact::redact(&c.summary, &g.known);
    let block = match g.card_blocks.iter().find(|(id, _)| *id == c.card_id) {
        Some((_, b)) => *b,
        None => {
            let b = new_block(g);
            g.card_blocks.push((c.card_id, b)); if g.card_blocks.len() > 64 { g.card_blocks.remove(0); }
            // anchor block: one CARD_BODY line so a ROM without card support still shows it
            let line = format!("{} {}", VERBS.get(c.tool as usize).unwrap_or(&"TOOL"), am::trunc(&arg, 120));
            g.out.push((T_BLOCK_BEGIN, am::block_begin_ref(g.conv, b, tid, kind::CARD_ANCHOR, 0, c.card_id)));
            g.out.push((T_LINE_PUT, am::line_put(g.conv, b, 0, role::CARD_BODY, 0x10, &line)));
            g.out.push((T_BLOCK_END, am::block_end(g.conv, b, 1, 0)));
            g.blocks.push(StoredBlock { block_id: b, turn_id: tid, kind: kind::CARD_ANCHOR, lines: vec![(role::CARD_BODY, line)] });
            g.stats.cards += 1;
            b
        }
    };
    let mut flags = c.flags; if !c.preview.is_empty() { flags |= 2; }
    let summary = if c.lenient && c.status == agent::card::OK { format!("{summary} (parsed from text)") } else { summary };
    g.out.push((T_CARD_UPSERT, am::card_upsert(c.card_id, block, c.step, c.tool, c.status, c.risk, flags, c.elapsed_ds, c.card_id, &arg, am::trunc(&summary, 120))));
    if matches!(c.status, agent::card::OK | agent::card::ERROR) {
        let n = c.preview.len().min(6) as u8;
        for (i, (k, t)) in c.preview.iter().take(6).enumerate() {
            let t = crate::security::redact::redact(t, &g.known);
            g.out.push((T_CARD_PREVIEW, am::card_preview(c.card_id, i as u8, n, *k, am::trunc(&t, 200))));
        }
    }
    // keep a status word in the anchor for HIST_REQ replays
    if let Some(sb) = g.blocks.iter_mut().find(|b| b.block_id == block) {
        let base = sb.lines[0].1.split(" \u{b7} ").next().unwrap_or("").to_string();
        sb.lines[0].1 = format!("{base} \u{b7} {}", STATUS_WORDS.get(c.status as usize).unwrap_or(&""));
    }
}

fn emit_plan(g: &mut Inner, t: &crate::tools::TodoState) {
    let done = t.items.iter().filter(|i| i.1 == 2).count() as u8;
    g.out.push((T_PLAN_RESET, am::plan_reset(1, t.items.len() as u8, done, 0, am::trunc(&t.goal, 120))));
    for (i, (txt, st)) in t.items.iter().enumerate() { g.out.push((T_PLAN_ITEM, am::plan_item(1, i as u8, *st, am::trunc(txt, 80)))); }
}

/// Open the next queued approval if none is open (one at a time, FIFO).
fn open_next_approval(g: &mut Inner, audit: &Audit) {
    if g.gate.pending.is_some() { return; }
    let Some((subj, tx)) = g.appr_q.pop_front() else { return };
    if tx.is_closed() { return open_next_approval(g, audit); }
    let req_id = g.gate.next_id();
    let qlen = (g.appr_q.len() + 1).min(255) as u8;
    let enc = approval::encode(&subj, req_id, 1, qlen);
    g.gate.open(&enc, req_id, &subj, Instant::now(), g.tick);
    g.out.push((T_APPROVAL_REQ, enc.req.clone()));
    for p in &enc.parts { g.out.push((T_APPROVAL_PART, p.clone())); }
    // approval focus at once: PC text passthrough off (§8.8.6, §10.9.4)
    g.focus = 3; g.stats.focus = 3;
    // full text for the viewer (VIEW_OPEN kind 0 diff / 2 approval_full_text)
    let mut rows: Vec<(u8, String)> = vec![];
    for l in subj.target.lines() { rows.push((3, approval::visible(l).0)); }
    for l in subj.diff.lines() { rows.push((if l.starts_with('+') && !l.starts_with("+++") { 1 } else if l.starts_with('-') && !l.starts_with("---") { 2 } else if l.starts_with("@@") { 3 } else { 0 }, approval::visible(l).0)); }
    g.views.retain(|v| v.0 != subj.view_ref); g.views.push((subj.view_ref, subj.title.clone(), rows)); if g.views.len() > 8 { g.views.remove(0); }
    audit.log("approval_req", serde_json::json!({"req": req_id, "tool": subj.tool.name(), "risk": subj.risk as u8, "target": crate::security::redact::redact(&subj.target, &g.known), "hash": format!("{:02x?}", enc.hash), "scope": subj.scope}));
    g.stats.approvals_sent += 1;
    g.appr_open = Some((subj, tx, req_id));
}

/// Close the open approval as Deny (STOP, link lost, epoch change) and drop the queue.
fn deny_all_approvals(g: &mut Inner, audit: &Audit, reason: u8, why: &str) {
    if let Some(req) = g.gate.close_deny() {
        g.out.push((T_APPROVAL_CANCEL, approval::cancel_msg(req, reason)));
        audit.log("approval_closed", serde_json::json!({"req": req, "why": why}));
    }
    if let Some((_, tx, _)) = g.appr_open.take() { let _ = tx.send(Outcome::Deny); }
    for (_, tx) in g.appr_q.drain(..) { let _ = tx.send(Outcome::Deny); }
    if g.focus == 3 { g.focus = 0; g.stats.focus = 0; }
}

fn poll_turn(g: &mut Inner, audit: &Audit) {
    if g.turn.is_none() { return; }
    let mut ended = false;
    loop {
        let t = g.turn.as_mut().unwrap();
        let ev = match t.rx.try_recv() { Ok(e) => e, Err(tmpsc::error::TryRecvError::Empty) => break, Err(_) => { ended = true; break; } };
        match ev {
            AgentEvent::Text(s) => {
                if t.block_id.is_none() {
                    let b = g.next_block; g.next_block += 1;
                    let t = g.turn.as_mut().unwrap(); t.block_id = Some(b);
                    g.out.push((T_BLOCK_BEGIN, am::block_begin(g.conv, b, t.turn_id, kind::MODEL, 0x02)));
                }
                let t = g.turn.as_mut().unwrap();
                t.first = false; t.any_text = true;
                t.tokens += 1; t.last_token = Instant::now();
                t.raw.push_str(&s);
                let mut v = vec![]; t.stream.push(&s, &mut v); t.pending.extend(v);
            }
            AgentEvent::Thought { secs, text } => { t.last_token = Instant::now(); emit_thought(g, secs, &text); }
            AgentEvent::Step { step, max, activity } => {
                if max > 0 { t.step = step; }
                let (tid, el, st) = (t.turn_id, t.started.elapsed().as_secs() as u16, t.step);
                let total = if max > 0 { max } else { 0 };
                g.out.push((T_STATUS, am::status_step(tid, turn_state::THINKING, el, st.min(255) as u8, total.min(255) as u8, 0, am::trunc(&crate::security::redact::redact(&activity, &g.known), 60))));
                g.stats.last_step = st;
            }
            AgentEvent::Card(c) => emit_card(g, &c),
            AgentEvent::Approval(subj, tx) => { g.appr_q.push_back((subj, tx)); open_next_approval(g, audit); }
            AgentEvent::Plan(tp) => emit_plan(g, &tp),
            AgentEvent::Toast(s) => { let s = crate::security::redact::redact(&s, &g.known); let s = l10n::toast(g.ui_lang, &s); g.out.push((T_TOAST, am::toast(0, am::trunc(&s, 80)))); }
            AgentEvent::Usage(n) => t.usage_out = Some(n),
            AgentEvent::Error(e) => t.error = Some(e),
            AgentEvent::UseTextTools(m) => { if !g.text_tools.contains(&m) { g.text_tools.push(m); } }
            AgentEvent::Done { reason, history, step } => { t.reason = Some(reason); t.step = step; g.history = history; ended = true; break; }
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
    // ---- finish the turn
    let t = g.turn.as_mut().unwrap();
    let reason_ev = t.reason.unwrap_or(EndReason::Error);
    let stopped = t.stop_requested || reason_ev == EndReason::Stopped;
    if !t.any_text && !stopped && t.error.is_none() && t.reason == Some(EndReason::Complete) && g.mode == Mode::Chat {
        // A reasoning model can spend the whole budget thinking: never end silently.
        let note = "(no answer from model)";
        let b = g.next_block; g.next_block += 1;
        let t = g.turn.as_mut().unwrap(); t.block_id = Some(b);
        g.out.push((T_BLOCK_BEGIN, am::block_begin(g.conv, b, t.turn_id, kind::MODEL, 0x02)));
        let mut v = vec![]; t.stream.push(note, &mut v); t.pending.extend(v);
    }
    let t = g.turn.as_ref().unwrap();
    let (reason, bflags) = if stopped { (turn_end::STOPPED, 0x01) }
        else if t.error.is_some() { (turn_end::ERROR, 0x04) }
        else { match reason_ev {
            EndReason::Length => (turn_end::LENGTH, 0), EndReason::Interrupted => (turn_end::INTERRUPTED, 0x02), EndReason::StepLimit => (turn_end::STEP_LIMIT, 0),
            EndReason::LoopDetected => (turn_end::LOOP_DETECTED, 0), EndReason::Error => (turn_end::ERROR, 0x04), _ => (turn_end::COMPLETE, 0) } };
    close_text_block(g, bflags);
    deny_all_approvals(g, audit, 0, "turn ended");
    let t = g.turn.take().unwrap();
    if let Some(e) = &t.error {
        if !stopped {
            g.err_id += 1; let id = g.err_id;
            let (code, msg) = match e { ProviderError::Timeout => (am::err::TIMEOUT, Msg::NoResponse), ProviderError::Stall => (am::err::STALL, Msg::Stalled),
                ProviderError::Auth => (am::err::AUTH, Msg::KeyRejected), ProviderError::NoKey => (am::err::AUTH, Msg::AddKey), ProviderError::Rate => (am::err::RATE, Msg::RateLimited),
                ProviderError::Connect(_) => (am::err::NETWORK, Msg::CannotReach), _ => (am::err::PROVIDER, Msg::ProviderError) };
            let text = l10n(g.ui_lang, msg); let text = text.as_str();
            let src = g.selected.as_ref().map(|m| m.endpoint.clone()).unwrap_or_default();
            let detail = crate::security::redact::redact(&e.to_string(), &g.known);
            let model = g.selected.as_ref().map(|m| m.name.clone()).unwrap_or_default();
            audit.log("provider_error", serde_json::json!({"code": code, "endpoint": src, "model": model, "detail": detail}));
            g.out.push((T_ERROR, am::error(id, code, t.turn_id, 0x01 | 0x40, &src, text, &detail)));
            g.stats.errors += 1;
        }
    }
    // history: keep user/assistant alternation and mark interruptions
    match g.history.last() {
        Some(m) if m.role == Role::User => g.history.push(Message::text(Role::Assistant, if t.raw.is_empty() { "[no answer]".to_string() } else if stopped { format!("{} [interrupted]", t.raw) } else { t.raw.clone() })),
        Some(m) if m.role == Role::Assistant && stopped => { let mut m2 = m.clone(); m2.parts.push(Part::Text(" [interrupted]".into())); *g.history.last_mut().unwrap() = m2; }
        _ => {}
    }
    let dur = t.started.elapsed().as_secs() as u16;
    g.out.push((T_TURN_END, am::turn_end(t.turn_id, reason, t.usage_out.unwrap_or(t.tokens), 0, dur)));
    g.out.push((T_STATUS, am::status(t.turn_id, turn_state::IDLE, dur, 0, 0, "")));
    g.stats.turns_ended += 1; g.stats.last_turn_end = Some(reason);
    persist(g);
    g.stats.last_reply_chars = t.raw.chars().count() as u32;
    g.stats.last_reply_head = crate::security::redact::redact(&t.raw.chars().take(80).collect::<String>(), &g.known);
}
