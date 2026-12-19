mod link;
mod settings;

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

/// ROM bytes for the emulator page. Path: $LBA_ROM, else <repo>/rom/llm-boy-advance.gba
/// (resolved from the crate dir at compile time; dev-only until M4 packaging).
#[tauri::command]
fn load_rom() -> Result<Response, String> {
    let path = std::env::var("LBA_ROM").unwrap_or_else(|_| {
        concat!(env!("CARGO_MANIFEST_DIR"), "/../../rom/llm-boy-advance.gba").to_string()
    });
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
        "sioProfile": profile, "keys": keys, "input": input })
}

/// Prints `LBA_STATUS {json}` (frontend fields + Rust link counters) to stdout.
#[tauri::command]
fn report_status(app: tauri::AppHandle, link: State<'_, LinkState>, mut status: serde_json::Value, exit: bool) {
    if let Some(o) = status.as_object_mut() {
        o.insert("link".into(), link.snapshot());
    }
    println!("LBA_STATUS {status}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    if exit {
        app.exit(0);
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(LinkState::new())
        .invoke_handler(tauri::generate_handler![link_pump, load_rom, startup_config, report_status,
            settings::open_settings, settings::list_providers, settings::rescan, settings::save_endpoint, settings::remove_endpoint,
            settings::set_key, settings::remove_key, settings::ime_commit, settings::ime_compose, settings::ime_key])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
