//! SSE and NDJSON framing over byte streams (spec §10.1 `sse.rs`/`ndjson.rs`).
//! Both feed a `Decoder`, which turns provider payloads into `StreamEvent`s.
use super::errors::{ProviderError, Result};
use super::types::StreamEvent;
use bytes::Bytes;
use eventsource_stream::Eventsource;
use futures::{Stream, StreamExt};

pub trait Decoder: Send {
    /// One SSE event (`event` may be empty) or one NDJSON line (`event` = "").
    fn on_data(&mut self, event: &str, data: &str) -> Result<Vec<StreamEvent>>;
    /// Called when the byte stream ends (with or without `[DONE]`).
    fn on_end(&mut self) -> Vec<StreamEvent> { vec![] }
}

/// Framing used by a provider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Framing { Sse, Ndjson }

/// Decode a whole byte stream into events. Used by the HTTP driver and by fixture tests.
pub fn decode_stream<S, E>(bytes: S, framing: Framing, mut dec: Box<dyn Decoder>) -> impl Stream<Item = Result<StreamEvent>> + Send
where S: Stream<Item = std::result::Result<Bytes, E>> + Send + Unpin + 'static, E: std::fmt::Display + Send + 'static {
    let (tx, rx) = futures::channel::mpsc::unbounded::<Result<StreamEvent>>();
    let fut = async move {
        let emit = |evs: Result<Vec<StreamEvent>>| -> bool {
            match evs {
                Ok(v) => { for e in v { if tx.unbounded_send(Ok(e)).is_err() { return false; } } true }
                Err(e) => { let _ = tx.unbounded_send(Err(e)); false }
            }
        };
        match framing {
            Framing::Sse => {
                let mut es = bytes.eventsource();
                while let Some(item) = es.next().await {
                    match item {
                        Ok(ev) => { if !emit(dec.on_data(&ev.event, &ev.data)) { return; } }
                        Err(e) => { let _ = tx.unbounded_send(Err(ProviderError::Stream(e.to_string()))); return; }
                    }
                }
            }
            Framing::Ndjson => {
                let mut nd = NdjsonSplitter::default();
                let mut bytes = bytes;
                while let Some(chunk) = bytes.next().await {
                    match chunk {
                        Ok(b) => for line in nd.push(&b) { if !emit(dec.on_data("", &line)) { return; } },
                        Err(e) => { let _ = tx.unbounded_send(Err(ProviderError::Stream(e.to_string()))); return; }
                    }
                }
                if let Some(line) = nd.finish() { if !emit(dec.on_data("", &line)) { return; } }
            }
        }
        let _ = emit(Ok(dec.on_end()));
    };
    // Drive the producer lazily together with the consumer.
    let producer = futures::stream::once(fut).filter_map(|_| async { None });
    futures::stream::select(producer, rx)
}

/// Line splitter that is safe across UTF-8 boundaries (bytes are split, not chars).
#[derive(Default)]
pub struct NdjsonSplitter { buf: Vec<u8> }
impl NdjsonSplitter {
    pub fn push(&mut self, b: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(b);
        let mut out = Vec::new();
        while let Some(p) = self.buf.iter().position(|&c| c == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=p).collect();
            let s = String::from_utf8_lossy(&line).trim().to_string();
            if !s.is_empty() { out.push(s); }
        }
        out
    }
    pub fn finish(&mut self) -> Option<String> {
        let s = String::from_utf8_lossy(&std::mem::take(&mut self.buf)).trim().to_string();
        if s.is_empty() { None } else { Some(s) }
    }
}

/// Streaming splitter for `<think>…</think>` in content and for leaked special tokens.
#[derive(Default)]
pub struct ThinkSplitter { pending: String, in_think: bool }
const SPECIAL: &[&str] = &["<|python_tag|>", "<|im_end|>", "<|eot_id|>", "<|im_start|>", "<|end_of_text|>", "<|endoftext|>", "<end_of_turn>"];
impl ThinkSplitter {
    pub fn push(&mut self, s: &str, out: &mut Vec<StreamEvent>) {
        self.pending.push_str(s);
        loop {
            for t in SPECIAL { if self.pending.contains(t) { self.pending = self.pending.replace(t, ""); } }
            let tag = if self.in_think { "</think>" } else { "<think>" };
            if let Some(p) = self.pending.find(tag) {
                let before: String = self.pending[..p].to_string();
                self.emit(before, out);
                self.pending.drain(..p + tag.len());
                self.in_think = !self.in_think;
                continue;
            }
            // hold back a tail that could be the start of a tag/special token
            let mut hold = 0;
            for cand in SPECIAL.iter().chain([tag].iter()) {
                for k in (1..cand.len()).rev() {
                    if k <= self.pending.len() && self.pending.is_char_boundary(self.pending.len() - k)
                        && cand.starts_with(&self.pending[self.pending.len() - k..]) { hold = hold.max(k); break; }
                }
            }
            let cut = self.pending.len() - hold;
            let head: String = self.pending[..cut].to_string();
            self.pending.drain(..cut);
            self.emit(head, out);
            break;
        }
    }
    pub fn flush(&mut self, out: &mut Vec<StreamEvent>) { let p = std::mem::take(&mut self.pending); self.emit(p, out); }
    fn emit(&self, s: String, out: &mut Vec<StreamEvent>) {
        if s.is_empty() { return; }
        out.push(if self.in_think { StreamEvent::ThinkingDelta(s) } else { StreamEvent::TextDelta(s) });
    }
}
