//! Builder: Mozc `src/data/dictionary_oss` (dictionary0*.txt, connection_single_column.txt,
//! id.def) → `ja_dict.bin` (layout in `dict.rs`). The input files are untrusted data: every
//! line is parsed defensively and bad lines are skipped and counted.
//!
//! Size controls (spec §5.10.3, target ≤ 25 MB installed):
//! - entries whose surface has a character outside the ROM body font are dropped (they could
//!   never be sent: spec §5.10.1 "후보 커버리지");
//! - per reading, at most `max_per_reading` entries (lowest cost first);
//! - the connection matrix is quantised to u8 with step `qstep` (saturating).
use super::dict::{put_varint, to_kata, HDR, MAGIC};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

pub struct BuildOpts { pub qstep: u16, pub max_per_reading: usize, pub max_cost: i32, pub max_reading_chars: usize, pub drop_kata_only_min: usize, pub covered: fn(u32) -> bool }
impl Default for BuildOpts {
    fn default() -> Self { BuildOpts { qstep: 64, max_per_reading: 64, max_cost: 30000, max_reading_chars: 16, drop_kata_only_min: 5, covered: crate::wrap::metrics::covered } }
}

#[derive(Debug, Default)]
pub struct BuildReport { pub lines: usize, pub bad_lines: usize, pub uncovered: usize, pub capped: usize, pub kata_only_dropped: usize, pub entries: usize, pub readings: usize, pub chars: usize, pub bytes: usize, pub fst_bytes: usize, pub blob_bytes: usize, pub matrix_bytes: usize }

fn is_hira_reading(s: &str) -> bool {
    !s.is_empty() && s.chars().count() <= 64 && s.chars().all(|c| ('\u{3041}'..='\u{309F}').contains(&c) || c == 'ー' || c == '・')
}

pub fn build(dir: &Path, opts: &BuildOpts) -> Result<(Vec<u8>, BuildReport), String> {
    let mut rep = BuildReport::default();
    // ---- id.def → function POS bitset, noun id
    let id_def = std::fs::read_to_string(dir.join("id.def")).map_err(|e| format!("id.def: {e}"))?;
    let mut func: Vec<u16> = vec![];
    let mut noun_id = 0u16;
    for l in id_def.lines() {
        let mut it = l.splitn(2, ' ');
        let (Some(id), Some(pos)) = (it.next(), it.next()) else { continue };
        let Ok(id) = id.parse::<u16>() else { continue };
        let f: Vec<&str> = pos.split(',').collect();
        if f.first() == Some(&"助詞") || f.first() == Some(&"助動詞") || f.get(1) == Some(&"接尾") || f.get(1) == Some(&"非自立") { func.push(id); }
        if pos == "名詞,一般,*,*,*,*,*" { noun_id = id; }
    }
    // ---- connection matrix
    let conn = std::fs::read_to_string(dir.join("connection_single_column.txt")).map_err(|e| format!("connection: {e}"))?;
    let mut lines = conn.lines();
    let n: usize = lines.next().and_then(|s| s.trim().parse().ok()).ok_or("connection: bad header")?;
    if n == 0 || n > 8192 { return Err(format!("connection: bad size {n}")); }
    let mut matrix = vec![255u8; n * n];
    let q = opts.qstep.max(1) as i32;
    for (i, l) in lines.take(n * n).enumerate() {
        let v: i32 = l.trim().parse().unwrap_or(30000);
        matrix[i] = ((v.max(0) + q / 2) / q).min(255) as u8;
    }
    // ---- dictionary entries
    let mut groups: BTreeMap<String, Vec<(u16, u16, i32, String)>> = BTreeMap::new();
    let mut freq: HashMap<char, u64> = HashMap::new();
    let mut files: Vec<_> = std::fs::read_dir(dir).map_err(|e| e.to_string())?.filter_map(|e| e.ok()).map(|e| e.path())
        .filter(|p| p.file_name().and_then(|f| f.to_str()).map(|f| f.starts_with("dictionary") && f.ends_with(".txt")).unwrap_or(false)).collect();
    files.sort();
    if files.is_empty() { return Err("no dictionary0*.txt".into()); }
    for f in files {
        let text = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        for l in text.lines() {
            rep.lines += 1;
            let c: Vec<&str> = l.split('\t').collect();
            if c.len() < 5 { rep.bad_lines += 1; continue; }
            let (Ok(lid), Ok(rid), Ok(cost)) = (c[1].parse::<u16>(), c[2].parse::<u16>(), c[3].parse::<i32>()) else { rep.bad_lines += 1; continue };
            let (reading, surface) = (c[0], c[4]);
            if !is_hira_reading(reading) || reading.chars().count() > opts.max_reading_chars || surface.is_empty() || surface.len() > 63 || lid as usize >= n || rid as usize >= n || cost > opts.max_cost { rep.bad_lines += 1; continue; }
            if !surface.chars().all(|ch| (opts.covered)(ch as u32)) { rep.uncovered += 1; continue; }
            groups.entry(reading.to_string()).or_default().push((lid, rid, cost.max(0), surface.to_string()));
        }
    }
    // long katakana-only readings (web-collected loanwords): the ④ katakana cell already
    // gives them, so they are dropped to stay under the size budget
    if opts.drop_kata_only_min > 0 {
        let before = groups.len();
        groups.retain(|r, v| r.chars().count() < opts.drop_kata_only_min || { let k = to_kata(r).replace('・', ""); !v.iter().all(|e| e.3.replace('・', "") == k) });
        rep.kata_only_dropped = before - groups.len();
    }
    for (r, v) in groups.iter_mut() {
        v.sort_by(|a, b| a.2.cmp(&b.2).then(a.3.cmp(&b.3)));
        // same surface + same ids: keep the cheapest
        let mut seen = std::collections::HashSet::new();
        v.retain(|e| seen.insert((e.0, e.1, e.3.clone())));
        if v.len() > opts.max_per_reading { rep.capped += v.len() - opts.max_per_reading; v.truncate(opts.max_per_reading); }
        let kata = to_kata(r);
        for e in v.iter() { if e.3 != *r && e.3 != kata { for ch in e.3.chars() { *freq.entry(ch).or_default() += 1; } } }
    }
    let mut chars: Vec<(char, u64)> = freq.into_iter().collect();
    chars.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let cidx: HashMap<char, u32> = chars.iter().enumerate().map(|(i, c)| (c.0, i as u32)).collect();
    // ---- blob + fst
    let mut blob = vec![];
    let mut fb = fst::MapBuilder::memory();
    for (r, v) in &groups {
        fb.insert(r.as_bytes(), blob.len() as u64).map_err(|e| e.to_string())?;
        put_varint(&mut blob, v.len() as u32);
        let kata = to_kata(r);
        for (lid, rid, cost, s) in v {
            let fl = (if lid == rid { 1 } else { 0 }) | (if s == r { 2 } else if *s == kata { 4 } else { 0 });
            blob.push(fl);
            put_varint(&mut blob, *lid as u32);
            if lid != rid { put_varint(&mut blob, *rid as u32); }
            put_varint(&mut blob, *cost as u32);
            if fl & 6 == 0 { put_varint(&mut blob, s.chars().count() as u32); for ch in s.chars() { put_varint(&mut blob, cidx[&ch]); } }
            rep.entries += 1;
        }
    }
    rep.readings = groups.len();
    if std::env::var_os("LBA_DICT_PROBE").is_some() {
        let mut a = fst::MapBuilder::memory(); let mut b = fst::SetBuilder::memory();
        for (i, r) in groups.keys().enumerate() { a.insert(r.as_bytes(), i as u64).unwrap(); b.insert(r.as_bytes()).unwrap(); }
        eprintln!("probe: ordinal map {} B, set {} B", a.into_inner().unwrap().len(), b.into_inner().unwrap().len());
    }
    let fst_bytes = fb.into_inner().map_err(|e| e.to_string())?;
    // ---- assemble
    let mut out = Vec::with_capacity(HDR + chars.len() * 4 + fst_bytes.len() + blob.len() + matrix.len());
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(n as u16).to_le_bytes());
    out.extend_from_slice(&noun_id.to_le_bytes());
    out.extend_from_slice(&opts.qstep.to_le_bytes());
    out.extend_from_slice(&(chars.len() as u32).to_le_bytes());
    out.extend_from_slice(&(fst_bytes.len() as u32).to_le_bytes());
    out.extend_from_slice(&(blob.len() as u32).to_le_bytes());
    out.extend_from_slice(&(rep.entries as u32).to_le_bytes());
    for (c, _) in &chars { out.extend_from_slice(&(*c as u32).to_le_bytes()); }
    let mut bits = vec![0u8; n.div_ceil(8)];
    for id in func { if (id as usize) < n { bits[id as usize / 8] |= 1 << (id % 8); } }
    out.extend_from_slice(&bits);
    out.extend_from_slice(&fst_bytes);
    out.extend_from_slice(&blob);
    out.extend_from_slice(&matrix);
    rep.chars = chars.len(); rep.fst_bytes = fst_bytes.len(); rep.blob_bytes = blob.len(); rep.matrix_bytes = matrix.len(); rep.bytes = out.len();
    Ok((out, rep))
}
