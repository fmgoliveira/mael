//! Tray icon: unread badge, tooltip and the Open / Compose / Quit menu.

use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{image::Image, AppHandle, Manager};

use crate::{badge, links};

const ID: &str = "main";

/// Brings the main window to the front, un-hiding and un-minimising it.
pub fn show_main(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

/// Creates the tray icon.
pub fn setup(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Mael", true, None::<&str>)?;
    let compose = MenuItem::with_id(app, "compose", "New message", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &compose, &sep, &quit])?;
    let mut builder = TrayIconBuilder::with_id(ID)
        .tooltip("Mael")
        .menu(&menu)
        // The menu belongs to the right button; a left click opens the app.
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => show_main(app),
            // An empty mailto: opens a blank composer through the same path as a real link.
            "compose" => links::deliver(app, "mailto:"),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

/// Shows `count` unread on the tray icon (0 removes the badge).
pub fn set_unread(app: &AppHandle, count: u32) {
    let Some(tray) = app.tray_by_id(ID) else {
        return;
    };
    let tooltip = match count {
        0 => "Mael".to_string(),
        1 => "Mael: 1 unread".to_string(),
        n => format!("Mael: {n} unread"),
    };
    let _ = tray.set_tooltip(Some(tooltip));
    if let Some(base) = app.default_window_icon() {
        let rgba = badge::with_badge(base.rgba(), base.width(), base.height(), count);
        let _ = tray.set_icon(Some(Image::new_owned(rgba, base.width(), base.height())));
    }
}
