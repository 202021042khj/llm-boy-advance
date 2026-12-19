//! M4 criterion 3: accumulator tests over SSE/NDJSON wire fixtures, every fixture
//! fed with many byte chunkings (incl. splits inside UTF-8 sequences).
use bytes::Bytes;
use futures::StreamExt;
use lba_bridge::providers::{accumulator::{Accumulator, Completed}, decoder_for, sse::decode_stream, types::*};
use serde_json::json;

fn run(style: ApiStyle, file: &str) -> Completed {
    let raw = std::fs::read(format!("{}/tests/fixtures/providers/{file}", env!("CARGO_MANIFEST_DIR"))).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let mut results = Vec::new();
    for step in [1usize, 2, 3, 5, 7, 13, 64, raw.len()] {
        let chunks: Vec<Result<Bytes, std::io::Error>> = raw.chunks(step).map(|c| Ok(Bytes::copy_from_slice(c))).collect();
        let (framing, dec) = decoder_for(style);
        let c = rt.block_on(async {
            let mut s = Box::pin(decode_stream(futures::stream::iter(chunks), framing, dec));
            let mut acc = Accumulator::new(3);
            while let Some(ev) = s.next().await { acc.push(ev.expect("event")); }
            acc.finish()
        });
        results.push(c);
    }
    for r in &results[1..] { assert_eq!(r, &results[0], "{file}: chunking changed result"); }
    results.remove(0)
}

fn calls(c: &Completed) -> Vec<(String, String, serde_json::Value, Option<serde_json::Value>)> {
    c.parts.iter().filter_map(|p| if let Part::ToolCall { id, name, args, provider_meta } = p { Some((id.clone(), name.clone(), args.clone(), provider_meta.clone())) } else { None }).collect()
}

#[test]
fn openai_fragmented_arguments() {
    let c = run(ApiStyle::OpenAiCompat, "openai_fragmented_args.sse");
    assert_eq!(c.text, "파일을 읽을게요. ");
    assert_eq!(calls(&c), vec![("call_abc".into(), "read_file".into(), json!({"path":"src/한글.rs"}), None)]);
    assert_eq!(c.stop, StopReason::ToolUse);
    assert_eq!(c.usage, (Some(812), Some(40)));
    assert!(!c.implicit_end);
}

#[test]
fn openai_object_arguments_and_stop_with_calls() {
    let c = run(ApiStyle::OpenAiCompat, "openai_object_args.sse");
    assert_eq!(calls(&c), vec![("call_obj".into(), "list_dir".into(), json!({"path":".","depth":2}), None)]);
    assert_eq!(c.stop, StopReason::ToolUse, "finish_reason stop + tool_calls => ToolUse");
}

#[test]
fn openai_repeated_id_not_concatenated() {
    let c = run(ApiStyle::OpenAiCompat, "openai_repeated_id.sse");
    assert_eq!(calls(&c), vec![("call_rep".into(), "search".into(), json!({"q":"日本語"}), None)]);
}

#[test]
fn openai_missing_index_uses_id() {
    let c = run(ApiStyle::OpenAiCompat, "openai_missing_index.sse");
    let cs = calls(&c);
    assert_eq!(cs.len(), 2);
    assert_eq!(cs[0], ("call_x".into(), "read_file".into(), json!({"path":"a.txt"}), None));
    assert_eq!(cs[1], ("call_y".into(), "read_file".into(), json!({"path":"b.txt"}), None));
}

#[test]
fn openai_no_id_no_index_slot0_and_generated_id() {
    let c = run(ApiStyle::OpenAiCompat, "openai_no_id_no_index.sse");
    assert_eq!(calls(&c), vec![("call_3_0".into(), "todo_write".into(), json!({"items":[]}), None)]);
}

#[test]
fn openai_gemini_extra_content_preserved() {
    let c = run(ApiStyle::OpenAiCompat, "openai_gemini_extra_content.sse");
    let cs = calls(&c);
    assert_eq!(cs[0].3, Some(json!({"extra_content":{"google":{"thought_signature":"CsYBAVSoXO7sig+AbC=="}}})));
}

#[test]
fn openai_missing_done() {
    let c = run(ApiStyle::OpenAiCompat, "openai_no_done.sse");
    assert_eq!(c.text, "Hello, world. こんにちは。");
    assert_eq!(c.stop, StopReason::EndTurn);
    let t = run(ApiStyle::OpenAiCompat, "openai_truncated.sse");
    assert!(t.implicit_end, "no finish_reason and no [DONE]");
    assert_eq!(calls(&t)[0].2, json!({"path":"x"}), "joined args parsed at finish");
}

#[test]
fn openai_think_tags_and_special_tokens() {
    let c = run(ApiStyle::OpenAiCompat, "openai_think_tags.sse");
    assert_eq!(c.text, "안녕하세요");
    assert_eq!(c.thinking, "let me thinkhidden");
}

#[test]
fn gemini_thought_signature_preserved() {
    let c = run(ApiStyle::Gemini, "gemini_thought_signature.sse");
    assert_eq!(c.thinking, "I'll check");
    let cs = calls(&c);
    assert_eq!(cs[0].1, "read_file");
    assert_eq!(cs[0].2, json!({"path":"src/lib.rs"}));
    assert_eq!(cs[0].3.as_ref().unwrap()["gemini_part"]["thoughtSignature"], "Ck4BcsjafOg7Zr0x==");
    assert_eq!(cs[0].0, "call_3_0");
    assert_eq!(c.usage, (Some(120), Some(15)));
    let t = run(ApiStyle::Gemini, "gemini_text.sse");
    assert_eq!(t.text, "日本語のテストです。");
    assert_eq!(t.stop, StopReason::EndTurn);
}

#[test]
fn anthropic_thinking_signature_and_tools() {
    let c = run(ApiStyle::Anthropic, "anthropic_tool_thinking.sse");
    assert_eq!(c.text, "확인해 볼게요.");
    match &c.parts[0] { Part::Thinking { text, provider_meta } => { assert_eq!(text, "Need the file."); assert_eq!(provider_meta["signature"], "EqQBCgIYAhIM"); } p => panic!("{p:?}") }
    let cs = calls(&c);
    assert_eq!(cs[0], ("toolu_01A".into(), "read_file".into(), json!({"path":"src/lib.rs"}), None));
    assert_eq!(cs[1], ("toolu_01B".into(), "list_dir".into(), json!({}), None), "no partial_json => {{}}");
    assert_eq!(c.stop, StopReason::ToolUse);
    assert_eq!(c.usage, (Some(50), Some(89)));
}

#[test]
fn ollama_complete_tool_calls() {
    let c = run(ApiStyle::Ollama, "ollama_tool_calls.ndjson");
    assert_eq!(c.thinking, "hmm");
    let cs = calls(&c);
    assert_eq!(cs[0], ("call_3_0".into(), "read_file".into(), json!({"path":"src/lib.rs"}), None));
    assert_eq!(cs[1], ("call_3_1".into(), "list_dir".into(), json!({"path":"."}), None));
    assert_eq!(c.stop, StopReason::ToolUse);
    let t = run(ApiStyle::Ollama, "ollama_text.ndjson");
    assert_eq!(t.text, "한국어 English 日本語");
}
