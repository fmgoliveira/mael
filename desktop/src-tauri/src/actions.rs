//! What a toast button does, whether or not the page exists.
//!
//! While the page is alive (window open, or hidden for less than a few minutes) it gets the event
//! and does the work, as always. Once the page is destroyed, Done and Mark read are sent as ops
//! from here without opening anything; Open and Reply need the page, so they wait in a queue and
//! the window is brought back.

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::notify::Action;
use crate::{headless, tray, AppState};

/// Button presses waiting for the page.
pub type ActionQueue = crate::handoff::Handoff<Action>;

/// The op a button sends on its own, when it is one that needs no page.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn op_for(a: &Action) -> Option<serde_json::Value> {
    let ids = [a.thread_id.as_str()];
    match a.action {
        "done" => Some(serde_json::json!({ "op": "archive", "thread_ids": ids })),
        "read" => Some(serde_json::json!({ "op": "mark_read", "thread_ids": ids, "read": true })),
        _ => None,
    }
}

/// A toast button was pressed (or the toast itself was clicked).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn on_toast(app: &AppHandle, a: Action) {
    let page_alive = app.get_webview_window("main").is_some();
    if page_alive {
        // A press on the toast itself surfaces the window at once; the page then opens the thread.
        if a.action == "open" {
            tray::show_main(app);
        }
        if app.state::<AppState>().actions.offer(&a) {
            let _ = app.emit_to("main", "mael://toast-action", a);
        }
        return;
    }
    if let Some(op) = op_for(&a) {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            if !headless::submit_op(&app, op).await {
                tracing::warn!("a toast button was pressed with no page and no background sync");
            }
        });
    } else {
        // Open or Reply: wait for the page, then bring the window back (which creates it).
        app.state::<AppState>().actions.offer(&a);
        tray::show_main(app);
    }
}

/// Button presses that arrived before the page was listening. Only the main window may ask.
#[tauri::command]
pub fn take_pending_actions(window: WebviewWindow, state: State<'_, AppState>) -> Vec<Action> {
    if window.label() == "main" {
        state.actions.take_pending()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(action: &'static str) -> Action {
        Action {
            action,
            thread_id: "t1".into(),
        }
    }

    #[test]
    fn done_and_mark_read_are_ops_open_and_reply_need_the_page() {
        assert_eq!(
            op_for(&press("done")).unwrap(),
            serde_json::json!({"op": "archive", "thread_ids": ["t1"]})
        );
        assert_eq!(
            op_for(&press("read")).unwrap(),
            serde_json::json!({"op": "mark_read", "thread_ids": ["t1"], "read": true})
        );
        assert!(op_for(&press("open")).is_none());
        assert!(op_for(&press("reply")).is_none());
    }
}
