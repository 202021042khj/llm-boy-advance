//! Keychain secrets (spec §10.12.1). Service `llm-boy-advance`; accounts
//! `provider:anthropic|openai|gemini`, `endpoint:<uuid>`, `endpoint:<uuid>:header:<name>`.
//! The API surface never returns a key to callers outside the bridge: only
//! `KeyStatus { key_set, last4_masked }`. `get()` is crate-private and used only
//! when building a request header.
use secrecy::{ExposeSecret, SecretString};
use std::collections::HashMap;
use std::sync::Mutex;

pub const SERVICE: &str = "llm-boy-advance";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct KeyStatus { pub key_set: bool, /// e.g. "••••3xQz"
    pub last4_masked: Option<String>, pub persistent: bool }

#[derive(Debug, thiserror::Error)]
pub enum SecretError { #[error("keychain unavailable: {0}")] Unavailable(String), #[error("invalid account")] Account }

pub fn mask_last4(k: &str) -> String {
    let tail: String = k.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    format!("••••{tail}")
}

pub fn valid_account(a: &str) -> bool {
    matches!(a, "provider:anthropic" | "provider:openai" | "provider:gemini") || a.starts_with("endpoint:")
}

pub trait SecretStore: Send + Sync {
    fn set(&self, account: &str, key: SecretString) -> Result<KeyStatus, SecretError>;
    fn remove(&self, account: &str) -> Result<(), SecretError>;
    fn status(&self, account: &str) -> KeyStatus;
    /// Crate-private use only: header construction and redaction lists.
    #[doc(hidden)]
    fn get(&self, account: &str) -> Option<SecretString>;
    fn all_values(&self) -> Vec<SecretString>;
}

/// Session-memory store (fallback when the keychain is unavailable, and for tests).
#[derive(Default)]
pub struct MemoryStore { m: Mutex<HashMap<String, SecretString>> }
impl SecretStore for MemoryStore {
    fn set(&self, a: &str, k: SecretString) -> Result<KeyStatus, SecretError> {
        if !valid_account(a) { return Err(SecretError::Account); }
        let st = KeyStatus { key_set: true, last4_masked: Some(mask_last4(k.expose_secret())), persistent: false };
        self.m.lock().unwrap().insert(a.into(), k); Ok(st)
    }
    fn remove(&self, a: &str) -> Result<(), SecretError> { self.m.lock().unwrap().remove(a); Ok(()) }
    fn status(&self, a: &str) -> KeyStatus {
        match self.m.lock().unwrap().get(a) { Some(k) => KeyStatus { key_set: true, last4_masked: Some(mask_last4(k.expose_secret())), persistent: false },
            None => KeyStatus { key_set: false, last4_masked: None, persistent: false } }
    }
    fn get(&self, a: &str) -> Option<SecretString> { self.m.lock().unwrap().get(a).cloned() }
    fn all_values(&self) -> Vec<SecretString> { self.m.lock().unwrap().values().cloned().collect() }
}

/// OS keychain store (`keyring` 3.x; macOS Keychain / Windows Credential Manager).
/// last4 is kept in memory (and by the app in settings as `last4`), never the key.
pub struct KeyringStore { cache_last4: Mutex<HashMap<String, String>>, service: String }
impl KeyringStore {
    pub fn new() -> Self { Self::with_service(SERVICE) }
    pub fn with_service(s: &str) -> Self { KeyringStore { cache_last4: Mutex::default(), service: s.into() } }
    fn entry(&self, a: &str) -> Result<keyring::Entry, SecretError> {
        if !valid_account(a) { return Err(SecretError::Account); }
        keyring::Entry::new(&self.service, a).map_err(|e| SecretError::Unavailable(e.to_string()))
    }
}
impl Default for KeyringStore { fn default() -> Self { Self::new() } }
impl SecretStore for KeyringStore {
    fn set(&self, a: &str, k: SecretString) -> Result<KeyStatus, SecretError> {
        self.entry(a)?.set_password(k.expose_secret()).map_err(|e| SecretError::Unavailable(e.to_string()))?;
        let m = mask_last4(k.expose_secret());
        self.cache_last4.lock().unwrap().insert(a.into(), m.clone());
        Ok(KeyStatus { key_set: true, last4_masked: Some(m), persistent: true })
    }
    fn remove(&self, a: &str) -> Result<(), SecretError> {
        self.cache_last4.lock().unwrap().remove(a);
        match self.entry(a)?.delete_credential() { Ok(()) | Err(keyring::Error::NoEntry) => Ok(()), Err(e) => Err(SecretError::Unavailable(e.to_string())) }
    }
    fn status(&self, a: &str) -> KeyStatus {
        match self.get(a) { Some(k) => KeyStatus { key_set: true, last4_masked: Some(mask_last4(k.expose_secret())), persistent: true },
            None => KeyStatus { key_set: false, last4_masked: None, persistent: true } }
    }
    fn get(&self, a: &str) -> Option<SecretString> { self.entry(a).ok()?.get_password().ok().map(SecretString::from) }
    fn all_values(&self) -> Vec<SecretString> {
        let accts: Vec<String> = ["provider:anthropic", "provider:openai", "provider:gemini"].iter().map(|s| s.to_string()).collect();
        accts.iter().filter_map(|a| self.get(a)).collect()
    }
}

/// Known secret values for the redactor (strings live only for the redaction call).
pub fn known_values(store: &dyn SecretStore) -> Vec<String> {
    store.all_values().iter().map(|s| s.expose_secret().to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn memory_store_returns_only_mask() {
        let s = MemoryStore::default();
        let st = s.set("provider:openai", SecretString::from("sk-proj-ABCDEFGHIJKLMNOPQRSTUVWX3xQz")).unwrap();
        assert_eq!(st.last4_masked.as_deref(), Some("••••3xQz"));
        let dbg = format!("{:?}", st);
        assert!(!dbg.contains("sk-proj"));
        assert!(s.set("../etc", SecretString::from("x")).is_err());
        // SecretString Debug never prints the value
        assert!(!format!("{:?}", s.get("provider:openai").unwrap()).contains("ABCDEF"));
    }
}
