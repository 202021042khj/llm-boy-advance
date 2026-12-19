//! Session ALWAYS rules (spec §10.8.6). Memory only; cleared on new chat, app restart and
//! workspace change. run rules match the exact normalised command string only (criterion 1:
//! no prefix, no wildcard). write rules are `dir/**` globs offered by Rust, fetch rules an
//! exact origin.
use globset::GlobBuilder;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleKind { Write, Run, Fetch }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rule { pub id: u16, pub kind: RuleKind, pub pattern: String }

impl Rule {
    pub fn label(&self) -> String {
        match self.kind { RuleKind::Write => format!("edit {}", self.pattern), RuleKind::Run => format!("run {}", self.pattern), RuleKind::Fetch => format!("fetch {}", self.pattern) }
    }
}

#[derive(Debug, Default, Clone)]
pub struct Rules { pub list: Vec<Rule>, next: u16 }

impl Rules {
    pub fn add(&mut self, kind: RuleKind, pattern: &str) -> u16 {
        if let Some(r) = self.list.iter().find(|r| r.kind == kind && r.pattern == pattern) { return r.id; }
        self.next = self.next.wrapping_add(1).max(1);
        self.list.push(Rule { id: self.next, kind, pattern: pattern.into() });
        self.next
    }
    pub fn revoke(&mut self, id: u16) -> bool { let n = self.list.len(); self.list.retain(|r| r.id != id); n != self.list.len() }
    pub fn clear(&mut self) { self.list.clear(); }
    /// Protected file changed: drop all run rules (§10.8.3). Returns how many were dropped.
    pub fn reset_run(&mut self) -> usize { let n = self.list.len(); self.list.retain(|r| r.kind != RuleKind::Run); n - self.list.len() }

    pub fn matches_write(&self, rel: &str) -> bool {
        self.list.iter().filter(|r| r.kind == RuleKind::Write).any(|r| {
            GlobBuilder::new(&r.pattern).literal_separator(true).build().map(|g| g.compile_matcher().is_match(rel)).unwrap_or(false)
        })
    }
    pub fn matches_run(&self, normalized_cmd: &str) -> bool { self.list.iter().any(|r| r.kind == RuleKind::Run && r.pattern == normalized_cmd) }
    pub fn matches_fetch(&self, origin: &str) -> bool { self.list.iter().any(|r| r.kind == RuleKind::Fetch && r.pattern == origin) }
}

/// Scope offered for a write/edit: parent `dir/**`, or the file itself directly under root.
pub fn write_scope(rel: &str) -> String {
    match rel.rsplit_once('/') { Some((d, _)) => format!("{d}/**"), None => rel.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_run_and_globs() {
        let mut r = Rules::default();
        r.add(RuleKind::Run, "cargo test");
        assert!(r.matches_run("cargo test"));
        assert!(!r.matches_run("cargo test --all"));
        assert!(!r.matches_run("cargo test; rm -rf x"));
        assert!(!r.matches_run("cargo"));
        r.add(RuleKind::Write, &write_scope("src/a/b.rs"));
        assert!(r.matches_write("src/a/c.rs"));
        assert!(r.matches_write("src/a/d/e.rs"));
        assert!(!r.matches_write("src/b.rs"));
        r.add(RuleKind::Write, &write_scope("README.md"));
        assert!(r.matches_write("README.md") && !r.matches_write("other.md"));
        assert_eq!(r.reset_run(), 1);
        assert!(!r.matches_run("cargo test"));
    }
}
