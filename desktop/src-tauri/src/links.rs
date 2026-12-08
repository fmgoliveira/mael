//! Links the OS hands to the app (`mailto:`), including ones that arrive while it is hidden.

use std::sync::Mutex;

use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow};

use crate::{tray, AppState};

/// Links waiting for the page, and whether the page is listening yet.
#[derive(Default)]
pub struct Links {
    ready: bool,
    pending: Vec<String>,
}

/// Wrapper so `AppState` can hold it without exposing the fields.
#[derive(Default)]
pub struct LinkQueue(Mutex<Links>);

/// True for the only scheme the app accepts from the outside.
pub fn is_mailto(url: &str) -> bool {
    url.get(..7)
        .is_some_and(|p| p.eq_ignore_ascii_case("mailto:"))
}

impl LinkQueue {
    /// What to do with a link now: `true` = send it to the page, `false` = it was queued.
    pub fn offer(&self, url: &str) -> bool {
        let mut q = self.0.lock().expect("lock");
        if q.ready {
            true
        } else {
            q.pending.push(url.to_string());
            false
        }
    }

    /// The page is listening: hand over what waited and send the rest live from now on.
    pub fn take_pending(&self) -> Vec<String> {
        let mut q = self.0.lock().expect("lock");
        q.ready = true;
        std::mem::take(&mut q.pending)
    }
}

/// The schemes a clicked link may hand to the OS. Anything else (`file:`, `javascript:`, custom
/// protocol handlers) is refused: mail content is untrusted.
pub fn is_openable(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    !lower.contains(['\r', '\n', '\0', ' '])
        && (lower.starts_with("https://") || lower.starts_with("http://") || is_mailto(&lower))
}

/// Opens a link in the default browser (or mail app for `mailto:`). No shell is involved, so the
/// URL cannot inject commands.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), String> {
    let url = url.trim();
    if !is_openable(url) {
        return Err("only http, https and mailto links can be opened".into());
    }
    #[cfg(windows)]
    let mut cmd = {
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut cmd = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// Delivers a link to the main window (queued until it is ready) and brings the app forward.
/// Anything that is not a `mailto:` link is ignored.
pub fn deliver(app: &AppHandle, url: &str) {
    if !is_mailto(url) {
        return;
    }
    let state = app.state::<AppState>();
    if state.links.offer(url) {
        let _ = app.emit_to("main", "mael://link", url);
    }
    tray::show_main(app);
}

/// Links that arrived before the page was listening. Only the main window may ask.
#[tauri::command]
pub fn take_pending_links(window: WebviewWindow, state: State<'_, AppState>) -> Vec<String> {
    if window.label() == "main" {
        state.links.take_pending()
    } else {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_web_and_mailto_links_open() {
        assert!(is_openable("https://example.com/a?b=1&c=2"));
        assert!(is_openable("HTTP://example.com"));
        assert!(is_openable("mailto:a@b.c"));
        assert!(!is_openable("file:///c:/windows/system32/calc.exe"));
        assert!(!is_openable("javascript:alert(1)"));
        assert!(!is_openable("ms-msdt:/id x"));
        assert!(!is_openable("https://x.io\nfile:///c"));
        assert!(!is_openable("https://x.io --flag"));
    }

    #[test]
    fn only_mailto_is_accepted() {
        assert!(is_mailto("mailto:a@b.c"));
        assert!(is_mailto("MAILTO:a@b.c"));
        assert!(is_mailto("mailto:"));
        assert!(!is_mailto("https://x.io"));
        assert!(!is_mailto("file:///c:/windows"));
        assert!(!is_mailto("mail"));
        assert!(!is_mailto("é"));
    }

    #[test]
    fn links_wait_until_the_page_listens_then_flow_live() {
        let q = LinkQueue::default();
        assert!(!q.offer("mailto:a@x.io"));
        assert!(!q.offer("mailto:b@x.io"));
        assert_eq!(q.take_pending(), ["mailto:a@x.io", "mailto:b@x.io"]);
        assert!(q.offer("mailto:c@x.io"), "after that, live");
        assert!(q.take_pending().is_empty(), "nothing is delivered twice");
    }
}
