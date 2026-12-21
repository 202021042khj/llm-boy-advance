//! Agent runtime (spec §10.5): modes, the step loop, batch execution with a result for
//! every call_id (F-1), stop/interrupt, termination rules, the text fallback protocol and
//! the approval hand-off. The runner is transport-agnostic: it talks to the ChatEngine
//! through `AgentEvent`s and gets approval outcomes back on oneshot channels.
pub mod prompts;
pub mod text_protocol;

use crate::approval::{flag, Outcome, Subject};
use crate::policy::{self, rules::RuleKind, Mode, Risk, Taint, ToolKind, Verdict};
use crate::providers::accumulator::Accumulator;
use crate::providers::errors::ProviderError;
use crate::providers::types::*;
use crate::providers::ChatProvider;
use crate::tools::{self, Plan, Planned, SessionTools, ToolEnv, ToolOut};
use futures::StreamExt;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

pub const MAX_CALLS_PER_MSG: usize = 8;

/// Card status codes (CARD_UPSERT.status).
pub mod card { pub const QUEUED: u8 = 0; pub const WAIT: u8 = 1; pub const RUNNING: u8 = 2; pub const OK: u8 = 3; pub const ERROR: u8 = 4; pub const DENIED: u8 = 5; pub const BLOCKED: u8 = 6; pub const SKIPPED: u8 = 7; pub const STOPPED: u8 = 8; }

#[derive(Debug, Clone, PartialEq)]
pub struct CardUpdate { pub card_id: u16, pub step: u16, pub tool: u8, pub status: u8, pub risk: u8, pub flags: u8, pub arg: String, pub summary: String, pub preview: Vec<(u8, String)>, pub elapsed_ds: u16, pub lenient: bool }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason { Complete, Length, Stopped, Interrupted, Error, StepLimit, LoopDetected, WaitingUser }

pub enum AgentEvent {
    Text(String),
    Thought { secs: u32, text: String },
    Step { step: u32, max: u32, activity: String },
    Card(CardUpdate),
    Approval(Subject, oneshot::Sender<Outcome>),
    Plan(tools::TodoState),
    Toast(String),
    Usage(u32),
    Error(ProviderError),
    /// M6: this model must use the text tool protocol from now on (engine remembers it).
    UseTextTools(String),
    Done { reason: EndReason, history: Vec<Message>, step: u32 },
}

/// Session-scoped agent state shared between the engine (ROM controls) and the runner.
#[derive(Default)]
pub struct AgentSession {
    pub mode: Mode,
    pub taint: Taint,
    pub rules: policy::rules::Rules,
    pub tools: SessionTools,
    pub ask_all: bool,
    pub next_card: u16,
    pub step_serial: u32,
    pub plan_hash: u64,
}
impl AgentSession {
    /// New chat / workspace change: rules, taint, read-set and plan are dropped.
    pub fn reset(&mut self) { let m = self.mode; let a = self.ask_all; *self = AgentSession { mode: m, ask_all: a, ..Default::default() }; }
}

pub struct RunCfg {
    pub provider: Arc<dyn ChatProvider>,
    pub model: String,
    pub local: bool,
    pub text_tools: bool,
    pub max_steps: u32,
    pub small: bool,
    pub max_tokens: u32,
    pub known_secrets: Vec<String>,
}

pub struct Controls { pub cancel: CancellationToken, pub soft: Arc<AtomicBool>, pub steer: Arc<Mutex<Vec<String>>> }
impl Default for Controls { fn default() -> Self { Controls { cancel: CancellationToken::new(), soft: Arc::new(AtomicBool::new(false)), steer: Arc::new(Mutex::new(vec![])) } } }

fn canon_hash(name: &str, args: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new(); name.hash(&mut h); args.to_string().hash(&mut h); h.finish()
}

/// F-1: every ToolCall in an assistant message must have a ToolResult in the next message.
/// Missing ones are filled with `skipped: not executed`. Returns how many were filled.
pub fn assert_tool_pairs(h: &mut Vec<Message>) -> usize {
    let mut filled = 0;
    let mut i = 0;
    while i < h.len() {
        if h[i].role == Role::Assistant {
            let calls: Vec<(String, String)> = h[i].parts.iter().filter_map(|p| if let Part::ToolCall { id, name, .. } = p { Some((id.clone(), name.clone())) } else { None }).collect();
            if !calls.is_empty() {
                let has_next = h.get(i + 1).map(|m| m.role == Role::Tool).unwrap_or(false);
                if !has_next { h.insert(i + 1, Message { role: Role::Tool, parts: vec![] }); }
                let next = &mut h[i + 1];
                for (id, name) in calls {
                    if !next.parts.iter().any(|p| matches!(p, Part::ToolResult { call_id, .. } if *call_id == id)) {
                        next.parts.push(Part::ToolResult { call_id: id, name, content: "skipped: not executed".into(), is_error: true }); filled += 1;
                    }
                }
            }
        }
        i += 1;
    }
    if filled > 0 { eprintln!("[agent] assert_tool_pairs filled {filled} missing tool_result(s)"); }
    filled
}

fn tool_code(k: ToolKind) -> u8 { k as u8 }
fn risk_u8(r: Risk) -> u8 { match r { Risk::R0 => 0, Risk::R1 => 1, Risk::R2 => 2, _ => 3 } }

fn arg_of(p: &Planned, name: &str) -> String {
    match &p.plan {
        Plan::Read { rel, .. } | Plan::List { rel, .. } | Plan::Write { rel, .. } => rel.as_string(),
        Plan::Search { pattern, .. } => pattern.clone(),
        Plan::Run { command, .. } => command.clone(),
        Plan::Fetch { url, .. } => url.clone(),
        Plan::Todo { goal, .. } => goal.clone().unwrap_or_else(|| name.into()),
    }
}

/// Build the frozen subject shown on the sheet.
pub fn subject_for(p: &Planned, call_id: &str, risk: Risk, reasons: Vec<String>, scope: Option<String>, taint: bool, ws_root: &str, card_id: u16) -> Subject {
    let (title, target, cwd, diff, preview, facts, truncated) = match &p.plan {
        Plan::Write { rel, diff, adds, dels, hunks, created, .. } => {
            let pv = tools::diff_preview(diff, 6);
            let changes = diff.lines().filter(|l| (l.starts_with('+') || l.starts_with('-')) && !l.starts_with("+++") && !l.starts_with("---")).count();
            (if p.facts.tool == ToolKind::Edit { "Edit this file?" } else if *created { "Create this file?" } else { "Overwrite this file?" }.to_string(),
             rel.as_string(), ".".to_string(), diff.clone(), pv,
             vec![format!("+{adds} \u{2212}{dels} \u{b7} {hunks} hunks \u{b7} in workspace \u{b7} net: no")], changes > 6)
        }
        Plan::Run { command, cwd_rel, timeout, class, .. } => {
            let pv: Vec<(u8, String)> = command.lines().take(6).map(|l| (crate::approval::pkind::CMD, l.to_string())).collect();
            ("Run this command?".into(), command.clone(), cwd_rel.as_string(), String::new(), pv,
             vec![format!("cwd {} \u{b7} timeout {timeout}s \u{b7} net: {}", cwd_rel.as_string(), if class.network { "yes" } else { "no" }), if class.compound { "compound command".into() } else { "simple command".into() }],
             command.lines().count() > 6)
        }
        Plan::Fetch { url, origin, .. } => ("Fetch this page?".into(), url.clone(), ".".into(), String::new(), vec![], vec![format!("{origin} \u{b7} GET \u{b7} result is untrusted")], false),
        Plan::Read { rel, .. } => ("Read this sensitive file?".into(), rel.as_string(), ".".into(), String::new(), vec![], vec!["contents go to the model".into()], false),
        _ => ("Allow this?".into(), arg_of(p, ""), ".".into(), String::new(), vec![], vec![], false),
    };
    let (_, hidden) = crate::approval::visible(&target);
    let scope = if hidden { None } else { scope };
    let mut flags = 0u8;
    if scope.is_some() { flags |= flag::ALWAYS; }
    if taint { flags |= flag::SRC_WEB; }
    if risk >= Risk::R3 { flags |= flag::HOLD; }
    if truncated && risk >= Risk::R2 { flags |= flag::MUST_VIEW_FULL; }
    let mut reasons = reasons;
    if hidden { reasons.insert(0, "hidden characters shown as \u{27E8}U+..\u{27E9}".into()); }
    // canonical args: what will actually run (normalised path/command/url, frozen content)
    let args = match &p.plan {
        Plan::Write { rel, bytes, .. } => serde_json::json!({"path": rel.as_string(), "content_sha256": crate::approval::hex(crate::policy::sandbox::sha256(bytes))}),
        Plan::Run { command, timeout, .. } => serde_json::json!({"command": command, "timeout": timeout}),
        Plan::Fetch { url, .. } => serde_json::json!({"url": url}),
        _ => p.args.clone(),
    };
    let base = if let Plan::Write { base, .. } = &p.plan { *base } else { None };
    Subject { call_id: call_id.into(), tool: p.facts.tool, risk, reasons, title, target, cwd, workspace_root: ws_root.into(), args, diff, preview, facts,
        scope, flags, base_hash: base, card_id, view_ref: card_id, truncated }
}

struct Ctx { tx: mpsc::UnboundedSender<AgentEvent>, sess: Arc<Mutex<AgentSession>>, env: Arc<ToolEnv>, ctl: Controls, step: u32 }

impl Ctx {
    fn send(&self, e: AgentEvent) { let _ = self.tx.send(e); }
    fn card(&self, c: &CardUpdate) { self.send(AgentEvent::Card(c.clone())); }
}

enum CallEnd { Done(ToolOut), Denied, Stopped }

/// Run one user turn to completion.
pub async fn run_turn(cfg: RunCfg, mut history: Vec<Message>, sess: Arc<Mutex<AgentSession>>, env: Arc<ToolEnv>, ctl: Controls, tx: mpsc::UnboundedSender<AgentEvent>) {
    let mode = sess.lock().unwrap().mode;
    sess.lock().unwrap().taint.clear_on_user_message();
    let tool_specs = tools::schema::for_mode(mode, cfg.small);
    let names: Vec<&str> = tool_specs.iter().map(|t| t.name).collect();
    let mut text_mode = cfg.text_tools && mode != Mode::Chat;
    let ws_root = env.ws.as_ref().map(|w| w.root.to_string_lossy().into_owned());
    let mut cx = Ctx { tx, sess, env, ctl, step: 0 };
    let (mut last_sig, mut same_n, mut err_run, mut len_run, mut parse_fail) = (0u64, 0u32, 0u32, 0u32, 0u32);
    let reason;
    let mut needs_summary = false;
    let user_text = history.iter().rev().find(|m| m.role == Role::User).map(|m| m.joined_text()).unwrap_or_default();
    let mut fell_back = false;
    loop {
        cx.step += 1;
        if cx.step > cfg.max_steps { reason = EndReason::StepLimit; needs_summary = true; break; }
        if cx.ctl.cancel.is_cancelled() { reason = EndReason::Stopped; break; }
        assert_tool_pairs(&mut history);
        cx.send(AgentEvent::Step { step: cx.step, max: cfg.max_steps, activity: "thinking".into() });
        let block = if text_mode { Some(text_protocol::prompt_block(&tool_specs, cfg.small)) } else { None };
        let req = ChatRequest { model: cfg.model.clone(), system: Some(prompts::system(mode, ws_root.as_deref(), block.as_deref(), cfg.small)), messages: history.clone(),
            max_tokens: Some(cfg.max_tokens), temperature: Some(if cfg.small { 0.2 } else { 0.7 }), num_ctx: Some(8192),
            tools: if text_mode || mode == Mode::Chat { vec![] } else { tool_specs.iter().map(|t| ToolDef { name: t.name.into(), description: t.description.into(), parameters: t.parameters.clone() }).collect() },
            stop: if text_mode { vec!["</tool_call>".into()] } else { vec![] } };
        let resp = match stream_step(&cfg, req, &cx, text_mode).await {
            Ok(r) => r,
            Err(e) => {
                // a local server that rejects `tools` → retry this step with the text protocol
                if !text_mode && mode != Mode::Chat && matches!(&e, ProviderError::Http(crate::providers::errors::ErrorClass::ToolsUnsupported, _, _)) {
                    text_mode = true; cx.step -= 1; cx.send(AgentEvent::Toast("Model has no tool support: using text tools".into())); cx.send(AgentEvent::UseTextTools(cfg.model.clone())); continue;
                }
                if cx.ctl.cancel.is_cancelled() { reason = EndReason::Stopped; } else { cx.send(AgentEvent::Error(e)); reason = EndReason::Error; }
                break;
            }
        };
        if resp.stop == StopReason::Cancelled || cx.ctl.cancel.is_cancelled() {
            // keep partial text; no calls run
            let mut parts = resp.parts.clone(); parts.retain(|p| !matches!(p, Part::ToolCall { .. }));
            if !parts.is_empty() { history.push(Message { role: Role::Assistant, parts }); }
            reason = EndReason::Stopped; break;
        }
        if resp.stop == StopReason::MaxTokens { len_run += 1; if len_run >= 2 { history.push(Message { role: Role::Assistant, parts: resp.parts.clone() }); reason = EndReason::Length; needs_summary = true; break; } } else { len_run = 0; }
        // calls: native first; text protocol only on assistant output when no native calls
        let mut calls: Vec<(String, String, Value, bool)> = resp.parts.iter().filter_map(|p| if let Part::ToolCall { id, name, args, .. } = p { Some((id.clone(), name.clone(), args.clone(), false)) } else { None }).collect();
        let mut assistant_parts = resp.parts.clone();
        let mut text_results: Vec<String> = vec![];
        // M6: a model that accepts `tools` but never calls them correctly → text protocol
        // (first step only, once per turn; conservative heuristics, see missed_tool_call)
        if !text_mode && !fell_back && mode != Mode::Chat && cx.step == 1 {
            let malformed = resp.stop == StopReason::MalformedToolCall || calls.iter().any(|(_, n, a, _)| !names.contains(&n.as_str()) || (a.is_string() && serde_json::from_str::<Value>(a.as_str().unwrap_or("")).map(|v| !v.is_object()).unwrap_or(true)));
            if malformed || (calls.is_empty() && missed_tool_call(&user_text, &resp.text, &names)) {
                fell_back = true; text_mode = true; cx.step -= 1;
                cx.send(AgentEvent::Toast("Model did not call tools: switching to text tools".into()));
                cx.send(AgentEvent::UseTextTools(cfg.model.clone()));
                continue;
            }
        }
        if calls.is_empty() && mode != Mode::Chat && (text_mode || resp.text.contains("<tool_call")) {
            match text_protocol::parse(&resp.text, &names, text_mode) {
                text_protocol::Parsed::Call { name, args, lenient, extra_calls, .. } => {
                    parse_fail = 0;
                    let id = format!("t{}", cx.step);
                    calls.push((id.clone(), name, args, lenient));
                    for k in 0..extra_calls { text_results.push(text_protocol::format_result(&format!("{id}x{k}"), "?", "skipped", "skipped: one call per message")); }
                }
                text_protocol::Parsed::Invalid { reason: why, .. } => {
                    parse_fail += 1;
                    history.push(Message { role: Role::Assistant, parts: assistant_parts });
                    if parse_fail > 2 { reason = EndReason::Error; needs_summary = true; break; }
                    cx.send(AgentEvent::Toast("tool call not understood; asking again".into()));
                    history.push(Message::text(Role::User, format!("<tool_result status=\"error\">Invalid tool call: {why}. Use exactly: <tool_call>{{\"name\":…,\"arguments\":{{…}}}}</tool_call></tool_result>")));
                    continue;
                }
                text_protocol::Parsed::None => {}
            }
        }
        if calls.is_empty() {
            history.push(Message { role: Role::Assistant, parts: assistant_parts });
            reason = if resp.stop == StopReason::MaxTokens { EndReason::Length } else { EndReason::Complete };
            break;
        }
        let native = !resp.parts.iter().all(|p| !matches!(p, Part::ToolCall { .. }));
        if native {
            // a malformed native call keeps its raw string args; it gets an error result below
            assistant_parts.retain(|_| true);
        }
        history.push(Message { role: Role::Assistant, parts: assistant_parts });
        // ---- batch
        let mut results: Vec<(String, String, ToolOut, &'static str)> = vec![];
        let mut ended: Option<EndReason> = None;
        let total = calls.len();
        for (i, (id, name, args, lenient)) in calls.into_iter().enumerate() {
            if let Some(e) = ended {
                let msg = match e { EndReason::WaitingUser => "skipped: an earlier call in this batch was denied", EndReason::Interrupted => "skipped: user interrupted", _ => "skipped: user stopped" };
                results.push((id, name, ToolOut::err(msg), "skipped")); continue;
            }
            if i >= MAX_CALLS_PER_MSG { results.push((id, name, ToolOut::err("skipped: too many calls in one message"), "skipped")); continue; }
            let sig = canon_hash(&name, &args);
            if sig == last_sig { same_n += 1; } else { same_n = 1; last_sig = sig; }
            let (out, status) = match run_call(&cx, &id, &name, &args, lenient, ws_root.as_deref().unwrap_or("")).await {
                CallEnd::Done(o) => { let st = if o.is_error { if o.content.starts_with("blocked by policy") { "blocked" } else { "error" } } else { "ok" }; (o, st) }
                CallEnd::Denied => { ended = Some(EndReason::WaitingUser); (ToolOut::err("User denied this action."), "denied") }
                CallEnd::Stopped => { ended = Some(EndReason::Stopped); (ToolOut::err("stopped by user (process tree killed)"), "skipped") }
            };
            if status == "error" { err_run += 1; } else if status == "ok" { err_run = 0; }
            results.push((id, name, out, status));
            if ended.is_none() && cx.ctl.cancel.is_cancelled() { ended = Some(EndReason::Stopped); }
            if ended.is_none() && cx.ctl.soft.load(Ordering::SeqCst) && i + 1 < total { ended = Some(EndReason::Interrupted); }
        }
        // ---- results into history (every call_id gets one)
        if native {
            let parts = results.iter().map(|(id, name, o, _)| Part::ToolResult { call_id: id.clone(), name: name.clone(), content: crate::security::redact::redact(&o.content, &cfg.known_secrets), is_error: o.is_error }).collect();
            history.push(Message { role: Role::Tool, parts });
        } else {
            let mut t = String::new();
            for (id, name, o, st) in &results { t.push_str(&text_protocol::format_result(id, name, st, &crate::security::redact::redact(&o.content, &cfg.known_secrets))); t.push('\n'); }
            for r in &text_results { t.push_str(r); t.push('\n'); }
            history.push(Message::text(Role::User, t));
        }
        if let Some(e) = ended { reason = e; break; }
        if cx.ctl.soft.load(Ordering::SeqCst) { reason = EndReason::Interrupted; break; }
        if same_n >= 3 { reason = EndReason::LoopDetected; needs_summary = true; break; }
        if err_run >= 3 { reason = EndReason::Error; needs_summary = true; break; }
        let steer: Vec<String> = std::mem::take(&mut *cx.ctl.steer.lock().unwrap());
        for m in steer { history.push(Message::text(Role::User, m)); }
    }
    assert_tool_pairs(&mut history);
    if needs_summary && !cx.ctl.cancel.is_cancelled() {
        history.push(Message::text(Role::User, "Stop using tools. In 3 short lines: what you did so far and what is left."));
        let req = ChatRequest { model: cfg.model.clone(), system: Some(prompts::system(Mode::Chat, None, None, true)), messages: history.clone(), max_tokens: Some(512), temperature: Some(0.2), num_ctx: Some(8192), ..Default::default() };
        match stream_step(&cfg, req, &cx, false).await {
            Ok(r) if !r.text.trim().is_empty() => history.push(Message { role: Role::Assistant, parts: vec![Part::Text(r.text)] }),
            _ => { let t = "Stopped before finishing. Ask me to continue."; cx.send(AgentEvent::Text(t.into())); history.push(Message::text(Role::Assistant, t)); }
        }
    }
    let step = cx.step;
    cx.send(AgentEvent::Done { reason, history, step });
}

/// Stream one model response, forwarding display text (filtered in text mode) and thinking.
async fn stream_step(cfg: &RunCfg, req: ChatRequest, cx: &Ctx, text_mode: bool) -> Result<crate::providers::accumulator::Completed, ProviderError> {
    let mut acc = Accumulator::new(cx.step);
    let mut s = cfg.provider.stream(req, cx.ctl.cancel.clone()).await?;
    let mut filt = text_protocol::TagFilter::default();
    let (mut th_start, mut th_text): (Option<Instant>, String) = (None, String::new());
    let flush_thought = |th_start: &mut Option<Instant>, th_text: &mut String| {
        if let Some(t0) = th_start.take() {
            let red = crate::security::redact::redact(th_text, &cfg.known_secrets);
            cx.send(AgentEvent::Thought { secs: t0.elapsed().as_secs().max(1) as u32, text: red });
            th_text.clear();
        }
    };
    loop {
        let ev = tokio::select! { _ = cx.ctl.cancel.cancelled() => { acc.push(StreamEvent::Done(StopReason::Cancelled)); break; } e = s.next() => e };
        let Some(ev) = ev else { break };
        let ev = ev?;
        match &ev {
            StreamEvent::ThinkingDelta(t) => { th_start.get_or_insert_with(Instant::now); th_text.push_str(t); }
            StreamEvent::TextDelta(t) => {
                flush_thought(&mut th_start, &mut th_text);
                let shown = if text_mode || t.contains('<') || filt.opened() { filt.push(t) } else { filt.push(t) };
                if !shown.is_empty() { cx.send(AgentEvent::Text(shown)); }
            }
            StreamEvent::ToolCallStart { .. } | StreamEvent::ToolCallDone { .. } => flush_thought(&mut th_start, &mut th_text),
            StreamEvent::Usage { output: Some(o), .. } => cx.send(AgentEvent::Usage(*o)),
            _ => {}
        }
        let done = matches!(ev, StreamEvent::Done(_));
        acc.push(ev);
        if done { break; }
    }
    flush_thought(&mut th_start, &mut th_text);
    let rest = filt.finish(); if !rest.is_empty() { cx.send(AgentEvent::Text(rest)); }
    Ok(acc.finish())
}

async fn run_call(cx: &Ctx, id: &str, name: &str, args: &Value, lenient: bool, ws_root: &str) -> CallEnd {
    let kind = ToolKind::from_name(name);
    let card_id = { let mut s = cx.sess.lock().unwrap(); s.next_card = s.next_card.wrapping_add(1).max(1); s.next_card };
    let mut cu = CardUpdate { card_id, step: cx.step as u16, tool: kind.map(tool_code).unwrap_or(0), status: card::QUEUED, risk: 0, flags: 0, arg: String::new(), summary: String::new(), preview: vec![], elapsed_ds: 0, lenient };
    // malformed native arguments (kept as a raw string by the accumulator)
    if !args.is_object() && !args.is_null() {
        cu.status = card::ERROR; cu.arg = name.into(); cu.summary = "invalid arguments".into(); cx.card(&cu);
        return CallEnd::Done(ToolOut::err("invalid arguments: arguments must be a JSON object"));
    }
    let planned = {
        let s = cx.sess.lock().unwrap();
        tools::plan(&cx.env, &s.tools, name, args)
    };
    let planned = match planned {
        Ok(p) => p,
        Err(e) => {
            cu.arg = args.get("path").or(args.get("command")).or(args.get("url")).and_then(|v| v.as_str()).unwrap_or(name).to_string();
            cu.status = if e.starts_with("blocked by policy") { card::BLOCKED } else { card::ERROR };
            cu.summary = e.chars().take(48).collect(); cx.card(&cu);
            return CallEnd::Done(ToolOut::err(e));
        }
    };
    cu.arg = arg_of(&planned, name);
    let verdict = { let s = cx.sess.lock().unwrap(); policy::decide(&planned.facts, s.mode, &s.taint, &s.rules, s.ask_all) };
    let tainted = cx.sess.lock().unwrap().taint.on;
    if tainted { cu.flags |= 4; }
    let mut approved_subject: Option<Subject> = None;
    match verdict {
        Verdict::Blocked(why) => {
            cu.status = card::BLOCKED; cu.risk = 3; cu.summary = format!("blocked: {why}").chars().take(48).collect(); cx.card(&cu);
            return CallEnd::Done(ToolOut::err(format!("blocked by policy: {why}")));
        }
        Verdict::Auto => {}
        Verdict::Ask { risk, reasons, scope } => {
            cu.risk = risk_u8(risk); cu.status = card::WAIT; cu.summary = "waiting for approval".into(); cx.card(&cu);
            let subj = subject_for(&planned, id, risk, reasons, scope, tainted, ws_root, card_id);
            let (otx, orx) = oneshot::channel();
            cx.send(AgentEvent::Approval(subj.clone(), otx));
            let out = tokio::select! { o = orx => o.unwrap_or(Outcome::Deny), _ = cx.ctl.cancel.cancelled() => { cu.status = card::STOPPED; cu.summary = "stopped".into(); cx.card(&cu); return CallEnd::Stopped; } };
            match out {
                Outcome::Deny => { cu.status = card::DENIED; cu.summary = "Denied by you".into(); cx.card(&cu); return CallEnd::Denied; }
                Outcome::AllowSession => {
                    if let Some(sc) = &subj.scope {
                        let k = match planned.facts.tool { ToolKind::Run => RuleKind::Run, ToolKind::Fetch => RuleKind::Fetch, _ => RuleKind::Write };
                        cx.sess.lock().unwrap().rules.add(k, sc);
                        cx.send(AgentEvent::Toast(format!("Auto-allow: {} {sc}", match k { RuleKind::Run => "run", RuleKind::Fetch => "fetch", RuleKind::Write => "edit" })));
                    }
                }
                Outcome::AllowOnce => {}
            }
            approved_subject = Some(subj);
        }
    }
    // TOCTOU: re-plan and compare the subject hash just before acting
    let planned = if let Some(subj) = &approved_subject {
        let again = { let s = cx.sess.lock().unwrap(); tools::plan(&cx.env, &s.tools, name, args) };
        match again {
            Ok(p2) => {
                let s2 = subject_for(&p2, id, subj.risk, subj.reasons.clone(), subj.scope.clone(), subj.flags & flag::SRC_WEB != 0, ws_root, card_id);
                if s2.content_hash() != subj.content_hash() {
                    cu.status = card::ERROR; cu.summary = "changed since approval".into(); cx.card(&cu);
                    return CallEnd::Done(ToolOut::err("file changed since approval; nothing was done. Read it again."));
                }
                planned // execute the frozen plan, not the re-plan
            }
            Err(e) => { cu.status = card::ERROR; cu.summary = e.chars().take(48).collect(); cx.card(&cu); return CallEnd::Done(ToolOut::err(e)); }
        }
    } else { planned };
    cu.status = card::RUNNING; cu.summary.clear(); cx.card(&cu);
    cx.send(AgentEvent::Step { step: cx.step, max: 0, activity: format!("{} {}", name, cu.arg.chars().take(40).collect::<String>()) });
    let t0 = Instant::now();
    let step_serial = { let mut s = cx.sess.lock().unwrap(); s.step_serial += 1; s.step_serial };
    // execute with the session tool state moved out (no lock across await)
    let mut st = std::mem::take(&mut cx.sess.lock().unwrap().tools);
    let out = tools::execute(&cx.env, &mut st, &planned, step_serial, cx.ctl.cancel.clone()).await;
    let todo = if planned.facts.tool == ToolKind::Todo { Some(st.todo.clone()) } else { None };
    cx.sess.lock().unwrap().tools = st;
    if let Some(t) = todo { cx.send(AgentEvent::Plan(t)); }
    if let Some(src) = &out.taint {
        let mut s = cx.sess.lock().unwrap(); s.taint.mark(src);
        if let Plan::Fetch { origin, .. } = &planned.plan { s.taint.fetched_origins.push(origin.clone()); }
    }
    if out.protected_changed {
        let n = cx.sess.lock().unwrap().rules.reset_run();
        if n > 0 { cx.send(AgentEvent::Toast("rules reset (build files changed)".into())); }
    }
    cu.elapsed_ds = (t0.elapsed().as_millis() / 100).min(u16::MAX as u128) as u16;
    let stopped = cx.ctl.cancel.is_cancelled() && out.content.starts_with("stopped by user");
    cu.status = if stopped { card::STOPPED } else if out.is_error { card::ERROR } else { card::OK };
    cu.summary = out.summary.clone(); cu.preview = out.preview.clone();
    if matches!(planned.plan, Plan::Write { .. }) { cu.flags |= 8; }
    if matches!(planned.plan, Plan::Run { .. }) { cu.flags |= 16; }
    cx.card(&cu);
    if stopped { return CallEnd::Stopped; }
    CallEnd::Done(out)
}

/// Heuristic for "the model wanted a tool but wrote prose instead" (M6, conservative):
/// strong signals are pseudo-call syntax naming one of our tools (`read_file(`, `"name": "read_file"`,
/// `<function…`, `{"name": …, "arguments": …}`); the weak signal (long prose naming a tool while the
/// user asked about a file/path) needs all three parts.
pub fn missed_tool_call(user: &str, reply: &str, names: &[&str]) -> bool {
    let r = reply;
    let named = |n: &str| r.contains(n);
    let any_named = names.iter().any(|n| named(n));
    if !any_named { return false; }
    for n in names {
        for pat in [format!("{n}("), format!("{n} ("), format!("\"{n}\""), format!("<{n}"), format!("{n}{{")] { if r.contains(&pat) { return true; } }
    }
    if r.contains("\"arguments\"") && r.contains("\"name\"") { return true; }
    if r.contains("<function") || r.contains("<tool_use") || r.contains("function-name") { return true; }
    let pathy = user.split(|c: char| c.is_whitespace() || "\"'`,()".contains(c)).any(|w| {
        w.contains('/') || w.rsplit_once('.').map(|(a, e)| !a.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or(false)
    });
    pathy && r.chars().count() >= 1200
}

pub fn timeout_default() -> Duration { Duration::from_secs(120) }
