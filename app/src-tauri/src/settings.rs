//! Desktop settings + PC input commands (spec §10.12.3). Keys go in once and are stored
//! only in the OS keychain; no command returns a key (only `key_set` + masked last 4).
//! Settings commands answer only to the `settings` window, input commands only to `main`.
use crate::link::LinkState;
use lba_bridge::chat::config::{new_id, EndpointCfg};
use lba_bridge::providers::types::ApiStyle;
use lba_bridge::security::secrets::valid_account;
use secrecy::SecretString;
use tauri::{Manager, State, WebviewWindow};

fn only(w: &WebviewWindow, label: &str) -> Result<(), String> {
    if w.label() == label { Ok(()) } else { Err(format!("not allowed from window {}", w.label())) }
}

// async: creating a window from a synchronous command (which runs on the main thread) deadlocks
// on Windows (tauri/wry#583): the new window stays blank and the app stops responding.
#[tauri::command]
pub async fn open_settings(app: tauri::AppHandle, window: WebviewWindow) -> Result<(), String> {
    only(&window, "main")?;
    if let Some(w) = app.get_webview_window("settings") { let _ = w.set_focus(); return Ok(()); }
    tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App("settings.html".into()))
        .title("LLM Boy Advance — Settings").inner_size(560.0, 620.0).build().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn list_providers(window: WebviewWindow, link: State<'_, LinkState>) -> Result<serde_json::Value, String> {
    only(&window, "settings")?;
    let e = link.engine.as_ref().ok_or("no engine")?;
    let sec = e.secrets();
    let cfg = e.config();
    let eps: Vec<_> = cfg.endpoints.iter().map(|ep| {
        let st = sec.status(&format!("endpoint:{}", ep.id));
        serde_json::json!({ "id": ep.id, "name": ep.name, "base_url": ep.base_url, "style": ep.style, "key_set": st.key_set, "last4": st.last4_masked })
    }).collect();
    let cloud: Vec<_> = ["anthropic", "openai", "gemini"].iter().map(|p| {
        let st = sec.status(&format!("provider:{p}"));
        serde_json::json!({ "provider": p, "key_set": st.key_set, "last4": st.last4_masked })
    }).collect();
    let models: Vec<_> = e.model_rows().into_iter().map(|(id, n, ep, f)| serde_json::json!({ "id": id, "name": n, "endpoint": ep, "flags": f })).collect();
    Ok(serde_json::json!({ "endpoints": eps, "cloud": cloud, "models": models }))
}

#[tauri::command]
pub fn rescan(window: WebviewWindow, link: State<'_, LinkState>) -> Result<(), String> {
    only(&window, "settings")?;
    link.engine.as_ref().ok_or("no engine")?.rescan();
    Ok(())
}

#[tauri::command]
pub fn save_endpoint(window: WebviewWindow, link: State<'_, LinkState>, id: Option<String>, name: String, base_url: String, style: ApiStyle) -> Result<String, String> {
    only(&window, "settings")?;
    let e = link.engine.as_ref().ok_or("no engine")?;
    let u = url::Url::parse(&base_url).map_err(|_| "invalid URL".to_string())?;
    if u.scheme() != "http" && u.scheme() != "https" { return Err("http(s) only".into()); }
    let mut cfg = e.config();
    let id = id.unwrap_or_else(new_id);
    cfg.endpoints.retain(|x| x.id != id);
    cfg.endpoints.push(EndpointCfg { id: id.clone(), name, base_url, style, key_set: false, last4: None, allow_insecure_key: false });
    e.set_config(cfg);
    e.rescan();
    Ok(id)
}

#[tauri::command]
pub fn remove_endpoint(window: WebviewWindow, link: State<'_, LinkState>, id: String) -> Result<(), String> {
    only(&window, "settings")?;
    let e = link.engine.as_ref().ok_or("no engine")?;
    let _ = e.secrets().remove(&format!("endpoint:{id}"));
    let mut cfg = e.config();
    cfg.endpoints.retain(|x| x.id != id);
    e.set_config(cfg);
    e.rescan();
    Ok(())
}

/// Stores a key once. Returns only the masked status.
#[tauri::command]
pub fn set_key(window: WebviewWindow, link: State<'_, LinkState>, account: String, key: String) -> Result<serde_json::Value, String> {
    only(&window, "settings")?;
    if !valid_account(&account) { return Err("invalid account".into()); }
    let key = key.trim().to_string();
    if key.is_empty() { return Err("empty key".into()); }
    let e = link.engine.as_ref().ok_or("no engine")?;
    let st = e.secrets().set(&account, SecretString::from(key)).map_err(|err| err.to_string())?;
    let mut cfg = e.config();
    if let Some(id) = account.strip_prefix("endpoint:") {
        if let Some(ep) = cfg.endpoints.iter_mut().find(|x| x.id == id) { ep.key_set = true; ep.last4 = st.last4_masked.clone(); }
    } else if let Some(p) = account.strip_prefix("provider:") {
        cfg.cloud_last4.insert(p.into(), st.last4_masked.clone().unwrap_or_default());
    }
    e.set_config(cfg);
    e.rescan();
    Ok(serde_json::json!({ "key_set": st.key_set, "last4": st.last4_masked, "persistent": st.persistent }))
}

#[tauri::command]
pub fn remove_key(window: WebviewWindow, link: State<'_, LinkState>, account: String) -> Result<(), String> {
    only(&window, "settings")?;
    if !valid_account(&account) { return Err("invalid account".into()); }
    let e = link.engine.as_ref().ok_or("no engine")?;
    e.secrets().remove(&account).map_err(|err| err.to_string())?;
    let mut cfg = e.config();
    if let Some(id) = account.strip_prefix("endpoint:") { if let Some(ep) = cfg.endpoints.iter_mut().find(|x| x.id == id) { ep.key_set = false; ep.last4 = None; } }
    else if let Some(p) = account.strip_prefix("provider:") { cfg.cloud_last4.remove(p); }
    e.set_config(cfg);
    e.rescan();
    Ok(())
}

/// PC keyboard / OS IME passthrough (INPUT_COMMIT / INPUT_COMPOSE / KEY). Returns false when
/// the ROM focus is not a text field (the text is dropped, spec §8.8.6).
#[tauri::command]
pub fn ime_commit(window: WebviewWindow, link: State<'_, LinkState>, text: String) -> Result<bool, String> {
    only(&window, "main")?;
    Ok(link.engine.as_ref().map(|e| e.ime_commit(&text)).unwrap_or(false))
}
#[tauri::command]
pub fn ime_compose(window: WebviewWindow, link: State<'_, LinkState>, text: String) -> Result<bool, String> {
    only(&window, "main")?;
    Ok(link.engine.as_ref().map(|e| e.ime_compose(&text)).unwrap_or(false))
}
#[tauri::command]
pub fn ime_key(window: WebviewWindow, link: State<'_, LinkState>, code: u8) -> Result<bool, String> {
    only(&window, "main")?;
    Ok(link.engine.as_ref().map(|e| e.key(code)).unwrap_or(false))
}

/// M6: webview `navigator.language` → CAPS_ACK ui_lang_hint (ko/en/ja, others en).
#[tauri::command]
pub fn set_locale_hint(window: WebviewWindow, link: State<'_, LinkState>, lang: String) -> Result<(), String> {
    only(&window, "main")?;
    if let Some(e) = link.engine.as_ref() { e.set_ui_lang_hint(&lang.chars().take(16).collect::<String>()); }
    Ok(())
}
/// M6: Japanese conversion: dictionary status, learned pairs reset, SKK user dictionary import.
#[tauri::command]
pub fn ime_info(window: WebviewWindow, link: State<'_, LinkState>) -> Result<serde_json::Value, String> {
    only(&window, "settings")?;
    let e = link.engine.as_ref().ok_or("no engine")?;
    let convs: Vec<serde_json::Value> = e.conversations().into_iter().take(50).map(|(id, t, m, u)| serde_json::json!({"id": id, "title": t, "model": m, "updated": u})).collect();
    Ok(serde_json::json!({ "ime_ja": match e.ime_status() { 0 => "full", _ => "kana_only" }, "conversations": convs, "current": e.current_conv_id(),
        "workspace": e.config().workspace, "logs": crate::link::config_dir().join("logs").to_string_lossy() }))
}
#[tauri::command]
pub fn ime_clear_learning(window: WebviewWindow, link: State<'_, LinkState>) -> Result<(), String> {
    only(&window, "settings")?;
    link.engine.as_ref().ok_or("no engine")?.ime_clear_learning();
    Ok(())
}
#[tauri::command]
pub fn ime_import_skk(window: WebviewWindow, link: State<'_, LinkState>, path: String) -> Result<usize, String> {
    only(&window, "settings")?;
    let p = std::path::PathBuf::from(path.trim());
    let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
    if !meta.is_file() || meta.len() > 64 << 20 { return Err("not a dictionary file (≤ 64 MB)".into()); }
    let bytes = std::fs::read(&p).map_err(|e| e.to_string())?;
    // SKK-JISYO files are often EUC-JP; only UTF-8 is accepted here
    let text = String::from_utf8(bytes).map_err(|_| "UTF-8 SKK dictionary expected".to_string())?;
    Ok(link.engine.as_ref().ok_or("no engine")?.ime_import_skk(&text))
}

#[cfg(test)]
mod tests {
    /// M4 criterion 4: the app layer can never read key material back: no secret exposure
    /// or keychain `get` anywhere in the Tauri crate, and no command whose name reads a key.
    #[test]
    fn no_command_returns_keys() {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/src");
        let mut src = String::new();
        for e in std::fs::read_dir(dir).unwrap().chain(std::fs::read_dir(format!("{dir}/link")).unwrap()) {
            let p = e.unwrap().path();
            if p.extension().map(|x| x == "rs").unwrap_or(false) { src += &std::fs::read_to_string(p).unwrap(); }
        }
        let needle_a = ["expose", "_secret"].concat();
        let needle_b = [".get", "(&acc"].concat();
        assert!(!src.contains(&needle_a), "Tauri crate must not expose secrets");
        assert!(!src.contains(&needle_b), "Tauri crate must not read keychain values");
        let lib = std::fs::read_to_string(format!("{dir}/lib.rs")).unwrap();
        let h = &lib[lib.find("generate_handler![").unwrap()..];
        let h = &h[..h.find(']').unwrap()];
        for bad in ["get_key", "read_key", "show_key", "reveal", "export_key", "approve"] { assert!(!h.contains(bad), "{bad}"); }
    }
}

/// Agent workspace folder (desktop Agent settings). Session rules are dropped on change.
#[tauri::command]
pub fn set_workspace(window: WebviewWindow, link: State<'_, LinkState>, path: Option<String>) -> Result<String, String> {
    only(&window, "settings")?;
    let e = link.engine.as_ref().ok_or("no engine")?;
    let app_dirs = vec![crate::link::config_dir()];
    let root = e.set_workspace(path.as_deref().map(std::path::Path::new), &app_dirs)?;
    let mut cfg = e.config(); cfg.workspace = if root.is_empty() { None } else { Some(root.clone()) }; e.set_config(cfg);
    Ok(root)
}

/// Session ALWAYS rules, for the desktop Approvals panel (view + revoke only).
#[tauri::command]
pub fn list_rules(window: WebviewWindow, link: State<'_, LinkState>) -> Result<Vec<String>, String> {
    only(&window, "settings")?;
    Ok(link.engine.as_ref().ok_or("no engine")?.rules())
}

#[tauri::command]
pub fn revoke_rule(window: WebviewWindow, link: State<'_, LinkState>, id: u16) -> Result<bool, String> {
    only(&window, "settings")?;
    Ok(link.engine.as_ref().ok_or("no engine")?.revoke_rule(id))
}

// ---------------------------------------------------------------- real GBA (USB link adapter)

/// Serial ports, our adapters first.
#[tauri::command]
pub fn usb_ports(window: WebviewWindow) -> Result<serde_json::Value, String> {
    only(&window, "settings")?;
    let mut v = crate::link::usb::ports();
    v.sort_by_key(|(_, ours)| !*ours);
    Ok(serde_json::json!(v.into_iter().map(|(name, adapter)| serde_json::json!({ "name": name, "adapter": adapter })).collect::<Vec<_>>()))
}

#[tauri::command]
pub fn usb_connect(window: WebviewWindow, link: State<'_, LinkState>, port: String) -> Result<(), String> {
    only(&window, "settings")?;
    if link.engine.is_none() { return Err("no chat engine (loopback backend)".into()); }
    if port.is_empty() || port.len() > 128 { return Err("bad port name".into()); }
    link.usb_start(port);
    Ok(())
}

#[tauri::command]
pub fn usb_disconnect(window: WebviewWindow, link: State<'_, LinkState>) -> Result<(), String> {
    only(&window, "settings")?;
    link.usb_stop();
    Ok(())
}

#[tauri::command]
pub fn usb_status(window: WebviewWindow, link: State<'_, LinkState>) -> Result<serde_json::Value, String> {
    only(&window, "settings")?;
    serde_json::to_value(link.usb_status()).map_err(|e| e.to_string())
}