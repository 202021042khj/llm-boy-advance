//! Policy engine (spec §10.8): risk levels, modes, taint and the per-call verdict.
pub mod pathnorm;
pub mod pwsh;
pub mod pwsh_ast;
pub mod rules;
pub mod sandbox;
pub mod sensitive;
pub mod shell;
pub mod web;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Risk { R0 = 0, R1 = 1, R2 = 2, R3 = 3, Blocked = 4 }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode { Chat, #[default] Agent, AgentEdit, Plan }
impl Mode {
    pub fn from_wire(b: u8) -> Mode { match b { 0 => Mode::Chat, 2 => Mode::AgentEdit, 3 => Mode::Plan, _ => Mode::Agent } }
    pub fn wire(self) -> u8 { match self { Mode::Chat => 0, Mode::Agent => 1, Mode::AgentEdit => 2, Mode::Plan => 3 } }
}

/// Session taint (§10.8.1 E-6): set by web_fetch / network command output / data from
/// outside the workspace; cleared when the user sends a new message.
#[derive(Debug, Clone, Default)]
pub struct Taint { pub on: bool, pub sources: Vec<String>, pub fetched_origins: Vec<String> }
impl Taint {
    pub fn mark(&mut self, why: &str) { self.on = true; if !self.sources.iter().any(|s| s == why) { self.sources.push(why.into()); } }
    pub fn clear_on_user_message(&mut self) { self.on = false; self.sources.clear(); }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Verdict {
    /// run without a sheet (receipt card only)
    Auto,
    /// needs a sheet; `scope` is the ALWAYS scope Rust offers (None → R disabled)
    Ask { risk: Risk, reasons: Vec<String>, scope: Option<String> },
    Blocked(String),
}

/// What the policy needs to know about one call (filled by the tool layer).
#[derive(Debug, Clone, Default)]
pub struct CallFacts {
    pub tool: ToolKind,
    pub rel: Option<String>,
    pub sensitive: bool,
    pub protected: bool,
    pub git_internal: bool,
    pub exists: bool,
    pub read_before: bool,
    pub multi_link: bool,
    pub cmd: Option<shell::CmdClass>,
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum ToolKind { #[default] Read, List, Search, Write, Edit, Run, Fetch, Todo }
impl ToolKind {
    pub fn from_name(n: &str) -> Option<ToolKind> {
        Some(match n { "read_file" => ToolKind::Read, "list_dir" => ToolKind::List, "search" => ToolKind::Search, "write_file" => ToolKind::Write,
            "edit_file" => ToolKind::Edit, "run_command" => ToolKind::Run, "web_fetch" => ToolKind::Fetch, "todo_write" => ToolKind::Todo, _ => return None })
    }
    pub fn name(self) -> &'static str {
        match self { ToolKind::Read => "read_file", ToolKind::List => "list_dir", ToolKind::Search => "search", ToolKind::Write => "write_file",
            ToolKind::Edit => "edit_file", ToolKind::Run => "run_command", ToolKind::Fetch => "web_fetch", ToolKind::Todo => "todo_write" }
    }
    /// APPROVAL_REQ kind (§8.8.7): 0 edit, 1 write, 2 run, 3 fetch, 4 read_sensitive
    pub fn wire_kind(self) -> u8 { match self { ToolKind::Edit => 0, ToolKind::Write => 1, ToolKind::Run => 2, ToolKind::Fetch => 3, _ => 4 } }
}

/// Decide one call. `ask_all` = ROM `Approvals: Ask everything` (can only make it stricter).
pub fn decide(f: &CallFacts, mode: Mode, taint: &Taint, rules: &rules::Rules, ask_all: bool) -> Verdict {
    use ToolKind::*;
    let mut reasons = vec![];
    let (risk, scope): (Risk, Option<String>) = match f.tool {
        Todo => return Verdict::Auto,
        Read | List | Search => {
            if f.sensitive { reasons.push("sensitive file".to_string()); (Risk::R2, None) }
            else if f.multi_link { reasons.push("file has several hard links".into()); (Risk::R2, None) }
            else { (Risk::R0, None) }
        }
        Write | Edit => {
            let rel = f.rel.clone().unwrap_or_default();
            let mut r = Risk::R1;
            if f.protected { r = Risk::R2; reasons.push("protected build/config file".into()); }
            if f.git_internal { r = Risk::R3; reasons.push("writes inside .git".into()); }
            if f.exists && !f.read_before { r = Risk::R3; reasons.push("overwrites a file the agent has not read".into()); }
            if f.sensitive { r = r.max(Risk::R2); reasons.push("sensitive file".into()); }
            let scope = if r <= Risk::R1 && !f.protected { Some(rules::write_scope(&rel)) } else { None };
            (r, scope)
        }
        Run => {
            let c = f.cmd.clone().unwrap_or_else(|| shell::CmdClass { risk: Risk::R3, reasons: vec!["unclassified".into()], compound: true, normalized: String::new(), allowlisted: false, network: false, always_ok: false });
            if c.risk == Risk::Blocked { return Verdict::Blocked(c.reasons.join(", ")); }
            reasons.extend(c.reasons.clone());
            let scope = if c.always_ok && c.risk == Risk::R2 { Some(c.normalized.clone()) } else { None };
            (c.risk, scope)
        }
        Fetch => (Risk::R2, f.origin.clone()),
    };
    if mode == Mode::Plan {
        let ok = matches!(f.tool, Read | List | Search) && risk == Risk::R0 || (f.tool == Fetch);
        if !ok { return Verdict::Blocked("not allowed in Plan mode".into()); }
    }
    if taint.on && risk >= Risk::R1 { reasons.push("session has untrusted web/network data".into()); }
    // automatic paths
    let auto = match (f.tool, risk) {
        (_, Risk::R0) => !ask_all,
        (Write | Edit, Risk::R1) => {
            (mode == Mode::AgentEdit && !taint.on && !ask_all) || (!taint.on && rules.matches_write(f.rel.as_deref().unwrap_or("")))
        }
        (Run, Risk::R2) => !taint.on && f.cmd.as_ref().map(|c| c.always_ok && rules.matches_run(&c.normalized)).unwrap_or(false),
        (Fetch, Risk::R2) => {
            // tainted: an ALWAYS rule only covers origins already fetched this turn (no new host)
            let o = f.origin.as_deref().unwrap_or("");
            rules.matches_fetch(o) && (!taint.on || taint.fetched_origins.iter().any(|x| x == o))
        }
        _ => false,
    };
    if auto { return Verdict::Auto; }
    let scope = if risk >= Risk::R3 || taint.on { None } else { scope };
    Verdict::Ask { risk, reasons, scope }
}
