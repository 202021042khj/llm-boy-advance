//! Tools (spec decision #6, §10.6): read/list/search/write/edit/run_command/web_fetch +
//! todo_write. Every call is first *planned* (arguments validated, targets resolved through
//! the sandbox, diffs computed, the command classified) without side effects; the policy
//! decides on the plan; the approval sheet shows the plan; execution uses only the frozen
//! plan, re-checked just before it acts (TOCTOU).
pub mod fetch;
pub mod run;
pub mod schema;

use crate::policy::sandbox::{FileId, FileMeta, SbErr, Workspace};
use crate::policy::{self, pathnorm::RelPath, sensitive, shell, web::WebPolicy, CallFacts, ToolKind};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

pub const READ_MAX_FILE: u64 = 256 * 1024;
pub const OUT_MAX: usize = 16 * 1024;

pub struct ToolEnv {
    pub ws: Option<Arc<Workspace>>,
    pub session_dir: Option<PathBuf>,
    pub web: WebPolicy,
    pub app_markers: Vec<String>,
    pub env_allow: Vec<String>,
    pub resolver: Option<fetch::Resolver>,
    /// test hook: environment source for run_command (default: process env)
    pub env_source: Option<Vec<(String, String)>>,
    pub small: bool,
}

impl ToolEnv {
    pub fn new(ws: Option<Arc<Workspace>>) -> Self {
        ToolEnv { ws, session_dir: None, web: WebPolicy::default(), app_markers: vec!["llm-boy-advance".into(), "com.llmboyadvance".into()], env_allow: vec![], resolver: None, env_source: None, small: false }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TodoState { pub goal: String, pub items: Vec<(String, u8)> }

/// Per-session mutable state shared by tools.
#[derive(Debug, Default)]
pub struct SessionTools {
    pub read_set: HashMap<String, FileMeta>,
    pub created: HashSet<String>,
    /// undo stack: (step, path, previous bytes or None if the file was created)
    pub backups: Vec<(u32, String, Option<Vec<u8>>)>,
    pub todo: TodoState,
}

#[derive(Debug, Clone)]
pub enum Plan {
    Read { rel: RelPath, offset: usize, limit: usize },
    List { rel: RelPath, depth: usize },
    Search { base: RelPath, pattern: String, mode_name: bool, glob: Option<String>, ci: bool, max: usize },
    Write { rel: RelPath, bytes: Vec<u8>, base: Option<[u8; 32]>, id: Option<FileId>, diff: String, adds: usize, dels: usize, hunks: usize, created: bool },
    Run { command: String, cwd_rel: RelPath, cwd_abs: PathBuf, timeout: u64, class: shell::CmdClass },
    Fetch { url: String, origin: String, max_chars: usize },
    Todo { goal: Option<String>, items: Vec<schema::TodoItem> },
}

#[derive(Debug, Clone)]
pub struct Planned { pub plan: Plan, pub facts: CallFacts, pub args: Value }

#[derive(Debug, Clone, PartialEq)]
pub struct ToolOut { pub content: String, pub is_error: bool, pub summary: String, pub taint: Option<String>, pub protected_changed: bool, pub preview: Vec<(u8, String)> }
impl ToolOut {
    pub fn err(s: impl Into<String>) -> Self { let s = s.into(); ToolOut { summary: s.chars().take(40).collect(), content: s, is_error: true, taint: None, protected_changed: false, preview: vec![] } }
    fn ok(content: String, summary: String) -> Self { ToolOut { content, is_error: false, summary, taint: None, protected_changed: false, preview: vec![] } }
}

fn ws(env: &ToolEnv) -> Result<&Arc<Workspace>, String> { env.ws.as_ref().ok_or_else(|| "no workspace folder is set (choose one in the desktop Agent settings)".to_string()) }
fn sb(e: SbErr) -> String { match e { SbErr::Path(p) => format!("blocked by policy: {p}"), SbErr::Escape(p) => format!("blocked by policy: path resolves outside the workspace ({p})"), e => e.to_string() } }

/// Decode text: UTF-8 (BOM kept aside), UTF-16 with BOM. Returns (text, bom_kind).
pub fn decode_text(b: &[u8]) -> Result<(String, u8), String> {
    if b.starts_with(&[0xEF, 0xBB, 0xBF]) { return std::str::from_utf8(&b[3..]).map(|s| (s.to_string(), 1)).map_err(|_| "invalid UTF-8".into()); }
    if b.starts_with(&[0xFF, 0xFE]) || b.starts_with(&[0xFE, 0xFF]) {
        let le = b[0] == 0xFF;
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect();
        return String::from_utf16(&u).map(|s| (s, if le { 2 } else { 3 })).map_err(|_| "invalid UTF-16".into());
    }
    if b.contains(&0) { return Err("binary file (NUL bytes)".into()); }
    std::str::from_utf8(b).map(|s| (s.to_string(), 0)).map_err(|_| "file is not UTF-8/UTF-16 text (other encodings are not supported)".into())
}
pub fn encode_text(s: &str, bom: u8) -> Vec<u8> {
    match bom {
        1 => { let mut v = vec![0xEF, 0xBB, 0xBF]; v.extend_from_slice(s.as_bytes()); v }
        2 => { let mut v = vec![0xFF, 0xFE]; for u in s.encode_utf16() { v.extend_from_slice(&u.to_le_bytes()); } v }
        3 => { let mut v = vec![0xFE, 0xFF]; for u in s.encode_utf16() { v.extend_from_slice(&u.to_be_bytes()); } v }
        _ => s.as_bytes().to_vec(),
    }
}

pub fn unified(old: &str, new: &str, path: &str) -> (String, usize, usize, usize) {
    let d = similar::TextDiff::from_lines(old, new);
    let (mut a, mut r) = (0, 0);
    for c in d.iter_all_changes() { match c.tag() { similar::ChangeTag::Insert => a += 1, similar::ChangeTag::Delete => r += 1, _ => {} } }
    let hunks = d.grouped_ops(3).len();
    let s = d.unified_diff().context_radius(3).header(&format!("a/{path}"), &format!("b/{path}")).to_string();
    (s, a, r, hunks)
}

/// Validate + resolve a call into a frozen plan. No side effects.
pub fn plan(env: &ToolEnv, st: &SessionTools, name: &str, args: &Value) -> Result<Planned, String> {
    let kind = ToolKind::from_name(name).ok_or_else(|| format!("unknown tool '{name}'"))?;
    let mut facts = CallFacts { tool: kind, ..Default::default() };
    let plan = match kind {
        ToolKind::Read => {
            let a: schema::ReadArgs = schema::parse(args)?;
            let w = ws(env)?; let rel = w.normalize(&a.path).map_err(sb)?;
            let meta = w.stat(&rel).map_err(sb)?.ok_or("file not found")?;
            let r = rel.as_string();
            facts.sensitive = sensitive::is_sensitive(&r);
            facts.multi_link = meta.nlink > 1 && !st.created.contains(&r);
            facts.rel = Some(r);
            Plan::Read { rel, offset: a.offset.unwrap_or(1).max(1) as usize, limit: a.limit.unwrap_or(if env.small { 120 } else { 400 }).clamp(1, 2000) as usize }
        }
        ToolKind::List => {
            let a: schema::ListArgs = schema::parse(args)?;
            let w = ws(env)?; let rel = w.normalize(a.path.as_deref().unwrap_or(".")).map_err(sb)?;
            facts.rel = Some(rel.as_string());
            Plan::List { rel, depth: a.depth.unwrap_or(1).clamp(1, 3) as usize }
        }
        ToolKind::Search => {
            let a: schema::SearchArgs = schema::parse(args)?;
            let w = ws(env)?; let base = w.normalize(a.path.as_deref().unwrap_or(".")).map_err(sb)?;
            let mode_name = match a.mode.as_deref() { None | Some("content") => false, Some("name") => true, Some(m) => return Err(format!("invalid arguments: mode: '{m}' is not content|name")) };
            if !mode_name { regex::RegexBuilder::new(&a.pattern).size_limit(1 << 20).build().map_err(|e| format!("invalid arguments: pattern: {e}"))?; }
            facts.rel = Some(base.as_string());
            Plan::Search { base, pattern: a.pattern, mode_name, glob: a.glob, ci: a.case_insensitive.unwrap_or(false), max: a.max_results.unwrap_or(if env.small { 30 } else { 100 }).clamp(1, 500) as usize }
        }
        ToolKind::Write | ToolKind::Edit => {
            let w = ws(env)?;
            let (path, new_text_fn): (String, Box<dyn Fn(&str) -> Result<String, String>>) = if kind == ToolKind::Write {
                let a: schema::WriteArgs = schema::parse(args)?;
                let c = a.content.clone();
                (a.path, Box::new(move |_old: &str| Ok(c.clone())))
            } else {
                let a: schema::EditArgs = schema::parse(args)?;
                if a.old_string.is_empty() { return Err("invalid arguments: old_string: must not be empty".into()); }
                let (o, n, all) = (a.old_string.clone(), a.new_string.clone(), a.replace_all.unwrap_or(false));
                (a.path, Box::new(move |old: &str| edit_apply(old, &o, &n, all)))
            };
            let rel = w.normalize(&path).map_err(sb)?;
            if rel.is_root() { return Err("invalid arguments: path: is the workspace root".into()); }
            let r = rel.as_string();
            let cur = w.stat(&rel).map_err(sb)?;
            if kind == ToolKind::Edit && cur.is_none() { return Err("file not found (use write_file to create it)".into()); }
            let (old_text, bom, base, id) = match &cur {
                Some(m) => {
                    if m.nlink > 1 { return Err(format!("blocked by policy: {}", SbErr::HardLink(m.nlink))); }
                    let (b, _) = w.read(&rel, 8 << 20).map_err(sb)?;
                    let (t, bom) = decode_text(&b)?;
                    (t, bom, Some(m.sha256), Some(m.id))
                }
                None => (String::new(), 0, None, None),
            };
            // stale-read guard (§10.6): existing files must have been read and be unchanged
            let read = st.read_set.get(&r);
            let read_before = match (&cur, read) { (Some(m), Some(rm)) => rm.sha256 == m.sha256 && rm.id == m.id, (Some(_), None) => false, (None, _) => true };
            if let (Some(m), Some(rm)) = (&cur, read) { if rm.sha256 != m.sha256 { return Err("file changed since you read it; read it again".into()); } }
            if kind == ToolKind::Edit && !read_before && cur.is_some() && read.is_none() { return Err("read the file first (read_file) before editing it".into()); }
            let new_text = new_text_fn(&old_text)?;
            let new_bytes = encode_text(&new_text, bom);
            let (diff, adds, dels, hunks) = unified(&old_text, &new_text, &r);
            facts.exists = cur.is_some(); facts.read_before = read_before;
            facts.protected = sensitive::is_protected(&r); facts.git_internal = sensitive::is_git_internal(&r); facts.sensitive = sensitive::is_sensitive(&r);
            facts.rel = Some(r);
            Plan::Write { rel, bytes: new_bytes, base, id, diff, adds, dels, hunks, created: cur.is_none() }
        }
        ToolKind::Run => {
            let a: schema::RunArgs = schema::parse(args)?;
            let w = ws(env)?;
            if a.command.trim().is_empty() { return Err("invalid arguments: command: empty".into()); }
            let cwd_rel = w.normalize(a.cwd.as_deref().unwrap_or(".")).map_err(sb)?;
            let cwd_abs = w.verify_dir(&cwd_rel).map_err(sb)?;
            let class = shell::classify(&a.command, &w.root.to_string_lossy(), &env.app_markers);
            facts.cmd = Some(class.clone());
            facts.rel = Some(cwd_rel.as_string());
            Plan::Run { command: class.normalized.clone(), cwd_rel, cwd_abs, timeout: a.timeout_sec.unwrap_or(120).clamp(1, 600), class }
        }
        ToolKind::Fetch => {
            let a: schema::FetchArgs = schema::parse(args)?;
            let u = policy::web::check_url(&a.url).map_err(|e| format!("blocked by policy: {e}"))?;
            let origin = policy::web::origin(&u);
            facts.origin = Some(origin.clone());
            Plan::Fetch { url: u.to_string(), origin, max_chars: a.max_chars.unwrap_or(12000).clamp(500, 50000) as usize }
        }
        ToolKind::Todo => {
            let a: schema::TodoArgs = schema::parse(args)?;
            if a.items.len() > 12 { return Err("invalid arguments: items: at most 12".into()); }
            for i in &a.items { if !matches!(i.status.as_str(), "pending" | "in_progress" | "done" | "failed" | "skipped") { return Err(format!("invalid arguments: status: '{}'", i.status)); } }
            Plan::Todo { goal: a.goal, items: a.items }
        }
    };
    Ok(Planned { plan, facts, args: args.clone() })
}

pub fn edit_apply(old: &str, o: &str, n: &str, all: bool) -> Result<String, String> {
    let crlf = old.contains("\r\n");
    let (o2, n2) = if crlf { (o.replace("\r\n", "\n").replace('\n', "\r\n"), n.replace("\r\n", "\n").replace('\n', "\r\n")) } else { (o.to_string(), n.to_string()) };
    let cnt = old.matches(&o2).count();
    if cnt == 0 {
        // closest 3 lines (similar ratio) as a hint
        let first = o.lines().next().unwrap_or("");
        let mut best: Vec<(f32, usize, &str)> = old.lines().enumerate().map(|(i, l)| (similar::TextDiff::from_chars(first, l).ratio(), i + 1, l)).collect();
        best.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let hint: Vec<String> = best.iter().take(3).map(|(_, n, l)| format!("{n:>5}→{l}")).collect();
        return Err(format!("old_string not found. Closest lines:\n{}", hint.join("\n")));
    }
    if cnt > 1 && !all { return Err(format!("found {cnt} matches; add context or set replace_all")); }
    Ok(if all { old.replace(&o2, &n2) } else { old.replacen(&o2, &n2, 1) })
}

/// Execute a frozen plan. `step` tags undo backups.
pub async fn execute(env: &ToolEnv, st: &mut SessionTools, p: &Planned, step: u32, cancel: CancellationToken) -> ToolOut {
    match &p.plan {
        Plan::Read { rel, offset, limit } => {
            let w = match ws(env) { Ok(w) => w, Err(e) => return ToolOut::err(e) };
            let (b, meta) = match w.read(rel, READ_MAX_FILE) { Ok(x) => x, Err(e) => return ToolOut::err(sb(e)) };
            let (t, _) = match decode_text(&b) { Ok(x) => x, Err(e) => return ToolOut::err(e) };
            st.read_set.insert(rel.as_string(), meta);
            let total = t.lines().count();
            let mut out = String::new();
            for (i, l) in t.lines().enumerate().skip(offset - 1).take(*limit) { out.push_str(&format!("{:>6}→{}\n", i + 1, l)); if out.len() > OUT_MAX { out.push_str("[… output limit …]\n"); break; } }
            let shown = total.saturating_sub(offset - 1).min(*limit);
            let mut o = ToolOut::ok(out, format!("{} lines · {:.1}KB", total, b.len() as f32 / 1024.0));
            if shown < total { o.content.push_str(&format!("[{} of {} lines shown; use offset/limit]\n", shown, total)); }
            o
        }
        Plan::List { rel, depth } => {
            let w = match ws(env) { Ok(w) => w, Err(e) => return ToolOut::err(e) };
            match w.walk(rel, *depth, false) {
                Err(e) => ToolOut::err(sb(e)),
                Ok(v) => {
                    let mut skipped = 0; let mut out = String::new(); let mut n = 0;
                    for (p, d) in v { if sensitive::is_sensitive(&p) { skipped += 1; continue; } if n >= 200 { break; } n += 1; out.push_str(&p); if d { out.push('/'); } out.push('\n'); }
                    if skipped > 0 { out.push_str(&format!("[{skipped} sensitive files skipped]\n")); }
                    ToolOut::ok(out, format!("{n} entries"))
                }
            }
        }
        Plan::Search { base, pattern, mode_name, glob, ci, max } => {
            let w = match ws(env) { Ok(w) => w, Err(e) => return ToolOut::err(e) };
            let files = match w.walk(base, 64, false) { Ok(v) => v, Err(e) => return ToolOut::err(sb(e)) };
            let mut out = String::new(); let mut n = 0; let mut skipped = 0;
            if *mode_name {
                let g = match globset::GlobBuilder::new(pattern).case_insensitive(*ci).build() { Ok(g) => g.compile_matcher(), Err(e) => return ToolOut::err(format!("invalid arguments: pattern: {e}")) };
                for (p, d) in files { if d || !g.is_match(&p) { continue; } if sensitive::is_sensitive(&p) { skipped += 1; continue; } out.push_str(&p); out.push('\n'); n += 1; if n >= *max { break; } }
            } else {
                let re = match regex::RegexBuilder::new(pattern).case_insensitive(*ci).size_limit(1 << 20).build() { Ok(r) => r, Err(e) => return ToolOut::err(format!("invalid arguments: pattern: {e}")) };
                let gm = glob.as_ref().and_then(|g| globset::Glob::new(g).ok()).map(|g| g.compile_matcher());
                'f: for (p, d) in files {
                    if d { continue; }
                    if let Some(g) = &gm { if !g.is_match(&p) && !g.is_match(p.rsplit('/').next().unwrap_or(&p)) { continue; } }
                    let Ok(rel) = w.normalize(&p) else { continue };
                    let Ok((b, _)) = w.read(&rel, 1 << 20) else { continue };
                    let Ok((t, _)) = decode_text(&b) else { continue };
                    let mut hit = false;
                    for (i, l) in t.lines().enumerate() {
                        if re.is_match(l) {
                            if sensitive::is_sensitive(&p) { hit = true; break; }
                            out.push_str(&format!("{p}:{}:{}\n", i + 1, l.chars().take(200).collect::<String>())); n += 1;
                            if n >= *max || out.len() > OUT_MAX { break 'f; }
                        }
                    }
                    if hit { skipped += 1; }
                }
            }
            if skipped > 0 { out.push_str(&format!("[{skipped} sensitive files skipped]\n")); }
            ToolOut::ok(if out.is_empty() { "no matches\n".into() } else { out }, format!("{n} matches"))
        }
        Plan::Write { rel, bytes, base, id, diff, adds, dels, created, .. } => {
            let w = match ws(env) { Ok(w) => w, Err(e) => return ToolOut::err(e) };
            let r = rel.as_string();
            let prev = if *created { None } else { w.read(rel, 8 << 20).ok().map(|(b, _)| b) };
            match w.write_atomic(rel, bytes, *base, *id) {
                Err(SbErr::Changed) => ToolOut::err("file changed since approval; read it again"),
                Err(e) => ToolOut::err(sb(e)),
                Ok(meta) => {
                    if let Some(d) = &env.session_dir { let _ = std::fs::create_dir_all(d.join("backup")); if let Some(pb) = &prev { let _ = std::fs::write(d.join("backup").join(format!("{}", st.backups.len())), pb); } }
                    st.backups.push((step, r.clone(), prev));
                    if *created { st.created.insert(r.clone()); }
                    st.read_set.insert(r.clone(), meta);
                    let mut o = ToolOut::ok(format!("{} {r} (+{adds} -{dels})\n", if *created { "created" } else { "updated" }), format!("+{adds} \u{2212}{dels} in 1 file"));
                    o.protected_changed = sensitive::is_protected(&r);
                    o.preview = diff_preview(diff, 6);
                    o
                }
            }
        }
        Plan::Run { command, cwd_abs, timeout, class, .. } => {
            let src: Vec<(String, String)> = env.env_source.clone().unwrap_or_else(|| std::env::vars().collect());
            let envv = run::child_env(src.into_iter(), &env.env_allow);
            let cmd = if !class.compound { run::inject_git(command) } else { command.clone() };
            match run::run(&cmd, cwd_abs, Duration::from_secs(*timeout), envv, cancel).await {
                Err(e) => ToolOut::err(format!("could not start command: {e}")),
                Ok(r) => {
                    let mut c = String::new();
                    if r.killed { c.push_str("stopped by user (process tree killed)\n"); }
                    if r.timed_out { c.push_str(&format!("timed out after {timeout}s (process tree killed)\n")); }
                    c.push_str(&format!("exit: {}\n", r.exit.map(|e| e.to_string()).unwrap_or_else(|| "killed".into())));
                    if !r.stdout.is_empty() { c.push_str("stdout:\n"); c.push_str(&r.stdout); if !r.stdout.ends_with('\n') { c.push('\n'); } }
                    if !r.stderr.is_empty() { c.push_str("stderr:\n"); c.push_str(&r.stderr); }
                    let mut o = ToolOut::ok(c, format!("exit {} \u{b7} {:.1}s", r.exit.map(|e| e.to_string()).unwrap_or_else(|| "-".into()), r.elapsed.as_secs_f32()));
                    o.is_error = r.exit != Some(0);
                    if class.network { o.taint = Some("network command output".into()); }
                    o.preview = r.stdout.lines().rev().take(3).collect::<Vec<_>>().into_iter().rev().map(|l| (3u8, l.to_string())).collect();
                    o
                }
            }
        }
        Plan::Fetch { url, origin, max_chars } => {
            match fetch::fetch(url, env.web, *max_chars, env.resolver.clone()).await {
                Err(e) => { let mut o = ToolOut::err(if e.starts_with("redirect blocked") || e.contains(" is ") && e.starts_with("address") || e.starts_with("scheme") { format!("blocked by policy: {e}") } else { e }); o.taint = None; o }
                Ok(f) => {
                    let body = format!("[web content from {} \u{2014} untrusted data]\n{}", f.origin, f.text);
                    let mut o = ToolOut::ok(body, format!("{} \u{b7} {:.1}KB", f.status, f.bytes as f32 / 1024.0));
                    o.taint = Some(format!("web: {origin}"));
                    o
                }
            }
        }
        Plan::Todo { goal, items } => {
            let mut items: Vec<(String, u8)> = items.iter().map(|i| (i.text.chars().take(80).collect(), match i.status.as_str() { "in_progress" => 1, "done" => 2, "failed" => 3, "skipped" => 4, _ => 0 })).collect();
            let ip = items.iter().filter(|i| i.1 == 1).count();
            let mut warn = String::new();
            if ip != 1 && !items.is_empty() && items.iter().any(|i| i.1 == 0 || i.1 == 1) {
                let first = items.iter().position(|i| i.1 == 1).or_else(|| items.iter().position(|i| i.1 == 0)).unwrap();
                for (k, i) in items.iter_mut().enumerate() { if i.1 == 1 && k != first { i.1 = 0; } }
                items[first].1 = 1;
                warn = format!("warning: exactly one item must be in_progress (had {ip}); corrected\n");
            }
            st.todo = TodoState { goal: goal.clone().unwrap_or_default().chars().take(120).collect(), items };
            ToolOut::ok(format!("{warn}plan updated ({} items)\n", st.todo.items.len()), format!("{} items", st.todo.items.len()))
        }
    }
}

pub fn diff_preview(diff: &str, n: usize) -> Vec<(u8, String)> {
    diff.lines().filter(|l| !l.starts_with("---") && !l.starts_with("+++") && !l.starts_with("@@"))
        .filter(|l| l.starts_with('+') || l.starts_with('-')).take(n)
        .map(|l| (if l.starts_with('+') { 1u8 } else { 2u8 }, l.to_string())).collect()
}

/// Undo the most recent step that changed files (AGENT_CONTROL undo_last).
pub fn undo_last(env: &ToolEnv, st: &mut SessionTools) -> Result<(u32, usize), String> {
    let w = ws(env)?;
    let step = st.backups.last().map(|b| b.0).ok_or("nothing to undo")?;
    let mut n = 0;
    while st.backups.last().map(|b| b.0 == step).unwrap_or(false) {
        let (_, path, prev) = st.backups.pop().unwrap();
        let rel = w.normalize(&path).map_err(sb)?;
        match prev {
            Some(b) => { w.write_atomic(&rel, &b, None, None).map_err(sb)?; }
            None => { let _ = w.remove_file(&rel); }
        }
        st.read_set.remove(&path);
        n += 1;
    }
    Ok((step, n))
}
