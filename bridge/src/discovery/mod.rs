//! Discovery (spec §10.11). Auto-discovery probes loopback only (127.0.0.1, ::1),
//! 300ms per probe, no DNS. Custom endpoints are only those the user entered.
pub mod fingerprint;

use crate::providers::types::{ApiStyle, ModelInfo};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::{Duration, Instant};

pub const PROBE_TIMEOUT: Duration = Duration::from_millis(300);
/// Default port table (spec §10.11.1). oMLX listens on 8000 by default.
pub const DEFAULT_PORTS: &[u16] = &[11434, 1234, 8000, 8080, 1337, 5001, 10240];

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub enum ServerKind { Ollama, LmStudio, Omlx, Vllm, LlamaCpp, KoboldCpp, Generic }

impl ServerKind {
    pub fn style(&self) -> ApiStyle { if *self == ServerKind::Ollama { ApiStyle::Ollama } else { ApiStyle::OpenAiCompat } }
    pub fn label(&self) -> &'static str {
        match self { ServerKind::Ollama => "Ollama", ServerKind::LmStudio => "LM Studio", ServerKind::Omlx => "oMLX", ServerKind::Vllm => "vLLM",
            ServerKind::LlamaCpp => "llama.cpp", ServerKind::KoboldCpp => "KoboldCpp", ServerKind::Generic => "local" }
    }
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Discovered {
    pub kind: ServerKind,
    pub base_url: String,
    pub port: u16,
    pub version: Option<String>,
    /// Server answered 401 on its model list: an endpoint key must be set on desktop.
    pub needs_key: bool,
    pub models: Vec<ModelInfo>,
    pub default_model: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ProbeResult { pub addr: SocketAddr, pub found: Option<Discovered>, pub elapsed: Duration }

/// Loopback-only target list. `OLLAMA_HOST` is added only when it is a loopback address.
pub fn default_targets() -> Vec<SocketAddr> {
    let mut v = Vec::new();
    for &p in DEFAULT_PORTS {
        v.push(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), p));
        v.push(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), p));
    }
    if let Ok(h) = std::env::var("OLLAMA_HOST") {
        let h = h.trim_start_matches("http://");
        if let Ok(sa) = h.parse::<SocketAddr>() { if sa.ip().is_loopback() && !v.contains(&sa) { v.push(sa); } }
    }
    v
}

/// Probe all targets in parallel. Non-loopback targets are rejected (LAN scan = 0).
pub async fn scan(targets: &[SocketAddr]) -> Vec<ProbeResult> {
    let client = reqwest::Client::builder().timeout(PROBE_TIMEOUT).connect_timeout(PROBE_TIMEOUT).no_proxy()
        .redirect(reqwest::redirect::Policy::none()).build().expect("client");
    let futs = targets.iter().filter(|a| a.ip().is_loopback()).map(|&addr| {
        let c = client.clone();
        async move {
            let t0 = Instant::now();
            let found = fingerprint::probe(&c, addr).await;
            ProbeResult { addr, found, elapsed: t0.elapsed() }
        }
    });
    futures::future::join_all(futs).await
}

/// Scan and dedupe (same kind+port on 127.0.0.1 and ::1 → keep IPv4).
pub async fn discover(targets: &[SocketAddr]) -> Vec<Discovered> {
    let mut out: Vec<Discovered> = Vec::new();
    for r in scan(targets).await {
        if let Some(d) = r.found {
            if !out.iter().any(|o| o.port == d.port && o.kind == d.kind) { out.push(d); }
        }
    }
    out
}
