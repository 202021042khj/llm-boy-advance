//! Provider layer (spec §10.4).
pub mod accumulator;
pub mod anthropic;
pub mod errors;
pub mod gemini;
pub mod http;
pub mod mock;
pub mod ollama;
pub mod openai_compat;
pub mod sse;
pub mod types;
pub mod wire;

use crate::security::secrets::SecretStore;
use errors::*;
use futures::stream::BoxStream;
use futures::StreamExt;
use secrecy::ExposeSecret;
use serde_json::Value;
use sse::{Decoder, Framing};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use types::*;

pub fn decoder_for(style: ApiStyle) -> (Framing, Box<dyn Decoder>) {
    match style {
        ApiStyle::OpenAiCompat => (Framing::Sse, Box::new(openai_compat::OpenAiDecoder::new())),
        ApiStyle::Ollama => (Framing::Ndjson, Box::new(ollama::OllamaDecoder::new())),
        ApiStyle::Anthropic => (Framing::Sse, Box::new(anthropic::AnthropicDecoder::new())),
        ApiStyle::Gemini => (Framing::Sse, Box::new(gemini::GeminiDecoder::new())),
    }
}

/// One configured endpoint (local server, cloud provider, or custom).
#[derive(Clone)]
pub struct HttpProvider {
    pub id: String,
    pub style: ApiStyle,
    pub base: url::Url,
    /// Keychain account holding the key (e.g. `provider:openai`); None for keyless local servers.
    pub key_account: Option<String>,
    pub allow_insecure_key: bool,
    pub cloud: bool,
    pub timeouts: http::Timeouts,
    client: reqwest::Client,
    secrets: Arc<dyn SecretStore>,
}

impl HttpProvider {
    pub fn new(id: &str, style: ApiStyle, base: &str, key_account: Option<&str>, secrets: Arc<dyn SecretStore>) -> Self {
        let t = http::Timeouts::default();
        let base = url::Url::parse(base).expect("base url");
        let cloud = !http::is_loopback_url(&base);
        HttpProvider { id: id.into(), style, base, key_account: key_account.map(String::from), allow_insecure_key: false, cloud,
            timeouts: t, client: http::client(&t), secrets }
    }
    pub fn anthropic(s: Arc<dyn SecretStore>) -> Self { Self::new("anthropic", ApiStyle::Anthropic, "https://api.anthropic.com/", Some("provider:anthropic"), s) }
    pub fn openai(s: Arc<dyn SecretStore>) -> Self { Self::new("openai", ApiStyle::OpenAiCompat, "https://api.openai.com/", Some("provider:openai"), s) }
    pub fn gemini(s: Arc<dyn SecretStore>) -> Self { Self::new("gemini", ApiStyle::Gemini, "https://generativelanguage.googleapis.com/", Some("provider:gemini"), s) }

    fn join(&self, path: &str) -> url::Url {
        let mut b = self.base.clone();
        if !b.path().ends_with('/') { let p = format!("{}/", b.path()); b.set_path(&p); }
        b.join(path.trim_start_matches('/')).expect("join")
    }

    fn authed(&self, rb: reqwest::RequestBuilder) -> Result<reqwest::RequestBuilder> {
        let Some(acct) = &self.key_account else { return Ok(rb) };
        let Some(key) = self.secrets.get(acct) else { return if self.cloud { Err(ProviderError::NoKey) } else { Ok(rb) } };
        if !http::key_transport_allowed(&self.base, self.allow_insecure_key) { return Err(ProviderError::Policy("key over plain http".into())); }
        let k = key.expose_secret();
        let hv = |v: String| { let mut h = reqwest::header::HeaderValue::from_str(&v).map_err(|_| ProviderError::Policy("bad key".into()))?; h.set_sensitive(true); Ok::<_, ProviderError>(h) };
        Ok(match self.style {
            ApiStyle::Anthropic => rb.header("x-api-key", hv(k.to_string())?).header("anthropic-version", "2023-06-01"),
            ApiStyle::Gemini => rb.header("x-goog-api-key", hv(k.to_string())?),
            _ => rb.header(reqwest::header::AUTHORIZATION, hv(format!("Bearer {k}"))?),
        })
        // `key` (SecretString) dropped here → zeroized
    }

    pub async fn list_models(&self) -> Result<Vec<ModelInfo>> {
        let path = match self.style { ApiStyle::Ollama => "api/tags", ApiStyle::Gemini => "v1beta/models", _ => "v1/models" };
        let rb = self.authed(self.client.get(self.join(path)).timeout(std::time::Duration::from_secs(30)))?;
        let v: Value = http::send_with_retry(rb).await?.json().await.map_err(|e| ProviderError::Stream(e.to_string()))?;
        if self.id == "openai" { return Ok(openai_cloud_models(&v)); }
        Ok(parse_models(self.style, &v))
    }

    pub async fn stream(&self, req: ChatRequest, cancel: CancellationToken) -> Result<BoxStream<'static, Result<StreamEvent>>> {
        let (url, body) = match self.style {
            ApiStyle::OpenAiCompat => (self.join("v1/chat/completions"), openai_compat::build_body(&req, self.cloud)),
            ApiStyle::Ollama => (self.join("api/chat"), ollama::build_body(&req)),
            ApiStyle::Anthropic => (self.join("v1/messages"), anthropic::build_body(&req)),
            ApiStyle::Gemini => (self.join(&format!("v1beta/models/{}:streamGenerateContent?alt=sse", req.model)), gemini::build_body(&req)),
        };
        let rb = self.authed(self.client.post(url).json(&body))?;
        let resp = tokio::select! {
            r = tokio::time::timeout(self.timeouts.first_token, http::send_with_retry(rb)) => r.map_err(|_| ProviderError::Timeout)??,
            _ = cancel.cancelled() => return Ok(futures::stream::iter(vec![Ok(StreamEvent::Done(StopReason::Cancelled))]).boxed()),
        };
        let (framing, dec) = decoder_for(self.style);
        let inner = sse::decode_stream(resp.bytes_stream().boxed(), framing, dec).boxed();
        Ok(guard_stream(inner, cancel, self.timeouts))
    }
}

/// Applies first-token / stall timeouts and cancellation to an event stream.
pub fn guard_stream(inner: BoxStream<'static, Result<StreamEvent>>, cancel: CancellationToken, t: http::Timeouts) -> BoxStream<'static, Result<StreamEvent>> {
    futures::stream::unfold((inner, cancel, true, false), move |(mut s, c, first, ended)| async move {
        if ended { return None; }
        let limit = if first { t.first_token } else { t.stall };
        tokio::select! {
            _ = c.cancelled() => Some((Ok(StreamEvent::Done(StopReason::Cancelled)), (s, c, false, true))), // drop → connection closed
            r = tokio::time::timeout(limit, s.next()) => match r {
                Err(_) => Some((Err(if first { ProviderError::Timeout } else { ProviderError::Stall }), (s, c, false, true))),
                Ok(None) => None,
                Ok(Some(ev)) => { let end = ev.is_err(); Some((ev, (s, c, false, end))) }
            }
        }
    }).boxed()
}

/// Gemini also serves speech, image, music, transcription and robotics models through
/// generateContent, so the method list alone lets them into a chat model list. They answer
/// a text chat with an error or with no text; leave them out by name.
pub fn gemini_chat_model(id: &str) -> bool {
    const NOT_CHAT: &[&str] = &["tts", "image", "lyria", "nano-banana", "transcribe", "robotics", "computer-use", "embedding", "aqa", "veo", "imagen"];
    !NOT_CHAT.iter().any(|k| id.contains(k))
}

/// api.openai.com lists every model of the account (100+): images, speech, embeddings,
/// moderation, realtime and legacy completion models next to the chat ones. Keep the chat
/// models, newest first (`created`), so the ROM list starts with the useful ones. Local
/// OpenAI-compatible servers are not filtered: their names are whatever the user loaded.
pub fn openai_chat_model(id: &str) -> bool {
    const NOT_CHAT: &[&str] = &["image", "dall-e", "tts", "whisper", "transcribe", "embedding", "moderation",
        "realtime", "audio", "search", "babbage", "davinci", "sora", "codex-mini", "computer-use", "instruct"];
    !NOT_CHAT.iter().any(|k| id.contains(k))
}

pub fn openai_cloud_models(v: &Value) -> Vec<ModelInfo> {
    let mut rows: Vec<(u64, String)> = v["data"].as_array().into_iter().flatten()
        .filter_map(|m| Some((m["created"].as_u64().unwrap_or(0), m["id"].as_str()?.to_string())))
        .filter(|(_, id)| !id.is_empty() && openai_chat_model(id)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    rows.into_iter().map(|(_, id)| ModelInfo { id, ctx: None, size: None }).collect()
}

pub fn parse_models(style: ApiStyle, v: &Value) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    match style {
        ApiStyle::Ollama => for m in v["models"].as_array().into_iter().flatten() {
            out.push(ModelInfo { id: m["name"].as_str().unwrap_or("").into(), ctx: None,
                size: m["details"]["parameter_size"].as_str().map(|p| format!("{} {}", p, m["details"]["quantization_level"].as_str().unwrap_or("")).trim().to_string()) });
        },
        ApiStyle::Gemini => for m in v["models"].as_array().into_iter().flatten() {
            let ok = m["supportedGenerationMethods"].as_array().map(|a| a.iter().any(|x| x == "generateContent")).unwrap_or(false);
            let id = m["name"].as_str().unwrap_or("").trim_start_matches("models/");
            if ok && gemini_chat_model(id) { out.push(ModelInfo { id: m["name"].as_str().unwrap_or("").trim_start_matches("models/").into(), ctx: m["inputTokenLimit"].as_u64().map(|x| x as u32), size: None }); }
        },
        _ => for m in v["data"].as_array().into_iter().flatten() {
            out.push(ModelInfo { id: m["id"].as_str().unwrap_or("").into(), ctx: m["max_model_len"].as_u64().or(m["context_length"].as_u64()).map(|x| x as u32), size: None });
        },
    }
    out.retain(|m| !m.id.is_empty());
    out
}

/// Provider trait (spec §10.4.1).
#[async_trait::async_trait]
pub trait ChatProvider: Send + Sync {
    fn id(&self) -> &str;
    async fn list_models(&self) -> Result<Vec<ModelInfo>>;
    async fn stream(&self, req: ChatRequest, cancel: CancellationToken) -> Result<BoxStream<'static, Result<StreamEvent>>>;
}

#[async_trait::async_trait]
impl ChatProvider for HttpProvider {
    fn id(&self) -> &str { &self.id }
    async fn list_models(&self) -> Result<Vec<ModelInfo>> { HttpProvider::list_models(self).await }
    async fn stream(&self, req: ChatRequest, cancel: CancellationToken) -> Result<BoxStream<'static, Result<StreamEvent>>> { HttpProvider::stream(self, req, cancel).await }
}

#[cfg(test)]
mod gemini_list_tests {
    use super::*;
    #[test]
    fn non_chat_gemini_models_are_hidden() {
        let names = ["gemini-3.5-flash", "gemini-flash-latest", "gemma-4-31b-it", "gemini-3.1-pro-preview-customtools",
            "gemini-2.5-flash-preview-tts", "gemini-3-pro-image", "nano-banana-pro-preview", "lyria-4",
            "gemini-3.5-transcribe", "gemini-robotics-er-2-preview", "gemini-2.5-computer-use-preview-10-2025"];
        let v = serde_json::json!({"models": names.iter().map(|n| serde_json::json!({"name": format!("models/{n}"), "supportedGenerationMethods": ["generateContent"]})).collect::<Vec<_>>()});
        let ids: Vec<String> = parse_models(ApiStyle::Gemini, &v).into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["gemini-3.5-flash", "gemini-flash-latest", "gemma-4-31b-it", "gemini-3.1-pro-preview-customtools"]);
    }
}

#[cfg(test)]
mod openai_list_tests {
    use super::*;
    #[test]
    fn openai_cloud_list_keeps_chat_models_newest_first() {
        let rows = [("gpt-4o", 10), ("gpt-5.2", 30), ("dall-e-3", 40), ("gpt-image-1", 41), ("tts-1-hd", 5),
            ("whisper-1", 6), ("text-embedding-3-large", 7), ("omni-moderation-latest", 8), ("gpt-4o-realtime-preview", 9),
            ("gpt-4o-mini-transcribe", 11), ("gpt-4o-audio-preview", 12), ("davinci-002", 1), ("gpt-3.5-turbo-instruct", 2), ("o4-mini", 20)];
        let v = serde_json::json!({"data": rows.iter().map(|(id, c)| serde_json::json!({"id": id, "created": c})).collect::<Vec<_>>()});
        let ids: Vec<String> = openai_cloud_models(&v).into_iter().map(|m| m.id).collect();
        assert_eq!(ids, ["gpt-5.2", "o4-mini", "gpt-4o"]);
    }
}
