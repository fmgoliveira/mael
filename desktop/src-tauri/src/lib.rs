//! Mael for Windows: a Tauri shell around the web UI.
//!
//! The page does the mail work. This side owns what a browser cannot: the SQLite cache, the tray,
//! toasts with buttons, `mailto:` links, extra windows, start on login and self-update.

mod actions;
mod api;
mod badge;
mod desktop;
mod downloads;
mod dragout;
mod handoff;
mod headless;
mod lifecycle;
mod links;
mod notify;
mod policy;
mod popout;
mod prefs;
mod session;
mod store;
mod tray;
mod update;

use std::path::PathBuf;
use std::sync::atomic::AtomicU32;
use std::sync::{Arc, Mutex};

use mael_desktop_cache::Cache;
use tauri::{Manager, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_deep_link::DeepLinkExt;
use tokio::sync::RwLock;

use prefs::Prefs;

/// Shared state behind the commands.
pub struct AppState {
    pub cache: RwLock<Option<Arc<Cache>>>,
    pub cache_path: Mutex<Option<PathBuf>>,
    pub prefs: Mutex<Prefs>,
    pub prefs_path: PathBuf,
    pub links: links::LinkQueue,
    pub update: update::Found,
    pub popouts: AtomicU32,
    /// The signed-in session, for the background sync while the page is destroyed.
    pub session: Arc<session::SessionStore>,
    pub headless: headless::Handle,
    pub actions: actions::ActionQueue,
    pub epoch: lifecycle::Epoch,
}

/// Starts the app.
pub fn run() {
    let mut builder = tauri::Builder::default()
        // First: a second launch (also a `mailto:` click) only reaches the running app.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            // The deep-link plugin picks the `mailto:` out of the arguments; here we just surface.
            tray::show_main(app);
        }))
        // Only the main window remembers its place; pop-outs open fresh.
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_filter(|label| label == "main")
                .build(),
        )
        .plugin(tauri_plugin_deep_link::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ));
    if update::PUBKEY.is_some() {
        builder = builder.plugin(tauri_plugin_updater::Builder::new().build());
    }

    builder
        .setup(|app| {
            dragout::clean_on_start();
            let prefs_path = app.path().app_config_dir()?.join("desktop.json");
            app.manage(AppState {
                cache: RwLock::new(None),
                cache_path: Mutex::new(None),
                prefs: Mutex::new(Prefs::load(&prefs_path)),
                prefs_path,
                links: links::LinkQueue::default(),
                update: update::Found::default(),
                popouts: AtomicU32::new(0),
                session: Arc::new(session::SessionStore::load(
                    app.path().app_config_dir()?.join("session.json"),
                )),
                headless: headless::Handle::default(),
                actions: actions::ActionQueue::default(),
                epoch: lifecycle::Epoch::default(),
            });
            let handle = app.handle().clone();
            tray::setup(&handle)?;

            // `mailto:` clicks: while running, and the one that launched us.
            let dl = app.deep_link();
            #[cfg(debug_assertions)]
            let _ = dl.register_all();
            let h = handle.clone();
            dl.on_open_url(move |e| {
                for url in e.urls() {
                    links::deliver(&h, url.as_str());
                }
            });
            if let Ok(Some(urls)) = dl.get_current() {
                for url in urls {
                    links::deliver(&handle, url.as_str());
                }
            }

            // Started at login (or with --minimized): stay in the tray, with no page at all when
            // the background sync can run without one.
            let hidden = std::env::args().any(|a| a == "--minimized");
            if !hidden {
                tray::show_main(&handle);
            } else {
                let h = handle.clone();
                tauri::async_runtime::spawn(async move {
                    if !headless::start(&h).await {
                        // Not signed in yet (or first run of this version): a hidden page, as before.
                        let _ = lifecycle::ensure_main(&h);
                        lifecycle::hidden(&h);
                    }
                });
            }
            update::spawn_checks(handle);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    let keep = window
                        .app_handle()
                        .state::<AppState>()
                        .prefs
                        .lock()
                        .expect("lock")
                        .close_to_tray;
                    if keep {
                        api.prevent_close();
                        let _ = window.hide();
                        lifecycle::hidden(window.app_handle());
                    } else {
                        window.app_handle().exit(0);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            store::cache_open,
            store::cache_load,
            store::cache_apply_changes,
            store::cache_messages_of,
            store::cache_put_threads,
            store::cache_replace_drafts,
            store::cache_put_draft,
            store::cache_delete_draft,
            store::cache_put_op,
            store::cache_delete_ops,
            store::cache_list_ops,
            store::cache_get_meta,
            store::cache_set_meta,
            store::cache_reset_synced,
            store::cache_clear,
            store::cache_get_body,
            store::cache_put_body,
            store::cache_body_bytes,
            desktop::desktop_prefs_get,
            desktop::desktop_prefs_set,
            desktop::set_unread,
            desktop::set_theme,
            links::take_pending_links,
            links::open_external,
            downloads::save_download,
            downloads::save_download_as,
            dragout::drag_prepare,
            dragout::drag_start,
            popout::open_popout,
            popout::close_window,
            popout::show_main,
            popout::window_minimize,
            popout::window_toggle_maximize,
            popout::window_close,
            popout::window_is_maximized,
            notify::toast_show,
            actions::take_pending_actions,
            session::session_sync,
            headless::headless_take_pending,
            headless::headless_prefs_set,
            update::update_status,
            update::update_install,
            update::restart_app,
        ])
        .build(tauri::generate_context!())
        .expect("error while building Mael")
        .run(|_, event| match event {
            // The last window going away (the page destroyed in the tray) must not end the app:
            // the tray and the background sync live on. Quit and `exit(0)` carry a code.
            tauri::RunEvent::ExitRequested {
                code: None, api, ..
            } => api.prevent_exit(),
            tauri::RunEvent::Exit => dragout::clean_on_exit(),
            _ => {}
        });
}
