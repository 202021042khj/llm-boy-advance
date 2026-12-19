//! Common provider types (spec §10.4.1).
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role { System, User, Assistant, Tool }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Part {
    Text(String),
    /// Raw provider block kept verbatim (signatures included) for round trips.
    Thinking { text: String, provider_meta: Value },
    ToolCall { id: String, name: String, args: Value, provider_meta: Option<Value> },
    ToolResult { call_id: String, name: String, content: String, is_error: bool },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Message { pub role: Role, pub parts: Vec<Part> }

impl Message {
    pub fn text(role: Role, t: impl Into<String>) -> Self { Message { role, parts: vec![Part::Text(t.into())] } }
    pub fn joined_text(&self) -> String {
        self.parts.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None }).collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum StopReason { EndTurn, ToolUse, MaxTokens, StopSequence, Safety, MalformedToolCall, Cancelled, Other(String) }

#[derive(Debug, Clone, PartialEq)]
pub enum StreamEvent {
    TextDelta(String),
    ThinkingDelta(String),
    /// Opaque thinking block to round-trip (Anthropic signature / redacted thinking).
    ThinkingMeta(Value),
    ToolCallStart { index: Option<u32>, id: Option<String>, name: Option<String> },
    ToolCallArgsDelta { index: Option<u32>, id: Option<String>, fragment: String },
    /// Complete call (Ollama/Gemini/object args); `args` may be a string to be parsed later.
    ToolCallDone { index: Option<u32>, id: Option<String>, name: String, args: Value, meta: Option<Value> },
    /// Extra provider metadata to keep on the call at `index` (e.g. Gemini-over-OpenAI extra_content).
    ToolCallMeta { index: Option<u32>, id: Option<String>, meta: Value },
    Usage { input: Option<u32>, output: Option<u32>, cached: Option<u32> },
    Done(StopReason),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ToolSupport { Native, NativeLeaky, TextProtocol, Unknown }

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelCaps {
    pub ctx_window: Option<u32>, pub max_output: Option<u32>, pub tools: ToolSupport,
    pub thinking: bool, pub parallel_tools: bool, pub vision: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelInfo { pub id: String, pub ctx: Option<u32>, pub size: Option<String> }

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApiStyle { OpenAiCompat, Ollama, Anthropic, Gemini }

#[derive(Debug, Clone, Default)]
pub struct ChatRequest {
    pub model: String,
    pub system: Option<String>,
    pub messages: Vec<Message>,
    pub max_tokens: Option<u32>,
    pub temperature: Option<f32>,
    pub num_ctx: Option<u32>,
    /// M5: tool definitions (empty = Chat mode: no `tools` field is sent)
    pub tools: Vec<ToolDef>,
    /// M5: stop sequences (text protocol `</tool_call>`)
    pub stop: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ToolDef { pub name: String, pub description: String, pub parameters: serde_json::Value }
