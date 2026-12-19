//! Model registry: discovery (loopback) + configured endpoints + cloud keys (spec §10.11).
use super::config::{norm, BridgeConfig};
use crate::discovery::{self, ServerKind};
use crate::protocol::appmsg::runtime;
use crate::providers::{ChatProvider, HttpProvider};
use crate::security::secrets::SecretStore;
use std::sync::Arc;

#[derive(Clone)]
pub struct ModelEntry {
    pub model_id: u32,
    pub name: String,
    pub detail: String,
    pub endpoint: String,
    pub runtime: u8,
    pub flags: u8,
    pub provider: Option<Arc<dyn ChatProvider>>,
    pub local: bool,
}
pub const F_LOCAL: u8 = 1; pub const F_CLOUD: u8 = 2; pub const F_ONLINE: u8 = 16; pub const F_NO_KEY: u8 = 32;

fn rt_of(k: &ServerKind) -> u8 {
    match k { ServerKind::Ollama => runtime::OLLAMA, ServerKind::LmStudio => runtime::LMSTUDIO, ServerKind::LlamaCpp => runtime::LLAMACPP,
        ServerKind::Vllm => runtime::VLLM, ServerKind::Omlx => runtime::MLX, ServerKind::KoboldCpp => runtime::KOBOLD, ServerKind::Generic => runtime::OTHER }
}
fn port_label(kind: &str, base: &str) -> String {
    let port = url::Url::parse(base).ok().and_then(|u| u.port()).map(|p| format!(" :{p}")).unwrap_or_default();
    format!("{kind}{port}")
}

pub async fn scan(cfg: &BridgeConfig, secrets: Arc<dyn SecretStore>) -> Vec<ModelEntry> {
    let mut out: Vec<ModelEntry> = Vec::new();
    let mut seen_bases: Vec<String> = Vec::new();
    let push = |mut e: ModelEntry, out: &mut Vec<ModelEntry>| { e.model_id = out.len() as u32 + 1; out.push(e); };
    // Headless path test only (LBA_MOCK_MODEL=1): a scripted local "model" that streams a fixed
    // ko/en/ja text in small chunks. Never enabled unless the env var is set.
    if std::env::var_os("LBA_MOCK_MODEL").is_some() {
        let text = "안녕하세요! 저는 테스트용 모의 모델입니다. Hello from the mock model; this reply streams in small chunks. \
                    こんにちは、これはストリーミングのテストです。".repeat(8);
        push(ModelEntry { model_id: 0, name: "mock-stream (test)".into(), detail: "scripted".into(), endpoint: "mock".into(),
            runtime: 7, flags: F_LOCAL | F_ONLINE, provider: Some(Arc::new(crate::providers::mock::MockProvider::text(&text, 6, 60))), local: true }, &mut out);
    }
    for d in discovery::discover(&discovery::default_targets()).await {
        seen_bases.push(norm(&d.base_url));
        let ep = cfg.endpoint_for_base(&d.base_url).cloned();
        let label = port_label(d.kind.label(), &d.base_url);
        let acct = ep.as_ref().map(|e| format!("endpoint:{}", e.id));
        let has_key = acct.as_ref().map(|a| secrets.status(a).key_set).unwrap_or(false);
        if d.needs_key && !has_key {
            push(ModelEntry { model_id: 0, name: format!("({}) add a key on desktop", d.kind.label()), detail: d.default_model.clone().unwrap_or_default(),
                endpoint: label, runtime: rt_of(&d.kind), flags: F_LOCAL | F_NO_KEY, provider: None, local: true }, &mut out);
            continue;
        }
        let p = Arc::new(HttpProvider::new(&label, d.kind.style(), &d.base_url, acct.as_deref(), secrets.clone()));
        let models = if d.models.is_empty() { p.list_models().await.unwrap_or_default() } else { d.models.clone() };
        for m in models {
            push(ModelEntry { model_id: 0, detail: m.size.clone().unwrap_or_else(|| m.ctx.map(|c| format!("ctx {}k", c / 1024)).unwrap_or_default()),
                name: m.id, endpoint: label.clone(), runtime: rt_of(&d.kind), flags: F_LOCAL | F_ONLINE, provider: Some(p.clone()), local: true }, &mut out);
        }
    }
    // user-entered endpoints that were not auto-discovered (custom / LAN, only what the user added)
    for e in &cfg.endpoints {
        if seen_bases.contains(&norm(&e.base_url)) { continue; }
        let mut hp = HttpProvider::new(&e.name, e.style, &e.base_url, Some(&format!("endpoint:{}", e.id)), secrets.clone());
        hp.allow_insecure_key = e.allow_insecure_key;
        let p = Arc::new(hp);
        let local = crate::providers::http::is_loopback_url(&p.base);
        match p.list_models().await {
            Ok(ms) => for m in ms {
                push(ModelEntry { model_id: 0, name: m.id, detail: String::new(), endpoint: e.name.clone(), runtime: runtime::OTHER,
                    flags: (if local { F_LOCAL } else { F_CLOUD }) | F_ONLINE, provider: Some(p.clone()), local }, &mut out);
            },
            Err(_) => push(ModelEntry { model_id: 0, name: format!("({}) offline", e.name), detail: String::new(), endpoint: e.name.clone(),
                runtime: runtime::OTHER, flags: if local { F_LOCAL } else { F_CLOUD }, provider: None, local }, &mut out),
        }
    }
    // cloud: list only when a key is in the keychain; model ids are never hard-coded
    for (acct, label, rt, mk) in [
        ("provider:anthropic", "Anthropic", runtime::ANTHROPIC, HttpProvider::anthropic as fn(Arc<dyn SecretStore>) -> HttpProvider),
        ("provider:openai", "OpenAI", runtime::OPENAI, HttpProvider::openai),
        ("provider:gemini", "Gemini", runtime::GEMINI, HttpProvider::gemini),
    ] {
        if !secrets.status(acct).key_set {
            push(ModelEntry { model_id: 0, name: format!("({label}) add a key on desktop"), detail: String::new(), endpoint: label.into(), runtime: rt,
                flags: F_CLOUD | F_NO_KEY, provider: None, local: false }, &mut out);
            continue;
        }
        let p = Arc::new(mk(secrets.clone()));
        match p.list_models().await {
            Ok(ms) => for m in ms {
                push(ModelEntry { model_id: 0, name: m.id, detail: m.ctx.map(|c| format!("ctx {}k", c / 1000)).unwrap_or_default(), endpoint: label.into(),
                    runtime: rt, flags: F_CLOUD | F_ONLINE, provider: Some(p.clone()), local: false }, &mut out);
            },
            Err(e) => push(ModelEntry { model_id: 0, name: format!("({label}) {e}"), detail: String::new(), endpoint: label.into(), runtime: rt,
                flags: F_CLOUD, provider: None, local: false }, &mut out),
        }
    }
    out
}
