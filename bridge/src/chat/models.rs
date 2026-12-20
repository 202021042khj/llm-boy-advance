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
    /// Provider host:port shown on the ROM model card ("127.0.0.1:8000"); empty for cloud.
    pub addr: String,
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
/// "http://127.0.0.1:8000/v1" -> "127.0.0.1:8000" (empty when the URL does not parse).
pub fn host_port(base: &str) -> String {
    let Ok(u) = url::Url::parse(base) else { return String::new() };
    let host = u.host_str().unwrap_or("");
    match u.port_or_known_default() { Some(p) if !host.is_empty() => format!("{host}:{p}"), _ => host.to_string() }
}

/// Size / quantisation hint from a model id when the server reports none:
/// "Qwen2.5-Coder-3B-4bit" -> "3B · 4bit", "gemma-4-e4b-it-4bit" -> "e4b · 4bit", "llama3.2:3b" -> "3b".
pub fn size_hint(id: &str) -> Option<String> {
    let last = id.rsplit('/').next().unwrap_or(id);
    let mut params: Option<&str> = None;
    let mut quant: Option<&str> = None;
    for t in last.split(|c: char| c == '-' || c == '_' || c == ':' || c == ' ') {
        let l = t.to_ascii_lowercase();
        let num = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.') && s.chars().next().unwrap().is_ascii_digit();
        let is_param = (l.ends_with('b') || l.ends_with('m')) && { let body = &l[..l.len() - 1]; num(body) || (body.starts_with('e') && num(&body[1..])) };
        let is_quant = (l.ends_with("bit") && num(&l[..l.len() - 3])) || (l.starts_with('q') && l.len() >= 2 && l.as_bytes()[1].is_ascii_digit())
            || l == "fp16" || l == "bf16" || l == "fp8";
        if is_param && params.is_none() { params = Some(t); } else if is_quant && quant.is_none() { quant = Some(t); }
    }
    match (params, quant) {
        (Some(p), Some(q)) => Some(format!("{p} \u{b7} {q}")),
        (Some(p), None) => Some(p.to_string()),
        (None, Some(q)) => Some(q.to_string()),
        _ => None,
    }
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
    // M5 (LBA_MOCK_AGENT=1): scripted agent model for scripts/test-m5-live.sh --mock:
    // read_file hello.txt → edit_file (asks for approval) → final text.
    // M7 (LBA_MOCK_SOAK=1): soak model for scripts/test-m7-soak.sh. Every turn: read_file →
    // edit_file (approval) → a long streamed answer; the script repeats forever.
    if std::env::var_os("LBA_MOCK_SOAK").is_some() {
        use crate::providers::mock::MockProvider;
        let text = "소크 테스트 응답입니다. 스트리밍과 에이전트 도구를 계속 돌립니다. Soak test reply: streaming text while the agent keeps working. \
                    ソークテストの応答です。".repeat(4);
        let mut p = MockProvider::scripted(vec![
            MockProvider::call("s1", "read_file", serde_json::json!({"path": "hello.txt"})),
            MockProvider::call("s2", "edit_file", serde_json::json!({"path": "hello.txt", "old_string": "hello", "new_string": "hullo"})),
            MockProvider::say_chunked(&text, 6),
            MockProvider::call("s3", "read_file", serde_json::json!({"path": "hello.txt"})),
            MockProvider::call("s4", "edit_file", serde_json::json!({"path": "hello.txt", "old_string": "hullo", "new_string": "hello"})),
            MockProvider::say_chunked(&text, 6),
        ]);
        p.cycle = true;
        p.delay = std::time::Duration::from_millis(40);
        push(ModelEntry { model_id: 0, name: "mock-soak (test)".into(), detail: "scripted soak".into(), endpoint: "mock".into(), addr: String::new(),
            runtime: 7, flags: F_LOCAL | F_ONLINE, provider: Some(Arc::new(p)), local: true }, &mut out);
    } else if std::env::var_os("LBA_MOCK_AGENT").is_some() {
        use crate::providers::mock::MockProvider;
        let p = MockProvider::scripted(vec![
            MockProvider::call("m1", "read_file", serde_json::json!({"path": "hello.txt"})),
            MockProvider::call("m2", "edit_file", serde_json::json!({"path": "hello.txt", "old_string": "hello", "new_string": "hello from the agent"})),
            MockProvider::say("Edited hello.txt."),
        ]);
        push(ModelEntry { model_id: 0, name: "mock-agent (test)".into(), detail: "scripted tools".into(), endpoint: "mock".into(), addr: String::new(),
            runtime: 7, flags: F_LOCAL | F_ONLINE, provider: Some(Arc::new(p)), local: true }, &mut out);
    } else if std::env::var_os("LBA_MOCK_MODEL").is_some() {
        let text = "안녕하세요! 저는 테스트용 모의 모델입니다. Hello from the mock model; this reply streams in small chunks. \
                    こんにちは、これはストリーミングのテストです。".repeat(8);
        push(ModelEntry { model_id: 0, name: "mock-stream (test)".into(), detail: "scripted".into(), endpoint: "mock".into(), addr: String::new(),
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
                endpoint: label, addr: host_port(&d.base_url), runtime: rt_of(&d.kind), flags: F_LOCAL | F_NO_KEY, provider: None, local: true }, &mut out);
            continue;
        }
        let p = Arc::new(HttpProvider::new(&label, d.kind.style(), &d.base_url, acct.as_deref(), secrets.clone()));
        let models = if d.models.is_empty() { p.list_models().await.unwrap_or_default() } else { d.models.clone() };
        for m in models {
            let detail = m.size.clone().or_else(|| size_hint(&m.id)).unwrap_or_else(|| m.ctx.map(|c| format!("ctx {}k", c / 1024)).unwrap_or_default());
            push(ModelEntry { model_id: 0, detail, addr: host_port(&d.base_url),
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
                push(ModelEntry { model_id: 0, detail: size_hint(&m.id).unwrap_or_default(), name: m.id, endpoint: e.name.clone(), addr: host_port(&e.base_url), runtime: runtime::OTHER,
                    flags: (if local { F_LOCAL } else { F_CLOUD }) | F_ONLINE, provider: Some(p.clone()), local }, &mut out);
            },
            Err(_) => push(ModelEntry { model_id: 0, name: format!("({}) offline", e.name), detail: String::new(), endpoint: e.name.clone(), addr: host_port(&e.base_url),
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
            push(ModelEntry { model_id: 0, name: format!("({label}) add a key on desktop"), detail: String::new(), endpoint: label.into(), addr: String::new(), runtime: rt,
                flags: F_CLOUD | F_NO_KEY, provider: None, local: false }, &mut out);
            continue;
        }
        let p = Arc::new(mk(secrets.clone()));
        match p.list_models().await {
            Ok(ms) => for m in ms {
                push(ModelEntry { model_id: 0, name: m.id, detail: m.ctx.map(|c| format!("ctx {}k", c / 1000)).unwrap_or_default(), endpoint: label.into(), addr: String::new(),
                    runtime: rt, flags: F_CLOUD | F_ONLINE, provider: Some(p.clone()), local: false }, &mut out);
            },
            Err(e) => push(ModelEntry { model_id: 0, name: format!("({label}) {e}"), detail: String::new(), endpoint: label.into(), addr: String::new(), runtime: rt,
                flags: F_CLOUD, provider: None, local: false }, &mut out),
        }
    }
    out
}
