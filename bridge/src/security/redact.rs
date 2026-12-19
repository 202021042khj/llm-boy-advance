//! Streaming redactor (spec §10.12.2). Mask format `[REDACTED:kind]`; no part of
//! the original (not even last4) is ever emitted. Hand-written matchers (no regex crate).

fn tok(c: char) -> bool { c.is_ascii_alphanumeric() || c == '_' || c == '-' }
fn run_len(s: &str, from: usize, f: impl Fn(char) -> bool) -> usize {
    s[from..].char_indices().find(|&(_, c)| !f(c)).map(|(i, _)| i).unwrap_or(s.len() - from)
}

const PREFIXES: &[&str] = &["sk-", "AIza", "ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_", "xoxa-", "xoxb-", "xoxp-", "xoxr-", "xoxs-", "AKIA", "ASIA", "eyJ", "-----BEGIN", "Bearer "];

/// Try to match a secret starting at byte `i`. Returns (len, kind).
fn match_at(s: &str, i: usize, known: &[String]) -> Option<(usize, &'static str)> {
    let r = &s[i..];
    // must start at a token boundary
    if i > 0 && s[..i].chars().next_back().map(tok).unwrap_or(false) && !r.starts_with("-----") { return None; }
    for k in known { if k.len() >= 8 && r.starts_with(k.as_str()) { return Some((k.len(), "key")); } }
    if r.starts_with("sk-") {
        let n = run_len(s, i, tok);
        let kind = if r.starts_with("sk-ant-") { "anthropic" } else if r.starts_with("sk-proj-") { "openai" } else { "sk" };
        if n >= 23 { return Some((n, kind)); }
    }
    if r.starts_with("AIza") { let n = run_len(s, i, tok); if n >= 39 { return Some((39, "google")); } }
    for p in ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"] {
        if r.starts_with(p) { let n = run_len(s, i, tok); if n >= p.len() + 20 { return Some((n, "github")); } }
    }
    if r.len() > 5 && r.starts_with("xox") && "abprs".contains(&r[3..4]) && &r[4..5] == "-" {
        let n = run_len(s, i, tok); if n >= 15 { return Some((n, "slack")); }
    }
    if (r.starts_with("AKIA") || r.starts_with("ASIA")) && r.len() >= 20 && r[4..20].chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit()) {
        return Some((20, "aws"));
    }
    if r.starts_with("eyJ") {
        let jwt = |c: char| tok(c) || c == '.';
        let n = run_len(s, i, jwt);
        let seg: Vec<&str> = r[..n].split('.').collect();
        if seg.len() >= 3 && seg[1].starts_with("eyJ") { return Some((n, "jwt")); }
    }
    if r.starts_with("-----BEGIN") {
        if let Some(h) = r.find("PRIVATE KEY-----") {
            if let Some(e) = r[h..].find("-----END") {
                let tail = &r[h + e..];
                if let Some(z) = tail.find("PRIVATE KEY-----") { return Some((h + e + z + "PRIVATE KEY-----".len(), "private_key")); }
            }
        }
    }
    if r.starts_with("Bearer ") {
        let n = run_len(s, i + 7, |c| !c.is_whitespace());
        if n >= 16 { return Some((7 + n, "bearer")); }
    }
    None
}

fn env_secret_name(name: &str) -> bool {
    let u = name.to_ascii_uppercase();
    !name.is_empty() && name.chars().all(|c| tok(c)) && ["KEY", "TOKEN", "SECRET", "PASSWORD"].iter().any(|k| u.contains(k))
}

/// Redact a complete string.
pub fn redact(s: &str, known: &[String]) -> String {
    // pass 1: .env style KEY=value lines
    let mut lines = Vec::new();
    for line in s.split_inclusive('\n') {
        let t = line.trim_start();
        let t = t.strip_prefix("export ").unwrap_or(t);
        if let Some(eq) = t.find('=') {
            if env_secret_name(t[..eq].trim()) {
                let val = t[eq + 1..].trim_end_matches(['\n', '\r']).trim();
                if !val.is_empty() {
                    let nl = if line.ends_with('\n') { "\n" } else { "" };
                    let pre = &line[..line.len() - t.len() + eq + 1];
                    lines.push(format!("{pre}[REDACTED:env]{nl}"));
                    continue;
                }
            }
        }
        lines.push(line.to_string());
    }
    let s = lines.concat();
    // pass 2: token patterns
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        if let Some((n, kind)) = match_at(&s, i, known) {
            out.push_str("[REDACTED:"); out.push_str(kind); out.push(']');
            i += n;
        } else {
            let c = s[i..].chars().next().unwrap();
            out.push(c); i += c.len_utf8();
        }
    }
    out
}

/// Streaming redactor: holds a suspicious tail (max `HOLD`, PEM blocks max `PEM_HOLD`) until it can be judged.
pub struct StreamRedactor { buf: String, known: Vec<String> }
pub const HOLD: usize = 256;
pub const PEM_HOLD: usize = 8192;

impl StreamRedactor {
    pub fn new(known: Vec<String>) -> Self { StreamRedactor { buf: String::new(), known } }

    pub fn push(&mut self, chunk: &str) -> String {
        self.buf.push_str(chunk);
        let cut = self.safe_cut();
        let head: String = self.buf.drain(..cut).collect();
        redact(&head, &self.known)
    }
    pub fn finish(&mut self) -> String { let b = std::mem::take(&mut self.buf); redact(&b, &self.known) }

    /// Offset within `t` from which the tail must be held, if any.
    fn hold_from(&self, t: &str) -> Option<usize> {
        let mut best: Option<usize> = None;
        let mut upd = |o: usize| best = Some(best.map_or(o, |b: usize| b.min(o)));
        let cands = PREFIXES.iter().map(|s| s.to_string()).chain(self.known.iter().cloned());
        for p in cands {
            if t.contains(p.as_str()) { upd(0); }
            for k in (1..p.len().min(t.len() + 1)).rev() {
                if p.is_char_boundary(k) && t.ends_with(&p[..k]) { upd(t.len() - k); break; }
            }
        }
        best
    }

    fn safe_cut(&self) -> usize {
        let b = &self.buf;
        let mut cut = b.len();
        // open PEM block
        if let Some(p) = b.rfind("-----BEGIN") {
            if !b[p..].contains("-----END") || !b[p + b[p..].find("-----END").unwrap()..].contains("KEY-----") {
                if b.len() - p <= PEM_HOLD { cut = cut.min(p); }
            }
        }
        // current line (for KEY=value lines): hold a line-leading identifier that may still become `NAME=`
        let line_start = b.rfind('\n').map(|x| x + 1).unwrap_or(0);
        let line = &b[line_start..];
        let body = line.trim_start().trim_start_matches("export ");
        let hold_line = match body.find('=') {
            Some(eq) => env_secret_name(body[..eq].trim()),
            None => body.len() <= 64 && body.chars().all(tok),
        };
        if hold_line && b.len() - line_start <= HOLD { cut = cut.min(line_start); }
        // trailing non-whitespace run (includes "Bearer <tok>")
        let mut start = b.len();
        for (i, c) in b.char_indices().rev() { if c.is_whitespace() { break; } start = i; }
        let mut s2 = start;
        if b[..start].ends_with("Bearer ") { s2 = start - 7; }
        else if b[..start].ends_with(' ') { if let Some(w) = b[..start - 1].rfind(|c: char| c.is_whitespace()).map(|x| x + 1).or(Some(0)) { if "Bearer".starts_with(&b[w..start - 1]) && start - 1 > w { s2 = w; } } }
        let tail = &b[s2..];
        if !tail.is_empty() && b.len() - s2 <= HOLD {
            if "Bearer".starts_with(tail.trim_end()) { cut = cut.min(s2); }
            else if let Some(o) = self.hold_from(tail) { cut = cut.min(s2 + o); }
        }
        while !b.is_char_boundary(cut) { cut -= 1; }
        // never cut inside a complete match
        let mut i = 0;
        while i < cut {
            if let Some((n, _)) = match_at(b, i, &self.known) { if i + n > cut { cut = i; break; } i += n; continue; }
            i += b[i..].chars().next().map(|c| c.len_utf8()).unwrap_or(1);
        }
        cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SAMPLES: &[(&str, &str)] = &[
        ("sk-ant-api03-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789", "anthropic"),
        ("sk-proj-AbCdEfGhIjKlMnOpQrStUvWxYz0123", "openai"),
        ("sk-AbCdEfGhIjKlMnOpQrStUvWx", "sk"),
        ("AIzaSyA1234567890abcdefghijklmnopqrstuv", "google"),
        ("ghp_abcdefghijklmnopqrstuvwxyz0123456789", "github"),
        ("github_pat_11ABCDEFG0123456789_abcdefghij", "github"),
        ("xoxb-1234567890-abcdefghij", "slack"),
        ("AKIAIOSFODNN7EXAMPLE", "aws"),
        ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dozjgNryP4J3jVmNHl0w5N_XgL0n3I9PlFUP0THsR8U", "jwt"),
        ("Bearer abcdefghijklmnopqrstuvwxyz", "bearer"),
    ];
    #[test]
    fn whole_string_patterns() {
        for (s, kind) in SAMPLES {
            let out = redact(&format!("x {s} y"), &[]);
            assert_eq!(out, format!("x [REDACTED:{kind}] y"), "{s}");
        }
        let pem = "a\n-----BEGIN RSA PRIVATE KEY-----\nMIIEow\nIBAAK\n-----END RSA PRIVATE KEY-----\nb";
        assert_eq!(redact(pem, &[]), "a\n[REDACTED:private_key]\nb");
        assert_eq!(redact("OPENAI_API_KEY=abc123\nPATH=/bin\n", &[]), "OPENAI_API_KEY=[REDACTED:env]\nPATH=/bin\n");
        assert_eq!(redact("my custom key is zzQQ-local-0001!", &["zzQQ-local-0001".into()]), "my custom key is [REDACTED:key]!");
        assert_eq!(redact("ask- task-list sk-short", &[]), "ask- task-list sk-short");
    }
    #[test]
    fn streaming_split_everywhere() {
        let known = vec!["zzQQ-local-0001-secret".to_string()];
        let mut text = String::from("한국어 텍스트 ");
        for (s, _) in SAMPLES { text.push_str(s); text.push_str(" 다음 "); }
        text.push_str("zzQQ-local-0001-secret end\nAPI_TOKEN=hunter2hunter2\n-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY----- 끝");
        let expect = redact(&text, &known);
        assert!(!expect.contains("sk-") && !expect.contains("hunter2") && !expect.contains("zzQQ"));
        let chars: Vec<char> = text.chars().collect();
        for step in 1..12 {
            let mut r = StreamRedactor::new(known.clone());
            let mut out = String::new();
            for chunk in chars.chunks(step) { out.push_str(&r.push(&chunk.iter().collect::<String>())); }
            out.push_str(&r.finish());
            assert_eq!(out, expect, "step {step}");
        }
    }
}
