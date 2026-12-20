//! Conversation list (M6 addition, spec §8.8.4 CONV_LIST_REQ / CONV_ITEM / CONV_OPEN).
//! One JSON file per conversation under `<app data>/conversations/c<id>.json` (never the
//! keychain; no keys inside: history is stored after redaction, as sent to the model).
//! A conversation remembers the model it last used (name + endpoint); opening it selects that
//! model again when it is still available. Switching models mid-conversation stays allowed and
//! simply updates the remembered model.
use crate::providers::types::Message;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const MAX_CONVS: usize = 200;
pub const TITLE_MAX: usize = 48;
/// User-set title limit (CONV_RENAME): 24 code points, the width of one list row in G9.
pub const TITLE_USER_MAX: usize = 24;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SavedBlock { pub block_id: u16, pub turn_id: u16, pub kind: u8, pub lines: Vec<(u8, String)> }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct Conv {
    pub id: u16,
    #[serde(default)] pub title: String,
    /// The title was set by the user (CONV_RENAME): auto-titling never overwrites it.
    #[serde(default)] pub title_user: bool,
    #[serde(default)] pub created: u64,
    #[serde(default)] pub updated: u64,
    #[serde(default)] pub agent: bool,
    /// Last-used model (name, endpoint). Empty = none yet.
    #[serde(default)] pub model: Option<(String, String)>,
    #[serde(default)] pub history: Vec<Message>,
    #[serde(default)] pub blocks: Vec<SavedBlock>,
    #[serde(default)] pub next_block: u16,
    #[serde(default)] pub next_turn: u16,
}

pub fn now_unix() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) }

/// Title from the first user message: first line, whitespace collapsed, ≤ TITLE_MAX bytes.
pub fn title_of(text: &str) -> String {
    let line = text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
    let t = crate::protocol::appmsg::trunc(&line, TITLE_MAX);
    if t.len() < line.len() { format!("{}…", crate::protocol::appmsg::trunc(t, TITLE_MAX - 3)) } else { t.to_string() }
}

/// CONV_RENAME text: control characters dropped, whitespace collapsed, ≤ TITLE_USER_MAX chars.
pub fn clean_user_title(text: &str) -> String {
    let t: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(TITLE_USER_MAX).collect()
}

pub struct ConvStore { dir: Option<PathBuf>, pub list: Vec<Conv> }

impl ConvStore {
    pub fn open(dir: Option<PathBuf>) -> Self {
        let mut list = vec![];
        if let Some(d) = &dir {
            if let Ok(rd) = std::fs::read_dir(d) {
                for e in rd.flatten() {
                    let p = e.path();
                    let ok = p.file_name().and_then(|f| f.to_str()).map(|f| f.starts_with('c') && f.ends_with(".json")).unwrap_or(false);
                    if !ok { continue; }
                    // untrusted local file: size cap and lenient parse; bad files are skipped
                    if std::fs::metadata(&p).map(|m| m.len() > 16 << 20).unwrap_or(true) { continue; }
                    if let Some(c) = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice::<Conv>(&b).ok()) { if c.id != 0 { list.push(c); } }
                }
            }
        }
        list.sort_by(|a, b| b.updated.cmp(&a.updated).then(b.id.cmp(&a.id)));
        list.dedup_by_key(|c| c.id);
        // "current" marker: the conversation that was open last goes first (resumed at start)
        let cur = dir.as_ref().and_then(|d| std::fs::read_to_string(d.join("current")).ok()).and_then(|t| t.trim().parse::<u16>().ok());
        if let Some(i) = cur.and_then(|id| list.iter().position(|c| c.id == id)) { let c = list.remove(i); list.insert(0, c); }
        ConvStore { dir, list }
    }
    /// Remember which conversation is open (plain id, no content).
    pub fn set_current(&self, id: u16) {
        if let Some(d) = &self.dir { if d.is_dir() { let _ = std::fs::write(d.join("current"), id.to_string()); } }
    }
    pub fn next_id(&self) -> u16 { self.list.iter().map(|c| c.id).max().unwrap_or(0).wrapping_add(1).max(1) }
    pub fn get(&self, id: u16) -> Option<&Conv> { self.list.iter().find(|c| c.id == id) }
    fn path(&self, id: u16) -> Option<PathBuf> { self.dir.as_ref().map(|d| d.join(format!("c{id}.json"))) }
    fn write(&self, c: &Conv) {
        if let (Some(p), Some(d)) = (self.path(c.id), self.dir.as_ref()) {
            let _ = std::fs::create_dir_all(d);
            let tmp = p.with_extension("json.tmp");
            if let Ok(b) = serde_json::to_vec(c) { if std::fs::write(&tmp, b).is_ok() { let _ = std::fs::rename(&tmp, &p); } }
        }
    }
    /// Insert or replace, newest first; persist. Empty conversations are kept in memory only.
    pub fn save(&mut self, c: Conv) {
        if c.history.is_empty() && c.blocks.is_empty() { return; }
        self.write(&c);
        self.list.retain(|x| x.id != c.id);
        self.list.insert(0, c);
        while self.list.len() > MAX_CONVS {
            if let Some(old) = self.list.pop() { if let Some(p) = self.path(old.id) { let _ = std::fs::remove_file(p); } }
        }
    }
    /// User rename of a stored conversation: keeps its place and `updated` (the list order
    /// follows activity, not renames). false = no such conversation.
    pub fn rename(&mut self, id: u16, title: &str) -> bool {
        let Some(i) = self.list.iter().position(|c| c.id == id) else { return false };
        self.list[i].title = title.to_string();
        self.list[i].title_user = true;
        let c = self.list[i].clone();
        self.write(&c);
        true
    }
    /// Most recently updated conversation (the one to switch to after deleting the open one).
    pub fn most_recent(&self) -> Option<&Conv> { self.list.iter().max_by_key(|c| (c.updated, c.id)) }
    pub fn remove(&mut self, id: u16) {
        self.list.retain(|x| x.id != id);
        if let Some(p) = self.path(id) { let _ = std::fs::remove_file(p); }
    }
}
