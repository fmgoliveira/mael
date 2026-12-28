//! The signed-in session, kept where Rust can reach it while the page is gone.
//!
//! The page owns the session while it is alive (localStorage, refreshed by the page) and tells the
//! shell about every change. While the page is destroyed, Rust owns it: it refreshes the tokens
//! for the background sync. A refresh token rotates on every use, so two owners at once would
//! revoke the device; the rule is one owner at a time, and a new page starts from Rust's copy.

use std::path::PathBuf;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::State;

use crate::AppState;

/// The same shape the page keeps (`Session` in `web/src/lib/api/client.ts`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    pub access_token: String,
    /// Epoch milliseconds when the access token stops being valid.
    pub access_expires_at: i64,
    pub refresh_token: String,
    pub device_id: String,
}

/// What is on disk: the server and the session (`None` after a sign-out).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Saved {
    pub server: String,
    pub session: Option<Session>,
}

/// The saved session. Same sensitivity as the page's localStorage, which lives in the app's data
/// folder too; the file is in the per-user config folder.
pub struct SessionStore {
    path: PathBuf,
    saved: Mutex<Option<Saved>>,
}

impl SessionStore {
    /// Loads the file when it exists.
    pub fn load(path: PathBuf) -> Self {
        let saved = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        Self {
            path,
            saved: Mutex::new(saved),
        }
    }

    /// The saved state, if the page ever reported one.
    pub fn get(&self) -> Option<Saved> {
        self.saved.lock().expect("lock").clone()
    }

    /// The saved session, when signed in.
    pub fn session(&self) -> Option<Session> {
        self.get().and_then(|s| s.session)
    }

    /// Replaces the saved state (written through a temp file so a crash never leaves half a file).
    pub fn set(&self, saved: Saved) {
        let mut slot = self.saved.lock().expect("lock");
        if slot.as_ref() == Some(&saved) {
            return;
        }
        if let Ok(json) = serde_json::to_string(&saved) {
            let tmp = self.path.with_extension("tmp");
            if let Some(dir) = self.path.parent() {
                let _ = std::fs::create_dir_all(dir);
            }
            if std::fs::write(&tmp, json).is_ok() {
                let _ = std::fs::rename(&tmp, &self.path);
            }
        }
        *slot = Some(saved);
    }

    /// Keeps the server, drops the session (signed out, or revoked while in the background).
    pub fn sign_out(&self) {
        let server = self.get().map(|s| s.server).unwrap_or_default();
        self.set(Saved {
            server,
            session: None,
        });
    }

    /// Script run before the page's own code in a new window: puts Rust's copy of the session into
    /// localStorage, once per window lifetime (`sessionStorage` marks it), so a page that starts
    /// after a background refresh never presents a rotated-away refresh token.
    pub fn init_script(&self) -> String {
        let Some(saved) = self.get() else {
            return String::new();
        };
        let js = |s: &str| serde_json::to_string(s).expect("string");
        let mut body = String::new();
        if !saved.server.is_empty() {
            body += &format!("localStorage.setItem('mael.server',{});", js(&saved.server));
        }
        match &saved.session {
            Some(s) => {
                let json = serde_json::to_string(s).expect("session");
                body += &format!("localStorage.setItem('mael.session',{});", js(&json));
            }
            None => body += "localStorage.removeItem('mael.session');",
        }
        format!(
            "(function(){{try{{if(window.top!==window||sessionStorage.getItem('mael.shell'))return;\
             sessionStorage.setItem('mael.shell','1');{body}}}catch(e){{}}}})();"
        )
    }
}

/// The page reports its server and session (or `null` after sign-out) whenever either changes.
#[tauri::command]
pub fn session_sync(state: State<'_, AppState>, server: String, session: Option<Session>) {
    state.session.set(Saved { server, session });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(refresh: &str) -> Session {
        Session {
            access_token: "a".into(),
            access_expires_at: 5,
            refresh_token: refresh.into(),
            device_id: "d".into(),
        }
    }

    #[test]
    fn the_saved_session_survives_a_restart_and_a_sign_out_keeps_the_server() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("session.json");
        let store = SessionStore::load(path.clone());
        assert!(store.get().is_none());
        store.set(Saved {
            server: "https://m.example".into(),
            session: Some(session("r1")),
        });
        let again = SessionStore::load(path);
        assert_eq!(again.session().unwrap().refresh_token, "r1");
        again.sign_out();
        assert!(again.session().is_none());
        assert_eq!(again.get().unwrap().server, "https://m.example");
    }

    #[test]
    fn the_init_script_restores_or_removes_the_session_once_per_window() {
        let dir = tempfile::tempdir().unwrap();
        let store = SessionStore::load(dir.path().join("s.json"));
        assert_eq!(
            store.init_script(),
            "",
            "nothing is known: leave the page alone"
        );
        store.set(Saved {
            server: "https://m.example".into(),
            session: Some(session("r\"1")),
        });
        let js = store.init_script();
        assert!(js.contains("mael.session") && js.contains("sessionStorage.getItem('mael.shell')"));
        // The refresh token's quote is escaped twice: once in the session JSON, once in the literal.
        assert!(js.contains(r#"r\\\"1"#), "{js}");
        store.sign_out();
        assert!(store.init_script().contains("removeItem('mael.session')"));
    }
}
