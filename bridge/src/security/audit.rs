//! Hash-chained JSONL audit log (spec §10.1 `audit.rs`). Each line carries `prev` (hash of
//! the previous line) so a removed or edited line breaks the chain. Text fields are
//! redacted by the caller; keys are never written.
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Audit { path: Option<PathBuf>, prev: Mutex<String>, pub mem: Mutex<Vec<String>> }

impl Audit {
    pub fn new(path: Option<PathBuf>) -> Self {
        let prev = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.lines().last().map(|l| line_hash(l))).unwrap_or_else(|| "0".repeat(16));
        Audit { path, prev: Mutex::new(prev), mem: Mutex::new(vec![]) }
    }
    pub fn log(&self, event: &str, fields: serde_json::Value) {
        let mut prev = self.prev.lock().unwrap();
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
        let line = serde_json::json!({"ts": ts, "event": event, "prev": *prev, "f": fields}).to_string();
        *prev = line_hash(&line);
        if let Some(p) = &self.path {
            if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
            if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{line}"); }
        }
        let mut m = self.mem.lock().unwrap(); m.push(line); if m.len() > 512 { m.remove(0); }
    }
    pub fn events(&self) -> Vec<String> { self.mem.lock().unwrap().clone() }
}

fn line_hash(l: &str) -> String { let d = Sha256::digest(l.as_bytes()); d[..8].iter().map(|b| format!("{b:02x}")).collect() }

/// Verify a chain; returns the index of the first broken line.
pub fn verify_chain(lines: &[String]) -> Result<(), usize> {
    for i in 1..lines.len() {
        let v: serde_json::Value = serde_json::from_str(&lines[i]).map_err(|_| i)?;
        if v["prev"].as_str() != Some(line_hash(&lines[i - 1]).as_str()) { return Err(i); }
    }
    Ok(())
}
