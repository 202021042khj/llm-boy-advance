//! M5 criterion 3 (offline part): per-provider tool round trip over recorded wire fixtures.
//! Recorded stream → accumulator → tool calls → executed results (F-1: one per call_id) →
//! next request body for that provider. Checks ids pair up, thinking signatures / Gemini
//! thoughtSignature / extra_content go back verbatim, tools are sent only when present.
//! Live calls against the real APIs are PENDING (user key): scripts/test-m5-live.sh.
use bytes::Bytes;
use futures::StreamExt;
use lba_bridge::agent::assert_tool_pairs;
use lba_bridge::providers::{accumulator::{Accumulator, Completed}, anthropic, decoder_for, gemini, ollama, openai_compat, sse::decode_stream, types::*};
use serde_json::{json, Value};

fn run(style: ApiStyle, file: &str) -> Completed {
    let raw = std::fs::read(format!("{}/tests/fixtures/providers/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let (framing, dec) = decoder_for(style);
    rt.block_on(async {
        let mut s = Box::pin(decode_stream(futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(raw))]), framing, dec));
        let mut acc = Accumulator::new(3);
        while let Some(ev) = s.next().await { acc.push(ev.expect("event")); }
        acc.finish()
    })
}

fn tools() -> Vec<ToolDef> {
    vec![ToolDef { name: "read_file".into(), description: "Read".into(), parameters: json!({"type":"object","properties":{"path":{"type":"string","maxLength":4096}},"required":["path"],"additionalProperties":false}) },
         ToolDef { name: "list_dir".into(), description: "List".into(), parameters: json!({"type":"object","properties":{"path":{"type":"string"}},"additionalProperties":false}) }]
}

/// History after one model step: user, assistant (as received), tool results for every call
/// (the second one "skipped" like a denied batch), and the request built from it.
fn round(c: &Completed) -> (Vec<Message>, Vec<String>) {
    let mut hist = vec![Message::text(Role::User, "src/lib.rs 봐줘")];
    let mut parts = c.parts.clone();
    if !c.text.is_empty() && !parts.iter().any(|p| matches!(p, Part::Text(_))) { parts.insert(0, Part::Text(c.text.clone())); }
    hist.push(Message { role: Role::Assistant, parts });
    // deliberately drop the result of the last call: assert_tool_pairs must fill it (F-1)
    let ids: Vec<(String, String)> = c.parts.iter().filter_map(|p| if let Part::ToolCall { id, name, .. } = p { Some((id.clone(), name.clone())) } else { None }).collect();
    let res: Vec<Part> = ids.iter().take(1).map(|(id, n)| Part::ToolResult { call_id: id.clone(), name: n.clone(), content: "1\tfn main() {}".into(), is_error: false }).collect();
    hist.push(Message { role: Role::Tool, parts: res });
    let filled = assert_tool_pairs(&mut hist);
    assert_eq!(filled, ids.len().saturating_sub(1), "missing results filled");
    assert_eq!(assert_tool_pairs(&mut hist), 0);
    (hist, ids.into_iter().map(|x| x.0).collect())
}

fn req(h: Vec<Message>, tools: Vec<ToolDef>) -> ChatRequest {
    ChatRequest { model: "m".into(), system: Some("sys".into()), messages: h, max_tokens: Some(512), temperature: None, num_ctx: None, tools, stop: vec![] }
}

#[test]
fn anthropic_round_trip() {
    let c = run(ApiStyle::Anthropic, "anthropic_tool_thinking.sse");
    let (h, ids) = round(&c);
    let b = anthropic::build_body(&req(h.clone(), tools()));
    assert_eq!(b["tools"].as_array().unwrap().len(), 2);
    let msgs = b["messages"].as_array().unwrap();
    let asst = &msgs[1]["content"];
    assert_eq!(asst[0]["type"], "thinking");
    assert_eq!(asst[0]["signature"], "EqQBCgIYAhIM", "signature verbatim");
    let uses: Vec<&Value> = asst.as_array().unwrap().iter().filter(|x| x["type"] == "tool_use").collect();
    let results: Vec<&Value> = msgs[2]["content"].as_array().unwrap().iter().filter(|x| x["type"] == "tool_result").collect();
    assert_eq!(uses.len(), ids.len());
    for id in &ids { assert!(results.iter().any(|r| r["tool_use_id"] == *id), "tool_result for {id}"); }
    let chat = anthropic::build_body(&req(h, vec![]));
    assert!(chat.get("tools").is_none(), "Chat mode sends no tools");
}

#[test]
fn openai_round_trip() {
    let c = run(ApiStyle::OpenAiCompat, "openai_missing_index.sse");
    let (h, ids) = round(&c);
    let b = openai_compat::build_body(&req(h, tools()), true);
    assert_eq!(b["tools"][0]["type"], "function");
    let msgs = b["messages"].as_array().unwrap();
    let a = msgs.iter().find(|m| m["role"] == "assistant").unwrap();
    assert_eq!(a["tool_calls"].as_array().unwrap().len(), ids.len());
    for id in &ids { assert!(msgs.iter().any(|m| m["role"] == "tool" && m["tool_call_id"] == *id), "tool message for {id}"); }
    // Gemini-over-OpenAI: extra_content.thought_signature goes back on the call
    let g = run(ApiStyle::OpenAiCompat, "openai_gemini_extra_content.sse");
    let (h, _) = round(&g);
    let b = openai_compat::build_body(&req(h, tools()), true);
    let a = b["messages"].as_array().unwrap().iter().find(|m| m["role"] == "assistant").unwrap().clone();
    assert_eq!(a["tool_calls"][0]["extra_content"]["google"]["thought_signature"], "CsYBAVSoXO7sig+AbC==");
}

#[test]
fn ollama_round_trip() {
    let c = run(ApiStyle::Ollama, "ollama_tool_calls.ndjson");
    let (h, ids) = round(&c);
    let b = ollama::build_body(&req(h, tools()));
    let msgs = b["messages"].as_array().unwrap();
    let a = msgs.iter().find(|m| m["role"] == "assistant").unwrap();
    assert_eq!(a["tool_calls"].as_array().unwrap().len(), ids.len());
    assert!(a["tool_calls"][0]["function"]["arguments"].is_object(), "Ollama takes object arguments");
    assert_eq!(msgs.iter().filter(|m| m["role"] == "tool").count(), ids.len());
    assert!(b["tools"].is_array());
}

#[test]
fn gemini_round_trip() {
    let c = run(ApiStyle::Gemini, "gemini_thought_signature.sse");
    let (h, ids) = round(&c);
    let b = gemini::build_body(&req(h, tools()));
    let decl = &b["tools"][0]["functionDeclarations"][0]["parameters"];
    assert!(decl.get("additionalProperties").is_none(), "schema sanitized");
    assert!(decl["properties"]["path"].get("maxLength").is_none());
    let contents = b["contents"].as_array().unwrap();
    let model = contents.iter().find(|m| m["role"] == "model").unwrap();
    let fc: Vec<&Value> = model["parts"].as_array().unwrap().iter().filter(|p| p.get("functionCall").is_some()).collect();
    assert_eq!(fc.len(), ids.len());
    assert_eq!(fc[0]["thoughtSignature"], "Ck4BcsjafOg7Zr0x==", "thoughtSignature verbatim");
    let fr: usize = contents.iter().filter(|m| m["role"] == "user").map(|m| m["parts"].as_array().unwrap().iter().filter(|p| p.get("functionResponse").is_some()).count()).sum();
    assert_eq!(fr, ids.len());
}
