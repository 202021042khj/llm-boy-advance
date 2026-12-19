//! Adapter-independent stream accumulator (spec §10.4.1).
//! Merges fragments by `index`; falls back to `id`, then to slot 0. If no
//! `ToolCallDone` arrives, the joined argument string is parsed at finish.
use super::types::*;
use serde_json::{Map, Value};

#[derive(Debug, Default, Clone)]
struct Slot { key: u32, id: Option<String>, name: Option<String>, args_str: String, args_obj: Option<Value>, meta: Option<Value> }

#[derive(Debug, Clone, PartialEq)]
pub struct Completed {
    pub text: String,
    pub thinking: String,
    pub parts: Vec<Part>,
    pub stop: StopReason,
    pub usage: (Option<u32>, Option<u32>),
    /// true when the stream ended without an explicit Done (e.g. missing `[DONE]`).
    pub implicit_end: bool,
}

#[derive(Debug, Default)]
pub struct Accumulator {
    turn: u32,
    text: String,
    thinking: String,
    thinking_meta: Vec<Value>,
    slots: Vec<Slot>,
    stop: Option<StopReason>,
    usage: (Option<u32>, Option<u32>),
}

impl Accumulator {
    pub fn new(turn: u32) -> Self { Accumulator { turn, ..Default::default() } }

    fn slot(&mut self, index: Option<u32>, id: &Option<String>, complete: bool) -> &mut Slot {
        let pos = if let Some(i) = index {
            self.slots.iter().position(|s| s.key == i)
        } else if let Some(id) = id {
            self.slots.iter().position(|s| s.id.as_deref() == Some(id))
        } else if complete {
            None // complete calls without index/id are distinct calls
        } else {
            self.slots.iter().position(|s| s.key == 0).or_else(|| if self.slots.is_empty() { None } else { Some(self.slots.len() - 1) })
        };
        match pos {
            Some(p) => &mut self.slots[p],
            None => {
                let key = index.unwrap_or_else(|| self.slots.iter().map(|s| s.key + 1).max().unwrap_or(0));
                self.slots.push(Slot { key, ..Default::default() });
                self.slots.last_mut().unwrap()
            }
        }
    }

    pub fn push(&mut self, ev: StreamEvent) {
        match ev {
            StreamEvent::TextDelta(t) => self.text.push_str(&t),
            StreamEvent::ThinkingDelta(t) => self.thinking.push_str(&t),
            StreamEvent::ThinkingMeta(v) => self.thinking_meta.push(v),
            StreamEvent::ToolCallStart { index, id, name } => {
                let s = self.slot(index, &id, false);
                if id.is_some() { s.id = id; } // repeated id: overwrite, never concatenate
                if s.name.is_none() { s.name = name; } // name keeps first value
            }
            StreamEvent::ToolCallArgsDelta { index, id, fragment } => {
                let s = self.slot(index, &id, false);
                if id.is_some() && s.id.is_none() { s.id = id; }
                s.args_str.push_str(&fragment);
            }
            StreamEvent::ToolCallDone { index, id, name, args, meta } => {
                let s = self.slot(index, &id, true);
                if id.is_some() { s.id = id; }
                if s.name.is_none() { s.name = Some(name); }
                match args {
                    Value::String(st) => { s.args_str = st; s.args_obj = None; }
                    other => s.args_obj = Some(other),
                }
                if meta.is_some() { s.meta = merge(s.meta.take(), meta); }
            }
            StreamEvent::ToolCallMeta { index, id, meta } => {
                let s = self.slot(index, &id, false);
                s.meta = merge(s.meta.take(), Some(meta));
            }
            StreamEvent::Usage { input, output, .. } => {
                if input.is_some() { self.usage.0 = input; }
                if output.is_some() { self.usage.1 = output; }
            }
            StreamEvent::Done(r) => { if self.stop.is_none() || r != StopReason::EndTurn { self.stop = Some(r); } }
        }
    }

    pub fn finish(self) -> Completed {
        let implicit_end = self.stop.is_none();
        let mut parts = Vec::new();
        for m in &self.thinking_meta {
            let text = m.get("thinking").and_then(|v| v.as_str()).unwrap_or("").to_string();
            parts.push(Part::Thinking { text, provider_meta: m.clone() });
        }
        if !self.text.is_empty() { parts.push(Part::Text(self.text.clone())); }
        let mut malformed = false;
        let mut slots = self.slots.clone();
        slots.sort_by_key(|s| s.key);
        for (i, s) in slots.into_iter().enumerate() {
            let args = match s.args_obj {
                Some(v) => v,
                None if s.args_str.trim().is_empty() => Value::Object(Map::new()),
                None => match serde_json::from_str::<Value>(&s.args_str) {
                    Ok(v) => v,
                    Err(_) => { malformed = true; Value::String(s.args_str.clone()) }
                },
            };
            let id = s.id.filter(|x| !x.is_empty()).unwrap_or_else(|| format!("call_{}_{}", self.turn, i));
            parts.push(Part::ToolCall { id, name: s.name.unwrap_or_default(), args, provider_meta: s.meta });
        }
        let has_calls = parts.iter().any(|p| matches!(p, Part::ToolCall { .. }));
        let mut stop = self.stop.unwrap_or(StopReason::EndTurn);
        if has_calls && stop == StopReason::EndTurn { stop = StopReason::ToolUse; }
        if malformed { stop = StopReason::MalformedToolCall; }
        Completed { text: self.text, thinking: self.thinking, parts, stop, usage: self.usage, implicit_end }
    }
}

fn merge(a: Option<Value>, b: Option<Value>) -> Option<Value> {
    match (a, b) {
        (Some(Value::Object(mut x)), Some(Value::Object(y))) => { for (k, v) in y { x.insert(k, v); } Some(Value::Object(x)) }
        (a, None) => a,
        (_, b) => b,
    }
}
