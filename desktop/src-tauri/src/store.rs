//! Tauri commands over the SQLite cache. The page sends and receives the same JSON it used with
//! IndexedDB; rows stay as text across the bridge.

use std::path::PathBuf;
use std::sync::Arc;

use mael_desktop_cache::Cache;
use serde_json::Value;
use tauri::{AppHandle, Manager, State};

use crate::AppState;

/// File name part for a server address: lowercase letters and digits only, so it is always safe.
pub fn sanitize_scope(scope: &str) -> String {
    let s: String = scope
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .take(80)
        .collect();
    if s.trim_matches('_').is_empty() {
        "default".into()
    } else {
        s
    }
}

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

impl AppState {
    async fn cache(&self) -> Result<Arc<Cache>, String> {
        self.cache
            .read()
            .await
            .clone()
            .ok_or_else(|| "the cache is not open".to_string())
    }
}

fn path_for(app: &AppHandle, scope: &str) -> Result<PathBuf, String> {
    let dir = app.path().app_data_dir().map_err(err)?;
    std::fs::create_dir_all(&dir).map_err(err)?;
    Ok(dir.join(format!("cache-{}.db", sanitize_scope(scope))))
}

/// Opens the cache of `scope` (a server address) unless it is open already.
pub async fn open_for(app: &AppHandle, scope: &str) -> Result<Arc<Cache>, String> {
    let state = app.state::<AppState>();
    let path = path_for(app, scope)?;
    let mut slot = state.cache.write().await;
    if state.cache_path.lock().expect("lock").as_ref() == Some(&path) {
        if let Some(c) = slot.as_ref() {
            return Ok(c.clone());
        }
    }
    let cache = Arc::new(Cache::open(&path).await.map_err(err)?);
    let cap = state.prefs.lock().expect("lock").cache_cap_bytes();
    cache.set_cap(cap).await.map_err(err)?;
    *slot = Some(cache.clone());
    *state.cache_path.lock().expect("lock") = Some(path);
    Ok(cache)
}

#[tauri::command]
pub async fn cache_open(app: AppHandle, scope: String) -> Result<(), String> {
    open_for(&app, &scope).await.map(|_| ())
}

#[tauri::command]
pub async fn cache_load(state: State<'_, AppState>) -> Result<String, String> {
    state.cache().await?.load().await.map_err(err)
}

#[tauri::command]
pub async fn cache_apply_changes(state: State<'_, AppState>, changes: Value) -> Result<(), String> {
    state
        .cache()
        .await?
        .apply_changes(&changes)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_messages_of(
    state: State<'_, AppState>,
    thread_id: String,
) -> Result<String, String> {
    state
        .cache()
        .await?
        .messages_of(&thread_id)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_put_threads(
    state: State<'_, AppState>,
    threads: Vec<Value>,
) -> Result<(), String> {
    state
        .cache()
        .await?
        .put_threads(&threads)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_replace_drafts(
    state: State<'_, AppState>,
    drafts: Vec<Value>,
    keep: Vec<String>,
) -> Result<(), String> {
    state
        .cache()
        .await?
        .replace_drafts(&drafts, &keep)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_put_draft(state: State<'_, AppState>, draft: Value) -> Result<(), String> {
    state.cache().await?.put_draft(&draft).await.map_err(err)
}

#[tauri::command]
pub async fn cache_delete_draft(state: State<'_, AppState>, id: String) -> Result<(), String> {
    state.cache().await?.delete_draft(&id).await.map_err(err)
}

#[tauri::command]
pub async fn cache_put_op(state: State<'_, AppState>, op: Value) -> Result<(), String> {
    state.cache().await?.put_op(&op).await.map_err(err)
}

#[tauri::command]
pub async fn cache_delete_ops(state: State<'_, AppState>, ids: Vec<String>) -> Result<(), String> {
    state.cache().await?.delete_ops(&ids).await.map_err(err)
}

#[tauri::command]
pub async fn cache_list_ops(state: State<'_, AppState>) -> Result<String, String> {
    state.cache().await?.list_ops().await.map_err(err)
}

#[tauri::command]
pub async fn cache_get_meta(
    state: State<'_, AppState>,
    key: String,
) -> Result<Option<String>, String> {
    state.cache().await?.get_meta(&key).await.map_err(err)
}

#[tauri::command]
pub async fn cache_set_meta(
    state: State<'_, AppState>,
    key: String,
    value: Value,
) -> Result<(), String> {
    state
        .cache()
        .await?
        .set_meta(&key, &value)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_reset_synced(state: State<'_, AppState>) -> Result<(), String> {
    state.cache().await?.reset_synced().await.map_err(err)
}

#[tauri::command]
pub async fn cache_clear(state: State<'_, AppState>) -> Result<(), String> {
    state.cache().await?.clear().await.map_err(err)
}

#[tauri::command]
pub async fn cache_get_body(
    state: State<'_, AppState>,
    message_id: String,
) -> Result<Option<String>, String> {
    state
        .cache()
        .await?
        .get_body(&message_id)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn cache_put_body(
    state: State<'_, AppState>,
    message_id: String,
    body: Value,
) -> Result<(), String> {
    let cap = state.prefs.lock().expect("lock").cache_cap_bytes();
    state
        .cache()
        .await?
        .put_body(&message_id, &body, cap)
        .await
        .map_err(err)?;
    Ok(())
}

#[tauri::command]
pub async fn cache_body_bytes(state: State<'_, AppState>) -> Result<i64, String> {
    state.cache().await?.body_bytes().await.map_err(err)
}

#[cfg(test)]
mod tests {
    use super::sanitize_scope;

    #[test]
    fn scopes_become_safe_file_names() {
        assert_eq!(
            sanitize_scope("https://Mail.Example.com"),
            "https___mail_example_com"
        );
        assert_eq!(sanitize_scope("../../etc/passwd"), "______etc_passwd");
        assert!(!sanitize_scope("a/b\\c:d").contains(['/', '\\', ':']));
        assert_eq!(sanitize_scope(""), "default");
        assert_eq!(sanitize_scope("///"), "default");
        assert_eq!(sanitize_scope(&"a".repeat(500)).len(), 80);
    }
}
