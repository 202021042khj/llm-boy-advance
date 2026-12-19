//! Endpoint settings (spec §10.11.3). No secret values here: keys live in the keychain
//! (`endpoint:<id>`); the file stores only `key_set` and the masked last 4.
use crate::providers::types::ApiStyle;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct EndpointCfg {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub style: ApiStyle,
    #[serde(default)] pub key_set: bool,
    #[serde(default)] pub last4: Option<String>,
    /// Allow sending the key over plain http to a non-loopback host (explicit opt-in, warned).
    #[serde(default)] pub allow_insecure_key: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct BridgeConfig {
    #[serde(default)] pub version: u32,
    #[serde(default)] pub endpoints: Vec<EndpointCfg>,
    /// Cloud providers with a key in the keychain: masked last 4 only.
    #[serde(default)] pub cloud_last4: std::collections::BTreeMap<String, String>,
    /// M5 agent workspace root (desktop Agent settings).
    #[serde(default)] pub workspace: Option<String>,
    /// M5: Agent-Edit (edits in the workspace without a sheet) is a policy relaxation; the ROM
    /// may pick it only when the desktop config enables it (spec §4.14 CAPS_ACK.edit_mode_allowed).
    #[serde(default)] pub agent_edit_enabled: bool,
}

impl BridgeConfig {
    pub fn load(path: &Option<PathBuf>) -> Self {
        path.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }
    pub fn save(&self, path: &Option<PathBuf>) {
        if let Some(p) = path {
            if let Some(d) = p.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(p, serde_json::to_vec_pretty(self).unwrap());
        }
    }
    pub fn endpoint_for_base(&self, base: &str) -> Option<&EndpointCfg> {
        let n = norm(base);
        self.endpoints.iter().find(|e| norm(&e.base_url) == n)
    }
}

/// Normalise a base URL for matching (localhost == 127.0.0.1, trailing slash).
pub fn norm(u: &str) -> String {
    let mut s = u.trim().trim_end_matches('/').to_ascii_lowercase();
    s = s.replace("://localhost", "://127.0.0.1");
    s
}

/// Short random id for new endpoints (hex, from the OS clock + address entropy; no extra crate).
pub fn new_id() -> String {
    use std::hash::{BuildHasher, Hasher};
    let mut h = std::collections::hash_map::RandomState::new().build_hasher();
    h.write_u128(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
    format!("{:016x}", h.finish())
}
