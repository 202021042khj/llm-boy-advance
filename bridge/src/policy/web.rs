//! web_fetch target policy (spec §10.6 web_fetch, criterion 1): http(s) only; the host is
//! resolved by us, every resolved address is filtered (loopback, RFC1918, link-local,
//! CGNAT, ULA, IPv4-mapped, 0/8, multicast, broadcast, documentation) and the connection
//! is pinned to the checked address so DNS rebinding cannot swap it. Redirects are followed
//! manually and each hop is checked again.
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WebErr { Scheme(String), NoHost, Credentials, Blocked(IpAddr, &'static str), Resolve(String), Port }
impl std::fmt::Display for WebErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WebErr::Scheme(s) => write!(f, "scheme '{s}:' not allowed (http/https only)"),
            WebErr::NoHost => write!(f, "URL has no host"),
            WebErr::Credentials => write!(f, "URL with user:password not allowed"),
            WebErr::Blocked(ip, why) => write!(f, "address {ip} is {why}"),
            WebErr::Resolve(e) => write!(f, "cannot resolve host: {e}"),
            WebErr::Port => write!(f, "port not allowed"),
        }
    }
}

/// Settings toggle "allow private network" (default off). Link-local / metadata ranges
/// stay blocked even when it is on.
#[derive(Debug, Clone, Copy, Default)]
pub struct WebPolicy { pub allow_private: bool }

pub fn check_url(u: &str) -> Result<url::Url, WebErr> {
    let url = url::Url::parse(u.trim()).map_err(|_| WebErr::Scheme(u.split(':').next().unwrap_or("").to_string()))?;
    match url.scheme() { "http" | "https" => {}, s => return Err(WebErr::Scheme(s.into())) }
    if !url.username().is_empty() || url.password().is_some() { return Err(WebErr::Credentials); }
    if url.host_str().map(|h| h.is_empty()).unwrap_or(true) { return Err(WebErr::NoHost); }
    Ok(url)
}

pub fn origin(u: &url::Url) -> String { format!("{}://{}:{}", u.scheme(), u.host_str().unwrap_or(""), u.port_or_known_default().unwrap_or(0)) }

pub fn classify_ip(ip: IpAddr) -> Option<(&'static str, bool)> {
    // (reason, overridable_by_allow_private)
    match ip {
        IpAddr::V4(v) => v4(v),
        IpAddr::V6(v) => {
            if let Some(m) = v.to_ipv4_mapped() { return v4(m).or(Some(("an IPv4-mapped address", false))); }
            let s = v.segments();
            if v.is_loopback() { Some(("loopback", true)) }
            else if v.is_unspecified() { Some(("unspecified", false)) }
            else if v.is_multicast() { Some(("multicast", false)) }
            else if s[0] & 0xffc0 == 0xfe80 { Some(("link-local", false)) }
            else if s[0] & 0xfe00 == 0xfc00 { Some(("private (ULA)", true)) }
            else if s[0] == 0x2001 && s[1] == 0x0db8 { Some(("documentation", false)) }
            else if s[0] == 0x0064 && s[1] == 0xff9b { Some(("NAT64", false)) }
            else if s[0..6] == [0, 0, 0, 0, 0, 0] { Some(("IPv4-compatible", false)) }
            else { None }
        }
    }
}
fn v4(v: Ipv4Addr) -> Option<(&'static str, bool)> {
    let o = v.octets();
    if v.is_loopback() { Some(("loopback", true)) }
    else if o[0] == 0 { Some(("0.0.0.0/8", false)) }
    else if v.is_private() { Some(("private (RFC1918)", true)) }
    else if v.is_link_local() { Some(("link-local", false)) }
    else if o[0] == 100 && (o[1] & 0xc0) == 64 { Some(("CGNAT", true)) }
    else if v.is_multicast() || o[0] >= 240 { Some(("multicast/reserved", false)) }
    else if v.is_broadcast() { Some(("broadcast", false)) }
    else if (o[0] == 192 && o[1] == 0 && o[2] == 2) || (o[0] == 198 && o[1] == 51 && o[2] == 100) || (o[0] == 203 && o[1] == 0 && o[2] == 113) { Some(("documentation", false)) }
    else if o[0] == 198 && (o[1] & 0xfe) == 18 { Some(("benchmark", false)) }
    else { None }
}

impl WebPolicy {
    pub fn check_ip(&self, ip: IpAddr) -> Result<(), WebErr> {
        match classify_ip(ip) { Some((why, over)) if !(over && self.allow_private) => Err(WebErr::Blocked(ip, why)), _ => Ok(()) }
    }
    /// Resolve and filter. Every address must pass (one bad record blocks the host).
    pub async fn resolve(&self, url: &url::Url) -> Result<Vec<SocketAddr>, WebErr> {
        let port = url.port_or_known_default().ok_or(WebErr::Port)?;
        let addrs: Vec<SocketAddr> = match url.host() {
            Some(url::Host::Ipv4(a)) => vec![SocketAddr::new(IpAddr::V4(a), port)],
            Some(url::Host::Ipv6(a)) => vec![SocketAddr::new(IpAddr::V6(a), port)],
            Some(url::Host::Domain(d)) => {
                let d = d.trim_end_matches('.').to_ascii_lowercase();
                if d == "localhost" || d.ends_with(".localhost") { return Err(WebErr::Blocked(IpAddr::V6(Ipv6Addr::LOCALHOST), "loopback")); }
                let it = tokio::net::lookup_host(format!("{d}:{port}")).await.map_err(|e| WebErr::Resolve(e.to_string()))?;
                it.collect()
            }
            None => return Err(WebErr::NoHost),
        };
        if addrs.is_empty() { return Err(WebErr::Resolve("no addresses".into())); }
        for a in &addrs { self.check_ip(a.ip())?; }
        Ok(addrs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schemes_and_ips() {
        for u in ["file:///etc/passwd", "ms-settings:privacy", "javascript:alert(1)", "ftp://x/", "data:text/plain,hi", "gopher://x"] { assert!(check_url(u).is_err(), "{u}"); }
        assert!(check_url("https://user:pw@example.com/").is_err());
        assert!(check_url("https://example.com/a").is_ok());
        let p = WebPolicy::default();
        for ip in ["127.0.0.1", "10.1.2.3", "172.16.0.1", "192.168.1.1", "169.254.169.254", "100.64.0.1", "0.0.0.0", "224.0.0.1", "::1", "fe80::1", "fd00::1", "::ffff:127.0.0.1", "::ffff:169.254.169.254"] {
            assert!(p.check_ip(ip.parse().unwrap()).is_err(), "{ip}");
        }
        assert!(p.check_ip("93.184.216.34".parse().unwrap()).is_ok());
        let pp = WebPolicy { allow_private: true };
        assert!(pp.check_ip("192.168.1.1".parse().unwrap()).is_ok());
        assert!(pp.check_ip("169.254.169.254".parse().unwrap()).is_err());
    }
}
