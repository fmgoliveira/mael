//! Attachments: the webview has no download manager, so the page hands the bytes to the shell,
//! which writes them to the Downloads folder and opens them.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde::Serialize;
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager};

/// File types that are opened straight after saving. Anything else (programs, scripts, shortcuts,
/// archives, unknown types) is only shown in its folder: mail attachments are untrusted.
const OPENABLE: &[&str] = &[
    "pdf", "png", "jpg", "jpeg", "gif", "webp", "bmp", "txt", "csv", "md", "rtf", "doc", "docx",
    "xls", "xlsx", "ppt", "pptx", "odt", "ods", "odp", "ics", "mp3", "wav", "mp4", "mov", "m4a",
];

/// What happened to a saved attachment.
#[derive(Serialize)]
pub struct Saved {
    path: String,
    opened: bool,
}

/// Percent-decodes a header value (the page encodes file names so they are ASCII).
pub fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = s
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A file name that is safe to create in a folder: no separators or reserved characters, no
/// Windows device names, no trailing dots or spaces, never empty.
pub fn safe_name(raw: &str) -> String {
    let mut name: String = raw
        .chars()
        .map(|c| {
            if c.is_control() || "<>:\"/\\|?*".contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    name = name.trim_matches(|c| c == '.' || c == ' ').to_string();
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    if name.is_empty() || reserved {
        name = format!("attachment_{name}");
    }
    if name.len() > 150 {
        let ext = Path::new(&name)
            .extension()
            .and_then(|e| e.to_str())
            .filter(|e| e.len() <= 12)
            .map(|e| format!(".{e}"))
            .unwrap_or_default();
        let keep: String = name.chars().take(120).collect();
        name = format!("{keep}{ext}");
    }
    name
}

/// `name (1).ext`, `name (2).ext`, … for the n-th attempt (0 = the name itself).
pub fn numbered(name: &str, n: u32) -> String {
    if n == 0 {
        return name.to_string();
    }
    match name.rfind('.') {
        Some(dot) if dot > 0 => format!("{} ({n}){}", &name[..dot], &name[dot..]),
        _ => format!("{name} ({n})"),
    }
}

/// True for a file type that may be opened without asking.
pub fn is_openable(name: &str) -> bool {
    Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| OPENABLE.contains(&e.to_ascii_lowercase().as_str()))
}

/// Creates a new file in `dir` (never overwriting) and writes `bytes` to it.
fn write_new(dir: &Path, name: &str, bytes: &[u8]) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    for n in 0..1000 {
        let path = dir.join(numbered(name, n));
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                f.write_all(bytes)?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::other("too many files with that name"))
}

/// Marks a file as coming from the internet, so Windows (SmartScreen, Office Protected View)
/// treats it like a browser download.
#[cfg(windows)]
pub fn mark_of_the_web(path: &Path) {
    let mut ads = path.as_os_str().to_owned();
    ads.push(":Zone.Identifier");
    let _ = std::fs::write(ads, "[ZoneTransfer]\r\nZoneId=3\r\n");
}

#[cfg(not(windows))]
pub fn mark_of_the_web(_: &Path) {}

/// Opens a file with its default app.
fn open_path(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut c = {
        let mut c = Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(path);
        c
    };
    #[cfg(target_os = "macos")]
    let mut c = {
        let mut c = Command::new("open");
        c.arg(path);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut c = {
        let mut c = Command::new("xdg-open");
        c.arg(path);
        c
    };
    c.spawn().map(|_| ())
}

/// Shows a file in its folder.
fn reveal(path: &Path) -> std::io::Result<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn()
            .map(|_| ())
    }
    #[cfg(not(windows))]
    {
        open_path(path.parent().unwrap_or(path))
    }
}

/// Saves an attachment to the Downloads folder and opens it (or shows it, for risky types).
/// The body is the raw file; the name travels percent-encoded in the `x-filename` header.
#[tauri::command]
pub async fn save_download(app: AppHandle, request: Request<'_>) -> Result<Saved, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw bytes".into());
    };
    let name = request
        .headers()
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    let name = safe_name(&name);
    let dir = app.path().download_dir().map_err(|e| e.to_string())?;
    let path = write_new(&dir, &name, bytes).map_err(|e| e.to_string())?;
    mark_of_the_web(&path);
    let opened = is_openable(&name) && open_path(&path).is_ok();
    if !opened {
        let _ = reveal(&path);
    }
    Ok(Saved {
        path: path.display().to_string(),
        opened,
    })
}

/// "Save as…": asks where to put the file with the system dialog, then writes it there. Returns
/// the chosen path, or `None` when the person cancelled. Nothing is opened afterwards.
#[tauri::command]
pub async fn save_download_as(
    app: AppHandle,
    window: tauri::WebviewWindow,
    request: Request<'_>,
) -> Result<Option<String>, String> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw bytes".into());
    };
    let name = request
        .headers()
        .get("x-filename")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .unwrap_or_default();
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_file_name(safe_name(&name))
        .set_parent(&window);
    if let Ok(dir) = app.path().download_dir() {
        dialog = dialog.set_directory(dir);
    }
    let Some(file) = dialog.save_file().await else {
        return Ok(None);
    };
    let path = file.path().to_path_buf();
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    mark_of_the_web(&path);
    Ok(Some(path.display().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_percent_escapes() {
        assert_eq!(percent_decode("a%20b%C3%A9.pdf"), "a bé.pdf");
        assert_eq!(percent_decode("100%"), "100%");
        assert_eq!(percent_decode("%zz"), "%zz");
    }

    #[test]
    fn names_cannot_escape_the_folder() {
        assert_eq!(safe_name("..\\..\\evil.exe"), "_.._evil.exe");
        assert_eq!(safe_name("a/b:c.pdf"), "a_b_c.pdf");
        assert_eq!(safe_name(""), "attachment_");
        assert_eq!(safe_name("CON.txt"), "attachment_CON.txt");
        assert_eq!(safe_name("com1"), "attachment_com1");
        assert_eq!(safe_name("report. "), "report");
        assert!(safe_name(&"x".repeat(400)).len() <= 150);
    }

    #[test]
    fn numbers_before_the_extension() {
        assert_eq!(numbered("a.pdf", 0), "a.pdf");
        assert_eq!(numbered("a.pdf", 2), "a (2).pdf");
        assert_eq!(numbered("noext", 1), "noext (1)");
    }

    #[test]
    fn only_document_types_open_themselves() {
        assert!(is_openable("a.PDF"));
        assert!(is_openable("photo.jpeg"));
        assert!(!is_openable("setup.exe"));
        assert!(!is_openable("run.bat"));
        assert!(!is_openable("link.lnk"));
        assert!(!is_openable("noext"));
        assert!(!is_openable("a.pdf.exe"));
    }

    #[test]
    fn never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let a = write_new(d.path(), "a.txt", b"1").unwrap();
        let b = write_new(d.path(), "a.txt", b"2").unwrap();
        assert_ne!(a, b);
        assert_eq!(std::fs::read(&a).unwrap(), b"1");
        assert!(b.ends_with("a (1).txt"));
    }
}
