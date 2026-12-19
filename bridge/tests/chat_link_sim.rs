//! M4: the real ChatEngine (mock provider) behind the Rust host link, against the C ROM
//! link layer (romsim): CHAT_SEND from the ROM offline queue → CHAT_ACCEPT → streamed
//! model block → TURN_END, without link loss. Run: cargo test --features romsim --test chat_link_sim
#![cfg(feature = "romsim")]
mod common;
use common::Harness;
use lba_bridge::chat::{models::ModelEntry, ChatEngine};
use lba_bridge::protocol::consts::*;
use lba_bridge::romsim::*;
use lba_bridge::providers::mock::MockProvider;
use lba_bridge::security::secrets::MemoryStore;
use std::sync::Arc;

fn stream_once(delay_ms: u64) -> (u32, u32, u32, lba_bridge::romsim::LinkStats, u64) {
    let reply = "안녕하세요! 저는 테스트용 모의 모델입니다. Hello from the mock model; this reply streams in small chunks. こんにちは、これはストリーミングのテストです。".repeat(8);
    let m = ModelEntry { model_id: 1, name: "mock".into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 1 | 16,
        provider: Some(Arc::new(MockProvider::text(&reply, 6, delay_ms))), local: true };
    let e = ChatEngine::with_models(Arc::new(MemoryStore::default()), vec![m]);
    let mut h = Harness::new(21);
    h.drv.app.engine = Some(e.clone());
    h.run_until(300, |h| h.state() == ST_SESSION).expect("session");
    // model list + select through the link
    assert!(h.sim.send(T_MODEL_LIST_REQ, &[0, 0, 16]));
    let mut gen = None;
    for _ in 0..600 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(1));
        while let Some((t, p)) = h.sim.recv() { if t == T_MODEL_ITEM { gen = Some([p[4], p[5]]); } }
        if gen.is_some() { break; }
    }
    let g = gen.expect("MODEL_ITEM");
    assert!(h.sim.send(T_MODEL_SELECT, &[1, 0, 0, 0, g[0], g[1], 0]));
    assert!(h.sim.chat_send("say hi".as_bytes()) > 0);
    let (mut appends, mut bytes, mut ends) = (0u32, 0u32, 0u32);
    for _ in 0..6000 {
        h.step();
        std::thread::sleep(std::time::Duration::from_micros(1500));
        while let Some((t, p)) = h.sim.recv() {
            if t == T_STREAM_APPEND { appends += 1; bytes += p[9 + 3 * p[8] as usize] as u32; }
            if t == T_TURN_END { ends += 1; }
        }
        if ends > 0 { break; }
    }
    (appends, bytes, ends, h.ls(), h.drv.link.stats.abandoned)
}

#[test]
fn engine_streams_to_rom_link() {
    let (appends, bytes, ends, ls, abandoned) = stream_once(5);
    println!("appends {appends} bytes {bytes} turn_end {ends} link_lost {} sessions {} pkts_rx {} abandoned {abandoned}", ls.link_lost, ls.sessions, ls.pkts_rx);
    assert_eq!(ends, 1);
    assert!(appends > 0 && bytes as usize >= 900, "streamed bytes {bytes}");
    assert_eq!(ls.link_lost, 0);
    assert_eq!(abandoned, 0);
}
