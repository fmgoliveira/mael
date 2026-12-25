//! Dragging an attachment out of the window to Explorer, the desktop or another app.
//!
//! The OS drag has to start synchronously while the mouse button is still down, and only the page
//! can fetch an attachment (it holds the session), so it works in two steps: the page hands the
//! bytes over ahead of time (`drag_prepare`, on hover) and the drag itself (`drag_start`) only
//! points the OS at the file that is already on disk.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use tauri::ipc::{InvokeBody, Request};

use crate::downloads::{mark_of_the_web, percent_decode, safe_name};

/// Files older than this are deleted when the app starts.
const MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// The per-user temp folder that holds files prepared for dragging.
pub fn root() -> PathBuf {
    std::env::temp_dir().join("mael-drag")
}

/// `<root>/<message>/<attachment>/<filename>`: the attachment id keeps two files with the same
/// name in one message apart. Every part is sanitised, so nothing can leave `root`.
pub fn target(root: &Path, message: &str, attachment: &str, filename: &str) -> PathBuf {
    root.join(safe_name(message))
        .join(safe_name(attachment))
        .join(safe_name(filename))
}

/// True when `path` is inside `root` (after resolving `..` and links).
pub fn inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(r), Ok(p)) => p.starts_with(r),
        _ => false,
    }
}

/// Deletes top-level entries of `root` that were last modified more than `max_age` before `now`.
pub fn clean_older(root: &Path, now: SystemTime, max_age: Duration) {
    let Ok(entries) = std::fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > max_age);
        if old {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

/// Start-up housekeeping: removes what an earlier run left behind for over an hour.
pub fn clean_on_start() {
    clean_older(&root(), SystemTime::now(), MAX_AGE);
}

/// Exit housekeeping: removes everything prepared for dragging.
pub fn clean_on_exit() {
    let _ = std::fs::remove_dir_all(root());
}

fn header(request: &Request<'_>, name: &str) -> String {
    request
        .headers()
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default()
}

/// Writes an attachment (raw body) to the drag folder and returns its path. The message id,
/// attachment id and file name travel percent-encoded in `x-message`, `x-attachment`, `x-filename`.
#[tauri::command]
pub async fn drag_prepare(request: Request<'_>) -> Result<String, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw bytes".into());
    };
    let path = target(
        &root(),
        &header(&request, "x-message"),
        &header(&request, "x-attachment"),
        &header(&request, "x-filename"),
    );
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    mark_of_the_web(&path);
    Ok(path.display().to_string())
}

/// Starts the OS drag of a file made by `drag_prepare`. Blocks until the drop or cancel, on the
/// main thread (a plain, non-async command), as Windows requires.
#[tauri::command]
pub fn drag_start(window: tauri::WebviewWindow, path: String) -> Result<(), String> {
    let path = PathBuf::from(path);
    if !inside(&root(), &path) || !path.is_file() {
        return Err("not a prepared attachment".into());
    }
    start(&window, path)
}

#[cfg(windows)]
fn start(window: &tauri::WebviewWindow, path: PathBuf) -> Result<(), String> {
    drag::start_drag(
        window,
        drag::DragItem::Files(vec![path]),
        drag::Image::Raw(include_bytes!("../icons/32x32.png").to_vec()),
        |_, _| {},
        drag::Options::default(),
    )
    .map_err(|e| e.to_string())
}

#[cfg(not(windows))]
fn start(_: &tauri::WebviewWindow, _: PathBuf) -> Result<(), String> {
    Err("dragging files out is only available on Windows".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn target_stays_inside_the_root() {
        let root = Path::new("/tmp/mael-drag");
        let t = target(root, "../m", "a/b", "..\\..\\x.pdf");
        assert!(t.starts_with(root));
        // Dots inside a name are harmless; what matters is that no component climbs out.
        assert!(!t
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir)));
        assert_eq!(t.strip_prefix(root).unwrap().components().count(), 3);
        assert!(target(root, "m", "1", "CON.txt").ends_with("attachment_CON.txt"));
    }

    #[test]
    fn same_name_in_one_message_gets_two_paths() {
        let root = Path::new("/r");
        assert_ne!(
            target(root, "m", "a1", "scan.pdf"),
            target(root, "m", "a2", "scan.pdf")
        );
    }

    #[test]
    fn only_files_in_the_root_may_be_dragged() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("root");
        let f = target(&root, "m", "a", "f.txt");
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, "x").unwrap();
        let outside = d.path().join("other.txt");
        std::fs::write(&outside, "x").unwrap();
        assert!(inside(&root, &f));
        assert!(!inside(&root, &outside));
        assert!(!inside(&root, &root.join("m/../../other.txt")));
        assert!(!inside(&root, &root.join("missing")));
    }

    #[test]
    fn old_entries_are_removed_and_new_ones_kept() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("msg1")).unwrap();
        let hour = Duration::from_secs(3600);
        // "Now" two hours ahead: the entry is two hours old.
        clean_older(d.path(), SystemTime::now() + 2 * hour, hour);
        assert!(!d.path().join("msg1").exists());
        std::fs::create_dir_all(d.path().join("msg2")).unwrap();
        clean_older(d.path(), SystemTime::now(), hour);
        assert!(d.path().join("msg2").exists());
    }
}
