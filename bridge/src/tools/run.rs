//! run_command executor (spec §10.6 run_command, criterion 1).
//! - environment is an allow-list; names that look like keys/tokens are refused even if
//!   allow-listed, and provider key variables are stripped.
//! - cwd = verified workspace directory.
//! - Unix: the child leads a new process group; timeout / STOP / normal end kill the whole
//!   group (the macOS/Linux stand-in for a Job Object with KILL_ON_JOB_CLOSE).
//! - Windows: Job Object with KILL_ON_JOB_CLOSE (PENDING (Windows): compiled only there).
use std::path::Path;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncReadExt;
use tokio_util::sync::CancellationToken;

const BASE_ALLOW: &[&str] = &["PATH", "HOME", "LANG", "LC_ALL", "LC_CTYPE", "TMPDIR", "TEMP", "TMP", "USER", "LOGNAME", "SHELL",
    "SystemRoot", "USERPROFILE", "PATHEXT", "COMSPEC", "NUMBER_OF_PROCESSORS", "PROCESSOR_ARCHITECTURE"];

/// Secret-looking variable names: never passed to a child, allow-listed or not.
pub fn is_secret_name(n: &str) -> bool {
    let u = n.to_ascii_uppercase();
    u.ends_with("_API_KEY") || u.ends_with("_TOKEN") || u.ends_with("_KEY") || u.ends_with("_SECRET") || u.contains("PASSWORD") || u.contains("PASSWD")
        || u.contains("SECRET") || u.contains("CREDENTIAL") || u.starts_with("AWS_") || u == "GITHUB_TOKEN" || u == "GH_TOKEN"
        || u.starts_with("ANTHROPIC") || u.starts_with("OPENAI") || u.starts_with("GEMINI") || u.starts_with("GOOGLE_API") || u.contains("API_KEY") || u.contains("APIKEY")
}

/// Build the child environment from `src` (normally `std::env::vars()`).
pub fn child_env(src: impl Iterator<Item = (String, String)>, extra_allow: &[String]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = src.filter(|(k, _)| (BASE_ALLOW.iter().any(|a| a.eq_ignore_ascii_case(k)) || extra_allow.iter().any(|a| a == k)) && !is_secret_name(k)).collect();
    for (k, v) in [("GIT_CONFIG_NOSYSTEM", "1"), ("GIT_TERMINAL_PROMPT", "0"), ("GIT_PAGER", "cat"), ("PAGER", "cat"), ("TERM", "dumb"), ("NO_COLOR", "1"), ("CI", "1")] {
        out.retain(|(a, _)| a != k); out.push((k.into(), v.into()));
    }
    out
}

/// Safe git config injected for `git ...` simple commands (§10.6, E-3).
pub fn inject_git(cmd: &str) -> String {
    let t = cmd.trim_start();
    if let Some(rest) = t.strip_prefix("git ") {
        let hooks = if cfg!(windows) { "NUL" } else { "/dev/null" };
        return format!("git -c core.fsmonitor= -c core.pager=cat -c diff.external= -c core.hooksPath={hooks} {rest}");
    }
    cmd.to_string()
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunOut { pub exit: Option<i32>, pub stdout: String, pub stderr: String, pub elapsed: Duration, pub timed_out: bool, pub killed: bool, pub raw_len: usize }

fn cap_head_tail(b: &[u8], n: usize) -> String {
    if b.len() <= 2 * n { return String::from_utf8_lossy(b).into_owned(); }
    let head = String::from_utf8_lossy(&b[..n]); let tail = String::from_utf8_lossy(&b[b.len() - n..]);
    let skipped = b[n..b.len() - n].iter().filter(|&&c| c == b'\n').count();
    format!("{head}\n[… {skipped} lines elided …]\n{tail}")
}

pub async fn run(command: &str, cwd: &Path, timeout: Duration, env: Vec<(String, String)>, cancel: CancellationToken) -> std::io::Result<RunOut> {
    let started = Instant::now();
    let mut c = shell_command(command);
    c.current_dir(cwd).env_clear().envs(env).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).kill_on_drop(true);
    #[cfg(unix)]
    { c.process_group(0); }
    let mut child = c.spawn()?;
    #[cfg(windows)]
    let _job = win::assign_job(&child);
    let pid = child.id();
    let mut so = child.stdout.take().unwrap(); let mut se = child.stderr.take().unwrap();
    let rd = async move {
        let (mut a, mut b) = (vec![], vec![]);
        let _ = tokio::join!(so.read_to_end(&mut a), se.read_to_end(&mut b));
        (a, b)
    };
    tokio::pin!(rd);
    let mut timed_out = false; let mut killed = false;
    let (status, out) = tokio::select! {
        r = async { let o = (&mut rd).await; let s = child.wait().await; (s, o) } => r,
        _ = tokio::time::sleep(timeout) => { timed_out = true; kill_tree(pid); let s = child.wait().await; (s, (&mut rd).await) }
        _ = cancel.cancelled() => { killed = true; kill_tree(pid); let s = child.wait().await; (s, (&mut rd).await) }
    };
    // the command is over: whatever it left behind in its group goes too (Job close)
    kill_tree(pid);
    let (a, b) = out;
    Ok(RunOut { exit: status.ok().and_then(|s| s.code()), raw_len: a.len() + b.len(), stdout: cap_head_tail(&a, 4096), stderr: cap_head_tail(&b, 4096),
        elapsed: started.elapsed(), timed_out, killed })
}

#[cfg(unix)]
fn shell_command(cmd: &str) -> tokio::process::Command { let mut c = tokio::process::Command::new("/bin/sh"); c.arg("-c").arg(cmd); c }
#[cfg(windows)]
fn shell_command(cmd: &str) -> tokio::process::Command {
    // pwsh 7 if present, else Windows PowerShell 5.1; -EncodedCommand = UTF-16LE base64 (§10.6)
    let pre = "[Console]::OutputEncoding=[Text.Encoding]::UTF8;$ProgressPreference='SilentlyContinue';";
    let utf16: Vec<u8> = format!("{pre}{cmd}").encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
    let exe = if which("pwsh.exe") { "pwsh.exe" } else { "powershell.exe" };
    let mut c = tokio::process::Command::new(exe);
    c.args(["-NoProfile", "-NonInteractive", "-NoLogo", "-EncodedCommand", &b64(&utf16)]);
    c
}
#[cfg(windows)]
fn which(exe: &str) -> bool { std::env::var_os("PATH").map(|p| std::env::split_paths(&p).any(|d| d.join(exe).is_file())).unwrap_or(false) }
#[cfg(windows)]
fn b64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for ch in b.chunks(3) {
        let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { if i <= ch.len() { s.push(T[(n >> (18 - 6 * i) & 63) as usize] as char) } else { s.push('=') } }
    }
    s
}

/// Kill the child's whole process group (Unix). No-op if it is already gone.
#[cfg(unix)]
pub fn kill_tree(pid: Option<u32>) {
    if let Some(p) = pid { unsafe { libc::killpg(p as libc::pid_t, libc::SIGKILL); } }
}
#[cfg(windows)]
pub fn kill_tree(_pid: Option<u32>) { /* the Job handle kills the tree when dropped (KILL_ON_JOB_CLOSE) */ }

#[cfg(windows)]
mod win {
    //! PENDING (Windows): Job Object with JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE (no breakaway).
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::JobObjects::*;
    pub struct Job(HANDLE);
    impl Drop for Job { fn drop(&mut self) { unsafe { CloseHandle(self.0); } } }
    pub fn assign_job(child: &tokio::process::Child) -> Option<Job> {
        unsafe {
            let h = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if h.is_null() { return None; }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_JOB_MEMORY;
            info.JobMemoryLimit = 4 << 30;
            SetInformationJobObject(h, JobObjectExtendedLimitInformation, &info as *const _ as _, std::mem::size_of_val(&info) as u32);
            let ph = child.raw_handle()? as HANDLE;
            AssignProcessToJobObject(h, ph);
            Some(Job(h))
        }
    }
}
