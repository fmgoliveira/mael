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
