//! Ollama native `/api/chat` NDJSON (spec §10.4.4).
use super::errors::Result;
use super::sse::{Decoder, ThinkSplitter};
use super::types::*;
use serde_json::{json, Value};

#[derive(Default)]
pub struct OllamaDecoder { think: ThinkSplitter, done: Option<StopReason>, n: u32 }
impl OllamaDecoder { pub fn new() -> Self { Self::default() } }

impl Decoder for OllamaDecoder {
    fn on_data(&mut self, _e: &str, line: &str) -> Result<Vec<StreamEvent>> {
        let mut out = Vec::new();
        let v: Value = match serde_json::from_str(line) { Ok(v) => v, Err(_) => return Ok(out) };
        if let Some(e) = v.get("error").and_then(|x| x.as_str()) { return Err(super::errors::ProviderError::Stream(e.into())); }
        if let Some(m) = v.get("message") {
            if let Some(t) = m.get("thinking").and_then(|x| x.as_str()) { if !t.is_empty() { out.push(StreamEvent::ThinkingDelta(t.into())); } }
            if let Some(t) = m.get("content").and_then(|x| x.as_str()) { self.think.push(t, &mut out); }
            for tc in m.get("tool_calls").and_then(|x| x.as_array()).into_iter().flatten() {
                let f = tc.get("function").cloned().unwrap_or(Value::Null);
                let id = tc.get("id").and_then(|x| x.as_str()).map(String::from);
                let index = f.get("index").and_then(|x| x.as_u64()).map(|x| x as u32).or(Some(self.n));
                self.n += 1;
                out.push(StreamEvent::ToolCallDone { index, id, name: f.get("name").and_then(|x| x.as_str()).unwrap_or("").into(),
                    args: f.get("arguments").cloned().unwrap_or(json!({})), meta: None });
            }
        }
        if v.get("done").and_then(|x| x.as_bool()) == Some(true) {
            out.push(StreamEvent::Usage { input: v.get("prompt_eval_count").and_then(|x| x.as_u64()).map(|x| x as u32),
                output: v.get("eval_count").and_then(|x| x.as_u64()).map(|x| x as u32), cached: None });
            self.done = Some(match v.get("done_reason").and_then(|x| x.as_str()) { Some("length") => StopReason::MaxTokens, _ => StopReason::EndTurn });
        }
        Ok(out)
    }
    fn on_end(&mut self) -> Vec<StreamEvent> {
        let mut out = Vec::new();
        self.think.flush(&mut out);
        if let Some(d) = self.done.take() { out.push(StreamEvent::Done(d)); }
        out
    }
}

pub fn build_body(req: &ChatRequest) -> Value {
    let mut msgs = Vec::new();
    if let Some(s) = &req.system { msgs.push(json!({"role":"system","content":s})); }
    msgs.extend(super::wire::openai_messages(&req.messages, true));
    let mut b = json!({"model": req.model, "stream": true, "keep_alive": "10m", "messages": msgs,
        "options": {"num_ctx": req.num_ctx.unwrap_or(8192), "temperature": req.temperature.unwrap_or(0.7), "num_predict": req.max_tokens.unwrap_or(2048)}});
    if !req.tools.is_empty() { b["tools"] = super::wire::openai_tools(&req.tools); }
    if !req.stop.is_empty() { b["options"]["stop"] = json!(req.stop); }
    b
}
