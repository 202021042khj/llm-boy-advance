//! web_fetch executor: GET only, no cookies or auth, manual redirects (≤5) with the policy
//! re-checked on every hop, the connection pinned to the address we checked (no second DNS
//! lookup → no rebinding), 10 s timeout, 2 MB cap, text/html/json only.
use crate::policy::web::{self, WebErr, WebPolicy};
use futures::StreamExt;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

/// Test hook: replaces DNS (host → addresses). Production uses the system resolver.
pub type Resolver = Arc<dyn Fn(&str) -> Vec<std::net::IpAddr> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub struct Fetched { pub final_url: String, pub origin: String, pub status: u16, pub text: String, pub bytes: usize, pub hops: Vec<String> }

pub async fn fetch(start: &str, policy: WebPolicy, max_chars: usize, resolver: Option<Resolver>) -> Result<Fetched, String> {
    let mut url = web::check_url(start).map_err(|e| e.to_string())?;
    let mut hops = vec![];
    for _ in 0..=5 {
        hops.push(url.to_string());
        let addrs: Vec<SocketAddr> = match (&resolver, url.host()) {
            (Some(r), Some(url::Host::Domain(d))) => {
                let port = url.port_or_known_default().unwrap_or(80);
                let v: Vec<SocketAddr> = r(d).into_iter().map(|ip| SocketAddr::new(ip, port)).collect();
                for a in &v { policy.check_ip(a.ip()).map_err(|e| e.to_string())?; }
                if v.is_empty() { return Err(WebErr::Resolve("no addresses".into()).to_string()); }
                v
            }
            _ => policy.resolve(&url).await.map_err(|e| e.to_string())?,
        };
        let host = url.host_str().unwrap_or("").to_string();
        let mut b = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(Duration::from_secs(10))
            .user_agent("Mozilla/5.0 (compatible; LBA-fetch/1.0)").no_proxy();
        // pin: reqwest connects to exactly the checked address
        if url.host().map(|h| matches!(h, url::Host::Domain(_))).unwrap_or(false) { b = b.resolve(&host, addrs[0]); }
        let client = b.build().map_err(|e| e.to_string())?;
        let resp = client.get(url.clone()).send().await.map_err(|e| format!("fetch failed: {e}"))?;
        let st = resp.status();
        if st.is_redirection() {
            let loc = resp.headers().get(reqwest::header::LOCATION).and_then(|v| v.to_str().ok()).ok_or("redirect without Location")?;
            let next = url.join(loc).map_err(|e| e.to_string())?;
            url = web::check_url(next.as_str()).map_err(|e| format!("redirect blocked: {e}"))?;
            continue;
        }
        let ct = resp.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
        if !(ct.starts_with("text/") || ct.contains("html") || ct.contains("json") || ct.contains("xml") || ct.is_empty()) { return Err(format!("unsupported content type '{ct}'")); }
        let mut body = vec![]; let mut s = resp.bytes_stream();
        while let Some(ch) = s.next().await { let ch = ch.map_err(|e| e.to_string())?; body.extend_from_slice(&ch); if body.len() > 2 << 20 { body.truncate(2 << 20); break; } }
        let raw = String::from_utf8_lossy(&body).into_owned();
        let mut text = if ct.contains("html") || raw.trim_start().starts_with('<') { html_to_text(&raw) } else { raw };
        if text.chars().count() > max_chars { text = text.chars().take(max_chars).collect::<String>() + "\n[… truncated …]"; }
        return Ok(Fetched { origin: web::origin(&url), final_url: url.to_string(), status: st.as_u16(), bytes: body.len(), text, hops });
    }
    Err("too many redirects".into())
}

/// Small HTML → text: drops script/style/head, turns block tags into newlines, strips tags,
/// decodes common entities, collapses blank runs.
pub fn html_to_text(h: &str) -> String {
    let mut s = h.to_string();
    for tag in ["script", "style", "noscript", "head", "svg"] {
        loop {
            let low = s.to_ascii_lowercase();
            let Some(a) = low.find(&format!("<{tag}")) else { break };
            let end = low[a..].find(&format!("</{tag}>")).map(|e| a + e + tag.len() + 3).unwrap_or(s.len());
            s.replace_range(a..end, "\n");
        }
    }
    let mut out = String::new(); let mut in_tag = false; let mut tag = String::new();
    for c in s.chars() {
        if in_tag { if c == '>' { in_tag = false; let t = tag.trim_start_matches('/').split_whitespace().next().unwrap_or("").to_ascii_lowercase();
                if matches!(t.as_str(), "p" | "br" | "div" | "li" | "tr" | "h1" | "h2" | "h3" | "h4" | "pre" | "section" | "article" | "ul" | "ol" | "table") { out.push('\n'); } tag.clear(); } else { tag.push(c); } continue; }
        if c == '<' { in_tag = true; continue; }
        out.push(c);
    }
    let out = out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&");
    let mut res = String::new(); let mut blank = 0;
    for l in out.lines() { let l = l.split_whitespace().collect::<Vec<_>>().join(" "); if l.is_empty() { blank += 1; if blank > 1 { continue; } } else { blank = 0; } res.push_str(&l); res.push('\n'); }
    res.trim().to_string()
}
