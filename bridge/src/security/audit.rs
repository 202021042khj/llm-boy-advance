//! Hash-chained JSONL audit log (spec §10.1 `audit.rs`). Each line carries `prev` (hash of
//! the previous line) so a removed or edited line breaks the chain. Text fields are
//! redacted by the caller; keys are never written.
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub struct Audit { path: Option<PathBuf>, prev: Mutex<String>, pub mem: Mutex<Vec<String>>, retention_days: u32, max_bytes: u64, writes: Mutex<u32> }

/// M7 retention (spec §10.12: "보존 기간 설정(기본 90일)"). The live file rolls to
/// `audit-<unix ms>.jsonl` at `MAX_BYTES`; rolled files older than the retention are deleted.
/// The chain continues across files: the first line of a new file has `prev` = hash of the
/// last line of the rolled one, and an `audit_roll` event names that file.
pub const RETENTION_DAYS: u32 = 90;
pub const MAX_BYTES: u64 = 8 << 20;

impl Audit {
    pub fn new(path: Option<PathBuf>) -> Self { Self::with_retention(path, RETENTION_DAYS, MAX_BYTES) }
    pub fn with_retention(path: Option<PathBuf>, retention_days: u32, max_bytes: u64) -> Self {
        let prev = path.as_ref().and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|s| s.lines().last().map(|l| line_hash(l))).unwrap_or_else(|| "0".repeat(16));
        let a = Audit { path, prev: Mutex::new(prev), mem: Mutex::new(vec![]), retention_days: retention_days.max(1), max_bytes, writes: Mutex::new(0) };
        a.prune();
        a
    }
    /// Rolled files of this log (oldest first).
    pub fn rolled_files(&self) -> Vec<PathBuf> {
        let Some(p) = &self.path else { return vec![] };
        let (Some(dir), Some(stem)) = (p.parent(), p.file_stem().and_then(|s| s.to_str())) else { return vec![] };
        let pre = format!("{stem}-");
        let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        v.retain(|f| f.file_name().and_then(|n| n.to_str()).map(|n| n.starts_with(&pre) && n.ends_with(".jsonl")).unwrap_or(false));
        v.sort();
        v
    }
    /// Deletes rolled files whose last write is older than the retention period.
    pub fn prune(&self) {
        let limit = std::time::Duration::from_secs(self.retention_days as u64 * 86_400);
        for f in self.rolled_files() {
            let old = std::fs::metadata(&f).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|e| e > limit).unwrap_or(false);
            if old { let _ = std::fs::remove_file(&f); }
        }
    }
    fn maybe_roll(&self, p: &PathBuf) -> Option<String> {
        if std::fs::metadata(p).map(|m| m.len() < self.max_bytes).unwrap_or(true) { return None; }
        let ts = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let stem = p.file_stem()?.to_str()?.to_string();
        let to = p.with_file_name(format!("{stem}-{ts:013}.jsonl"));
        std::fs::rename(p, &to).ok()?;
        self.prune();
        to.file_name()?.to_str().map(|s| s.to_string())
    }
    pub fn log(&self, event: &str, fields: serde_json::Value) {
        let mut prev = self.prev.lock().unwrap();
        if let Some(p) = &self.path {
            let mut w = self.writes.lock().unwrap();
            *w = w.wrapping_add(1);
            if *w % 64 == 1 {
                if let Some(rolled) = self.maybe_roll(p) { self.write_line(&mut prev, "audit_roll", serde_json::json!({"rolled": rolled})); }
            }
        }
        self.write_line(&mut prev, event, fields);
    }
    fn write_line(&self, prev: &mut String, event: &str, fields: serde_json::Value) {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rolls_keeps_chain_and_prunes() {
        let d = std::env::temp_dir().join(format!("lba-audit-roll-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let p = d.join("audit.jsonl");
        let a = Audit::with_retention(Some(p.clone()), 90, 2_000);
        for i in 0..400 { a.log("tool", serde_json::json!({"i": i, "pad": "xxxxxxxxxxxxxxxxxxxxxxxx"})); }
        let rolled = a.rolled_files();
        assert!(!rolled.is_empty());
        // chain across the last rolled file and the live file
        let mut lines: Vec<String> = std::fs::read_to_string(rolled.last().unwrap()).unwrap().lines().map(String::from).collect();
        lines.extend(std::fs::read_to_string(&p).unwrap().lines().map(String::from));
        assert_eq!(verify_chain(&lines), Ok(()));
        assert!(lines.iter().any(|l| l.contains("audit_roll")));
        // retention: age a rolled file past 90 days → deleted on prune
        let f = std::fs::File::options().write(true).open(&rolled[0]).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(91 * 86_400)).unwrap();
        a.prune();
        assert!(!rolled[0].exists());
    }
}
