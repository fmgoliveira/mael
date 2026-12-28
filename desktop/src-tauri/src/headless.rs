//! Background sync while the window is closed to the tray and the page is destroyed.
//!
//! The page normally does this work (sync engine, socket, toast decisions). Once the main window
//! has been hidden for a few minutes the page is destroyed so WebView2 can exit, and this module
//! takes over: it keeps the same websocket, applies `/changes` to the same SQLite cache, raises the
//! same toasts under the same rules, keeps the tray badge, and sends Done / Mark read presses and
//! any ops the page left behind. When the window comes back the page starts from the cache and
//! catches up. Only one side runs at a time: the page owns everything while it exists.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use mael_desktop_cache::Cache;
use serde_json::{json, Value};
use tauri::{AppHandle, Manager};
use tokio::sync::watch;
use tokio_tungstenite::tungstenite::protocol::Message;

use crate::api::{now_ms, Api, ApiError};
use crate::{policy, store, tray, AppState};

/// Close code the server uses for a failed or revoked session.
const CLOSE_UNAUTHORIZED: u16 = 4401;
const BACKOFF: [u64; 6] = [1, 2, 4, 8, 15, 30];
/// The server pings every 30 s; this long without a frame means the connection is dead.
const SILENCE: Duration = Duration::from_secs(90);
const PAGE_LIMIT: usize = 500;
const OPS_RETRY: Duration = Duration::from_secs(60);

/// Meta keys in the cache shared with the page.
const META_PREFS: &str = "notify_prefs";
const META_PENDING: &str = "pending_extras";

struct Running {
    stop: watch::Sender<bool>,
    shared: Arc<Shared>,
}

/// The background sync, if running.
#[derive(Default)]
pub struct Handle(Mutex<Option<Running>>);

/// What the sync and the toast buttons share.
pub struct Shared {
    app: AppHandle,
    api: Api,
    cache: Arc<Cache>,
    /// Pulls and applies one at a time.
    pull: tokio::sync::Mutex<()>,
    /// Sends ops one batch at a time.
    flush: tokio::sync::Mutex<()>,
}

/// True while the background sync runs.
pub fn is_running(app: &AppHandle) -> bool {
    app.state::<AppState>()
        .headless
        .0
        .lock()
        .expect("lock")
        .is_some()
}

/// Starts the background sync. Returns `false` when it cannot (nobody is signed in), in which case
/// the caller must keep the page.
pub async fn start(app: &AppHandle) -> bool {
    let state = app.state::<AppState>();
    if is_running(app) {
        return true;
    }
    let Some(saved) = state.session.get().filter(|s| s.session.is_some()) else {
        return false;
    };
    let Ok(api) = Api::new(&saved.server, state.session.clone()) else {
        return false;
    };
    let Ok(cache) = store::open_for(app, &saved.server).await else {
        return false;
    };
    let shared = Arc::new(Shared {
        app: app.clone(),
        api,
        cache,
        pull: tokio::sync::Mutex::new(()),
        flush: tokio::sync::Mutex::new(()),
    });
    let (stop, rx) = watch::channel(false);
    {
        let mut slot = state.headless.0.lock().expect("lock");
        if slot.is_some() {
            return true;
        }
        *slot = Some(Running {
            stop,
            shared: shared.clone(),
        });
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tracing::info!("background sync started");
        shared.serve(rx).await;
        tracing::info!("background sync ended");
        // Leave the slot only if it is still ours (a signed-out end; a stop already emptied it).
        let state = app.state::<AppState>();
        let mut slot = state.headless.0.lock().expect("lock");
        if slot
            .as_ref()
            .is_some_and(|r| Arc::ptr_eq(&r.shared, &shared))
        {
            *slot = None;
        }
    });
    true
}

/// Stops the background sync (the page is coming back). It finishes the page it is applying first.
pub fn stop(app: &AppHandle) {
    let state = app.state::<AppState>();
    let running = state.headless.0.lock().expect("lock").take();
    if let Some(r) = running {
        let _ = r.stop.send(true);
    }
}

/// Queues an op (a toast button) and sends it. `false` when the background sync is not running.
#[cfg_attr(not(windows), allow(dead_code))]
pub async fn submit_op(app: &AppHandle, op: Value) -> bool {
    let shared = {
        let state = app.state::<AppState>();
        let slot = state.headless.0.lock().expect("lock");
        slot.as_ref().map(|r| r.shared.clone())
    };
    let Some(shared) = shared else { return false };
    let queued = json!({
        "id": new_op_id(),
        "op": op,
        "createdAt": now_ms(),
        "attempts": 0,
        "sent": false,
    });
    if shared.cache.put_op(&queued).await.is_err() {
        return false;
    }
    // A failure leaves the op in the cache; the retry timer and the next start send it.
    let _ = shared.flush_ops().await;
    true
}

#[cfg_attr(not(windows), allow(dead_code))]
fn new_op_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    format!(
        "win-{:x}-{:x}-{:x}",
        now_ms(),
        N.fetch_add(1, Ordering::Relaxed),
        std::process::id()
    )
}

/// How one connection ended.
enum Ended {
    Stopped,
    SignedOut,
    Retry,
}

impl Shared {
    async fn serve(self: &Arc<Self>, mut stop: watch::Receiver<bool>) {
        self.update_badge().await;
        let mut retries = 0usize;
        let mut auth_strikes = 0u8;
        loop {
            if *stop.borrow() {
                return;
            }
            match self
                .connection(&mut stop, &mut retries, &mut auth_strikes)
                .await
            {
                Ended::Stopped => return,
                Ended::SignedOut => {
                    tracing::warn!("background sync: signed out");
                    self.app.state::<AppState>().session.sign_out();
                    return;
                }
                Ended::Retry => {}
            }
            let wait = Duration::from_secs(BACKOFF[retries.min(BACKOFF.len() - 1)]);
            retries += 1;
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = stop.changed() => return,
            }
        }
    }

    /// One websocket connection: catch up, then follow `state` events until it ends.
    async fn connection(
        &self,
        stop: &mut watch::Receiver<bool>,
        retries: &mut usize,
        auth_strikes: &mut u8,
    ) -> Ended {
        let token = match self.api.access_token().await {
            Ok(t) => t,
            Err(ApiError::SignedOut) => return Ended::SignedOut,
            Err(_) => return Ended::Retry,
        };
        let connect = tokio_tungstenite::connect_async(self.api.events_url());
        let mut ws = match tokio::time::timeout(Duration::from_secs(15), connect).await {
            Ok(Ok((ws, _))) => ws,
            _ => return Ended::Retry,
        };
        if ws
            .send(Message::text(json!({ "token": token }).to_string()))
            .await
            .is_err()
        {
            return Ended::Retry;
        }
        match self.catch_up().await {
            Err(ApiError::SignedOut) => return Ended::SignedOut,
            Err(e) => {
                tracing::warn!("background sync: {e}");
                return Ended::Retry;
            }
            Ok(()) => {}
        }
        let mut ops_timer = tokio::time::interval(OPS_RETRY);
        ops_timer.tick().await;
        loop {
            tokio::select! {
                _ = stop.changed() => {
                    let _ = ws.close(None).await;
                    return Ended::Stopped;
                }
                _ = ops_timer.tick() => {
                    if let Err(ApiError::SignedOut) = self.flush_ops().await {
                        return Ended::SignedOut;
                    }
                }
                frame = tokio::time::timeout(SILENCE, ws.next()) => {
                    let Ok(Some(Ok(frame))) = frame else { return Ended::Retry };
                    match frame {
                        Message::Text(t) => {
                            *retries = 0;
                            *auth_strikes = 0;
                            let Ok(ev) = serde_json::from_str::<Value>(t.as_str()) else { continue };
                            if ev["t"] == "state" && ev["state"].as_i64() != Some(self.state().await) {
                                match self.catch_up().await {
                                    Err(ApiError::SignedOut) => return Ended::SignedOut,
                                    Err(e) => {
                                        tracing::warn!("background sync: {e}");
                                        return Ended::Retry;
                                    }
                                    Ok(()) => {}
                                }
                            }
                        }
                        Message::Close(c) => {
                            let unauthorized = c.is_some_and(|c| u16::from(c.code) == CLOSE_UNAUTHORIZED);
                            if !unauthorized {
                                return Ended::Retry;
                            }
                            // The token may merely have expired: a refresh that works and a second
                            // refusal right after means the device was revoked.
                            *auth_strikes += 1;
                            if *auth_strikes >= 2 {
                                self.app.state::<AppState>().session.sign_out();
                                return Ended::SignedOut;
                            }
                            return match self.api.access_token().await {
                                Err(ApiError::SignedOut) => Ended::SignedOut,
                                _ => Ended::Retry,
                            };
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Everything the server has that the cache lacks, then any ops waiting to go out.
    async fn catch_up(&self) -> Result<(), ApiError> {
        self.pull_all().await?;
        self.flush_ops().await
    }

    async fn state(&self) -> i64 {
        self.cache
            .get_meta("state")
            .await
            .ok()
            .flatten()
            .and_then(|s| s.trim().parse().ok())
            .unwrap_or(0)
    }

    /// Fetches `/changes` until caught up, applying each page to the cache.
    async fn pull_all(&self) -> Result<(), ApiError> {
        let _one = self.pull.lock().await;
        loop {
            let since = self.state().await;
            let page = match self
                .api
                .get(&format!("/changes?since={since}&limit={PAGE_LIMIT}"))
                .await
            {
                Err(ApiError::Status(410)) => {
                    // Too far behind: start over. The page does the same.
                    let _ = self.cache.reset_synced().await;
                    continue;
                }
                other => other?,
            };
            let more = page["has_more"].as_bool().unwrap_or(false);
            self.apply(&page, since == 0).await?;
            if !more {
                break;
            }
        }
        self.update_badge().await;
        Ok(())
    }

    /// Applies one page, then raises toasts for new mail (never for the first full sync).
    async fn apply(&self, page: &Value, initial: bool) -> Result<(), ApiError> {
        let threads = page["upserts"]["threads"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let ids: Vec<String> = threads
            .iter()
            .filter_map(|t| t["id"].as_str().map(str::to_owned))
            .collect();
        let before = if initial {
            Default::default()
        } else {
            self.cache.threads_by_ids(&ids).await.unwrap_or_default()
        };
        self.cache
            .apply_changes(page)
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        self.keep_extras(page).await;
        if initial {
            return Ok(());
        }
        let fresh: Vec<Value> = threads
            .iter()
            .filter(|t| policy::is_new_mail(t["id"].as_str().and_then(|i| before.get(i)), t))
            .cloned()
            .collect();
        if !fresh.is_empty() {
            self.notify(fresh).await;
        }
        Ok(())
    }

    /// The part of a page the cache does not hold, kept for the page: changed settings (the page
    /// keeps them in localStorage) and whether signatures, templates, views, rules or the outbox
    /// moved. Also keeps the notification settings this side needs.
    async fn keep_extras(&self, page: &Value) {
        let settings = page["upserts"]["settings"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        let library = ["signatures", "templates", "views", "rules", "outbox"]
            .iter()
            .any(|k| {
                page["upserts"][k].as_array().is_some_and(|a| !a.is_empty())
                    || page["deletes"][k].as_array().is_some_and(|a| !a.is_empty())
            });
        if settings.is_empty() && !library {
            return;
        }
        let mut pending = self.load_pending().await;
        let list = pending["settings"].as_array_mut().expect("array");
        let mut prefs = self.load_prefs().await;
        for s in &settings {
            let Some(key) = s["key"].as_str() else {
                continue;
            };
            list.retain(|p| p["key"] != s["key"]);
            list.push(s.clone());
            if policy::KEYS.contains(&key) {
                prefs[key] = s["value"].clone();
            }
        }
        if library {
            pending["library"] = json!(true);
        }
        let _ = self.cache.set_meta(META_PENDING, &pending).await;
        if !settings.is_empty() {
            let _ = self.cache.set_meta(META_PREFS, &prefs).await;
        }
    }

    async fn load_pending(&self) -> Value {
        let mut v: Value = self
            .cache
            .get_meta(META_PENDING)
            .await
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}));
        if !v["settings"].is_array() {
            v["settings"] = json!([]);
        }
        v
    }

    async fn load_prefs(&self) -> Value {
        self.cache
            .get_meta(META_PREFS)
            .await
            .ok()
            .flatten()
            .and_then(|s| serde_json::from_str(&s).ok())
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({}))
    }

    async fn notify(&self, fresh: Vec<Value>) {
        let prefs = self.load_prefs().await;
        let policy = policy::Policy::from_settings(|k| prefs.get(k).cloned());
        let own = self.cache.own_addresses().await.unwrap_or_default();
        let now = now_ms();
        let allowed: Vec<Value> = fresh
            .into_iter()
            .filter(|t| policy::allowed(&policy, t, &own, now))
            .collect();
        // A one-time code is shown in the toast so it can be read without opening the mail.
        let mut codes = std::collections::HashMap::new();
        for t in allowed.iter().take(3) {
            let Some(id) = t["id"].as_str() else { continue };
            if let Some(c) = self.fresh_code(id).await {
                codes.insert(id.to_string(), c);
            }
        }
        for toast in policy::toasts_for(&allowed, &own, |id| codes.get(id).cloned()) {
            crate::notify::show(&self.app, &toast);
        }
    }

    /// The one-time code of a conversation's newest message, when it has one.
    async fn fresh_code(&self, thread_id: &str) -> Option<String> {
        let json = self.cache.messages_of(thread_id).await.ok()?;
        let messages: Vec<Value> = serde_json::from_str(&json).ok()?;
        messages
            .iter()
            .rev()
            .find(|m| m["code"].as_str().is_some() && m["flags"]["draft"] != true)
            .and_then(|m| m["code"].as_str().map(str::to_owned))
    }

    async fn update_badge(&self) {
        if let Ok(n) = self.cache.unread_inbox_count().await {
            tray::set_unread(&self.app, n);
        }
    }

    /// Sends ops the page (or a toast button) left in the cache. Ops the server already took are
    /// dropped; ones it refused for good are dropped and logged; network trouble leaves them queued.
    async fn flush_ops(&self) -> Result<(), ApiError> {
        let _one = self.flush.lock().await;
        loop {
            let json = self
                .cache
                .list_ops()
                .await
                .map_err(|e| ApiError::Network(e.to_string()))?;
            let ops: Vec<Value> = serde_json::from_str(&json).unwrap_or_default();
            let settled: Vec<String> = ops
                .iter()
                .filter(|q| q["sent"] == true)
                .filter_map(|q| q["id"].as_str().map(str::to_owned))
                .collect();
            if !settled.is_empty() {
                let _ = self.cache.delete_ops(&settled).await;
            }
            let batch: Vec<&Value> = ops.iter().filter(|q| q["sent"] != true).take(200).collect();
            if batch.is_empty() {
                return Ok(());
            }
            let body = json!({ "ops": batch.iter().map(|q| {
                let mut env = q["op"].clone();
                env["id"] = q["id"].clone();
                env
            }).collect::<Vec<_>>() });
            let ids: Vec<String> = batch
                .iter()
                .filter_map(|q| q["id"].as_str().map(str::to_owned))
                .collect();
            match self.api.post("/ops", &body).await {
                Ok(res) => {
                    let answered: Vec<String> = res["results"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|r| {
                            if r["status"] == "failed" {
                                tracing::warn!("an op was refused: {}", r["reason"]);
                            }
                            r["id"].as_str().map(str::to_owned)
                        })
                        .collect();
                    if answered.is_empty() {
                        return Ok(()); // nothing settled: do not spin
                    }
                    let _ = self.cache.delete_ops(&answered).await;
                    // Fold the server's view of the change into the cache (and the badge).
                    drop(_one);
                    self.pull_all().await?;
                    return Box::pin(self.flush_ops()).await;
                }
                Err(ApiError::Status(s)) if (400..500).contains(&s) && s != 401 && s != 429 => {
                    tracing::warn!("ops batch refused with {s}; dropped");
                    let _ = self.cache.delete_ops(&ids).await;
                }
                Err(e) => return Err(e),
            }
        }
    }
}

/// What the page missed while it was gone: settings that changed (applied by the page on start)
/// and whether library data (signatures, rules, …) must be re-read. Reading clears it.
#[tauri::command]
pub async fn headless_take_pending(state: tauri::State<'_, AppState>) -> Result<Value, String> {
    let Some(cache) = state.cache.read().await.clone() else {
        return Ok(json!({ "settings": [], "library": false }));
    };
    let pending: Value = cache
        .get_meta(META_PENDING)
        .await
        .map_err(|e| e.to_string())?
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(Value::is_object)
        .unwrap_or_else(|| json!({}));
    cache
        .set_meta(META_PENDING, &json!({}))
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "settings": if pending["settings"].is_array() { pending["settings"].clone() } else { json!([]) },
        "library": pending["library"] == true,
    }))
}

/// The page reports its notification settings (the four `notify.*` keys) when they change, so the
/// background sync decides like the page does.
#[tauri::command]
pub async fn headless_prefs_set(
    state: tauri::State<'_, AppState>,
    prefs: Value,
) -> Result<(), String> {
    let Some(cache) = state.cache.read().await.clone() else {
        return Ok(());
    };
    let mut keep = json!({});
    for k in policy::KEYS {
        if !prefs[k].is_null() {
            keep[k] = prefs[k].clone();
        }
    }
    cache
        .set_meta(META_PREFS, &keep)
        .await
        .map_err(|e| e.to_string())
}
