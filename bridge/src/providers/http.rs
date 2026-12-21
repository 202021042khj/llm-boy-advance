//! reqwest clients, timeouts and the retry policy (spec §10.4.1).
//! connect 10s, first token 120s (E:TIMEOUT), stall 60s (E:STALL). Thinking models
//! (Gemini 3, o-series, Claude with thinking) can stay silent for a minute on a busy free
//! tier, and B on the GBA stops a turn at any time, so the limits only catch dead servers.
//! Retries only on
//! connect failures and 429/503 (Retry-After honoured), max 3, exponential backoff;
//! never after the stream started.
use super::errors::*;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
pub struct Timeouts { pub connect: Duration, pub first_token: Duration, pub stall: Duration }
impl Default for Timeouts {
    fn default() -> Self { Timeouts { connect: Duration::from_secs(10), first_token: Duration::from_secs(120), stall: Duration::from_secs(60) } }
}

pub fn client(t: &Timeouts) -> reqwest::Client {
    reqwest::Client::builder().connect_timeout(t.connect).redirect(reqwest::redirect::Policy::none())
        .no_proxy().build().expect("reqwest client")
}

pub fn is_loopback_url(u: &url::Url) -> bool {
    match u.host() {
        Some(url::Host::Ipv4(a)) => a.is_loopback(),
        Some(url::Host::Ipv6(a)) => a.is_loopback(),
        Some(url::Host::Domain(d)) => d.eq_ignore_ascii_case("localhost"),
        None => false,
    }
}

/// Keys are never sent over plain http to a non-loopback host unless explicitly allowed.
pub fn key_transport_allowed(u: &url::Url, allow_insecure: bool) -> bool {
    u.scheme() == "https" || is_loopback_url(u) || allow_insecure
}

pub async fn send_with_retry(rb: reqwest::RequestBuilder) -> Result<reqwest::Response> {
    let mut delay = Duration::from_millis(500);
    for attempt in 0..=3 {
        let req = rb.try_clone().expect("cloneable request");
        match req.send().await {
            Ok(r) if (r.status().as_u16() == 429 || r.status().as_u16() == 503) && attempt < 3 => {
                let ra = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|s| s.parse::<u64>().ok())
                    .map(Duration::from_secs).unwrap_or(delay);
                tokio::time::sleep(ra.min(Duration::from_secs(30))).await;
            }
            Ok(r) if r.status().is_success() => return Ok(r),
            Ok(r) => {
                let st = r.status().as_u16();
                let body = r.text().await.unwrap_or_default();
                return Err(match classify(st, &body) { ErrorClass::Auth => ProviderError::Auth, ErrorClass::Rate => ProviderError::Rate, c => ProviderError::Http(c, st, super::errors::body_message(&body)) });
            }
            Err(e) if e.is_connect() && attempt < 3 => tokio::time::sleep(delay).await,
            Err(e) if e.is_timeout() => return Err(ProviderError::Timeout),
            Err(e) => return Err(ProviderError::Connect(strip_url(&e))),
        }
        delay *= 2;
    }
    Err(ProviderError::Connect("retries exhausted".into()))
}

/// reqwest errors embed the URL; URLs never carry keys here, but keep messages short.
fn strip_url(e: &reqwest::Error) -> String { e.without_url_ref().to_string() }

trait WithoutUrl { fn without_url_ref(&self) -> String; }
impl WithoutUrl for reqwest::Error {
    fn without_url_ref(&self) -> String {
        if self.is_connect() { "connection refused".into() } else if self.is_timeout() { "timeout".into() } else { "request error".into() }
    }
}
