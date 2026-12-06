//! Extra windows: a composer or a conversation in its own window, sharing the SQLite cache.

use std::sync::atomic::Ordering;

use tauri::{AppHandle, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::{tray, AppState};

/// The page URL for a pop-out. `id` is a draft or thread id; both are opaque ids from the server,
/// so they are percent-encoded before they go into a URL.
pub fn popout_url(kind: &str, id: Option<&str>) -> Option<String> {
    if kind != "compose" && kind != "thread" {
        return None;
    }
    let mut url = format!("index.html?popout={kind}");
    if let Some(id) = id.filter(|i| !i.is_empty()) {
        url.push_str("&id=");
        for b in id.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                url.push(b as char);
            } else {
                url.push_str(&format!("%{b:02X}"));
            }
        }
    }
    Some(url)
}

/// Opens a pop-out window.
#[tauri::command]
pub async fn open_popout(
    app: AppHandle,
    state: State<'_, AppState>,
    kind: String,
    id: Option<String>,
) -> Result<(), String> {
    let url = popout_url(&kind, id.as_deref()).ok_or("unknown pop-out kind")?;
    let n = state.popouts.fetch_add(1, Ordering::Relaxed);
    let (title, w, h) = if kind == "compose" {
        ("New message", 780.0, 700.0)
    } else {
        ("Mael", 860.0, 760.0)
    };
    WebviewWindowBuilder::new(&app, format!("popout-{n}"), WebviewUrl::App(url.into()))
        .title(title)
        .inner_size(w, h)
        .min_inner_size(420.0, 420.0)
        .decorations(false)
        .disable_drag_drop_handler()
        .build()
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Closes the window that asked (a pop-out whose composer finished).
#[tauri::command]
pub fn close_window(window: WebviewWindow) {
    if window.label() != "main" {
        let _ = window.close();
    }
}

/// Minimises the window that asked (the page draws its own title bar).
#[tauri::command]
pub fn window_minimize(window: WebviewWindow) {
    let _ = window.minimize();
}

/// Maximises or restores the window that asked.
#[tauri::command]
pub fn window_toggle_maximize(window: WebviewWindow) {
    let _ = if window.is_maximized().unwrap_or(false) {
        window.unmaximize()
    } else {
        window.maximize()
    };
}

/// Closes the window that asked. The main window follows the close-to-tray setting.
#[tauri::command]
pub fn window_close(window: WebviewWindow) {
    let _ = window.close();
}

/// Whether the window that asked is maximised.
#[tauri::command]
pub fn window_is_maximized(window: WebviewWindow) -> bool {
    window.is_maximized().unwrap_or(false)
}

/// Shows the main window (a toast's Reply button).
#[tauri::command]
pub fn show_main(app: AppHandle) {
    tray::show_main(&app);
}

#[cfg(test)]
mod tests {
    use super::popout_url;

    #[test]
    fn urls_carry_the_kind_and_an_encoded_id() {
        assert_eq!(
            popout_url("compose", None).unwrap(),
            "index.html?popout=compose"
        );
        assert_eq!(
            popout_url("thread", Some("t-1_a")).unwrap(),
            "index.html?popout=thread&id=t-1_a"
        );
        assert_eq!(
            popout_url("thread", Some("a b&popout=x#")).unwrap(),
            "index.html?popout=thread&id=a%20b%26popout%3Dx%23"
        );
        assert_eq!(
            popout_url("compose", Some("")).unwrap(),
            "index.html?popout=compose"
        );
    }

    #[test]
    fn other_kinds_are_refused() {
        assert!(popout_url("settings", None).is_none());
        assert!(popout_url("", None).is_none());
    }
}
