//! Settings the Windows shell keeps for itself, in `desktop.json` in the app's config folder.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Smallest and largest budget for cached message bodies, in MB.
pub const CACHE_MB_MIN: u32 = 100;
pub const CACHE_MB_MAX: u32 = 50 * 1024;

/// What the person can switch in Settings › Windows app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Closing the window hides it to the tray instead of quitting.
    pub close_to_tray: bool,
    /// Start (hidden) when signing in to Windows.
    pub autostart: bool,
    /// Show toasts for new mail.
    pub notifications: bool,
    /// Budget for cached message bodies, in MB.
    pub cache_cap_mb: u32,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            close_to_tray: true,
            autostart: false,
            notifications: true,
            cache_cap_mb: 2048,
        }
    }
}

impl Prefs {
    /// Keeps values in a sane range (the page is not trusted to send only sane ones).
    pub fn clamped(mut self) -> Self {
        self.cache_cap_mb = self.cache_cap_mb.clamp(CACHE_MB_MIN, CACHE_MB_MAX);
        self
    }

    /// The body budget in bytes.
    pub fn cache_cap_bytes(&self) -> i64 {
        i64::from(self.cache_cap_mb) * 1024 * 1024
    }

    /// Reads the file; a missing or damaged one gives the defaults.
    pub fn load(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Prefs>(&s).ok())
            .unwrap_or_default()
            .clamped()
    }

    /// Writes the file (through a temp file, so a crash never leaves half of it).
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp: PathBuf = path.with_extension("json.tmp");
        std::fs::write(
            &tmp,
            serde_json::to_vec_pretty(self).expect("prefs serialise"),
        )?;
        std::fs::rename(tmp, path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn missing_or_damaged_file_gives_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("desktop.json");
        assert_eq!(Prefs::load(&p), Prefs::default());
        std::fs::write(&p, "{not json").unwrap();
        assert_eq!(Prefs::load(&p), Prefs::default());
    }

    #[test]
    fn saved_prefs_come_back_and_unknown_fields_are_tolerated() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("desktop.json");
        let prefs = Prefs {
            close_to_tray: false,
            autostart: true,
            notifications: false,
            cache_cap_mb: 512,
        };
        prefs.save(&p).unwrap();
        assert_eq!(Prefs::load(&p), prefs);
        std::fs::write(&p, r#"{"autostart": true, "future": 1}"#).unwrap();
        let loaded = Prefs::load(&p);
        assert!(
            loaded.autostart && loaded.close_to_tray,
            "missing fields take defaults"
        );
    }

    #[test]
    fn cache_budget_is_clamped() {
        let low = Prefs {
            cache_cap_mb: 0,
            ..Prefs::default()
        }
        .clamped();
        assert_eq!(low.cache_cap_mb, CACHE_MB_MIN);
        let high = Prefs {
            cache_cap_mb: u32::MAX,
            ..Prefs::default()
        }
        .clamped();
        assert_eq!(high.cache_cap_mb, CACHE_MB_MAX);
        assert_eq!(Prefs::default().cache_cap_bytes(), 2 * 1024 * 1024 * 1024);
    }
}
