//! Scripted provider for tests and the headless demo (no network).
use super::errors::Result;
use super::types::*;
use futures::stream::BoxStream;
use futures::StreamExt;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct MockProvider { pub chunks: Vec<String>, pub delay: Duration, pub fail: Option<fn() -> super::errors::ProviderError> }

impl MockProvider {
    pub fn text(s: &str, chunk_chars: usize, delay_ms: u64) -> Self {
        let cs: Vec<char> = s.chars().collect();
        MockProvider { chunks: cs.chunks(chunk_chars.max(1)).map(|c| c.iter().collect()).collect(), delay: Duration::from_millis(delay_ms), fail: None }
    }
}

#[async_trait::async_trait]
impl super::ChatProvider for MockProvider {
    fn id(&self) -> &str { "mock" }
    async fn list_models(&self) -> Result<Vec<ModelInfo>> { Ok(vec![ModelInfo { id: "mock-1".into(), ctx: None, size: None }]) }
    async fn stream(&self, _req: ChatRequest, _cancel: CancellationToken) -> Result<BoxStream<'static, Result<StreamEvent>>> {
        if let Some(f) = self.fail { return Err(f()); }
        let d = self.delay;
        let evs: Vec<StreamEvent> = self.chunks.iter().cloned().map(StreamEvent::TextDelta).chain([StreamEvent::Done(StopReason::EndTurn)]).collect();
        Ok(futures::stream::iter(evs).then(move |e| async move { tokio::time::sleep(d).await; Ok(e) }).boxed())
    }
}
