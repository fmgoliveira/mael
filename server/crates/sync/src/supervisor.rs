//! One task per account that keeps it in sync, with backoff and a visible status.
//!
//! Status (`ok | syncing | auth_error | offline`) lives on the account row, so changes are
//! pushed to clients like any other change.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_proto::AccountStatus;
use mael_store::accounts::{get_account, list_all_accounts, set_account_status, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::adapter::{ProviderAdapter, ProviderError, SyncPolicy};
use crate::engine::{ensure_threading, sync_account, BodyPolicy, SyncError};

/// Builds adapters for accounts. The provider crates implement it.
#[async_trait]
pub trait AdapterFactory: Send + Sync {
    /// Creates an (unconnected) adapter. `secrets` are the account's decrypted secrets by kind.
    async fn create(
        &self,
        account: &AccountRecord,
        secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError>;
}

/// Timing knobs; tests use short ones.
#[derive(Debug, Clone, Copy)]
pub struct SupervisorConfig {
    /// First retry delay after a transient failure.
    pub backoff_min: Duration,
    /// Cap of the retry delay.
    pub backoff_max: Duration,
    /// How long to wait for provider changes between full passes. IDLE wakes the pass earlier
    /// for INBOX changes; this interval is the polling cycle for every other mailbox (2-5 min).
    pub idle_wait: Duration,
    /// How long to wait after an authentication failure before trying again.
    pub auth_retry: Duration,
    /// Body downloads use this window (PLAN D3: 12 months).
    pub body_window_days: i64,
    /// Bodies per pass.
    pub body_batch: u32,
}

impl Default for SupervisorConfig {
    fn default() -> Self {
        Self {
            backoff_min: Duration::from_secs(2),
            backoff_max: Duration::from_secs(300),
            idle_wait: Duration::from_secs(3 * 60),
            auth_retry: Duration::from_secs(3600),
            body_window_days: 365,
            body_batch: 100,
        }
    }
}

struct Handle {
    task: JoinHandle<()>,
    wake: Arc<Notify>,
}

/// Owns the per-account sync tasks.
#[derive(Clone)]
pub struct Supervisor {
    inner: Arc<Inner>,
}

struct Inner {
    store: Store,
    blobs: BlobStore,
    key: MasterKey,
    factory: Arc<dyn AdapterFactory>,
    config: SupervisorConfig,
    tasks: Mutex<HashMap<String, Handle>>,
    /// Runs the hooks for new mail (rules, Gatekeeper, reminders); set once at start-up.
    ops: std::sync::OnceLock<crate::ops::OpsEngine>,
}

impl Supervisor {
    /// Creates a supervisor; no tasks run until [`Supervisor::start_all`] or [`Supervisor::start`].
    pub fn new(
        store: Store,
        blobs: BlobStore,
        key: MasterKey,
        factory: Arc<dyn AdapterFactory>,
        config: SupervisorConfig,
    ) -> Self {
        Self {
            inner: Arc::new(Inner {
                store,
                blobs,
                key,
                factory,
                config,
                tasks: Mutex::new(HashMap::new()),
                ops: std::sync::OnceLock::new(),
            }),
        }
    }

    /// Lets the sync passes run the hooks of [`OpsEngine::after_sync`] for new mail.
    #[must_use]
    pub fn with_ops(self, ops: crate::ops::OpsEngine) -> Self {
        // A sent mail's copy is fetched at once (weak: the engine must not keep the tasks alive).
        let weak = Arc::downgrade(&self.inner);
        ops.on_resync(move |id| {
            if let Some(inner) = weak.upgrade() {
                Supervisor { inner }.sync_now(id);
            }
        });
        let _ = self.inner.ops.set(ops);
        self
    }

    /// Starts a task for every stored account.
    pub async fn start_all(&self) -> Result<(), mael_store::StoreError> {
        let accounts = list_all_accounts(&mut *self.inner.store.pool().acquire().await?).await?;
        for a in accounts {
            self.start(&a.id);
        }
        Ok(())
    }

    /// Starts (or restarts) the task of one account.
    pub fn start(&self, account_id: &str) {
        let wake = Arc::new(Notify::new());
        let inner = self.inner.clone();
        let id = account_id.to_owned();
        let w = wake.clone();
        let task = tokio::spawn(async move { run_account(inner, id, w).await });
        let old = self
            .inner
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(account_id.to_owned(), Handle { task, wake });
        if let Some(old) = old {
            old.task.abort();
        }
    }

    /// Stops the task of an account (for example when it is deleted).
    pub fn stop(&self, account_id: &str) {
        if let Some(h) = self
            .inner
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(account_id)
        {
            h.task.abort();
        }
    }

    /// Asks an account's task to sync now instead of waiting.
    pub fn sync_now(&self, account_id: &str) {
        if let Some(h) = self
            .inner
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(account_id)
        {
            h.wake.notify_one();
        }
    }

    /// Ids of accounts with a running task.
    pub fn running(&self) -> HashSet<String> {
        self.inner
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .filter(|(_, h)| !h.task.is_finished())
            .map(|(k, _)| k.clone())
            .collect()
    }

    /// Stops everything.
    pub fn shutdown(&self) {
        for (_, h) in self
            .inner
            .tasks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain()
        {
            h.task.abort();
        }
    }
}

async fn set_status(inner: &Inner, id: &str, status: AccountStatus, detail: Option<&str>) {
    let result = async {
        let mut conn = inner.store.pool().acquire().await?;
        set_account_status(&mut conn, id, status, detail).await
    }
    .await;
    match result {
        Ok(u) if u.changed() => inner.store.announce().await,
        Ok(_) => {}
        Err(e) => tracing::warn!(account = id, error = %e, "could not record account status"),
    }
}

/// Loads and opens every secret stored for an account, by kind.
pub async fn load_account_secrets(
    store: &Store,
    key: &MasterKey,
    id: &str,
) -> Result<HashMap<String, Vec<u8>>, String> {
    let kinds: Vec<String> =
        mael_store::sqlx::query_scalar("SELECT kind FROM account_secret WHERE account_id = ?1")
            .bind(id)
            .fetch_all(store.pool())
            .await
            .map_err(|e| e.to_string())?;
    let mut out = HashMap::new();
    for kind in kinds {
        let mut conn = store.pool().acquire().await.map_err(|e| e.to_string())?;
        if let Some(v) = mael_core::secrets::get_secret(&mut conn, key, id, &kind)
            .await
            .map_err(|e| e.to_string())?
        {
            out.insert(kind, v);
        }
    }
    Ok(out)
}

async fn load_secrets(inner: &Inner, id: &str) -> Result<HashMap<String, Vec<u8>>, String> {
    load_account_secrets(&inner.store, &inner.key, id).await
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn jitter(d: Duration) -> Duration {
    // Up to +25 % without a RNG dependency: derive from the clock.
    let extra = (now_ms() as u64 % 250) as f64 / 1000.0;
    d.mul_f64(1.0 + extra)
}

/// One account's lifetime: connect, sync, wait, repeat; back off on failures.
async fn run_account(inner: Arc<Inner>, id: String, wake: Arc<Notify>) {
    let cfg = inner.config;
    let mut backoff = cfg.backoff_min;
    loop {
        let account = match get_account(
            &mut *match inner.store.pool().acquire().await {
                Ok(c) => c,
                Err(_) => {
                    tokio::time::sleep(backoff).await;
                    continue;
                }
            },
            &id,
        )
        .await
        {
            Ok(Some(a)) => a,
            Ok(None) => return, // deleted
            Err(e) => {
                tracing::warn!(account = %id, error = %e, "cannot load account");
                tokio::time::sleep(jitter(backoff)).await;
                continue;
            }
        };
        set_status(&inner, &id, AccountStatus::Syncing, None).await;
        match run_session(&inner, &account, &wake).await {
            // Unreachable in practice: sessions loop until an error.
            Ok(()) => {}
            Err(SessionEnd::Auth(msg)) => {
                tracing::warn!(account = %id, "authentication failed");
                set_status(&inner, &id, AccountStatus::AuthError, Some(&msg)).await;
                // Wait for the user to fix credentials (sync_now / restart) or a long timeout.
                let _ = tokio::time::timeout(cfg.auth_retry, wake.notified()).await;
                backoff = cfg.backoff_min;
            }
            Err(SessionEnd::Transient(msg)) => {
                tracing::info!(account = %id, error = %msg, retry_in = ?backoff, "sync failed, will retry");
                set_status(&inner, &id, AccountStatus::Offline, Some(&msg)).await;
                let _ = tokio::time::timeout(jitter(backoff), wake.notified()).await;
                backoff = (backoff * 2).min(cfg.backoff_max);
            }
            Err(SessionEnd::Fatal(msg)) => {
                tracing::error!(account = %id, error = %msg, "sync stopped");
                set_status(&inner, &id, AccountStatus::Offline, Some(&msg)).await;
                return;
            }
        }
    }
}

enum SessionEnd {
    Auth(String),
    Transient(String),
    Fatal(String),
}

impl From<SyncError> for SessionEnd {
    fn from(e: SyncError) -> Self {
        match e {
            SyncError::Provider(ProviderError::Auth(m)) => SessionEnd::Auth(m),
            SyncError::Provider(p) if p.is_transient() => SessionEnd::Transient(p.to_string()),
            SyncError::Provider(p) => SessionEnd::Transient(p.to_string()),
            SyncError::Store(s) => SessionEnd::Transient(s.to_string()),
        }
    }
}

async fn run_session(
    inner: &Inner,
    account: &AccountRecord,
    wake: &Notify,
) -> Result<(), SessionEnd> {
    let secrets = load_secrets(inner, &account.id)
        .await
        .map_err(SessionEnd::Transient)?;
    let mut adapter = inner
        .factory
        .create(account, &secrets)
        .await
        .map_err(|e| match e {
            ProviderError::Auth(m) => SessionEnd::Auth(m),
            other => SessionEnd::Fatal(other.to_string()),
        })?;
    adapter.connect().await.map_err(SyncError::Provider)?;
    ensure_threading(adapter.as_mut(), &inner.store, account).await?;
    loop {
        let policy = SyncPolicy::default();
        let bodies = BodyPolicy {
            since: now_ms() - inner.config.body_window_days * 86_400_000,
            batch: inner.config.body_batch,
        };
        let report = sync_account(
            adapter.as_mut(),
            &inner.store,
            &inner.blobs,
            account,
            &policy,
            bodies,
        )
        .await;
        let report = match report {
            Ok(r) => r,
            Err(e) => {
                if let SyncError::Provider(p) = &e {
                    crate::engine::record_if_rate_limited(&inner.store, &account.id, p).await;
                }
                return Err(e.into());
            }
        };
        set_status(inner, &account.id, AccountStatus::Ok, None).await;
        if let Some(ops) = inner.ops.get() {
            ops.after_sync(account, report.arrivals.clone()).await;
        }
        if report.bodies_remaining > 0 {
            // More bodies to download: go again at once, but stay responsive to new mail.
            set_status(inner, &account.id, AccountStatus::Syncing, None).await;
            continue;
        }
        tokio::select! {
            r = adapter.wait_for_changes(inner.config.idle_wait) => { r.map_err(SyncError::Provider)?; }
            () = wake.notified() => {}
        }
        set_status(inner, &account.id, AccountStatus::Syncing, None).await;
    }
}
