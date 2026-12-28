//! Toast notifications with Done / Mark read / Reply buttons.
//!
//! `tauri-plugin-notification` cannot show action buttons on Windows, so toasts are made with
//! `tauri-winrt-notification` (the library that plugin itself uses there). A button press comes
//! back through `actions`: to the page while it exists (its JavaScript keeps running while the
//! window is hidden), otherwise handled here so "Done" archives the thread without opening anything.

// Only the Windows build shows toasts, so elsewhere the toast helpers are unused (tests still run).
#![cfg_attr(not(windows), allow(dead_code))]

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::AppState;

/// What the page asks to show.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Toast {
    pub thread_id: String,
    pub title: String,
    pub body: String,
    pub detail: String,
}

/// What a button press sends back to the page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Action {
    pub action: &'static str,
    pub thread_id: String,
}

/// Button ids put into the toast. The thread id follows the first `|`.
const ACTIONS: [(&str, &str); 3] = [("done", "Done"), ("read", "Mark read"), ("reply", "Reply")];

/// Encodes a button as the argument string Windows hands back on activation.
pub fn encode(action: &str, thread_id: &str) -> String {
    format!("{action}|{thread_id}")
}

/// Decodes an activation argument. A press on the toast body has no argument and opens the thread.
pub fn decode(arg: Option<&str>, thread_id: &str) -> Option<Action> {
    let action = match arg {
        None => "open",
        Some(a) => {
            let name = a.split_once('|').map_or(a, |(n, _)| n);
            ACTIONS.iter().find(|(id, _)| *id == name)?.0
        }
    };
    Some(Action {
        action,
        thread_id: thread_id.to_string(),
    })
}

#[cfg(windows)]
fn show_toast(app: &AppHandle, t: &Toast) -> Result<(), String> {
    use tauri_winrt_notification::Toast as Win;

    // An installed app uses its own identifier; a dev build borrows PowerShell's so toasts show at all.
    let app_id = if cfg!(debug_assertions) {
        Win::POWERSHELL_APP_ID.to_string()
    } else {
        app.config().identifier.clone()
    };
    let handle = app.clone();
    let thread_id = t.thread_id.clone();
    let mut toast = Win::new(&app_id)
        .title(&t.title)
        .text1(&t.body)
        .text2(&t.detail)
        .on_activated(move |arg| {
            if let Some(a) = decode(arg.as_deref(), &thread_id) {
                crate::actions::on_toast(&handle, a);
            }
            Ok(())
        });
    for (id, label) in ACTIONS {
        toast = toast.add_button(label, &encode(id, &t.thread_id));
    }
    toast.show().map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn show_toast(_app: &AppHandle, t: &Toast) -> Result<(), String> {
    // Toasts with buttons are a Windows feature; elsewhere (development) just note it.
    tracing::info!("toast (not shown on this OS): {}", t.title);
    Ok(())
}

/// Shows a toast, unless notifications are switched off.
pub fn show(app: &AppHandle, toast: &Toast) {
    use tauri::Manager;
    if !app
        .state::<AppState>()
        .prefs
        .lock()
        .expect("lock")
        .notifications
    {
        return;
    }
    if let Err(e) = show_toast(app, toast) {
        tracing::warn!("toast failed: {e}");
    }
}

/// The page asks for a toast (the window is open but not focused).
#[tauri::command]
pub fn toast_show(app: AppHandle, state: State<'_, AppState>, toast: Toast) -> Result<(), String> {
    if !state.prefs.lock().expect("lock").notifications {
        return Ok(());
    }
    show_toast(&app, &toast)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_round_trip_with_the_thread_id() {
        for (id, _) in ACTIONS {
            let arg = encode(id, "thr|1");
            let a = decode(Some(&arg), "thr|1").unwrap();
            assert_eq!(a.action, id);
            assert_eq!(a.thread_id, "thr|1");
        }
    }

    #[test]
    fn a_press_on_the_body_opens_the_thread() {
        assert_eq!(decode(None, "t").unwrap().action, "open");
    }

    #[test]
    fn unknown_buttons_are_ignored() {
        assert!(decode(Some("delete|t"), "t").is_none());
        assert!(decode(Some(""), "t").is_none());
    }
}
