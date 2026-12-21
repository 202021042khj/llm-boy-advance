//! W4: PowerShell AST helper (spec §10.8.4 step 2, open item #23).
//! One persistent `pwsh -NoProfile -NonInteractive` child parses commands with
//! `[System.Management.Automation.Language.Parser]::ParseInput` (parse only, never runs
//! them) and answers one JSON line per request. The result becomes the same `Parsed`
//! shape as the Rust tokenizer (`pwsh.rs`); `shell::classify` evaluates both and keeps the
//! stricter verdict, so the AST can only add findings.
//! Fallback to the tokenizer alone (the conservative path) when pwsh is missing, still
//! starting, broken, or slower than `TIMEOUT` (300 ms) for a request.
use super::pwsh::{alias, expand_param};
use super::shell::Parsed;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const TIMEOUT: Duration = Duration::from_millis(300);

/// Request line: `<id> <base64(utf8 command)>`. Reply: one compressed JSON object.
const SCRIPT: &str = r#"
$ErrorActionPreference = 'Stop'
$utf8 = New-Object System.Text.UTF8Encoding $false
[Console]::OutputEncoding = $utf8
$L = 'System.Management.Automation.Language.'
$null = [System.Management.Automation.Language.Parser]::ParseInput('Get-Item x | Out-Null', [ref]$null, [ref]$null)
[Console]::Out.WriteLine('READY'); [Console]::Out.Flush()
while ($null -ne ($line = [Console]::In.ReadLine())) {
  $id = ($line -split ' ', 2)[0]
  try {
    $src = $utf8.GetString([Convert]::FromBase64String(($line -split ' ', 2)[1]))
    $tk = $null; $er = $null
    $ast = [System.Management.Automation.Language.Parser]::ParseInput($src, [ref]$tk, [ref]$er)
    $all = @($ast.FindAll({ param($a) $a -is [System.Management.Automation.Language.CommandAst] }, $true))
    $cmds = @(foreach ($c in $all) {
      $els = $c.CommandElements
      $first = $els[0]
      $dyn = -not ($first -is [System.Management.Automation.Language.StringConstantExpressionAst])
      $name = if ($dyn) { '' } else { $first.Value }
      $cargs = @(foreach ($e in ($els | Select-Object -Skip 1)) {
        if ($e -is [System.Management.Automation.Language.CommandParameterAst]) {
          if ($e.Argument) { '-' + $e.ParameterName + ':' + $e.Argument.Extent.Text } else { '-' + $e.ParameterName }
        } elseif ($e -is [System.Management.Automation.Language.StringConstantExpressionAst]) { $e.Value }
        else { $e.Extent.Text }
      })
      [ordered]@{ name = $name; dyn = $dyn; op = $c.InvocationOperator.ToString(); args = $cargs; redir = ($c.Redirections.Count -gt 0) }
    })
    $pipes = @(foreach ($p in $ast.FindAll({ param($a) $a -is [System.Management.Automation.Language.PipelineAst] }, $true)) {
      ,@(foreach ($el in $p.PipelineElements) { $i = [Array]::IndexOf($all, $el); if ($i -ge 0) { $i } })
    })
    $static = $null -ne $ast.Find({ param($a) ($a -is [System.Management.Automation.Language.MemberExpressionAst]) -and $a.Static }, $true)
    $bg = $null -ne $ast.Find({ param($a) ($a -is [System.Management.Automation.Language.PipelineAst]) -and $a.Background }, $true)
    $sb = $null -ne $ast.Find({ param($a) $a -is [System.Management.Automation.Language.ScriptBlockExpressionAst] }, $true)
    $sub = $null -ne $ast.Find({ param($a) ($a -is [System.Management.Automation.Language.SubExpressionAst]) -or ($a -is [System.Management.Automation.Language.ArrayExpressionAst]) -or ($a -is [System.Management.Automation.Language.ParenExpressionAst]) }, $true)
    $stmts = $ast.EndBlock.Statements.Count + $ast.BeginBlock.Statements.Count + $ast.ProcessBlock.Statements.Count
    $o = [ordered]@{ id = $id; cmds = $cmds; pipes = $pipes; static = $static; bg = $bg; sb = $sb; sub = $sub; stmts = $stmts; errors = @($er | ForEach-Object { $_.Message }) }
    [Console]::Out.WriteLine(($o | ConvertTo-Json -Compress -Depth 6))
  } catch {
    [Console]::Out.WriteLine((@{ id = $id; fatal = $_.Exception.Message } | ConvertTo-Json -Compress))
  }
  [Console]::Out.Flush()
}
"#;

pub struct Helper { child: Child, stdin: ChildStdin, rx: Receiver<String>, ready: bool, next_id: u64, pub started: Instant, pub cold_start: Option<Duration> }

impl Drop for Helper { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }

impl Helper {
    /// Start the helper with `exe` (normally `pwsh.exe` found on PATH).
    pub fn spawn(exe: &Path) -> std::io::Result<Helper> {
        let utf16: Vec<u8> = SCRIPT.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
        let mut c = Command::new(exe);
        c.args(["-NoProfile", "-NonInteractive", "-NoLogo", "-EncodedCommand", &b64(&utf16)])
            .env_clear().envs(crate::tools::run::child_env(std::env::vars(), &[]))
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; c.creation_flags(0x0800_0000); } // CREATE_NO_WINDOW
        let mut child = c.spawn()?;
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || { for l in BufReader::new(out).lines() { let Ok(l) = l else { break }; if tx.send(l).is_err() { break; } } });
        Ok(Helper { child, stdin, rx, ready: false, next_id: 1, started: Instant::now(), cold_start: None })
    }

    /// Block up to `max` for the READY line. Returns whether the helper is ready.
    pub fn wait_ready(&mut self, max: Duration) -> bool {
        if self.ready { return true; }
        let end = Instant::now() + max;
        loop {
            let left = end.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(l) if l.trim() == "READY" => { self.ready = true; self.cold_start = Some(self.started.elapsed()); return true; }
                Ok(_) => continue,
                Err(_) => return false,
            }
        }
    }

    /// Parse one command. `None` = not ready, timed out, or helper failure (caller falls back).
    /// After a timeout or failure the helper must be discarded (`ok()` turns false).
    pub fn parse(&mut self, src: &str, timeout: Duration) -> Option<Parsed> {
        if !self.wait_ready(Duration::ZERO) { return None; }
        let id = self.next_id; self.next_id += 1;
        if writeln!(self.stdin, "{id} {}", b64(src.as_bytes())).and_then(|_| self.stdin.flush()).is_err() { self.ready = false; return None; }
        let end = Instant::now() + timeout;
        loop {
            match self.rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(l) => {
                    let Ok(v) = serde_json::from_str::<serde_json::Value>(&l) else { continue };
                    if v.get("id").and_then(|x| x.as_str()) != Some(&id.to_string()) { continue; } // stale reply
                    return to_parsed(&v);
                }
                Err(RecvTimeoutError::Timeout) | Err(RecvTimeoutError::Disconnected) => { self.ready = false; return None; }
            }
        }
    }

    pub fn ok(&self) -> bool { self.ready }
}

fn to_parsed(v: &serde_json::Value) -> Option<Parsed> {
    if v.get("fatal").is_some() { return None; }
    let mut p = Parsed::default();
    let arr = |k: &str| v.get(k).and_then(|x| x.as_array()).cloned().unwrap_or_default();
    let flag = |k: &str| v.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
    for c in arr("cmds") {
        let dyn_ = c.get("dyn").and_then(|x| x.as_bool()).unwrap_or(true);
        let op = c.get("op").and_then(|x| x.as_str()).unwrap_or("");
        if op == "Ampersand" || op == "Dot" { p.call_op = true; p.compound = true; }
        if dyn_ { p.call_dynamic = true; }
        if c.get("redir").and_then(|x| x.as_bool()).unwrap_or(false) { p.redirect = true; p.compound = true; }
        let name = alias(c.get("name").and_then(|x| x.as_str()).unwrap_or(""));
        let mut argv = vec![if name.is_empty() { "<dynamic>".to_string() } else { name.clone() }];
        for a in c.get("args").and_then(|x| x.as_array()).cloned().unwrap_or_default() {
            let a = a.as_str().map(String::from).unwrap_or_else(|| a.to_string());
            argv.push(if a.starts_with('-') { expand_param(&name, &a) } else { a });
        }
        p.cmds.push(argv);
    }
    for pi in arr("pipes") {
        let idx: Vec<usize> = pi.as_array().map(|a| a.iter().filter_map(|x| x.as_u64()).map(|x| x as usize).filter(|&x| x < p.cmds.len()).collect()).unwrap_or_default();
        if !idx.is_empty() { p.pipes.push(idx); }
    }
    p.static_call = flag("static");
    p.background = flag("bg");
    p.script_block = flag("sb");
    p.subst = flag("sub");
    let stmts = v.get("stmts").and_then(|x| x.as_u64()).unwrap_or(0);
    if stmts > 1 || p.cmds.len() > 1 || p.pipes.iter().any(|x| x.len() > 1) || p.static_call || p.background || p.script_block || p.subst { p.compound = true; }
    let errs = arr("errors");
    if !errs.is_empty() { p.parse_error = Some(errs.iter().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("; ")); }
    Some(p)
}

fn b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= ch.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    s
}

pub fn find_pwsh() -> Option<PathBuf> {
    let name = if cfg!(windows) { "pwsh.exe" } else { "pwsh" };
    std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(name)).find(|f| f.is_file()))
}

static SHARED: OnceLock<Mutex<Option<Helper>>> = OnceLock::new();

/// Start the shared helper in the background (call once at bridge start; harmless to repeat).
pub fn warm_up() {
    let m = SHARED.get_or_init(|| Mutex::new(None));
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() { if let Some(exe) = find_pwsh() { *g = Helper::spawn(&exe).ok(); } }
}

/// Parse with the shared helper; `None` → use the tokenizer alone. A helper that timed out
/// or failed is dropped and restarted for the next call (that call falls back meanwhile).
pub fn parse(src: &str) -> Option<Parsed> {
    warm_up();
    let m = SHARED.get()?;
    let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
    let h = g.as_mut()?;
    if !h.wait_ready(Duration::ZERO) {
        if h.child.try_wait().ok().flatten().is_some() { *g = None; } // died during start
        return None;
    }
    let r = h.parse(src, TIMEOUT);
    if !h.ok() { *g = None; }
    r
}
