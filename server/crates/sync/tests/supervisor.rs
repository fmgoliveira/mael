//! Supervisor behaviour against the in-memory provider: sync, status changes, recovery.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{get_account, upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::changes::changes_since;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use mael_sync::conformance::sample_message;
use mael_sync::fake::FakeServer;
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::{AdapterFactory, Supervisor, SupervisorConfig};

struct Factory(FakeServer);

#[async_trait]
impl AdapterFactory for Factory {
    async fn create(
        &self,
        _account: &AccountRecord,
        _secrets: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        Ok(Box::new(self.0.adapter()))
    }
}

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    server: FakeServer,
    sup: Supervisor,
    ops: OpsEngine,
}

async fn env() -> Env {
    env_waiting(Duration::from_millis(50)).await
}

async fn env_waiting(idle_wait: Duration) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("mael.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let server = FakeServer::new();
    let cfg = SupervisorConfig {
        backoff_min: Duration::from_millis(150),
        backoff_max: Duration::from_millis(300),
        idle_wait,
        auth_retry: Duration::from_secs(30),
        body_window_days: 365,
        body_batch: 50,
    };
    let factory: Arc<dyn AdapterFactory> = Arc::new(Factory(server.clone()));
    let key = MasterKey::from_bytes([7; 32]);
    let ops = OpsEngine::new(store.clone(), blobs.clone(), key.clone(), factory.clone());
    let sup = Supervisor::new(store.clone(), blobs, key, factory, cfg).with_ops(ops.clone());
    let rec = AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "Test".into(),
        email: "me@example.com".into(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({}),
        status: AccountStatus::Syncing,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &rec).await.unwrap();
    drop(conn);
    Env {
        _dir: dir,
        store,
        server,
        sup,
        ops,
    }
}

async fn status(store: &Store) -> (AccountStatus, Option<String>) {
    let mut c = store.pool().acquire().await.unwrap();
    let a = get_account(&mut c, "a1").await.unwrap().unwrap();
    (a.status, a.status_detail)
}

async fn wait_for<F: Fn(AccountStatus) -> bool>(store: &Store, f: F) -> AccountStatus {
    for _ in 0..200 {
        let (s, _) = status(store).await;
        if f(s) {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("status never reached; now {:?}", status(store).await);
}

async fn message_count(store: &Store) -> i64 {
    mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message")
        .fetch_one(store.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn syncs_and_picks_up_new_mail() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sup.start("a1");
    wait_for(&e.store, |s| s == AccountStatus::Ok).await;
    for _ in 0..100 {
        if message_count(&e.store).await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(message_count(&e.store).await, 1);

    e.server
        .add_message("INBOX", &sample_message(2, "two"), false);
    e.sup.sync_now("a1");
    for _ in 0..100 {
        if message_count(&e.store).await == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(message_count(&e.store).await, 2);
    e.sup.shutdown();
}

#[tokio::test]
async fn the_engine_can_wake_an_accounts_sync_without_waiting_for_the_next_pass() {
    // Passes are far apart here: only a wake-up brings the new message in quickly.
    let e = env_waiting(Duration::from_secs(60)).await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sup.start("a1");
    for _ in 0..100 {
        if message_count(&e.store).await == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(message_count(&e.store).await, 1);

    // As after a send: the copy lands in Sent, and the engine asks for a sync.
    e.server
        .add_message("Sent", &sample_message(2, "two"), true);
    e.ops.request_sync("a1");
    for _ in 0..100 {
        if message_count(&e.store).await == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert_eq!(message_count(&e.store).await, 2);
    e.sup.shutdown();
}

#[tokio::test]
async fn auth_failure_sets_auth_error_and_is_pushed_as_a_change() {
    let e = env().await;
    let before = e.store.current_modseq().await.unwrap();
    e.server
        .fail_next(ProviderError::Auth("bad password".into()));
    e.sup.start("a1");
    wait_for(&e.store, |s| s == AccountStatus::AuthError).await;
    let (_, detail) = status(&e.store).await;
    assert_eq!(detail.as_deref(), Some("bad password"));

    // The status change is in the change log, so connected clients learn of it.
    // The status column and its change-log entry are written a moment apart, so wait for the entry.
    let mut text = String::new();
    for _ in 0..100 {
        let mut conn = e.store.pool().acquire().await.unwrap();
        let ch = changes_since(&mut conn, "u1", before, 100).await.unwrap();
        text = format!("{ch:?}");
        if text.contains("AuthError") || text.contains("auth_error") {
            break;
        }
        drop(conn);
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(
        text.contains("AuthError") || text.contains("auth_error"),
        "{text}"
    );

    // Fixing the credentials and asking for a sync recovers.
    e.sup.sync_now("a1");
    wait_for(&e.store, |s| s == AccountStatus::Ok).await;
    e.sup.shutdown();
}

#[tokio::test]
async fn transient_failure_goes_offline_then_recovers() {
    let e = env().await;
    e.server.fail_next(ProviderError::Offline("down".into()));
    e.sup.start("a1");
    wait_for(&e.store, |s| s == AccountStatus::Offline).await;
    wait_for(&e.store, |s| s == AccountStatus::Ok).await;
    e.sup.shutdown();
}

#[tokio::test]
async fn stop_ends_the_task() {
    let e = env().await;
    e.sup.start("a1");
    assert!(e.sup.running().contains("a1"));
    e.sup.stop("a1");
    assert!(e.sup.running().is_empty());
}
