//! Scripted provider for tests and the headless demo (no network).
use super::errors::Result;
use super::types::*;
use futures::stream::BoxStream;
use futures::StreamExt;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

#[derive(Clone)]
pub struct MockProvider {
    pub chunks: Vec<String>, pub delay: Duration, pub fail: Option<fn() -> super::errors::ProviderError>,
    /// M5: scripted steps (one event list per model call; when empty, `chunks` is used).
    pub script: Option<Arc<Mutex<VecDeque<Vec<StreamEvent>>>>>,
    /// M5: every request the engine sent (F-1 tool_result completeness checks).
    pub seen: Arc<Mutex<Vec<ChatRequest>>>,
    /// M5: reject native tools like a model without tool calling (text-protocol fallback).
    pub no_tools: bool,
    /// M7 soak: scripted steps repeat forever (a popped step goes to the back).
    pub cycle: bool,
}

impl MockProvider {
    pub fn text(s: &str, chunk_chars: usize, delay_ms: u64) -> Self {
        let cs: Vec<char> = s.chars().collect();
        MockProvider { chunks: cs.chunks(chunk_chars.max(1)).map(|c| c.iter().collect()).collect(), delay: Duration::from_millis(delay_ms), fail: None,
            script: None, seen: Arc::default(), no_tools: false, cycle: false }
    }
    /// Scripted agent model: each element is one model call's stream.
    pub fn scripted(steps: Vec<Vec<StreamEvent>>) -> Self {
        let mut m = Self::text("done.", 8, 0);
        m.script = Some(Arc::new(Mutex::new(steps.into())));
        m
    }
    /// Helper: one native tool call step.
    pub fn call(id: &str, name: &str, args: serde_json::Value) -> Vec<StreamEvent> {
        vec![StreamEvent::ToolCallDone { index: Some(0), id: Some(id.into()), name: name.into(), args, meta: None }, StreamEvent::Done(StopReason::ToolUse)]
    }
    /// M7 soak: one step that streams `text` in `chunk`-char deltas.
    pub fn say_chunked(text: &str, chunk: usize) -> Vec<StreamEvent> {
        let cs: Vec<char> = text.chars().collect();
        let mut v: Vec<StreamEvent> = cs.chunks(chunk.max(1)).map(|c| StreamEvent::TextDelta(c.iter().collect())).collect();
        v.push(StreamEvent::Done(StopReason::EndTurn));
        v
    }
    pub fn say(text: &str) -> Vec<StreamEvent> { vec![StreamEvent::TextDelta(text.into()), StreamEvent::Done(StopReason::EndTurn)] }
}

#[async_trait::async_trait]
impl super::ChatProvider for MockProvider {
    fn id(&self) -> &str { "mock" }
    async fn list_models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![ModelInfo { id: "mock-1".into(), ctx: None, size: None }]) }
    async fn stream(&self, req: ChatRequest, _cancel: CancellationToken) -> Result<BoxStream<'static, Result<StreamEvent>>> {
        if let Some(f) = self.fail { return Err(f()); }
        if self.no_tools && !req.tools.is_empty() {
            return Err(super::errors::ProviderError::Http(super::errors::ErrorClass::ToolsUnsupported, 400, "mock: tools unsupported".into()));
        }
        self.seen.lock().unwrap().push(req);
        let d = self.delay;
        if let Some(sc) = &self.script {
            let step = { let mut q = sc.lock().unwrap(); let st = q.pop_front(); if self.cycle { if let Some(x) = &st { q.push_back(x.clone()); } } st };
            let evs = step.unwrap_or_else(|| Self::say("done."));
            return Ok(futures::stream::iter(evs).then(move |e| async move { tokio::time::sleep(d).await; Ok(e) }).boxed());
        }
        let evs: Vec<StreamEvent> = self.chunks.iter().cloned().map(StreamEvent::TextDelta).chain([StreamEvent::Done(StopReason::EndTurn)]).collect();
        Ok(futures::stream::iter(evs).then(move |e| async move { tokio::time::sleep(d).await; Ok(e) }).boxed())
    }
}
