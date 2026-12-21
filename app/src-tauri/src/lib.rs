#[cfg(windows)]
mod kbhook;
mod link;
mod settings;
mod updater;

use link::LinkState;
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::State;

/// JS SIO pump round trip (spec 9.6). Raw body in, raw body out.
#[tauri::command]
fn link_pump(request: Request<'_>, link: State<'_, LinkState>) -> Result<Response, String> {
    let InvokeBody::Raw(body) = request.body() else {
        return Err("link_pump: expected raw body".into());
    };
    let (room, tx) = link::decode_request(body)?;
    let rx = link.pump(&tx, room);
    Ok(Response::new(link::encode_words(&rx)))
}

/// ROM bytes for the emulator page. Path: $LBA_ROM, else the bundled resource
/// (`bundle.resources`, M7), else <repo>/rom/llm-boy-advance.gba (dev builds; resolved from
/// the crate dir at compile time).
#[tauri::command]
fn load_rom(app: tauri::AppHandle) -> Result<Response, String> {
    use tauri::Manager;
    let path = std::env::var("LBA_ROM").ok()
        .or_else(|| app.path().resource_dir().ok().map(|d| d.join("llm-boy-advance.gba")).filter(|p| p.exists()).map(|p| p.to_string_lossy().into_owned()))
        .unwrap_or_else(|| concat!(env!("CARGO_MANIFEST_DIR"), "/../../rom/llm-boy-advance.gba").to_string());
    std::fs::read(&path).map(Response::new).map_err(|e| format!("load_rom {path}: {e}"))
}

/// Status-report trigger from the environment: LBA_REPORT_SECS=N (0/unset = off),
/// LBA_REPORT_EXIT=0 keeps the app open after reporting (default: exit).
/// LBA_ROM_RESULT_ADDR=0x0203F000 (hex or decimal GBA EWRAM address): where the
/// frontend looks for a test ROM result struct (docs/m2/sio-test-rom.md). Unset = default.
#[tauri::command]
fn startup_config() -> serde_json::Value {
    let secs: u32 = std::env::var("LBA_REPORT_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let exit = std::env::var("LBA_REPORT_EXIT").map(|v| v != "0").unwrap_or(true);
    let rom_result_addr: Option<u32> = std::env::var("LBA_ROM_RESULT_ADDR").ok().and_then(|s| {
        let t = s.trim();
        match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
            Some(h) => u32::from_str_radix(h, 16).ok(),
            None => t.parse().ok(),
        }
    });
    // M3 test hooks (docs/m3/t7.md): LBA_SIO_PROFILE="name:arg@frame;..." and
    // LBA_KEYS="frame:KEY[*n];..." (emulated frames since boot).
    let profile = std::env::var("LBA_SIO_PROFILE").unwrap_or_default();
    let keys = std::env::var("LBA_KEYS").unwrap_or_default();
    // M4: LBA_INPUT="frame:text|frame:text" types text through the PC-input path (ime_commit).
    let input = std::env::var("LBA_INPUT").unwrap_or_default();
    serde_json::json!({ "reportSecs": secs, "reportExit": exit, "romResultAddr": rom_result_addr,
        "sioProfile": profile, "keys": keys, "input": input, "soak": std::env::var_os("LBA_SOAK").is_some() })
}

/// Prints `LBA_STATUS {json}` (frontend fields + Rust link counters) to stdout.
#[tauri::command]
fn report_status(app: tauri::AppHandle, link: State<'_, LinkState>, mut status: serde_json::Value, exit: bool) {
    if let Some(o) = status.as_object_mut() {
        o.insert("link".into(), link.snapshot());
        // M5: bridge engine counters (approvals sent/accepted/rejected, cards, mode, ...)
        if let Some(e) = link.engine.as_ref() { o.insert("engine".into(), serde_json::to_value(e.stats()).unwrap_or_default()); }
    }
    println!("LBA_STATUS {status}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    if exit {
        app.exit(0);
    }
}

/// M7 soak sample (LBA_SOAK=1): prints `LBA_SOAK {json}` with the Rust link counters added.
#[tauri::command]
fn soak_sample(link: State<'_, LinkState>, mut sample: serde_json::Value) {
    if let Some(o) = sample.as_object_mut() {
        let snap = link.snapshot();
        let proto = &snap["proto"];
        o.insert("link".into(), serde_json::json!({
            "pending": snap["pending"], "pumps": snap["pumps"], "inSession": proto["inSession"], "lost": proto["lost"],
            "epoch": proto["epoch"], "hostSession": proto["hostSession"], "linkLost": proto["app"]["linkLost"],
            "sessionsNew": proto["app"]["sessionsNew"], "sessionsResumed": proto["app"]["sessionsResumed"], "host": proto["host"],
        }));
    }
    println!("LBA_SOAK {sample}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
}

/// Webview saw a synthetic (`!isTrusted`) key/pointer event on a joypad key. Never
/// approves anything: it only makes Rust re-issue an open approval with a new req_id.
#[tauri::command]
fn report_synthetic_input(link: State<'_, LinkState>, source: String) {
    if let Some(e) = link.engine.as_ref() { e.report_injected_input(&format!("webview:{}", source.chars().take(32).collect::<String>())); }
}

/// Command names compiled into the app (checked by build.rs; see tests).
pub const TAURI_COMMANDS: &str = env!("LBA_TAURI_COMMANDS");

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // M7: crash files + rolled app log in <app data>/logs (keys are redacted, never logged).
    let logs = link::config_dir().join("logs");
    lba_bridge::security::logroll::install_panic_hook(logs.clone());
    lba_bridge::security::logroll::RollingLog::new(&logs, "app")
        .line(&format!("start v{} {} {}", env!("CARGO_PKG_VERSION"), std::env::consts::OS, std::env::consts::ARCH));
    let link_state = LinkState::new();
    // W3: injected-key guard (Windows); hook lives only while the window has focus
    #[cfg(windows)]
    if let Some(e) = link_state.engine.clone() { kbhook::start(e); }
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| { updater::spawn_check(app.handle().clone()); Ok(()) })
        .manage(link_state)
        .on_window_event(|_w, _ev| {
            #[cfg(windows)]
            match _ev { tauri::WindowEvent::Focused(f) => kbhook::on_focus(*f), tauri::WindowEvent::Destroyed => kbhook::uninstall(), _ => {} }
        })
        .invoke_handler(tauri::generate_handler![link_pump, load_rom, startup_config, report_status,
            settings::open_settings, settings::list_providers, settings::rescan, settings::save_endpoint, settings::remove_endpoint,
            settings::set_key, settings::remove_key, settings::ime_commit, settings::ime_compose, settings::ime_key,
            settings::set_workspace, settings::list_rules, settings::revoke_rule, report_synthetic_input,
            settings::set_locale_hint, soak_sample, settings::ime_info, settings::ime_clear_learning, settings::ime_import_skk,
            settings::usb_ports, settings::usb_connect, settings::usb_disconnect, settings::usb_status])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    #[test]
    fn no_approve_commands() {
        let cmds: Vec<&str> = super::TAURI_COMMANDS.split(',').collect();
        assert!(cmds.contains(&"link_pump") && cmds.contains(&"report_synthetic_input"));
        for c in cmds { let l = c.to_ascii_lowercase(); assert!(!["approve", "approval", "allow", "grant", "consent"].iter().any(|f| l.contains(f)), "{c}"); }
    }
}
