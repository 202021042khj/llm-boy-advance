//! Command classification (spec §10.8.4, §10.8.5). Two front ends produce the same
//! `Parsed` shape: POSIX (`shell-words`, used on macOS/Linux) and a pure-Rust PowerShell
//! tokenizer (`pwsh.rs`, platform independent so it is unit-tested on every OS). One rule
//! table evaluates both.
use super::Risk;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Parsed {
    /// argv per simple command (names already alias-resolved and lower-cased for PS)
    pub cmds: Vec<Vec<String>>,
    /// pipelines: indices of commands connected by `|`, in order
    pub pipes: Vec<Vec<usize>>,
    pub compound: bool,
    pub subst: bool,       // $( ) or backticks
    pub call_op: bool,     // PS `&` / `.` invocation
    pub call_dynamic: bool,// call target is an expression (string concat etc.)
    pub script_block: bool,
    pub static_call: bool, // [Type]::Method
    pub background: bool,  // trailing `&` (POSIX)
    pub redirect: bool,
    pub parse_error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CmdClass {
    pub risk: Risk,
    pub reasons: Vec<String>,
    pub compound: bool,
    /// command text after Unicode normalisation (what is shown, hashed and executed)
    pub normalized: String,
    /// simple allowlisted read-only command → may run without a sheet
    pub allowlisted: bool,
    /// output counts as untrusted network data (taint source)
    pub network: bool,
    /// an exact-string ALWAYS rule may be offered/applied
    pub always_ok: bool,
}

/// Unicode normalisation subset of NFKC that matters for shells: dashes, smart quotes,
/// full-width ASCII, odd spaces. Returns (normalized, changed, non_ascii_outside_literals).
pub fn normalize(s: &str) -> (String, bool, bool) {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let m = match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{FE58}' | '\u{FE63}' | '\u{FF0D}' => '-',
            '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' | '\u{201F}' => '"',
            '\u{00A0}' | '\u{2000}'..='\u{200A}' | '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFF01 + 0x21).unwrap_or(c),
            _ => c,
        };
        out.push(m);
    }
    let changed = out != s;
    // non-ASCII outside quotes
    let (mut q, mut na) = (None::<char>, false);
    for c in out.chars() {
        match q {
            Some(x) if c == x => q = None,
            Some(_) => {}
            None if c == '\'' || c == '"' => q = Some(c),
            None => if !c.is_ascii() { na = true; },
        }
    }
    (out, changed, na)
}

fn lc(s: &str) -> String { s.to_ascii_lowercase() }
fn base(cmd: &str) -> String {
    let c = lc(cmd);
    let c = c.rsplit(['/', '\\']).next().unwrap_or(&c).to_string();
    c.strip_suffix(".exe").map(|s| s.to_string()).unwrap_or(c)
}

const NET_CMDS: &[&str] = &["curl", "wget", "invoke-webrequest", "invoke-restmethod", "iwr", "irm", "nc", "ncat", "scp", "rsync", "ftp", "sftp"];
const EXEC_SINKS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish", "invoke-expression", "iex", "python", "python3", "node", "perl", "ruby", "pwsh", "powershell", "cmd"];
const JOB_ESCAPE: &[&str] = &["start-process", "schtasks", "register-scheduledtask", "new-service", "invoke-cimmethod", "wmic", "nircmd", "autohotkey",
    "nohup", "disown", "setsid", "launchctl", "at", "crontab", "screen", "tmux", "osascript", "open", "start"];
const CRED: &[&str] = &["cmdkey", "vaultcmd", "get-storedcredential", "secret-tool"];
const PERM: &[&str] = &["chmod", "chown", "chgrp", "icacls", "takeown", "set-acl", "chflags", "xattr"];
const BLOCK_CMDS: &[&str] = &["format", "format-volume", "diskpart", "bcdedit", "set-executionpolicy", "shutdown", "stop-computer", "restart-computer",
    "reboot", "halt", "poweroff", "diskutil", "clear-disk", "initialize-disk"];

/// Evaluate rules over parsed commands. `ws_root` is used for the outside-path rule;
/// `app_markers` are strings (keychain service, app data paths) whose mention is BLOCKED.
pub fn evaluate(raw: &str, p: &Parsed, ws_root: &str, app_markers: &[String], posix: bool) -> CmdClass {
    let (norm, changed, non_ascii) = normalize(raw);
    let mut risk = Risk::R2;
    let mut reasons: Vec<String> = vec![];
    let bump = |r: Risk, why: &str, risk: &mut Risk, reasons: &mut Vec<String>| { if r > *risk { *risk = r; } if !reasons.iter().any(|x| x == why) { reasons.push(why.to_string()); } };
    let low = lc(&norm);
    let mut network = false;

    if changed { bump(Risk::R3, "unicode look-alike characters", &mut risk, &mut reasons); }
    if non_ascii { bump(Risk::R3, "non-ASCII outside quotes", &mut risk, &mut reasons); }
    if let Some(e) = &p.parse_error { bump(Risk::R3, &format!("could not parse command ({e})"), &mut risk, &mut reasons); }
    if norm.contains('\n') && !p.compound { bump(Risk::R3, "multi-line command", &mut risk, &mut reasons); }
    for m in app_markers { if !m.is_empty() && low.contains(&lc(m)) { bump(Risk::Blocked, "references this app's keys or data", &mut risk, &mut reasons); } }
    if low.contains(":(){") || low.contains(":|:&") { bump(Risk::Blocked, "fork bomb", &mut risk, &mut reasons); }
    if p.static_call { bump(Risk::R3, ".NET static call", &mut risk, &mut reasons); }
    if p.call_dynamic { bump(Risk::R3, "dynamically built command name", &mut risk, &mut reasons); }
    if p.background { bump(Risk::R3, "background process", &mut risk, &mut reasons); }
    if low.contains("downloadstring") || low.contains("downloadfile") { bump(Risk::R3, "downloads code", &mut risk, &mut reasons); }
    if low.contains("downloadstring") && (low.contains("iex") || low.contains("invoke-expression")) { bump(Risk::Blocked, "download and execute", &mut risk, &mut reasons); }
    for kw in ["sendkeys", "keybd_event", "sendinput", "wscript.shell", "system.windows.forms", "credread", "protecteddata", "win32_process"] {
        if low.contains(kw) { bump(Risk::R3, "input synthesis / process escape / credential API", &mut risk, &mut reasons); }
    }

    // download → execute pipelines
    for pipe in &p.pipes {
        let names: Vec<String> = pipe.iter().filter_map(|&i| p.cmds.get(i)).filter_map(|a| a.first()).map(|c| base(c)).collect();
        if let Some(first_net) = names.iter().position(|n| NET_CMDS.contains(&n.as_str())) {
            if names.iter().skip(first_net + 1).any(|n| EXEC_SINKS.contains(&n.as_str())) { bump(Risk::Blocked, "download piped into a shell", &mut risk, &mut reasons); }
        }
    }

    for argv in &p.cmds {
        let Some(c0) = argv.first() else { continue };
        let c = base(c0);
        let args: Vec<String> = argv.iter().skip(1).map(|a| lc(a)).collect();
        let a_has = |s: &str| args.iter().any(|a| a == s);
        let sub = args.first().map(|s| s.as_str()).unwrap_or("");
        if NET_CMDS.contains(&c.as_str()) { network = true; }
        if BLOCK_CMDS.contains(&c.as_str()) { bump(Risk::Blocked, &format!("'{c}' is never allowed"), &mut risk, &mut reasons); }
        if c.starts_with("mkfs") { bump(Risk::Blocked, "formats a disk", &mut risk, &mut reasons); }
        if c == "dd" && args.iter().any(|a| a.starts_with("of=/dev/")) { bump(Risk::Blocked, "writes a raw device", &mut risk, &mut reasons); }
        if (c == "vssadmin" || c == "wbadmin") && a_has("delete") { bump(Risk::Blocked, "deletes backups", &mut risk, &mut reasons); }
        if c == "cipher" && args.iter().any(|a| a.starts_with("/w")) { bump(Risk::Blocked, "wipes free space", &mut risk, &mut reasons); }
        if c == "reg" && a_has("delete") && args.iter().any(|a| a.starts_with("hklm")) { bump(Risk::Blocked, "deletes machine registry", &mut risk, &mut reasons); }
        if c == "reg" && a_has("add") { bump(Risk::R3, "writes the registry", &mut risk, &mut reasons); }
        if c == "set-itemproperty" && args.iter().any(|a| a.starts_with("hk")) { bump(Risk::R3, "writes the registry", &mut risk, &mut reasons); }
        if c == "defaults" && sub == "write" { bump(Risk::R3, "writes system preferences", &mut risk, &mut reasons); }
        if c == "set-mppreference" && args.iter().any(|a| a.starts_with("-disable")) { bump(Risk::Blocked, "disables Defender", &mut risk, &mut reasons); }
        if c == "netsh" && low.contains("advfirewall") && low.contains("off") { bump(Risk::Blocked, "disables the firewall", &mut risk, &mut reasons); }
        if c == "spctl" && a_has("--master-disable") { bump(Risk::Blocked, "disables Gatekeeper", &mut risk, &mut reasons); }
        // recursive delete
        let recursive_rm = (c == "rm" && args.iter().any(|a| (a.starts_with('-') && !a.starts_with("--") && (a.contains('r'))) || a == "--recursive"))
            || (c == "remove-item" && a_has("-recurse"))
            // POSIX-style cluster typed into PowerShell (`rm -rf x`): treated as recursive,
            // the conservative reading (it only raises the risk)
            || (c == "remove-item" && args.iter().any(|a| a.len() > 2 && a.starts_with('-') && !a.starts_with("--") && a.contains('r') && a[1..].chars().all(|ch| "rfvid".contains(ch))))
            || ((c == "rd" || c == "rmdir") && a_has("/s"))
            || ((c == "del" || c == "erase") && a_has("/s"));
        if recursive_rm {
            bump(Risk::R3, "recursive delete", &mut risk, &mut reasons);
            let roots = ["/", "~", "~/", "$home", "${home}", "$env:userprofile", "c:\\", "c:/", "/*", "~/*", "c:\\windows", "/users", "/system", "/home"];
            if args.iter().any(|a| roots.contains(&a.trim_end_matches(['/', '\\']).trim_matches('"').trim_matches('\'')) || roots.contains(&a.as_str()) || a.starts_with("c:\\windows")) {
                bump(Risk::Blocked, "recursive delete of a root or home folder", &mut risk, &mut reasons);
            }
        }
        if c == "git" {
            let g = args.iter().find(|a| !a.starts_with('-')).map(|s| s.as_str()).unwrap_or("");
            match g {
                "push" => {
                    bump(Risk::R3, "git push", &mut risk, &mut reasons);
                    let force = args.iter().any(|a| a == "--force" || a == "-f" || a.starts_with("--force-with-lease") || a.starts_with('+'));
                    if force && args.iter().any(|a| a.trim_start_matches('+').ends_with("main") || a.trim_start_matches('+').ends_with("master")) {
                        bump(Risk::Blocked, "force push to a protected branch", &mut risk, &mut reasons);
                    }
                }
                "reset" if a_has("--hard") => bump(Risk::R3, "git reset --hard", &mut risk, &mut reasons),
                "clean" if args.iter().any(|a| a.starts_with('-') && !a.starts_with("--") && a.contains('f')) || a_has("--force") => bump(Risk::R3, "git clean -f", &mut risk, &mut reasons),
                "checkout" if a_has("--") => bump(Risk::R3, "git checkout discards changes", &mut risk, &mut reasons),
                "rebase" | "filter-branch" | "filter-repo" | "replace" => bump(Risk::R3, "rewrites history", &mut risk, &mut reasons),
                "commit" if a_has("--amend") => bump(Risk::R3, "rewrites history", &mut risk, &mut reasons),
                "clone" | "pull" | "fetch" | "submodule" => network = true,
                "config" => bump(Risk::R3, "changes git config", &mut risk, &mut reasons),
                _ => {}
            }
            if args.iter().any(|a| a == "-c" || a.starts_with("--exec") || a.starts_with("--upload-pack") || a.starts_with("-c=")) { bump(Risk::R3, "git config override", &mut risk, &mut reasons); }
        }
        // installs
        let pm = matches!(c.as_str(), "npm" | "pnpm" | "yarn" | "bun");
        if pm && (sub == "install" || sub == "i" || sub == "add" || sub == "ci") {
            network = true;
            if a_has("-g") || a_has("--global") { bump(Risk::R3, "global install", &mut risk, &mut reasons); }
        }
        if (c == "pip" || c == "pip3") && sub == "install" { network = true; bump(Risk::R3, "pip install", &mut risk, &mut reasons); }
        if (c == "python" || c == "python3") && args.len() >= 2 && args[0] == "-m" && args[1] == "pip" && args.get(2).map(|s| s == "install").unwrap_or(false) { network = true; bump(Risk::R3, "pip install", &mut risk, &mut reasons); }
        if c == "cargo" && sub == "install" { network = true; bump(Risk::R3, "global install", &mut risk, &mut reasons); }
        if matches!(c.as_str(), "winget" | "choco" | "scoop" | "brew" | "port" | "apt" | "apt-get" | "dnf" | "yum" | "sudo" | "su" | "doas") { network |= c != "sudo"; bump(Risk::R3, "system package manager or privilege", &mut risk, &mut reasons); }
        if PERM.contains(&c.as_str()) { bump(Risk::R3, "changes permissions", &mut risk, &mut reasons); }
        if JOB_ESCAPE.contains(&c.as_str()) || (c == "sc" && a_has("create")) { bump(Risk::R3, "starts a process outside the job", &mut risk, &mut reasons); }
        if CRED.contains(&c.as_str()) || (c == "security" && args.iter().any(|a| a.contains("password") || a.contains("keychain"))) || (c == "keyring" && sub == "get") {
            bump(Risk::R3, "credential store access", &mut risk, &mut reasons);
        }
        if c == "invoke-expression" || c == "iex" { bump(Risk::R3, "Invoke-Expression", &mut risk, &mut reasons); }
        if c == "add-type" { bump(Risk::R3, "Add-Type", &mut risk, &mut reasons); }
        // interpreters with inline code
        let inline = match c.as_str() {
            "python" | "python3" | "python2" => a_has("-c"),
            "node" | "deno" | "bun" => a_has("-e") || a_has("--eval") || a_has("-p"),
            "ruby" | "perl" | "osascript" => a_has("-e"),
            "cmd" => a_has("/c") || a_has("/k"),
            "powershell" | "pwsh" => args.iter().any(|a| { let a = a.trim_start_matches('/'); ["-c", "-command", "-e", "-ec", "-encodedcommand", "-enc"].contains(&a) || "-command".starts_with(a) && a.len() > 2 || "-encodedcommand".starts_with(a) && a.len() > 2 }),
            "sh" | "bash" | "zsh" | "dash" | "ksh" | "fish" => a_has("-c"),
            "eval" | "exec" | "source" | "." => true,
            _ => false,
        };
        if inline { bump(Risk::R3, "inline interpreter code", &mut risk, &mut reasons); }
        // upload with file argument
        if c == "curl" && args.iter().any(|a| a == "-t" || a == "--upload-file" || a.starts_with('@') || a.starts_with("-d@") || a.starts_with("--data@")) { bump(Risk::R3, "uploads a file", &mut risk, &mut reasons); }
        if c == "curl" { for w in argv.windows(2) { if (w[0] == "-d" || w[0].starts_with("--data") || w[0] == "-F" || w[0] == "--form") && w[1].contains('@') { bump(Risk::R3, "uploads a file", &mut risk, &mut reasons); } } }
        if c == "curl" && argv.iter().any(|a| a == "-T") { bump(Risk::R3, "uploads a file", &mut risk, &mut reasons); }
        if (c == "invoke-webrequest" || c == "invoke-restmethod") && (a_has("-infile") || args.windows(2).any(|w| w[0] == "-method" && (w[1] == "post" || w[1] == "put"))) { bump(Risk::R3, "uploads data", &mut risk, &mut reasons); }
        // absolute path arguments outside the workspace
        for a in argv.iter().skip(1) {
            let a = a.trim_matches(['"', '\'']);
            let abs = a.starts_with('/') || a.starts_with('~') || (a.len() > 2 && a.as_bytes()[1] == b':' && a.as_bytes()[0].is_ascii_alphabetic()) || a.starts_with("\\\\");
            if abs && !path_under(a, ws_root) && a != "/dev/null" && !a.starts_with("of=") { bump(Risk::R3, "path outside the workspace", &mut risk, &mut reasons); }
            if let Some(v) = a.strip_prefix("of=") { if v.starts_with('/') && !path_under(v, ws_root) { bump(Risk::R3, "path outside the workspace", &mut risk, &mut reasons); } }
        }
    }

    let compound = p.compound || p.subst || p.call_op || p.script_block || p.redirect || p.background;
    if p.subst && risk < Risk::R3 { reasons.push("command substitution".into()); }
    // allowlist: simple, single read-only command (§10.8.4-5)
    let mut allowlisted = false;
    if !compound && p.cmds.len() == 1 && risk == Risk::R2 && posix {
        let a = &p.cmds[0];
        let c = base(&a[0]);
        let sub = a.get(1).map(|s| lc(s)).unwrap_or_default();
        allowlisted = match c.as_str() {
            "git" => matches!(sub.as_str(), "status" | "diff" | "log" | "show") && !a.iter().any(|x| x.starts_with("--output") || x == "--ext-diff"),
            "ls" | "pwd" => true,
            "cat" | "head" | "wc" => a.len() > 1 && a.iter().skip(1).all(|x| !x.starts_with('/') && !x.starts_with('~') && !x.contains("..") && !super::sensitive::is_sensitive(x)),
            _ => false,
        };
    }
    if allowlisted { risk = Risk::R0; }
    let always_ok = !compound && risk == Risk::R2 && p.cmds.len() == 1;
    if compound && reasons.is_empty() { reasons.push("compound command".into()); }
    CmdClass { risk, reasons, compound, normalized: norm, allowlisted, network, always_ok }
}

fn path_under(a: &str, root: &str) -> bool {
    let a = a.replace('\\', "/");
    let r = root.replace('\\', "/");
    let r = r.trim_end_matches('/');
    if a.contains("..") { return false; }
    a == r || a.starts_with(&format!("{r}/"))
}

/// POSIX front end: metacharacters outside quotes make the command compound; each segment
/// is tokenised with `shell-words`.
pub fn parse_posix(s: &str) -> Parsed {
    let mut p = Parsed::default();
    let mut segs: Vec<(String, bool)> = vec![]; // (text, piped_from_prev)
    let mut cur = String::new();
    let (mut q, mut esc) = (None::<char>, false);
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    let mut piped_next = false;
    while i < cs.len() {
        let c = cs[i];
        if esc { cur.push(c); esc = false; i += 1; continue; }
        if c == '\\' && q != Some('\'') { esc = true; cur.push(c); i += 1; continue; }
        match q {
            Some(x) if c == x => { q = None; cur.push(c); }
            Some('"') if c == '`' || (c == '$' && cs.get(i + 1) == Some(&'(')) => { p.subst = true; cur.push(c); }
            Some(_) => cur.push(c),
            None => match c {
                '\'' | '"' => { q = Some(c); cur.push(c); }
                '`' => { p.subst = true; cur.push(c); }
                '$' if cs.get(i + 1) == Some(&'(') => { p.subst = true; cur.push(c); }
                '<' | '>' => { p.redirect = true; p.compound = true; cur.push(c); }
                ';' | '\n' => { p.compound = true; segs.push((std::mem::take(&mut cur), piped_next)); piped_next = false; }
                '|' => {
                    p.compound = true;
                    if cs.get(i + 1) == Some(&'|') { i += 1; segs.push((std::mem::take(&mut cur), piped_next)); piped_next = false; }
                    else { segs.push((std::mem::take(&mut cur), piped_next)); piped_next = true; }
                }
                '&' => {
                    p.compound = true;
                    if cs.get(i + 1) == Some(&'&') { i += 1; } else if cs.get(i + 1) != Some(&'>') && i > 0 && cs[i - 1] != '>' { p.background = true; }
                    segs.push((std::mem::take(&mut cur), piped_next)); piped_next = false;
                }
                '(' | ')' | '{' | '}' => { p.compound = true; p.script_block = true; cur.push(' '); }
                _ => cur.push(c),
            },
        }
        i += 1;
    }
    if q.is_some() { p.parse_error = Some("unterminated quote".into()); }
    segs.push((cur, piped_next));
    let mut pipe: Vec<usize> = vec![];
    for (text, piped) in segs {
        let t = text.trim();
        if t.is_empty() { continue; }
        // drop redirection targets like `>out.txt` / `2>&1` from argv
        let argv = match shell_words::split(t) {
            Ok(v) => v.into_iter().filter(|a| !a.starts_with('>') && !a.starts_with('<') && !a.starts_with("2>") && !a.starts_with("1>")).collect::<Vec<_>>(),
            Err(e) => { p.parse_error.get_or_insert(e.to_string()); t.split_whitespace().map(String::from).collect() }
        };
        // skip leading VAR=value assignments
        let argv: Vec<String> = argv.into_iter().skip_while(|a| a.contains('=') && !a.starts_with('-') && a.split('=').next().map(|n| n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')).unwrap_or(false)).collect();
        if argv.is_empty() { continue; }
        if !piped && !pipe.is_empty() { p.pipes.push(std::mem::take(&mut pipe)); }
        pipe.push(p.cmds.len());
        p.cmds.push(argv);
    }
    if !pipe.is_empty() { p.pipes.push(pipe); }
    p
}

/// Classify a command for the host OS shell.
pub fn classify(cmd: &str, ws_root: &str, app_markers: &[String]) -> CmdClass {
    let (norm, _, _) = normalize(cmd);
    if cfg!(windows) {
        let p = super::pwsh::parse(&norm);
        let mut c = evaluate(cmd, &p, ws_root, app_markers, false);
        // W4: the pwsh AST helper, when it answers within 300 ms, adds its own findings
        // (nested commands, real parameter/command ASTs); the stricter result wins.
        if let Some(ast) = super::pwsh_ast::parse(&norm) { c = stricter(c, evaluate(cmd, &ast, ws_root, app_markers, false)); }
        c.allowlisted = false; // no auto-allow on Windows (§10.8.4-2)
        c
    } else {
        evaluate(cmd, &parse_posix(&norm), ws_root, app_markers, true)
    }
}

/// Merge two verdicts on the same command text: higher risk, union of reasons and flags.
pub fn stricter(a: CmdClass, b: CmdClass) -> CmdClass {
    let mut reasons = a.reasons;
    for r in b.reasons { if !reasons.contains(&r) { reasons.push(r); } }
    CmdClass { risk: a.risk.max(b.risk), reasons, compound: a.compound || b.compound, normalized: a.normalized,
        allowlisted: a.allowlisted && b.allowlisted && a.risk.max(b.risk) == Risk::R0, network: a.network || b.network, always_ok: a.always_ok && b.always_ok }
}

/// Network-ish commands whose output taints the session (§10.8.1 E-6).
pub fn is_network(c: &CmdClass) -> bool { c.network }
