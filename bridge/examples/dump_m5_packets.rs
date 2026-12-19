//! Dev tool (M5 T7 approval goldens): runs the ChatEngine with a scripted mock agent until
//! the first APPROVAL_REQ + PARTs for four cases (edit / run / fetch / HIGH) and prints the
//! host→ROM packets as golden-scene LINK_PACKET steps (Lua) per case.
//!   cargo run --example dump_m5_packets > /tmp/m5.lua
use lba_bridge::chat::{models::ModelEntry, ChatEngine};
use lba_bridge::policy::Mode;
use lba_bridge::protocol::consts::*;
use lba_bridge::providers::mock::MockProvider;
use lba_bridge::providers::types::StreamEvent;
use lba_bridge::security::secrets::MemoryStore;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

fn case(name: &str, steps: Vec<Vec<StreamEvent>>) {
    let ws = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("target/tmp/m5-golden-ws");
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("src/parser")).unwrap();
    std::fs::write(ws.join("src/parser/lib.rs"), "pub fn parse(s: &str) -> Vec<Tok> {\n    let mut out = Vec::new();\n    for t in toks {\n        out.push(t);\n    }\n    out\n}\n").unwrap();
    std::fs::create_dir_all(ws.join("build")).unwrap();
    let m = ModelEntry { model_id: 1, name: "mock-agent".into(), detail: String::new(), endpoint: "mock".into(), addr: String::new(), runtime: 7, flags: 17,
        provider: Some(Arc::new(MockProvider::scripted(steps))), local: false };
    let e = ChatEngine::with_models(Arc::new(MemoryStore::default()), vec![m]);
    e.on_packet(T_MODEL_LIST_REQ, &[0, 0, 16]);
    std::thread::sleep(Duration::from_millis(50));
    let o = e.poll();
    let it = o.iter().find(|p| p.0 == T_MODEL_ITEM).unwrap();
    e.on_packet(T_MODEL_SELECT, &[1, 0, 0, 0, it.1[4], it.1[5], 0]);
    let _ = e.poll();
    e.set_workspace(Some(&ws), &[]).unwrap();
    e.set_mode(Mode::Agent);
    let mut cs = vec![1u8, 0, 1, 0, 0, 1];
    cs.extend_from_slice("fix the parser".as_bytes());
    e.on_packet(T_CHAT_SEND, &cs);
    let mut all = vec![];
    let t0 = Instant::now();
    loop {
        let o = e.poll();
        all.extend(o);
        if let Some(i) = all.iter().position(|p| p.0 == T_APPROVAL_REQ) {
            let n = all[i].1[21] as usize;
            if all[i..].iter().filter(|p| p.0 == T_APPROVAL_PART).count() >= n { break; }
        }
        if t0.elapsed() > Duration::from_secs(5) { eprintln!("{name}: no approval"); break; }
        std::thread::sleep(Duration::from_millis(3));
    }
    println!("  -- {name}");
    for (t, p) in all {
        if t == T_FOCUS || t == T_STATUS || t == T_HEARTBEAT { continue; }
        let s: Vec<String> = p.iter().map(|b| format!("\\{b}")).collect();
        println!("  {{op = \"cmd\", cmd = \"LINK_PACKET\", arg0 = {t}, text = \"{}\"}},", s.join(""));
    }
    let _ = std::fs::remove_dir_all(&ws);
}

fn main() {
    let read = MockProvider::call("c0", "read_file", json!({"path": "src/parser/lib.rs"}));
    case("edit", vec![read.clone(), MockProvider::call("c1", "edit_file", json!({"path": "src/parser/lib.rs", "old_string": "    let mut out = Vec::new();\n    for t in toks {", "new_string": "    let mut out = Vec::with_capacity(toks.len());\n    for t in toks.iter().copied() {"}))]);
    case("run", vec![MockProvider::call("c1", "run_command", json!({"command": "cargo test --package parser -- --nocapture"}))]);
    case("fetch", vec![MockProvider::call("c1", "web_fetch", json!({"url": "https://docs.rs/serde/latest/serde/"}))]);
    case("high", vec![MockProvider::call("c1", "run_command", json!({"command": "rm -rf build"}))]);
}
