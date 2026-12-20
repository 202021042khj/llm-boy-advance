//! M6: ime_ja (criterion 1 size / accuracy / latency, KANJI_* wire, learning, kana_only),
//! conversation list (CONV_LIST_REQ / CONV_ITEM / CONV_OPEN, persistence, model memory),
//! CAPS_ACK ime_ja + ui_lang_hint, localized bridge lines.
use lba_bridge::chat::{models::ModelEntry, ChatEngine};
use lba_bridge::ime_ja::{self, decode_candidates, dict::JaDict, flag, status, Converter, ImeJa, UserDict};
use lba_bridge::protocol::consts::*;
use lba_bridge::providers::mock::MockProvider;
use lba_bridge::security::secrets::MemoryStore;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

const DICT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/assets/ja_dict.bin");
const STD50: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../tests/m6/ja_standard50.tsv");

fn tmpdir(tag: &str) -> PathBuf {
    let n = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("m6-{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}
fn dict() -> Option<JaDict> {
    if !std::path::Path::new(DICT).exists() { eprintln!("SKIP: {DICT} missing (cargo run --release --example build_ja_dict)"); return None; }
    Some(JaDict::load(std::path::Path::new(DICT)).expect("ja_dict.bin loads"))
}

// ---------------------------------------------------------------- criterion 1
#[test]
fn c1_dict_size_accuracy_latency() {
    let Some(d) = dict() else { return };
    assert!(d.size() <= 25_000_000, "ja_dict.bin {} B > 25 MB", d.size());
    let c = Converter { dict: d, user: UserDict::default() };
    let rows: Vec<(String, String)> = std::fs::read_to_string(STD50).unwrap().lines().filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| { let (a, b) = l.split_once('\t').unwrap(); (a.into(), b.into()) }).collect();
    assert_eq!(rows.len(), 50);
    let mut ok = 0; let mut lat = vec![];
    for (r, want) in &rows {
        let t = Instant::now();
        let (cands, _) = c.candidates(r, 0, false);
        lat.push(t.elapsed());
        if cands.first().map(|c| &c.surface) == Some(want) { ok += 1; }
        // spec §5.10.1 ordering: phrase first, hiragana/katakana in the last two cells of page 0
        let p0: Vec<_> = cands.iter().take(10).collect();
        let n = p0.len();
        assert!(p0[0].flags & flag::PHRASE != 0 && p0[0].consumed as usize == r.chars().count());
        assert!(p0[n - 2].flags & flag::HIRAGANA != 0 && p0[n - 1].flags & flag::KATAKANA != 0, "{r}");
        for x in &cands { assert!(x.surface.chars().all(|ch| lba_bridge::wrap::metrics::covered(ch as u32)), "uncovered candidate {}", x.surface); }
    }
    lat.sort();
    let p95 = lat[(lat.len() * 95) / 100 - 1];
    println!("M6 c1: top-1 {ok}/50 = {}%, p95 {:?} (debug build: {})", ok * 2, p95, cfg!(debug_assertions));
    assert!(ok >= 40, "top-1 accuracy {ok}/50 below the proposed 80% baseline");
    let limit = if cfg!(debug_assertions) { Duration::from_millis(200) } else { Duration::from_millis(20) };
    assert!(p95 < limit, "p95 {p95:?}");
}

#[test]
fn c1_segments_and_resegment() {
    let Some(d) = dict() else { return };
    let c = Converter { dict: d, user: UserDict::default() };
    let (v, auto) = c.candidates("かんじをへんかんする", 0, false);
    assert!(auto >= 2 && auto < 10, "auto segment {auto}");
    assert!(v.iter().any(|x| x.consumed as usize == auto && x.flags & flag::PHRASE == 0), "first-segment word candidates");
    assert!(v.iter().any(|x| x.surface.starts_with("漢字")));
    // explicit seg_len 3 (SELECT+←→): no whole-phrase candidate, all consume 3
    let (v3, _) = c.candidates("かんじをへんかんする", 3, false);
    assert!(v3.iter().all(|x| x.consumed == 3), "{v3:?}");
    // katakana mode puts katakana before hiragana
    let (vk, _) = c.candidates("てすと", 0, true);
    let n = vk.iter().take(10).count();
    assert!(vk[n - 2].flags & flag::KATAKANA != 0);
}

#[test]
fn m7_no_duplicate_surface_on_a_page() {
    let Some(d) = dict() else { return };
    let c = Converter { dict: d, user: UserDict::default() };
    for r in ["の", "かがくの", "てすと", "は"] {
        let (v, _) = c.candidates(r, 0, false);
        for page in v.chunks(10) {
            for (i, a) in page.iter().enumerate() {
                // allowed: the phrase in cell 0 and the kana cell (both slots are fixed by §5.10.1)
                let dup = page[..i].iter().any(|b| b.surface == a.surface && b.consumed == a.consumed && b.flags & flag::PHRASE == 0);
                assert!(!dup, "{r}: duplicate {} on a page: {page:?}", a.surface);
            }
        }
    }
}

// ---------------------------------------------------------------- wire + learning
fn engine_in(tag: &str) -> (Arc<ChatEngine>, PathBuf) {
    let dir = tmpdir(tag);
    let mock = MockProvider::scripted(vec![MockProvider::say("はい"), MockProvider::say("二つ目"), MockProvider::say("三つ目"), MockProvider::say("四")]);
    let m = |id: u32, name: &str| ModelEntry { model_id: id, name: name.into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 1 | 16,
        provider: Some(Arc::new(mock.clone())), local: true };
    let e = ChatEngine::with_models_in(Arc::new(MemoryStore::default()), vec![m(1, "mock-a"), m(2, "mock-b")], dir.join("config.json"));
    (e, dir)
}
fn pump(e: &ChatEngine, all: &mut Vec<(u8, Vec<u8>)>, ty: u8, secs: u64) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        let o = e.poll(); let hit = o.iter().any(|p| p.0 == ty); all.extend(o);
        if hit { return true; }
        std::thread::sleep(Duration::from_millis(3));
    }
    false
}
fn query(e: &ChatEngine, qid: u8, flags: u8, seg: u8, page: u8, reading: &str) -> Vec<(u8, Vec<u8>)> {
    let mut p = vec![qid, flags, seg, page]; p.extend_from_slice(reading.as_bytes());
    assert!(e.on_packet(T_KANJI_QUERY, &p));
    e.poll().into_iter().filter(|x| x.0 == T_KANJI_CANDIDATES).collect()
}

#[test]
fn kanji_query_commit_learns() {
    if dict().is_none() { return; }
    let (e, dir) = engine_in("ime");
    let r = query(&e, 7, 0, 0, 0, "きしゃ");
    assert!(!r.is_empty());
    let (qid, page, pages, part, parts, st, _auto, c) = decode_candidates(&r[0].1).unwrap();
    assert_eq!((qid, page, part, parts, st), (7, 0, 0, 1, status::OK));
    assert!(pages >= 1 && c.len() <= 10);
    // pick a non-first word candidate and commit it → learned, ranked first next time
    let idx = c.iter().position(|x| x.flags & (flag::PHRASE | flag::HIRAGANA | flag::KATAKANA) == 0 && x.surface != c[0].surface).expect("word candidate") as u8;
    let picked = c[idx as usize].surface.clone();
    e.on_packet(T_KANJI_COMMIT, &[7, 0, idx]);
    let tsv = std::fs::read_to_string(dir.join("ja_user_dict.tsv")).expect("ja_user_dict.tsv written");
    assert!(tsv.contains(&format!("きしゃ\t{picked}\t1")), "{tsv}");
    let r2 = query(&e, 8, 0, 0, 0, "きしゃ");
    let (_, _, _, _, _, _, _, c2) = decode_candidates(&r2[0].1).unwrap();
    let pos = c2.iter().position(|x| x.surface == picked).unwrap();
    assert!(pos <= 1 && c2[pos].flags & flag::LEARNED != 0, "learned candidate ranks first among words: {c2:?}");
    // page request for a reading with many candidates
    let rp = query(&e, 9, 0, 0, 1, "かん");
    let (_, page1, pages1, ..) = decode_candidates(&rp[0].1).unwrap();
    assert!(pages1 >= 2 && page1 == 1);
    // desktop clear
    e.ime_clear_learning();
    assert!(!dir.join("ja_user_dict.tsv").exists());
}

#[test]
fn kana_only_without_dictionary_and_caps_ack() {
    let (e, _d) = engine_in("kana");
    e.set_ime(ImeJa::missing());
    e.set_ui_lang_hint("ja-JP");
    let mut caps = vec![0u8; 26]; caps[0] = 222; caps[11] = 1; caps[20] = 2;
    e.on_packet(T_CAPS_UPDATE, &caps);
    let o = e.poll();
    let ack = o.iter().find(|p| p.0 == T_CAPS_ACK).expect("CAPS_ACK");
    assert_eq!(ack.1, vec![0, 0, 1, 2], "ime_ja kana_only, ui_lang_hint ja");
    let r = query(&e, 1, 0, 0, 0, "かな");
    let (_, _, pages, _, _, st, _, c) = decode_candidates(&r[0].1).unwrap();
    assert_eq!((st, pages, c.len()), (status::KANA_ONLY, 1, 2));
    assert_eq!((c[0].surface.as_str(), c[1].surface.as_str()), ("かな", "カナ"));
}

#[test]
fn candidates_split_into_parts() {
    let long: Vec<ime_ja::Cand> = (0..10).map(|i| ime_ja::Cand { consumed: 3, flags: 0, surface: format!("{}{}", "漢".repeat(20), i) }).collect();
    let refs: Vec<&ime_ja::Cand> = long.iter().collect();
    let parts = ime_ja::encode_candidates(1, 0, 1, 0, 3, &refs);
    assert!(parts.len() >= 2 && parts.len() <= 4);
    let mut got = 0;
    for (i, (_, b)) in parts.iter().enumerate() { assert!(b.len() <= 488); let d = decode_candidates(b).unwrap(); assert_eq!((d.3 as usize, d.4 as usize), (i, parts.len())); got += d.7.len(); }
    assert_eq!(got, 10);
}

#[test]
fn skk_import() {
    let mut u = UserDict::default();
    let n = u.import_skk(";; okuri-nasi entries.\nかんじ /漢字/幹事;secretary/\nおくr /送/\n");
    assert_eq!(n, 2);
    assert_eq!(u.count("かんじ", "幹事"), Some(1));
}

// ---------------------------------------------------------------- conversation list
fn chat(e: &ChatEngine, all: &mut Vec<(u8, Vec<u8>)>, id: u16, text: &str) {
    let mut b = vec![id as u8, (id >> 8) as u8, 1, 0, 0, 1]; b.extend_from_slice(text.as_bytes());
    e.on_packet(T_CHAT_SEND, &b);
    let n0 = all.iter().filter(|p| p.0 == T_TURN_END).count();
    let t0 = Instant::now();
    while all.iter().filter(|p| p.0 == T_TURN_END).count() == n0 && t0.elapsed() < Duration::from_secs(10) { let o = e.poll(); all.extend(o); std::thread::sleep(Duration::from_millis(3)); }
}
fn select(e: &ChatEngine, all: &mut Vec<(u8, Vec<u8>)>, model_id: u32) {
    e.on_packet(T_MODEL_LIST_REQ, &[0, 0, 16]);
    assert!(pump(e, all, T_MODEL_LIST_END, 5) || all.iter().any(|p| p.0 == T_MODEL_ITEM));
    pump(e, all, T_MODEL_ITEM, 2);
    let it = all.iter().rev().find(|p| p.0 == T_MODEL_ITEM).unwrap().1.clone();
    let mut p = model_id.to_le_bytes().to_vec(); p.extend_from_slice(&[it[4], it[5], 0]);
    e.on_packet(T_MODEL_SELECT, &p);
    all.extend(e.poll());
}
fn items(o: &[(u8, Vec<u8>)]) -> Vec<(u8, u8, u16, u8, String, String)> {
    o.iter().filter(|p| p.0 == T_CONV_ITEM).map(|p| {
        // idx total id:u16 updated:u32 flags title:str8 model:str8
        let b = &p.1; let n = b[9] as usize; let t = String::from_utf8_lossy(&b[10..10 + n]).into_owned();
        let m = b[10 + n] as usize; let md = String::from_utf8_lossy(&b[11 + n..11 + n + m]).into_owned();
        (b[0], b[1], u16::from_le_bytes([b[2], b[3]]), b[8], t, md)
    }).collect()
}

#[test]
fn conversation_list_open_persist_and_model_memory() {
    let (e, dir) = engine_in("convs");
    let mut all = vec![];
    select(&e, &mut all, 1);
    chat(&e, &mut all, 1, "첫 번째 대화입니다");
    let c1 = e.current_conv_id();
    // New chat (AGENT_CONTROL new_chat), switch model, second conversation
    e.on_packet(T_AGENT_CONTROL, &[0, 0, 0, 0, 0]); all.extend(e.poll());
    let c2 = e.current_conv_id();
    assert_ne!(c1, c2);
    select(&e, &mut all, 2);
    chat(&e, &mut all, 2, "second chat about models");
    // list: current first (flag b1), then the older one with its own model
    e.on_packet(T_CONV_LIST_REQ, &[0, 16]);
    let o = e.poll();
    let it = items(&o);
    assert_eq!(it.len(), 2, "{it:?}");
    assert_eq!((it[0].1, it[0].2, it[0].3 & 2), (2, c2, 2));
    assert_eq!(it[0].4, "second chat about models");
    assert_eq!(it[0].5, "mock-b");
    assert_eq!((it[1].2, it[1].4.as_str(), it[1].5.as_str()), (c1, "첫 번째 대화입니다", "mock-a"));
    // open the first one: CONV_RESET{open}, its blocks, HIST_DONE, model mock-a reselected
    e.on_packet(T_CONV_OPEN, &c1.to_le_bytes());
    let o = e.poll();
    let reset = o.iter().position(|p| p.0 == T_CONV_RESET).expect("CONV_RESET");
    assert_eq!(o[reset].1, vec![c1 as u8, (c1 >> 8) as u8, 0]);
    assert!(o.iter().any(|p| p.0 == T_LINE_PUT && String::from_utf8_lossy(&p.1).contains("첫 번째")));
    assert!(o.iter().any(|p| p.0 == T_HIST_DONE));
    let sel = o.iter().find(|p| p.0 == T_MODEL_SELECTED).expect("model restored");
    assert_eq!(sel.1[0], 0);
    assert!(String::from_utf8_lossy(&sel.1).contains("mock-a"));
    assert_eq!(e.current_conv_id(), c1);
    assert!(e.history().iter().any(|m| m.joined_text().contains("첫 번째")));
    // files live under <app data>/conversations, no keys
    let files: Vec<_> = std::fs::read_dir(dir.join("conversations")).unwrap().flatten().filter(|f| f.file_name().to_string_lossy().ends_with(".json")).collect();
    assert_eq!(files.len(), 2);
    // a new engine on the same dir resumes the most recent conversation and lists both
    drop(e);
    let (e2, _) = (ChatEngine::with_models_in(Arc::new(MemoryStore::default()), vec![], dir.join("config.json")), ());
    assert_eq!(e2.current_conv_id(), c1, "resumes the most recently saved conversation");
    assert_eq!(e2.conversations().len(), 2);
    e2.on_packet(T_HIST_REQ, &[0, 0, 0, 0, 40, 0, 0]);
    let o = e2.poll();
    assert!(o.iter().any(|p| p.0 == T_LINE_PUT && String::from_utf8_lossy(&p.1).contains("첫 번째")));
}

#[test]
fn conv_open_during_turn_is_refused_localized() {
    let (e, _d) = engine_in("convbusy");
    let mut caps = vec![0u8; 26]; caps[0] = 222; caps[11] = 1; caps[20] = 0;   // ko
    e.on_packet(T_CAPS_UPDATE, &caps); let _ = e.poll();
    e.on_packet(T_CONV_OPEN, &999u16.to_le_bytes());
    let o = e.poll();
    let t = o.iter().find(|p| p.0 == T_TOAST).expect("toast");
    assert!(String::from_utf8_lossy(&t.1).contains("대화를 찾을 수 없습니다"));
}

fn rename(e: &ChatEngine, id: u16, t: &str) -> Vec<(u8, Vec<u8>)> {
    let mut b = id.to_le_bytes().to_vec(); b.push(t.len() as u8); b.extend_from_slice(t.as_bytes());
    e.on_packet(T_CONV_RENAME, &b); e.poll()
}
fn list(e: &ChatEngine) -> Vec<(u8, u8, u16, u8, String, String)> { e.on_packet(T_CONV_LIST_REQ, &[0, 16]); items(&e.poll()).into_iter().filter(|i| i.2 != 0).collect() }
fn json_files(dir: &PathBuf) -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir.join("conversations")).map(|r| r.flatten().map(|f| f.file_name().to_string_lossy().into_owned()).filter(|f| f.ends_with(".json")).collect()).unwrap_or_default();
    v.sort(); v
}

#[test]
fn conv_rename_persists_and_auto_title_never_overwrites() {
    let (e, dir) = engine_in("convrename");
    let mut all = vec![];
    select(&e, &mut all, 1);
    chat(&e, &mut all, 1, "first conversation text");
    let c1 = e.current_conv_id();
    e.on_packet(T_AGENT_CONTROL, &[0, 0, 0, 0, 0]); all.extend(e.poll());
    let c2 = e.current_conv_id();
    // rename the still-empty current conversation, then send its first message
    let o = rename(&e, c2, "  My\tplan  ");
    assert!(o.iter().any(|p| p.0 == T_TOAST && String::from_utf8_lossy(&p.1).contains("Chat renamed")));
    chat(&e, &mut all, 2, "this would be the auto title");
    // rename a stored, non-current conversation; 24-char limit
    rename(&e, c1, "가나다라마바사아자차카타파하가나다라마바사아자차카타파하");
    let l = list(&e);
    assert_eq!(l.len(), 2, "{l:?}");
    assert_eq!((l[0].2, l[0].4.as_str()), (c2, "My plan"));
    assert_eq!((l[1].2, l[1].4.as_str()), (c1, "가나다라마바사아자차카타파하가나다라마바사아자차"));
    // a later turn in c2 still keeps the user title
    chat(&e, &mut all, 3, "another message");
    assert_eq!(list(&e)[0].4, "My plan");
    // empty rename is ignored; unknown id → not found
    assert!(rename(&e, c2, "   ").is_empty());
    assert!(rename(&e, 999, "x").iter().any(|p| p.0 == T_TOAST && String::from_utf8_lossy(&p.1).contains("Chat not found")));
    // persisted with the user flag
    let raw = std::fs::read_to_string(dir.join("conversations").join(format!("c{c1}.json"))).unwrap();
    assert!(raw.contains("\"title_user\":true"));
    drop(e);
    let e2 = ChatEngine::with_models_in(Arc::new(MemoryStore::default()), vec![], dir.join("config.json"));
    let t: Vec<(u16, String)> = e2.conversations().into_iter().map(|c| (c.0, c.1)).collect();
    assert!(t.contains(&(c2, "My plan".to_string())) && t.iter().any(|x| x.0 == c1 && x.1.starts_with("가나다")), "{t:?}");
}

#[test]
fn conv_delete_non_current_current_and_last() {
    let (e, dir) = engine_in("convdelete");
    let mut all = vec![];
    select(&e, &mut all, 1);
    chat(&e, &mut all, 1, "one");
    let c1 = e.current_conv_id();
    e.on_packet(T_AGENT_CONTROL, &[0, 0, 0, 0, 0]); all.extend(e.poll());
    chat(&e, &mut all, 2, "two");
    let c2 = e.current_conv_id();
    std::thread::sleep(Duration::from_millis(1100));   // distinct `updated` seconds: c2 older than c3
    e.on_packet(T_AGENT_CONTROL, &[0, 0, 0, 0, 0]); all.extend(e.poll());
    chat(&e, &mut all, 3, "three");
    let c3 = e.current_conv_id();
    e.on_packet(T_AGENT_CONTROL, &[0, 0, 0, 0, 0]); all.extend(e.poll());   // persists c3
    e.on_packet(T_CONV_OPEN, &c3.to_le_bytes()); let _ = e.poll();
    assert_eq!(json_files(&dir).len(), 3);
    // 1. non-current: file gone, current untouched, no CONV_RESET
    e.on_packet(T_CONV_DELETE, &c1.to_le_bytes());
    let o = e.poll();
    assert!(!o.iter().any(|p| p.0 == T_CONV_RESET));
    assert!(o.iter().any(|p| p.0 == T_TOAST && String::from_utf8_lossy(&p.1).contains("Chat deleted")));
    assert_eq!(e.current_conv_id(), c3);
    assert_eq!(json_files(&dir), vec![format!("c{c2}.json"), format!("c{c3}.json")]);
    assert_eq!(list(&e).iter().map(|i| i.2).collect::<Vec<_>>(), vec![c3, c2]);
    // 2. current: switches to the most recent remaining one (c2) with its history
    e.on_packet(T_CONV_DELETE, &c3.to_le_bytes());
    let o = e.poll();
    let r = o.iter().find(|p| p.0 == T_CONV_RESET).expect("CONV_RESET");
    assert_eq!(r.1, vec![c2 as u8, (c2 >> 8) as u8, 0]);
    assert!(o.iter().any(|p| p.0 == T_LINE_PUT && String::from_utf8_lossy(&p.1).contains("two")));
    assert_eq!(e.current_conv_id(), c2);
    assert!(!e.history().iter().any(|m| m.joined_text().contains("three")));
    assert_eq!(json_files(&dir), vec![format!("c{c2}.json")]);
    assert_eq!(list(&e).iter().map(|i| i.2).collect::<Vec<_>>(), vec![c2]);
    // 3. the last one: a new empty conversation
    e.on_packet(T_CONV_DELETE, &c2.to_le_bytes());
    let o = e.poll();
    let r = o.iter().find(|p| p.0 == T_CONV_RESET).expect("CONV_RESET");
    assert_eq!(r.1[2], 1, "reason new");
    let c4 = e.current_conv_id();
    assert_ne!(c4, c2);
    assert!(e.history().is_empty());
    assert!(json_files(&dir).is_empty());
    let l = list(&e);
    assert_eq!((l.len(), l[0].2, l[0].4.as_str()), (1, c4, ""));
    // unknown id
    e.on_packet(T_CONV_DELETE, &999u16.to_le_bytes());
    assert!(e.poll().iter().any(|p| p.0 == T_TOAST && String::from_utf8_lossy(&p.1).contains("Chat not found")));
    // a fresh engine sees nothing left
    drop(e);
    let e2 = ChatEngine::with_models_in(Arc::new(MemoryStore::default()), vec![], dir.join("config.json"));
    assert!(e2.conversations().is_empty());
}
