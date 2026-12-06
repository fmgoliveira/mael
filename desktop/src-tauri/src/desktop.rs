//! Small commands the page calls: settings, tray badge, window theme.

use tauri::{AppHandle, State, Theme};
use tauri_plugin_autostart::ManagerExt;

use crate::prefs::Prefs;
use crate::{tray, AppState};

#[tauri::command]
pub fn desktop_prefs_get(state: State<'_, AppState>) -> Prefs {
    state.prefs.lock().expect("lock").clone()
}

/// Saves new settings and applies them (start on login, cache budget). Returns what was kept.
#[tauri::command]
pub async fn desktop_prefs_set(
    app: AppHandle,
    state: State<'_, AppState>,
    prefs: Prefs,
) -> Result<Prefs, String> {
    let prefs = prefs.clamped();
    let manager = app.autolaunch();
    let enabled = manager.is_enabled().unwrap_or(false);
    if prefs.autostart && !enabled {
        manager.enable().map_err(|e| e.to_string())?;
    } else if !prefs.autostart && enabled {
        manager.disable().map_err(|e| e.to_string())?;
    }
    prefs.save(&state.prefs_path).map_err(|e| e.to_string())?;
    *state.prefs.lock().expect("lock") = prefs.clone();
    if let Some(cache) = state.cache.read().await.clone() {
        cache
            .set_cap(prefs.cache_cap_bytes())
            .await
            .map_err(|e| e.to_string())?;
    }
    Ok(prefs)
}

/// Updates the unread badge on the tray icon.
#[tauri::command]
pub fn set_unread(app: AppHandle, count: u32) {
    tray::set_unread(&app, count);
}

/// Makes the native title bars follow the app's theme (`light`, `dark` or anything else = system).
#[tauri::command]
pub fn set_theme(app: AppHandle, theme: String) {
    let t = match theme.as_str() {
        "light" => Some(Theme::Light),
        "dark" => Some(Theme::Dark),
        _ => None,
    };
    app.set_theme(t);
}
