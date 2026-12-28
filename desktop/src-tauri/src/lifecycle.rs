//! The main window's page: created on demand, destroyed after a while in the tray.
//!
//! Closing the window only hides it, so the page keeps syncing and raising toasts. After
//! [`RELEASE_AFTER`] hidden (and no pop-out open) the page is destroyed so WebView2's processes
//! exit, and `headless` does the background work until the window is wanted again.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder};

use crate::{headless, AppState};

/// How long the window stays hidden before its page is destroyed. Long enough that a quick
/// close-and-reopen stays instant.
pub const RELEASE_AFTER: Duration = Duration::from_secs(5 * 60);

/// Counts hide and show events, so a timer that was overtaken does nothing.
#[derive(Default)]
pub struct Epoch(AtomicU64);

/// The main window was hidden: destroy its page after [`RELEASE_AFTER`] unless it is shown again.
pub fn hidden(app: &AppHandle) {
    let epoch = app
        .state::<AppState>()
        .epoch
        .0
        .fetch_add(1, Ordering::SeqCst)
        + 1;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(RELEASE_AFTER).await;
        if app.state::<AppState>().epoch.0.load(Ordering::SeqCst) == epoch {
            release(&app).await;
        }
    });
}

/// The window is wanted: cancel any pending release.
pub fn shown(app: &AppHandle) {
    app.state::<AppState>()
        .epoch
        .0
        .fetch_add(1, Ordering::SeqCst);
}

/// Destroys the main page when that is safe, and hands the work to the background sync.
async fn release(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(true) {
        return;
    }
    // A pop-out (an open composer, say) is a page too, and it needs the WebView2 processes.
    if app.webview_windows().len() > 1 {
        hidden(app);
        return;
    }
    // Without a saved session nobody can take over, so the page stays as it is.
    if !app.state::<AppState>().session.session().is_some() {
        return;
    }
    let state = app.state::<AppState>();
    state.links.reset();
    state.actions.reset();
    if window.destroy().is_err() {
        return;
    }
    if !headless::start(app).await {
        // Cannot happen after the check above, but never leave the app with nothing running.
        crate::tray::show_main(app);
    }
}

/// The main window, created now if its page was destroyed. The background sync stops first (the
/// page owns everything while it exists) and the new page starts from the session Rust holds.
pub fn ensure_main(app: &AppHandle) -> Option<WebviewWindow> {
    if let Some(w) = app.get_webview_window("main") {
        return Some(w);
    }
    headless::stop(app);
    let cfg = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")?
        .clone();
    let script = app.state::<AppState>().session.init_script();
    let builder = WebviewWindowBuilder::from_config(app, &cfg).ok()?;
    let builder = if script.is_empty() {
        builder
    } else {
        builder.initialization_script(script)
    };
    match builder.build() {
        Ok(w) => Some(w),
        Err(e) => {
            tracing::error!("cannot create the main window: {e}");
            None
        }
    }
}
