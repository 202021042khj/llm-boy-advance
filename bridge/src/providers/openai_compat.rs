//! OpenAI-compatible `/v1/chat/completions` (spec §10.4.3): OpenAI cloud + local servers (oMLX, LM Studio, vLLM, llama.cpp…).
use super::errors::Result;
use super::sse::{Decoder, ThinkSplitter};
use super::types::*;
use serde_json::{json, Value};

#[derive(Default)]
pub struct OpenAiDecoder { think: ThinkSplitter, finish: Option<StopReason>, saw_done: bool }

impl OpenAiDecoder { pub fn new() -> Self { Self::default() } }

fn u32f(v: &Value, k: &str) -> Option<u32> { v.get(k).and_then(|x| x.as_u64()).map(|x| x as u32) }

impl Decoder for OpenAiDecoder {
    fn on_data(&mut self, _event: &str, data: &str) -> Result<Vec<StreamEvent>> {
        let mut out = Vec::new();
        let data = data.trim();
        if data.is_empty() { return Ok(out); }
        if data == "[DONE]" { self.saw_done = true; return Ok(out); }
        let v: Value = match serde_json::from_str(data) { Ok(v) => v, Err(_) => return Ok(out) };
        if let Some(err) = v.get("error") {
            return Err(super::errors::ProviderError::Stream(err.get("message").and_then(|m| m.as_str()).unwrap_or("error").to_string()));
        }
        if let Some(u) = v.get("usage").filter(|u| u.is_object()) {
            out.push(StreamEvent::Usage { input: u32f(u, "prompt_tokens"), output: u32f(u, "completion_tokens"),
                cached: u.get("prompt_tokens_details").and_then(|d| u32f(d, "cached_tokens")) });
        }
        for ch in v.get("choices").and_then(|c| c.as_array()).into_iter().flatten() {
            let delta = ch.get("delta").or_else(|| ch.get("message")).cloned().unwrap_or(Value::Null);
            for k in ["reasoning_content", "reasoning"] {
                if let Some(t) = delta.get(k).and_then(|x| x.as_str()) { if !t.is_empty() { out.push(StreamEvent::ThinkingDelta(t.into())); } }
            }
            if let Some(t) = delta.get("content").and_then(|x| x.as_str()) { self.think.push(t, &mut out); }
            for (i, tc) in delta.get("tool_calls").and_then(|x| x.as_array()).into_iter().flatten().enumerate() {
                let index = tc.get("index").and_then(|x| x.as_u64()).map(|x| x as u32);
                let id = tc.get("id").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from);
                let f = tc.get("function").cloned().unwrap_or(Value::Null);
                let name = f.get("name").and_then(|x| x.as_str()).filter(|s| !s.is_empty()).map(String::from);
                let index = if index.is_none() && id.is_none() { Some(i as u32) } else { index };
                if id.is_some() || name.is_some() { out.push(StreamEvent::ToolCallStart { index, id: id.clone(), name: name.clone() }); }
                match f.get("arguments") {
                    Some(Value::String(s)) if !s.is_empty() => out.push(StreamEvent::ToolCallArgsDelta { index, id: id.clone(), fragment: s.clone() }),
                    Some(obj @ Value::Object(_)) => out.push(StreamEvent::ToolCallDone { index, id: id.clone(), name: name.clone().unwrap_or_default(), args: obj.clone(), meta: None }),
                    _ => {}
                }
                if let Some(extra) = tc.get("extra_content") {
                    out.push(StreamEvent::ToolCallMeta { index, id: id.clone(), meta: json!({"extra_content": extra}) });
                }
            }
            if let Some(fr) = ch.get("finish_reason").and_then(|x| x.as_str()) {
                let r = match fr { "stop" => StopReason::EndTurn, "tool_calls" | "function_call" => StopReason::ToolUse,
                    "length" => StopReason::MaxTokens, "content_filter" => StopReason::Safety, o => StopReason::Other(o.into()) };
                self.finish = Some(r);
            }
        }
        Ok(out)
    }
    fn on_end(&mut self) -> Vec<StreamEvent> {
        let mut out = Vec::new();
        self.think.flush(&mut out);
        // Missing `[DONE]` is tolerated: finish_reason (if any) still ends the turn.
        if let Some(r) = self.finish.take() { out.push(StreamEvent::Done(r)); }
        else if self.saw_done { out.push(StreamEvent::Done(StopReason::EndTurn)); }
        out
    }
}

pub fn build_body(req: &ChatRequest, cloud: bool) -> Value {
    let mut msgs = Vec::new();
    if let Some(s) = &req.system { msgs.push(json!({"role":"system","content":s})); }
    for m in &req.messages {
        let role = match m.role { Role::System => "system", Role::User => "user", Role::Assistant => "assistant", Role::Tool => "tool" };
        msgs.push(json!({"role": role, "content": m.joined_text()}));
    }
    let mut b = json!({"model": req.model, "stream": true, "stream_options": {"include_usage": true}, "messages": msgs});
    if let Some(t) = req.temperature { b["temperature"] = json!(t); }
    if let Some(mt) = req.max_tokens { b[if cloud { "max_completion_tokens" } else { "max_tokens" }] = json!(mt); }
    b
}
