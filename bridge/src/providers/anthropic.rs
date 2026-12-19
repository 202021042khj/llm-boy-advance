//! Anthropic Messages API SSE (spec §10.4.2).
use super::errors::{ProviderError, Result};
use super::sse::Decoder;
use super::types::*;
use serde_json::{json, Value};
use std::collections::HashMap;

#[derive(Default)]
pub struct AnthropicDecoder { blocks: HashMap<u32, Value>, stop: Option<StopReason> }
impl AnthropicDecoder { pub fn new() -> Self { Self::default() } }

impl Decoder for AnthropicDecoder {
    fn on_data(&mut self, _event: &str, data: &str) -> Result<Vec<StreamEvent>> {
        let mut out = Vec::new();
        let v: Value = match serde_json::from_str(data) { Ok(v) => v, Err(_) => return Ok(out) };
        let idx = v.get("index").and_then(|x| x.as_u64()).map(|x| x as u32);
        match v.get("type").and_then(|x| x.as_str()).unwrap_or("") {
            "content_block_start" => {
                let b = v["content_block"].clone();
                if b["type"] == "tool_use" {
                    out.push(StreamEvent::ToolCallStart { index: idx, id: b["id"].as_str().map(String::from), name: b["name"].as_str().map(String::from) });
                }
                if let Some(i) = idx { self.blocks.insert(i, b); }
            }
            "content_block_delta" => {
                let d = &v["delta"];
                match d["type"].as_str().unwrap_or("") {
                    "text_delta" => out.push(StreamEvent::TextDelta(d["text"].as_str().unwrap_or("").into())),
                    "input_json_delta" => out.push(StreamEvent::ToolCallArgsDelta { index: idx, id: None, fragment: d["partial_json"].as_str().unwrap_or("").into() }),
                    "thinking_delta" => {
                        let t = d["thinking"].as_str().unwrap_or("");
                        out.push(StreamEvent::ThinkingDelta(t.into()));
                        if let Some(b) = idx.and_then(|i| self.blocks.get_mut(&i)) {
                            let cur = b["thinking"].as_str().unwrap_or("").to_string() + t; b["thinking"] = json!(cur);
                        }
                    }
                    "signature_delta" => if let Some(b) = idx.and_then(|i| self.blocks.get_mut(&i)) {
                        let cur = b["signature"].as_str().unwrap_or("").to_string() + d["signature"].as_str().unwrap_or(""); b["signature"] = json!(cur);
                    },
                    _ => {}
                }
            }
            "content_block_stop" => if let Some(b) = idx.and_then(|i| self.blocks.remove(&i)) {
                if b["type"] == "thinking" || b["type"] == "redacted_thinking" { out.push(StreamEvent::ThinkingMeta(b)); }
            },
            "message_start" => if let Some(u) = v["message"].get("usage") {
                out.push(StreamEvent::Usage { input: u["input_tokens"].as_u64().map(|x| x as u32), output: None, cached: u["cache_read_input_tokens"].as_u64().map(|x| x as u32) });
            },
            "message_delta" => {
                if let Some(r) = v["delta"]["stop_reason"].as_str() {
                    self.stop = Some(match r { "end_turn" => StopReason::EndTurn, "tool_use" => StopReason::ToolUse, "max_tokens" => StopReason::MaxTokens,
                        "stop_sequence" => StopReason::StopSequence, "refusal" => StopReason::Safety, o => StopReason::Other(o.into()) });
                }
                if let Some(o) = v["usage"]["output_tokens"].as_u64() { out.push(StreamEvent::Usage { input: None, output: Some(o as u32), cached: None }); }
            }
            "message_stop" => if let Some(s) = self.stop.take() { out.push(StreamEvent::Done(s)); } else { out.push(StreamEvent::Done(StopReason::EndTurn)); },
            "error" => return Err(ProviderError::Stream(v["error"]["message"].as_str().unwrap_or("error").into())),
            _ => {} // ping etc.
        }
        Ok(out)
    }
    fn on_end(&mut self) -> Vec<StreamEvent> { self.stop.take().map(|s| vec![StreamEvent::Done(s)]).unwrap_or_default() }
}

pub fn build_body(req: &ChatRequest) -> Value {
    let msgs = super::wire::anthropic_messages(&req.messages);
    let mut b = json!({"model": req.model, "max_tokens": req.max_tokens.unwrap_or(4096), "stream": true, "messages": msgs});
    if let Some(s) = &req.system { b["system"] = json!([{"type":"text","text":s,"cache_control":{"type":"ephemeral"}}]); }
    if !req.tools.is_empty() { b["tools"] = json!(req.tools.iter().map(|t| json!({"name": t.name, "description": t.description, "input_schema": t.parameters})).collect::<Vec<_>>()); }
    if !req.stop.is_empty() { b["stop_sequences"] = json!(req.stop); }
    b
}
