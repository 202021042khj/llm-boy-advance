use tauri::ipc::Channel;

#[tauri::command]
fn ping(n: i64) -> i64 {
    n + 1
}

#[tauri::command]
fn stream(on_event: Channel<u32>, count: u32) -> Result<(), String> {
    for i in 0..count {
        on_event.send(i).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Spike-only: print the frontend's result and exit (automatic verification).
#[tauri::command]
fn report_spike(app: tauri::AppHandle, json: String) {
    println!("SPIKE_RESULT {json}");
    use std::io::Write;
    let _ = std::io::stdout().flush();
    app.exit(0);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![ping, stream, report_spike])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
