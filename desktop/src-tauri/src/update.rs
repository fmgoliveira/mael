//! Self-update from GitHub Releases. The public key is baked in at build time
//! (`MAEL_UPDATER_PUBKEY`); builds without one (CI, local) never check.

use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::AppState;

/// The updater's public key, when this build is a release build.
pub const PUBKEY: Option<&str> = option_env!("MAEL_UPDATER_PUBKEY");
const FIRST_CHECK: Duration = Duration::from_secs(20);
const EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// The update found by the last check.
#[derive(Default)]
pub struct Found(Mutex<Option<Update>>);

async fn check(app: &AppHandle) {
    let Some(key) = PUBKEY else { return };
    let result = async {
        let updater = app.updater_builder().pubkey(key).build()?;
        updater.check().await
    }
    .await;
    match result {
        Ok(Some(update)) => {
            let version = update.version.clone();
            *app.state::<AppState>().update.0.lock().expect("lock") = Some(update);
            let _ = app.emit_to("main", "mael://update", version);
        }
        Ok(None) => {}
        // Offline or the release is not published yet: try again at the next round.
        Err(e) => tracing::warn!("update check failed: {e}"),
    }
}

/// Checks soon after start and then daily, for as long as the app runs.
pub fn spawn_checks(app: AppHandle) {
    if PUBKEY.is_none() {
        return;
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            check(&app).await;
            tokio::time::sleep(EVERY).await;
        }
    });
}

/// The version waiting to be installed, if a check found one (the page asks at start-up).
#[tauri::command]
pub fn update_status(state: State<'_, AppState>) -> Option<String> {
    state
        .update
        .0
        .lock()
        .expect("lock")
        .as_ref()
        .map(|u| u.version.clone())
}

/// Downloads and installs the update found earlier. The app restarts on request, not by itself.
#[tauri::command]
pub async fn update_install(state: State<'_, AppState>) -> Result<(), String> {
    let update = state
        .update
        .0
        .lock()
        .expect("lock")
        .clone()
        .ok_or("no update is waiting")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| e.to_string())
}

/// Restarts the app (after an update was installed).
#[tauri::command]
pub fn restart_app(app: AppHandle, window: WebviewWindow) {
    if window.label() == "main" {
        app.restart();
    }
}
