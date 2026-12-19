//! Dev tool: runs the ChatEngine with the mock provider for one turn and prints the
//! host→ROM packets as golden-scene LINK_PACKET steps (Lua), for ROM-side replay.
use lba_bridge::chat::{models::ModelEntry, ChatEngine};
use lba_bridge::protocol::consts::*;
use lba_bridge::providers::mock::MockProvider;
use lba_bridge::security::secrets::MemoryStore;
use std::sync::Arc;
fn main() {
    let reply = "안녕하세요! 저는 테스트용 모의 모델입니다. Hello from the mock model; this reply streams in small chunks. こんにちは、これはストリーミングのテストです。".repeat(3);
    let m = ModelEntry { model_id: 1, name: "mock".into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 17,
        provider: Some(Arc::new(MockProvider::text(&reply, 6, 2))), local: true };
    let e = ChatEngine::with_models(Arc::new(MemoryStore::default()), vec![m]);
    e.on_packet(T_MODEL_LIST_REQ, &[0, 0, 16]);
    std::thread::sleep(std::time::Duration::from_millis(50));
    let o = e.poll();
    let it = o.iter().find(|p| p.0 == T_MODEL_ITEM).unwrap();
    e.on_packet(T_MODEL_SELECT, &[1, 0, 0, 0, it.1[4], it.1[5], 0]);
    let _ = e.poll();
    let mut cs = vec![1u8, 0, 1, 0, 0, 1];
    cs.extend_from_slice("say hi".as_bytes());
    e.on_packet(T_CHAT_SEND, &cs);
    let mut all = vec![];
    for _ in 0..2000 {
        let o = e.poll();
        let end = o.iter().any(|p| p.0 == T_TURN_END);
        all.extend(o);
        if end { break; }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    for (t, p) in all {
        let s: Vec<String> = p.iter().map(|b| format!("\\{b}")).collect();
        println!("    {{op = \"cmd\", cmd = \"LINK_PACKET\", arg0 = {t}, text = \"{}\"}},", s.join(""));
    }
}
