//! Provider error classification (spec §10.4.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorClass { CtxOverflow, Schema, ToolsUnsupported, Auth, Rate, Server, Other }

#[derive(Debug, thiserror::Error)]
pub enum ProviderError {
    #[error("E:TIMEOUT")] Timeout,
    #[error("E:STALL")] Stall,
    #[error("E:AUTH")] Auth,
    #[error("E:RATE")] Rate,
    #[error("E:NOKEY")] NoKey,
    /// Class, HTTP status, the provider's own message (short, from the error body).
    #[error("E:PROVIDER {0:?} status {1}: {2}")] Http(ErrorClass, u16, String),
    #[error("E:PROVIDER stream error: {0}")] Stream(String),
    #[error("E:PROVIDER connect: {0}")] Connect(String),
    #[error("E:POLICY {0}")] Policy(String),
}
pub type Result<T> = std::result::Result<T, ProviderError>;

/// The provider's error message from an error body: `error.message` (OpenAI, Anthropic,
/// Gemini all use it), else the body itself; one line, at most 200 characters.
pub fn body_message(body: &str) -> String {
    let m = serde_json::from_str::<serde_json::Value>(body).ok()
        .and_then(|v| v["error"]["message"].as_str().or(v["message"].as_str()).map(String::from))
        .unwrap_or_else(|| body.to_string());
    let m = m.split_whitespace().collect::<Vec<_>>().join(" ");
    m.chars().take(200).collect()
}

pub fn classify(status: u16, body: &str) -> ErrorClass {
    let b = body.to_lowercase();
    let has = |ks: &[&str]| ks.iter().any(|k| b.contains(k));
    match status {
        401 | 403 => ErrorClass::Auth,
        429 => ErrorClass::Rate,
        500..=599 => ErrorClass::Server,
        400 | 413 if has(&["context", "too long", "maximum context", "n_ctx", "prompt is too long"]) => ErrorClass::CtxOverflow,
        400 if has(&["schema", "additionalproperties", "invalid json payload", "unknown field"]) => ErrorClass::Schema,
        400 if has(&["tool", "function", "auto-tool-choice", "jinja", "does not support tools"]) => ErrorClass::ToolsUnsupported,
        _ => ErrorClass::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn classes() {
        assert_eq!(classify(400, "This model's maximum context length is 8192"), ErrorClass::CtxOverflow);
        assert_eq!(classify(400, "Invalid JSON payload received. Unknown name"), ErrorClass::Schema);
        assert_eq!(classify(400, "\"auto\" tool choice requires --enable-auto-tool-choice"), ErrorClass::ToolsUnsupported);
        assert_eq!(classify(401, ""), ErrorClass::Auth);
        assert_eq!(classify(429, ""), ErrorClass::Rate);
        assert_eq!(classify(503, ""), ErrorClass::Server);
    }

    #[test]
    fn body_message_takes_the_provider_text() {
        let g = r#"{"error":{"code":503,"message":"The model is overloaded.\n Please try again later.","status":"UNAVAILABLE"}}"#;
        assert_eq!(body_message(g), "The model is overloaded. Please try again later.");
        assert_eq!(body_message("plain text"), "plain text");
        assert_eq!(body_message(&"x".repeat(500)).len(), 200);
    }
}
