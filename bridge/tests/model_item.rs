//! MODEL_ITEM wire layout incl. the optional trailing provider address (ROM design pass 2),
//! and the size hint / host:port helpers the ROM model card shows.
use lba_bridge::chat::models::{host_port, size_hint};
use lba_bridge::protocol::appmsg::ModelItem;

fn str8(b: &[u8], o: usize) -> (String, usize) { let n = b[o] as usize; (String::from_utf8(b[o + 1..o + 1 + n].to_vec()).unwrap(), o + 1 + n) }

#[test]
fn model_item_layout_with_addr() {
    let it = ModelItem { idx: 1, total: 3, list_gen: 7, model_id: 0x01020304, flags: 0x11 | 0x40, runtime: 4, ctx_k: 0,
        name: "Qwen2.5-Coder-3B-4bit".into(), detail: "3B · 4bit".into(), endpoint: "oMLX :8000".into(), addr: "127.0.0.1:8000".into() };
    let b = it.encode();
    assert_eq!(&b[..14], &[1, 0, 3, 0, 7, 0, 4, 3, 2, 1, 0x51, 4, 0, 0]);
    let (name, o) = str8(&b, 14);
    let (detail, o) = str8(&b, o);
    let (ep, o) = str8(&b, o);
    let (addr, o) = str8(&b, o);
    assert_eq!((name.as_str(), detail.as_str(), ep.as_str(), addr.as_str()), ("Qwen2.5-Coder-3B-4bit", "3B · 4bit", "oMLX :8000", "127.0.0.1:8000"));
    assert_eq!(o, b.len());
}

#[test]
fn model_item_empty_addr_is_one_zero_byte() {
    let it = ModelItem { idx: 0, total: 1, list_gen: 1, model_id: 1, flags: 0x12, runtime: 16, ctx_k: 0,
        name: "m".into(), detail: String::new(), endpoint: "Anthropic".into(), addr: String::new() };
    let b = it.encode();
    assert_eq!(*b.last().unwrap(), 0);
    assert_eq!(b.len(), 14 + 2 + 1 + 10 + 1);
}

#[test]
fn size_hints() {
    assert_eq!(size_hint("Qwen2.5-Coder-3B-4bit").as_deref(), Some("3B · 4bit"));
    assert_eq!(size_hint("gemma-4-e4b-it-4bit").as_deref(), Some("e4b · 4bit"));
    assert_eq!(size_hint("mlx-community/Qwen3.5-9B-8bit").as_deref(), Some("9B · 8bit"));
    assert_eq!(size_hint("llama3.2:3b").as_deref(), Some("3b"));
    assert_eq!(size_hint("qwen2.5-coder:7b-instruct-q4_K_M").as_deref(), Some("7b · q4"));
    assert_eq!(size_hint("claude-sonnet"), None);
    assert_eq!(size_hint("gpt-4o"), None);
}

#[test]
fn host_ports() {
    assert_eq!(host_port("http://127.0.0.1:8000/"), "127.0.0.1:8000");
    assert_eq!(host_port("http://localhost:11434/v1"), "localhost:11434");
    assert_eq!(host_port("https://example.com"), "example.com:443");
    assert_eq!(host_port("not a url"), "");
}
