//! Server fingerprints (spec §10.11.1). The runner kind comes from the response, not the port.
use super::{Discovered, ServerKind, PROBE_TIMEOUT};
use crate::providers::{parse_models, types::ApiStyle};
use serde_json::Value;
use std::net::SocketAddr;

async fn get(c: &reqwest::Client, base: &str, path: &str) -> Option<(u16, Option<String>, Value)> {
    let r = c.get(format!("{base}{path}")).send().await.ok()?;
    let st = r.status().as_u16();
    let server = r.headers().get("server").and_then(|v| v.to_str().ok()).map(String::from);
    let v = r.json::<Value>().await.unwrap_or(Value::Null);
    Some((st, server, v))
}

pub async fn probe(c: &reqwest::Client, addr: SocketAddr) -> Option<Discovered> {
    // Fast fail for closed ports: plain TCP connect bounded by the probe timeout.
    tokio::time::timeout(PROBE_TIMEOUT, tokio::net::TcpStream::connect(addr)).await.ok()?.ok()?;
    let base = match addr { SocketAddr::V4(a) => format!("http://{}:{}/", a.ip(), a.port()), SocketAddr::V6(a) => format!("http://[{}]:{}/", a.ip(), a.port()) };
    let port = addr.port();
    let mk = |kind, version: Option<String>| Discovered { kind, base_url: base.clone(), port, version, needs_key: false, models: vec![], default_model: None };

    // Ollama
    if let Some((200, _, v)) = get(c, &base, "api/version").await {
        if let Some(ver) = v["version"].as_str() {
            let mut d = mk(ServerKind::Ollama, Some(ver.into()));
            if let Some((200, _, t)) = get(c, &base, "api/tags").await { d.models = parse_models(ApiStyle::Ollama, &t); }
            return Some(d);
        }
    }
    // oMLX: unauthenticated /health with an `engine_pool` object
    if let Some((200, _, v)) = get(c, &base, "health").await {
        if v.get("engine_pool").is_some() {
            let mut d = mk(ServerKind::Omlx, None);
            d.default_model = v["default_model"].as_str().map(String::from);
            fill_openai_models(c, &base, &mut d).await;
            return Some(d);
        }
    }
    // LM Studio
    if let Some((200, _, v)) = get(c, &base, "api/v0/models").await {
        if v["data"].is_array() {
            let mut d = mk(ServerKind::LmStudio, None);
            fill_openai_models(c, &base, &mut d).await;
            return Some(d);
        }
    }
    // llama.cpp
    if let Some((200, _, v)) = get(c, &base, "props").await {
        if v.get("default_generation_settings").is_some() {
            let mut d = mk(ServerKind::LlamaCpp, None);
            fill_openai_models(c, &base, &mut d).await;
            return Some(d);
        }
    }
    // KoboldCpp
    if let Some((200, _, v)) = get(c, &base, "api/extra/version").await {
        if v["result"] == "KoboldCpp" { return Some(mk(ServerKind::KoboldCpp, v["version"].as_str().map(String::from))); }
    }
    // vLLM / generic OpenAI-compatible
    let mut d = mk(ServerKind::Generic, None);
    let (st, _server, v) = get(c, &base, "v1/models").await?;
    match st {
        200 if v["data"].is_array() => {
            if v["data"].as_array().unwrap().iter().any(|m| m["owned_by"] == "vllm") {
                d.kind = ServerKind::Vllm;
                if let Some((200, _, ver)) = get(c, &base, "version").await { d.version = ver["version"].as_str().map(String::from); }
            }
            d.models = parse_models(ApiStyle::OpenAiCompat, &v);
            Some(d)
        }
        401 | 403 => { d.needs_key = true; Some(d) }
        _ => None,
    }
}

async fn fill_openai_models(c: &reqwest::Client, base: &str, d: &mut Discovered) {
    match get(c, base, "v1/models").await {
        Some((200, _, v)) => d.models = parse_models(ApiStyle::OpenAiCompat, &v),
        Some((401 | 403, _, _)) => d.needs_key = true,
        _ => {}
    }
}
