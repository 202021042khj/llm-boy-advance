//! In-app updates from GitHub Releases.
//!
//! On start (release builds only) the app fetches `latest.json` from the latest release. When a
//! newer version is listed, it asks the user first; only after "Update" does it download, check
//! the file against the public key in tauri.conf.json (a bad signature is refused), install and
//! restart. Network or signature failures are logged and otherwise silent: the app keeps running.
use tauri::AppHandle;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

fn log(line: &str) {
    let logs = crate::link::config_dir().join("logs");
    lba_bridge::security::logroll::RollingLog::new(&logs, "app").line(line);
}

pub fn spawn_check(app: AppHandle) {
    // `tauri dev` builds would offer to "update" a working tree to the last release.
    if cfg!(debug_assertions) { return; }
    tauri::async_runtime::spawn(async move {
        if let Err(e) = check(&app).await { log(&format!("update check failed: {e}")); }
    });
}

async fn check(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let Some(update) = app.updater()?.check().await? else { return Ok(()); };
    let current = app.package_info().version.to_string();
    log(&format!("update available: {current} -> {}", update.version));
    let msg = format!(
        "LLM Boy Advance {} is available (you have {current}).\n\nDownload and install it now? The app restarts when it is done.",
        update.version
    );
    // blocking_show must not run on an async worker; give it a blocking thread.
    let h = app.clone();
    let yes = tauri::async_runtime::spawn_blocking(move || {
        h.dialog().message(msg).title("Update available").kind(MessageDialogKind::Info)
            .buttons(MessageDialogButtons::OkCancelCustom("Update".into(), "Later".into()))
            .blocking_show()
    }).await?;
    if !yes { log("update postponed by user"); return Ok(()); }
    update.download_and_install(|_, _| {}, || {}).await?;
    log(&format!("update installed: {}", update.version));
    app.restart();
}
