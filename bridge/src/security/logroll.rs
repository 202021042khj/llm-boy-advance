//! M7 crash handling and log rolling (spec §13 M7). Files live in `<app data>/logs/`:
//!   app.log, app.1.log … app.<keep-1>.log  (size-rolled text log)
//!   crash-<unix ms>.log                     (one per panic, newest `MAX_CRASH` kept)
//! Every line goes through `redact` with the env-derived secret patterns: keys never land
//! in a log file (spec §1 "비밀값은 … 로그 … 에 실리지 않는다").
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const MAX_BYTES: u64 = 1 << 20;
pub const KEEP: usize = 4;
pub const MAX_CRASH: usize = 10;

pub struct RollingLog { dir: PathBuf, name: String, max: u64, keep: usize, lock: Mutex<()> }

fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0) }

impl RollingLog {
    pub fn new(dir: &Path, name: &str) -> Self { Self::with_limits(dir, name, MAX_BYTES, KEEP) }
    pub fn with_limits(dir: &Path, name: &str, max: u64, keep: usize) -> Self {
        RollingLog { dir: dir.to_path_buf(), name: name.to_string(), max, keep: keep.max(1), lock: Mutex::new(()) }
    }
    fn file(&self, i: usize) -> PathBuf { if i == 0 { self.dir.join(format!("{}.log", self.name)) } else { self.dir.join(format!("{}.{i}.log", self.name)) } }
    pub fn path(&self) -> PathBuf { self.file(0) }
    fn roll(&self) {
        let _ = std::fs::remove_file(self.file(self.keep - 1));
        for i in (0..self.keep - 1).rev() { let _ = std::fs::rename(self.file(i), self.file(i + 1)); }
    }
    pub fn line(&self, s: &str) {
        let _g = self.lock.lock().unwrap_or_else(|e| e.into_inner());
        let _ = std::fs::create_dir_all(&self.dir);
        if std::fs::metadata(self.file(0)).map(|m| m.len() >= self.max).unwrap_or(false) { self.roll(); }
        let s = super::redact::redact(s, &[]);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(self.file(0)) { let _ = writeln!(f, "{} {}", now_ms(), s.replace('\n', "\n  ")); }
    }
}

/// Writes one crash file and prunes old ones (newest `MAX_CRASH` stay). Returns its path.
pub fn write_crash(dir: &Path, text: &str) -> Option<PathBuf> {
    let _ = std::fs::create_dir_all(dir);
    let p = dir.join(format!("crash-{}.log", now_ms()));
    std::fs::write(&p, super::redact::redact(text, &[])).ok()?;
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
        .filter(|p| p.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with("crash-") && n.ends_with(".log")).unwrap_or(false)).collect();
    v.sort();
    while v.len() > MAX_CRASH { let _ = std::fs::remove_file(v.remove(0)); }
    Some(p)
}

/// Installs a panic hook: crash file + app.log line, then the previous hook (stderr).
pub fn install_panic_hook(dir: PathBuf) {
    let prev = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        let text = format!("LLM Boy Advance {} crash\nthread: {thread}\n{info}\n\nbacktrace:\n{bt}\n", env!("CARGO_PKG_VERSION"));
        let p = write_crash(&dir, &text);
        RollingLog::new(&dir, "app").line(&format!("panic on {thread}: {info} (crash file {:?})", p.as_ref().and_then(|p| p.file_name())));
        prev(info);
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn tmp(t: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("lba-logroll-{t}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); d }
    #[test]
    fn rolls_and_keeps_n() {
        let d = tmp("roll");
        let l = RollingLog::with_limits(&d, "app", 200, 3);
        for i in 0..100 { l.line(&format!("line {i} ........................")); }
        let mut names: Vec<String> = std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect();
        names.sort();
        assert_eq!(names, vec!["app.1.log", "app.2.log", "app.log"]);
        assert!(std::fs::read_to_string(d.join("app.log")).unwrap().contains("line 99"));
    }
    #[test]
    fn crash_files_pruned_and_redacted() {
        let d = tmp("crash");
        for i in 0..(MAX_CRASH + 3) { write_crash(&d, &format!("boom {i} sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA")); std::thread::sleep(std::time::Duration::from_millis(2)); }
        let v: Vec<_> = std::fs::read_dir(&d).unwrap().flatten().collect();
        assert_eq!(v.len(), MAX_CRASH);
        for e in v { assert!(!std::fs::read_to_string(e.path()).unwrap().contains("AAAAAAAAAAAAAAAAAAAA")); }
    }
}
