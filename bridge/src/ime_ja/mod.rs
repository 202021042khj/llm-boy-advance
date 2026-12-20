//! `ime_ja`: kana → kanji conversion for the ROM candidate sheet (spec §5.10).
//! Lattice over the reading (fst prefix search at every position) + Viterbi with the Mozc
//! connection matrix; first-segment word candidates; learning in `ja_user_dict.tsv`
//! (reading, surface, count) under the app data dir. Wire: KANJI_QUERY 0x34 →
//! KANJI_CANDIDATES 0x35 (parts), KANJI_COMMIT 0x36, KANJI_CANCEL 0x37 (§5.10.1 payloads).
pub mod build;
pub mod dict;

use crate::protocol::appmsg::trunc;
use crate::protocol::consts::T_KANJI_CANDIDATES;
use dict::{to_hira, to_kata, Entry, JaDict};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const MAX_READING: usize = 32;
pub const PER_PAGE: usize = 10;
const MAX_SEG_CANDS: usize = 37;   // page 0 holds 7, pages 1..3 hold 10 each
const UNKNOWN_COST: i32 = 14000;
const LEARN_BONUS: i32 = 4000;
pub mod flag { pub const PHRASE: u8 = 1; pub const LEARNED: u8 = 2; pub const HIRAGANA: u8 = 4; pub const KATAKANA: u8 = 8; pub const LLM: u8 = 16; }
pub mod status { pub const OK: u8 = 0; pub const KANA_ONLY: u8 = 1; pub const NO_RESULT: u8 = 2; }

#[derive(Debug, Clone, PartialEq)]
pub struct Cand { pub consumed: u8, pub flags: u8, pub surface: String }

#[derive(Debug, Clone)]
struct Node { s: usize, e: usize, lid: u16, rid: u16, cost: i32, surf: String }

/// Best path through the reading: (surfaces per node, char lengths per node, total cost).
pub fn viterbi(d: &JaDict, r: &[char]) -> Option<(Vec<String>, Vec<(usize, u16, u16)>, i32)> {
    let n = r.len();
    if n == 0 { return None; }
    let s: String = r.iter().collect();
    let offs: Vec<usize> = { let mut v = vec![0]; let mut a = 0; for c in r { a += c.len_utf8(); v.push(a); } v };
    let mut by_end: Vec<Vec<Node>> = vec![vec![]; n + 1];
    for i in 0..n {
        let mut has1 = false;
        for (len, es) in d.prefixes(&s[offs[i]..], 48) {
            if len == 1 && !es.is_empty() { has1 = true; }
            for e in es { by_end[i + len].push(Node { s: i, e: i + len, lid: e.lid, rid: e.rid, cost: e.cost, surf: e.surface }); }
        }
        // unknown single kana keeps the lattice connected
        let _ = has1;
        by_end[i + 1].push(Node { s: i, e: i + 1, lid: d.noun_id, rid: d.noun_id, cost: UNKNOWN_COST, surf: r[i].to_string() });
    }
    // best[end][k] = (cost, back (end, k))
    let mut best: Vec<Vec<(i32, usize, usize)>> = by_end.iter().map(|v| vec![(i32::MAX, usize::MAX, usize::MAX); v.len()]).collect();
    for e in 1..=n {
        for k in 0..by_end[e].len() {
            let nd = &by_end[e][k];
            let mut b = (i32::MAX, usize::MAX, usize::MAX);
            if nd.s == 0 {
                b = (d.conn(0, nd.lid) + nd.cost, usize::MAX, usize::MAX);
            } else {
                for (pk, p) in by_end[nd.s].iter().enumerate() {
                    let pc = best[nd.s][pk].0; if pc == i32::MAX { continue; }
                    let c = pc + d.conn(p.rid, nd.lid) + nd.cost;
                    if c < b.0 { b = (c, nd.s, pk); }
                }
            }
            best[e][k] = b;
        }
    }
    let (mut bk, mut bc) = (usize::MAX, i32::MAX);
    for (k, nd) in by_end[n].iter().enumerate() { if best[n][k].0 == i32::MAX { continue; } let c = best[n][k].0 + d.conn(nd.rid, 0); if c < bc { bc = c; bk = k; } }
    if bk == usize::MAX { return None; }
    let (mut surfs, mut meta) = (vec![], vec![]);
    let (mut e, mut k) = (n, bk);
    loop {
        let nd = &by_end[e][k];
        surfs.push(nd.surf.clone()); meta.push((nd.e - nd.s, nd.lid, nd.rid));
        let (_, pe, pk) = best[e][k];
        if pe == usize::MAX { break; }
        e = pe; k = pk;
    }
    surfs.reverse(); meta.reverse();
    Some((surfs, meta, bc))
}

fn covered(s: &str) -> bool { s.chars().all(|c| crate::wrap::metrics::covered(c as u32)) }

pub struct Converter { pub dict: JaDict, pub user: UserDict }

impl Converter {
    /// Automatic first segment: first node + trailing function words (particles, auxiliaries).
    fn auto_seg(&self, meta: &[(usize, u16, u16)]) -> usize {
        let mut k = meta.first().map(|m| m.0).unwrap_or(0);
        for m in meta.iter().skip(1) { if self.dict.is_func(m.1) { k += m.0; } else { break; } }
        k
    }
    /// Candidates for a reading (hiragana). `seg_len` 0 = automatic. Returns (cands, seg_len_auto).
    pub fn candidates(&self, reading: &str, seg_len: usize, prefer_kata: bool) -> (Vec<Cand>, usize) {
        let r: Vec<char> = reading.chars().take(MAX_READING).collect();
        let n = r.len();
        if n == 0 { return (vec![], 0); }
        let mut out: Vec<Cand> = vec![];
        let whole = viterbi(&self.dict, &r);
        let auto = whole.as_ref().map(|w| self.auto_seg(&w.1)).unwrap_or(n).clamp(1, n);
        let explicit = seg_len > 0;
        let k = if explicit { seg_len.min(n) } else { auto };
        let push = |out: &mut Vec<Cand>, c: Cand| { if !out.iter().any(|x| x.surface == c.surface && x.consumed == c.consumed) && covered(&c.surface) { out.push(c); } };
        if !explicit {
            if let Some((s, _, _)) = &whole { push(&mut out, Cand { consumed: n as u8, flags: flag::PHRASE, surface: s.concat() }); }
        }
        // segment candidates
        let seg: String = r[..k].iter().collect();
        let mut scored: Vec<(i32, String, u8)> = vec![];
        if let Some((ss, sm, sc)) = viterbi(&self.dict, &r[..k]) {
            scored.push((i32::MIN + 1, ss.concat(), if sm.len() > 1 { flag::PHRASE } else { 0 }));
            let m0 = sm[0].0;
            let tail: String = ss[1..].concat();
            let next_lid = sm.get(1).map(|m| m.1).unwrap_or(0);
            let head: String = r[..m0].iter().collect();
            for e in self.dict.lookup(&head, 64) {
                let c = self.dict.conn(0, e.lid) + e.cost + self.dict.conn(e.rid, next_lid);
                scored.push((c, format!("{}{}", e.surface, tail), 0));
            }
            if m0 < k { for e in self.dict.lookup(&seg, 64) { scored.push((self.dict.conn(0, e.lid) + e.cost + self.dict.conn(e.rid, 0), e.surface, 0)); } }
            let _ = sc;
        }
        // learning: bonus for committed (reading, surface) pairs, user-only entries added
        for (s, cnt) in self.user.for_reading(&seg) { scored.push((i32::MIN / 2 - cnt as i32, s, flag::LEARNED)); }
        for x in scored.iter_mut() { if x.2 & flag::LEARNED == 0 { if let Some(c) = self.user.count(&seg, &x.1) { x.0 = x.0.saturating_sub(LEARN_BONUS * c.min(5) as i32); x.2 |= flag::LEARNED; } } }
        scored.sort_by(|a, b| a.0.cmp(&b.0));
        let kata_seg = to_kata(&seg);
        let mut nseg = 0;
        for (_, s, f) in scored {
            if s == seg || s == kata_seg { continue; }
            if nseg >= MAX_SEG_CANDS { break; }
            let before = out.len();
            push(&mut out, Cand { consumed: k as u8, flags: f, surface: s });
            if out.len() > before { nseg += 1; }
        }
        // hiragana / katakana as-is: last two cells of page 0
        let kc = if explicit { k } else { n };
        let hs: String = r[..kc].iter().collect();
        let mut kana = vec![Cand { consumed: kc as u8, flags: flag::HIRAGANA, surface: hs.clone() }, Cand { consumed: kc as u8, flags: flag::KATAKANA, surface: to_kata(&hs) }];
        if prefer_kata { kana.reverse(); }
        // M7: a segment conversion equal to a kana cell would show twice on page 0 (e.g. の / の).
        // The whole-phrase candidate stays in cell 0 even then (spec §5.10.1 ordering).
        out.retain(|c| c.flags & flag::PHRASE != 0 || !kana.iter().any(|k| k.surface == c.surface && k.consumed == c.consumed));
        (paginate(out, kana), auto)
    }
}

/// Page 0: up to 8 conversions then the two kana cells; following pages: 10 conversions each.
pub fn paginate(conv: Vec<Cand>, kana: Vec<Cand>) -> Vec<Cand> {
    let mut v: Vec<Cand> = conv.iter().take(PER_PAGE - 2).cloned().collect();
    v.extend(kana);
    v.extend(conv.into_iter().skip(PER_PAGE - 2));
    v
}

/// Kana-only list (dictionary missing): hiragana, katakana of the whole reading.
pub fn kana_only(reading: &str, prefer_kata: bool) -> Vec<Cand> {
    let n = reading.chars().count().min(MAX_READING) as u8;
    let h: String = reading.chars().take(MAX_READING).collect();
    let mut v = vec![Cand { consumed: n, flags: flag::HIRAGANA, surface: h.clone() }, Cand { consumed: n, flags: flag::KATAKANA, surface: to_kata(&h) }];
    if prefer_kata { v.reverse(); }
    v
}

// ---------------------------------------------------------------- learning (TSV)
#[derive(Default)]
pub struct UserDict { map: HashMap<String, Vec<(String, u32)>>, path: Option<PathBuf> }
impl UserDict {
    pub fn load(path: Option<PathBuf>) -> Self {
        let mut u = UserDict { map: HashMap::new(), path };
        if let Some(t) = u.path.as_ref().and_then(|p| std::fs::read_to_string(p).ok()) {
            for l in t.lines() {
                let c: Vec<&str> = l.split('\t').collect();
                if c.len() >= 3 { if let Ok(n) = c[2].parse::<u32>() { u.add(c[0], c[1], n); } }
            }
        }
        u
    }
    fn add(&mut self, r: &str, s: &str, n: u32) {
        if r.is_empty() || s.is_empty() || r.contains(['\t', '\n']) || s.contains(['\t', '\n']) { return; }
        let v = self.map.entry(r.to_string()).or_default();
        if let Some(x) = v.iter_mut().find(|x| x.0 == s) { x.1 = x.1.saturating_add(n); } else { v.push((s.to_string(), n)); }
    }
    pub fn count(&self, r: &str, s: &str) -> Option<u32> { self.map.get(r)?.iter().find(|x| x.0 == s).map(|x| x.1) }
    pub fn for_reading(&self, r: &str) -> Vec<(String, u32)> { self.map.get(r).cloned().unwrap_or_default() }
    pub fn learn(&mut self, r: &str, s: &str) { self.add(r, s, 1); self.save(); }
    pub fn clear(&mut self) { self.map.clear(); if let Some(p) = &self.path { let _ = std::fs::remove_file(p); } }
    pub fn len(&self) -> usize { self.map.values().map(|v| v.len()).sum() }
    pub fn is_empty(&self) -> bool { self.len() == 0 }
    fn save(&self) {
        let Some(p) = &self.path else { return };
        let mut keys: Vec<&String> = self.map.keys().collect(); keys.sort();
        let mut t = String::new();
        for k in keys { for (s, n) in &self.map[k] { t.push_str(&format!("{k}\t{s}\t{n}\n")); } }
        if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
        let tmp = p.with_extension("tsv.tmp");
        if std::fs::write(&tmp, t).is_ok() { let _ = std::fs::rename(&tmp, p); }
    }
    /// SKK dictionary import (okuri-nasi lines only: `よみ /候補1/候補2;注釈/`). Returns pairs added.
    pub fn import_skk(&mut self, text: &str) -> usize {
        let mut n = 0;
        for l in text.lines() {
            if l.starts_with(';') { continue; }
            let Some((r, rest)) = l.split_once(' ') else { continue };
            if !r.chars().all(|c| ('\u{3041}'..='\u{309F}').contains(&c) || c == 'ー') || r.is_empty() { continue; }
            for c in rest.trim().trim_matches('/').split('/') {
                let s = c.split(';').next().unwrap_or("").trim();
                if s.is_empty() || s.starts_with('(') || !covered(s) { continue; }
                if self.count(r, s).is_none() { self.add(r, s, 1); n += 1; }
            }
        }
        self.save();
        n
    }
}

// ---------------------------------------------------------------- engine (wire)
pub struct ImeJa {
    conv: Option<Converter>,
    load_err: Option<String>,
    user_path: Option<PathBuf>,
    tried: bool,
    dict_path: Option<PathBuf>,
    /// qid → (reading in hiragana, pages of candidates)
    last: Option<(u8, Vec<Cand>, String)>,
    last_key: (String, usize, bool),
    last_status: (u8, usize),
    pub queries: u32, pub commits: u32, pub cancels: u32, pub learned: u32,
}

/// Dictionary search order: `LBA_JA_DICT`, `<app data>/ja_dict.bin`, the bundled resource, the repo build output.
pub fn default_dict_paths(app_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(p) = std::env::var_os("LBA_JA_DICT") { v.push(PathBuf::from(p)); }
    if let Some(d) = app_dir { v.push(d.join("ja_dict.bin")); }
    // M7: bundled app resource (Tauri `bundle.resources`): macOS <App>.app/Contents/Resources,
    // Windows/Linux next to the executable (or ../lib/<app> on Linux .deb).
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            v.push(dir.join("../Resources/ja_dict.bin"));
            v.push(dir.join("ja_dict.bin"));
        }
    }
    v.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets").join("ja_dict.bin"));
    v
}

impl ImeJa {
    pub fn new(app_dir: Option<&Path>) -> Self {
        let user_path = app_dir.map(|d| d.join("ja_user_dict.tsv"));
        let dict_path = default_dict_paths(app_dir).into_iter().find(|p| p.exists());
        ImeJa { conv: None, load_err: None, user_path, tried: false, dict_path, last: None, last_key: Default::default(), last_status: (0, 0), queries: 0, commits: 0, cancels: 0, learned: 0 }
    }
    pub fn with_dict(dict: JaDict, user_path: Option<PathBuf>) -> Self {
        let user = UserDict::load(user_path.clone());
        ImeJa { conv: Some(Converter { dict, user }), load_err: None, user_path, tried: true, dict_path: None, last: None, last_key: Default::default(), last_status: (0, 0), queries: 0, commits: 0, cancels: 0, learned: 0 }
    }
    /// No dictionary (tests, load failure path): kana_only.
    pub fn missing() -> Self {
        ImeJa { conv: None, load_err: Some("ja_dict.bin not found".into()), user_path: None, tried: true, dict_path: None, last: None, last_key: Default::default(), last_status: (0, 0), queries: 0, commits: 0, cancels: 0, learned: 0 }
    }
    fn ensure(&mut self) {
        if self.tried { return; }
        self.tried = true;
        match &self.dict_path {
            None => self.load_err = Some("ja_dict.bin not found".into()),
            Some(p) => match JaDict::load(p) {
                Ok(d) => self.conv = Some(Converter { dict: d, user: UserDict::load(self.user_path.clone()) }),
                Err(e) => self.load_err = Some(e),
            },
        }
    }
    /// CAPS_ACK `ime_ja`: 0 full, 1 kana_only.
    pub fn status(&mut self) -> u8 { self.ensure(); if self.conv.is_some() { 0 } else { 1 } }
    pub fn load_error(&self) -> Option<&str> { self.load_err.as_deref() }
    pub fn converter(&mut self) -> Option<&mut Converter> { self.ensure(); self.conv.as_mut() }
    pub fn clear_learning(&mut self) {
        if let Some(c) = self.conv.as_mut() { c.user.clear(); } else if let Some(p) = &self.user_path { let _ = std::fs::remove_file(p); }
    }
    pub fn import_skk(&mut self, text: &str) -> usize {
        self.ensure();
        match self.conv.as_mut() { Some(c) => c.user.import_skk(text), None => { let mut u = UserDict::load(self.user_path.clone()); u.import_skk(text) } }
    }

    /// KANJI_QUERY payload → KANJI_CANDIDATES packets.
    pub fn on_query(&mut self, p: &[u8]) -> Vec<(u8, Vec<u8>)> {
        if p.len() < 4 { return vec![]; }
        let (qid, fl, seg, page) = (p[0], p[1], p[2] as usize, p[3]);
        let raw = String::from_utf8_lossy(&p[4..]).into_owned();
        let prefer_kata = fl & 1 != 0;
        let reading: String = to_hira(&raw).chars().take(MAX_READING).collect();
        self.queries += 1;
        let resegment = fl & 2 != 0;
        let key = (reading.clone(), seg, prefer_kata);
        let cached = self.last.is_some() && self.last_key == key && !resegment && page > 0;
        let (status, auto) = if cached { if let Some(l) = self.last.as_mut() { l.0 = qid; } self.last_status } else {
            self.ensure();
            let (cands, st, auto) = match self.conv.as_ref() {
                Some(c) => { let (v, a) = c.candidates(&reading, seg, prefer_kata); let st = if v.len() <= 2 { status::NO_RESULT } else { status::OK }; (v, st, a) }
                None => (kana_only(&reading, prefer_kata), status::KANA_ONLY, reading.chars().count()),
            };
            self.last = Some((qid, cands, reading.clone()));
            self.last_key = key; self.last_status = (st, auto);
            (st, auto)
        };
        let cands = &self.last.as_ref().unwrap().1;
        let pages = cands.len().div_ceil(PER_PAGE).max(1).min(255) as u8;
        let page = page.min(pages - 1);
        let list: Vec<&Cand> = cands.iter().skip(page as usize * PER_PAGE).take(PER_PAGE).collect();
        encode_candidates(qid, page, pages, status, auto.min(255) as u8, &list)
    }
    pub fn on_commit(&mut self, p: &[u8]) {
        if p.len() < 3 { return; }
        let (qid, page, idx) = (p[0], p[1] as usize, p[2] as usize);
        self.commits += 1;
        let Some((q, cands, reading)) = &self.last else { return };
        if *q != qid { return; }
        let Some(c) = cands.get(page * PER_PAGE + idx) else { return };
        if c.flags & (flag::HIRAGANA | flag::KATAKANA) != 0 { return; }
        let r: String = reading.chars().take(c.consumed as usize).collect();
        let s = c.surface.clone();
        if let Some(cv) = self.conv.as_mut() { cv.user.learn(&r, &s); self.learned += 1; }
    }
    pub fn on_cancel(&mut self, _p: &[u8]) { self.cancels += 1; }
}

/// KANJI_CANDIDATES: header 8 B + count × [consumed, flags, len, surface]. Split into parts
/// of ≤ 480 B payload (§5.10.1: parts ≤ 4).
pub fn encode_candidates(qid: u8, page: u8, pages: u8, status: u8, seg_auto: u8, list: &[&Cand]) -> Vec<(u8, Vec<u8>)> {
    let items: Vec<Vec<u8>> = list.iter().map(|c| { let s = trunc(&c.surface, 63); let mut b = vec![c.consumed, c.flags, s.len() as u8]; b.extend_from_slice(s.as_bytes()); b }).collect();
    let mut parts: Vec<Vec<&Vec<u8>>> = vec![vec![]];
    let mut sz = 8;
    for it in &items {
        if sz + it.len() > 480 && !parts.last().unwrap().is_empty() { parts.push(vec![]); sz = 8; }
        sz += it.len(); parts.last_mut().unwrap().push(it);
    }
    let np = parts.len().min(4) as u8;
    parts.into_iter().take(4).enumerate().map(|(i, ps)| {
        let mut b = vec![qid, page, pages, i as u8, np, ps.len() as u8, status, seg_auto];
        for it in ps { b.extend_from_slice(it); }
        (T_KANJI_CANDIDATES, b)
    }).collect()
}

/// Decoder (tests, romsim checks): (qid, page, pages, part, parts, status, seg_auto, cands).
pub fn decode_candidates(b: &[u8]) -> Option<(u8, u8, u8, u8, u8, u8, u8, Vec<Cand>)> {
    if b.len() < 8 { return None; }
    let mut o = 8; let mut v = vec![];
    for _ in 0..b[5] {
        let (c, f, l) = (*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)? as usize);
        let s = std::str::from_utf8(b.get(o + 3..o + 3 + l)?).ok()?.to_string();
        v.push(Cand { consumed: c, flags: f, surface: s }); o += 3 + l;
    }
    Some((b[0], b[1], b[2], b[3], b[4], b[6], b[7], v))
}

pub fn entry_debug(e: &Entry) -> String { format!("{}({},{},{})", e.surface, e.lid, e.rid, e.cost) }
