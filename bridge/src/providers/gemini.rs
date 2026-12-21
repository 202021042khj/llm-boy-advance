//! Gemini native `streamGenerateContent?alt=sse` (spec §10.4.5). Key only in `x-goog-api-key`.
use super::errors::Result;
use super::sse::Decoder;
use super::types::*;
use serde_json::{json, Value};

#[derive(Default)]
pub struct GeminiDecoder { stop: Option<StopReason>, n: u32 }
impl GeminiDecoder { pub fn new() -> Self { Self::default() } }

impl Decoder for GeminiDecoder {
    fn on_data(&mut self, _e: &str, data: &str) -> Result<Vec<StreamEvent>> {
        let mut out = Vec::new();
        let v: Value = match serde_json::from_str(data) { Ok(v) => v, Err(_) => return Ok(out) };
        if let Some(e) = v.get("error") { return Err(super::errors::ProviderError::Stream(e["message"].as_str().unwrap_or("error").into())); }
        if let Some(c) = v["candidates"].get(0) {
            for p in c["content"]["parts"].as_array().into_iter().flatten() {
                if let Some(fc) = p.get("functionCall") {
                    let idx = self.n; self.n += 1;
                    // keep the original part verbatim (thoughtSignature included)
                    out.push(StreamEvent::ToolCallDone { index: Some(idx), id: fc["id"].as_str().map(String::from),
                        name: fc["name"].as_str().unwrap_or("").into(), args: fc.get("args").cloned().unwrap_or(json!({})), meta: Some(json!({"gemini_part": p})) });
                } else if let Some(t) = p["text"].as_str() {
                    if p["thought"] == true { out.push(StreamEvent::ThinkingDelta(t.into())); } else { out.push(StreamEvent::TextDelta(t.into())); }
                    if p.get("thoughtSignature").is_some() { out.push(StreamEvent::ThinkingMeta(json!({"gemini_part": p}))); }
                } else if p.get("thoughtSignature").is_some() {
                    out.push(StreamEvent::ThinkingMeta(json!({"gemini_part": p})));
                }
            }
            if let Some(r) = c["finishReason"].as_str() {
                self.stop = Some(match r { "STOP" => StopReason::EndTurn, "MAX_TOKENS" => StopReason::MaxTokens, "SAFETY" | "RECITATION" => StopReason::Safety,
                    "MALFORMED_FUNCTION_CALL" => StopReason::MalformedToolCall, o => StopReason::Other(o.into()) });
            }
        }
        if let Some(u) = v.get("usageMetadata") {
            out.push(StreamEvent::Usage { input: u["promptTokenCount"].as_u64().map(|x| x as u32), output: u["candidatesTokenCount"].as_u64().map(|x| x as u32), cached: None });
        }
        Ok(out)
    }
    fn on_end(&mut self) -> Vec<StreamEvent> { vec![StreamEvent::Done(self.stop.take().unwrap_or(StopReason::EndTurn))] }
}

/// Every current Gemini model thinks, aliases included (gemini-flash-latest, gemini-pro-latest
/// point at thinking models). Only the older generations and Gemma reject thinkingConfig.
fn thinks(model: &str) -> bool {
    let m = model.trim_start_matches("models/");
    !(m.starts_with("gemini-1") || m.starts_with("gemini-2.0") || m.starts_with("gemma"))
}

pub fn build_body(req: &ChatRequest) -> Value {
    let contents = super::wire::gemini_contents(&req.messages);
    let mut b = json!({"contents": contents, "generationConfig": {"maxOutputTokens": req.max_tokens.unwrap_or(4096)}});
    if let Some(t) = req.temperature { b["generationConfig"]["temperature"] = json!(t); }
    // Thinking models (2.5, 3) think before the first visible token and send nothing
    // meanwhile; streaming the thought summaries keeps the first-token / stall timeouts
    // from cutting them off and shows the thinking on the GBA like other providers.
    if thinks(&req.model) { b["generationConfig"]["thinkingConfig"] = json!({"includeThoughts": true}); }
    if let Some(s) = &req.system { b["systemInstruction"] = json!({"parts":[{"text": s}]}); }
    if !req.tools.is_empty() {
        b["tools"] = json!([{"functionDeclarations": req.tools.iter().map(|t| json!({"name": t.name, "description": t.description, "parameters": super::wire::gemini_schema(&t.parameters)})).collect::<Vec<_>>()}]);
    }
    if !req.stop.is_empty() { b["generationConfig"]["stopSequences"] = json!(req.stop); }
    b
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn thinking_models_stream_thoughts() {
        let mut r = ChatRequest { model: "gemini-2.5-flash".into(), ..Default::default() };
        assert_eq!(build_body(&r)["generationConfig"]["thinkingConfig"]["includeThoughts"], true);
        r.model = "gemini-3-pro-preview".into();
        assert_eq!(build_body(&r)["generationConfig"]["thinkingConfig"]["includeThoughts"], true);
        r.model = "gemini-flash-latest".into();
        assert_eq!(build_body(&r)["generationConfig"]["thinkingConfig"]["includeThoughts"], true);
        r.model = "gemma-3-27b-it".into();
        assert!(build_body(&r)["generationConfig"].get("thinkingConfig").is_none());
        r.model = "gemini-2.0-flash".into();
        assert!(build_body(&r)["generationConfig"].get("thinkingConfig").is_none());
    }
}
