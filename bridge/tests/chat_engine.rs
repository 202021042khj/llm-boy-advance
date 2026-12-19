//! M4 (b): chat engine over the app-layer packets: CHAT_SEND → CHAT_ACCEPT, user block,
//! streamed model block (STREAM_APPEND, byte_off continuity, line widths == ROM wrap),
//! TURN_END; STOP mid-stream → BLOCK_END stopped + TURN_END stopped; HIST_REQ; models.
use lba_bridge::chat::{models::ModelEntry, ChatEngine};
use lba_bridge::protocol::consts::*;
use lba_bridge::providers::mock::MockProvider;
use lba_bridge::security::secrets::MemoryStore;
use lba_bridge::wrap;
use std::sync::Arc;
use std::time::{Duration, Instant};

const REPLY: &str = "parse()가 루프마다 Vec을 새로 만들어서 느려요. 밖으로 빼면 한 번으로 끝납니다. Hoisting the buffer out of the loop removes one allocation per line. 日本語も大丈夫です。「テスト」。";

fn engine(reply: &str, delay_ms: u64) -> Arc<ChatEngine> {
    let m = ModelEntry { model_id: 1, name: "mock-1".into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 1 | 16,
        provider: Some(Arc::new(MockProvider::text(reply, 3, delay_ms))), local: true };
    let e = ChatEngine::with_models(Arc::new(MemoryStore::default()), vec![m]);
    e
}
fn chat_send(msg_id: u16, text: &str) -> Vec<u8> {
    let mut b = vec![msg_id as u8, (msg_id >> 8) as u8, 1, 0, 0, 1];
    b.extend_from_slice(text.as_bytes());
    b
}
fn pump_until(e: &ChatEngine, all: &mut Vec<(u8, Vec<u8>)>, ty: u8, secs: u64) -> bool {
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_secs(secs) {
        let o = e.poll();
        let hit = o.iter().any(|p| p.0 == ty);
        all.extend(o);
        if hit { return true; }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}
fn select(e: &ChatEngine) {
    let mut all = vec![];
    e.on_packet(T_MODEL_LIST_REQ, &[0, 0, 16]);
    assert!(pump_until(e, &mut all, T_MODEL_ITEM, 5));
    let item = all.iter().find(|p| p.0 == T_MODEL_ITEM).unwrap();
    let gen = u16::from_le_bytes([item.1[4], item.1[5]]);
    e.on_packet(T_MODEL_SELECT, &[1, 0, 0, 0, gen as u8, (gen >> 8) as u8, 0]);
    let o = e.poll();
    let s = o.iter().find(|p| p.0 == T_MODEL_SELECTED).expect("selected");
    assert_eq!(s.1[0], 0, "select ok");
}

/// Reassemble model lines from STREAM_APPEND packets, checking byte_off continuity.
fn model_lines(all: &[(u8, Vec<u8>)], block: u16) -> Vec<String> {
    let mut lines: Vec<String> = vec![];
    for (t, p) in all {
        if *t != T_STREAM_APPEND || u16::from_le_bytes([p[2], p[3]]) != block { continue; }
        let li = u16::from_le_bytes([p[4], p[5]]) as usize;
        let off = p[6] as usize; let n_runs = p[8] as usize; let tl = p[9 + 3 * n_runs] as usize;
        let text = std::str::from_utf8(&p[10 + 3 * n_runs..10 + 3 * n_runs + tl]).unwrap();
        while lines.len() <= li { lines.push(String::new()); }
        assert_eq!(lines[li].len(), off, "byte_off continuity");
        lines[li].push_str(text);
    }
    lines
}

#[test]
fn full_turn_streams_wrapped_lines_and_turn_end() {
    let e = engine(REPLY, 2);
    select(&e);
    e.on_packet(T_CHAT_SEND, &chat_send(41, "이 함수 왜 이렇게 느려?"));
    let mut all = vec![];
    assert!(pump_until(&e, &mut all, T_TURN_END, 10), "TURN_END");
    let acc = all.iter().find(|p| p.0 == T_CHAT_ACCEPT).unwrap();
    assert_eq!(acc.1[2], 0);
    let user_block = u16::from_le_bytes([acc.1[5], acc.1[6]]);
    assert!(all.iter().any(|p| p.0 == T_LINE_PUT && u16::from_le_bytes([p.1[2], p.1[3]]) == user_block));
    let bb: Vec<_> = all.iter().filter(|p| p.0 == T_BLOCK_BEGIN).collect();
    let model_block = u16::from_le_bytes([bb[1].1[2], bb[1].1[3]]);
    let lines = model_lines(&all, model_block);
    assert_eq!(lines, wrap::display_lines(REPLY, &[], 1, wrap::breaker::TEXT_PX), "streamed lines == batch wrap");
    let te = all.iter().find(|p| p.0 == T_TURN_END).unwrap();
    assert_eq!(te.1[2], 0, "complete");
    let be = all.iter().rev().find(|p| p.0 == T_BLOCK_END).unwrap();
    assert_eq!(be.1[6], 0);
    // duplicate msg_id -> status 3, no new turn
    e.on_packet(T_CHAT_SEND, &chat_send(41, "again"));
    let o = e.poll();
    assert_eq!(o.iter().find(|p| p.0 == T_CHAT_ACCEPT).unwrap().1[2], 3);
    // HIST_REQ returns both blocks with history flag
    e.on_packet(T_HIST_REQ, &[1, 0, 0, 0, 50, 0, 0]);
    let h = e.poll();
    assert!(h.iter().filter(|p| p.0 == T_BLOCK_BEGIN).all(|p| p.1[7] & 1 == 1));
    assert_eq!(h.iter().filter(|p| p.0 == T_LINE_PUT).count(), 1 + lines.len());
    assert_eq!(h.last().unwrap().0, T_HIST_DONE);
}

#[test]
fn stop_mid_stream() {
    let long: String = REPLY.repeat(6);
    let e = engine(&long, 15);
    select(&e);
    e.on_packet(T_CHAT_SEND, &chat_send(7, "long answer please"));
    let mut all = vec![];
    assert!(pump_until(&e, &mut all, T_STREAM_APPEND, 5));
    std::thread::sleep(Duration::from_millis(200));
    all.extend(e.poll());
    e.on_packet(T_STOP, &[1, 0, 0, 0, 0]);
    assert!(pump_until(&e, &mut all, T_TURN_END, 5));
    let te = all.iter().find(|p| p.0 == T_TURN_END).unwrap();
    assert_eq!(te.1[2], 2, "TURN_END stopped");
    let be = all.iter().rev().find(|p| p.0 == T_BLOCK_END).unwrap();
    assert_eq!(be.1[6] & 1, 1, "BLOCK_END stopped flag");
    let st = e.stats();
    assert!(st.last_reply_chars > 0 && (st.last_reply_chars as usize) < long.chars().count(), "partial kept");
    assert!(all.iter().any(|p| p.0 == T_STATUS && p.1[2] == 7), "STATUS stopping");
}

#[test]
fn no_model_is_rejected_with_error() {
    let e = ChatEngine::with_models(Arc::new(MemoryStore::default()), vec![]);
    e.on_packet(T_CHAT_SEND, &chat_send(1, "hi"));
    let o = e.poll();
    assert_eq!(o.iter().find(|p| p.0 == T_CHAT_ACCEPT).unwrap().1[2], 2);
    assert!(o.iter().any(|p| p.0 == T_ERROR));
}

#[test]
fn ime_passthrough_only_with_text_focus() {
    let e = engine("x", 1);
    assert!(!e.ime_commit("안녕"));
    e.on_packet(T_FOCUS, &[2, 2, 1, 0, 0, 0, 0, 4]);
    assert!(e.ime_commit("안녕"));
    assert!(e.ime_compose("ㅎ"));
    let o = e.poll();
    assert_eq!(o[0].0, T_INPUT_COMMIT);
    assert_eq!(&o[0].1[6..], "안녕".as_bytes());
    assert_eq!(o[1].0, T_INPUT_COMPOSE);
}

#[test]
fn keys_never_reach_rom_packets() {
    let key = "sk-proj-SECRETVALUEabcdefghijkl1234";
    let store = Arc::new(MemoryStore::default());
    use lba_bridge::security::secrets::SecretStore;
    store.set("provider:openai", secrecy::SecretString::from(key)).unwrap();
    let reply = format!("your key is {key} and AIzaSyA1234567890abcdefghijklmnopqrstuv ok");
    let m = ModelEntry { model_id: 1, name: "mock-1".into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 17,
        provider: Some(Arc::new(MockProvider::text(&reply, 2, 1))), local: true };
    let e = ChatEngine::with_models(store, vec![m]);
    select(&e);
    e.on_packet(T_CHAT_SEND, &chat_send(3, &format!("echo {key}")));
    let mut all = vec![];
    assert!(pump_until(&e, &mut all, T_TURN_END, 10));
    let blob: Vec<u8> = all.iter().flat_map(|p| p.1.clone()).collect();
    let s = String::from_utf8_lossy(&blob);
    assert!(!s.contains("SECRETVALUE") && !s.contains("AIzaSy"), "no key material in ROM packets");
    assert!(s.contains("[REDACTED:"));
}
