//! The supervisor + IMAP adapter + store, end to end against GreenMail: changes made by another
//! client show up quickly, and a dropped connection recovers by itself.
#![cfg(feature = "imap-it")]

mod support;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use mael_core::crypto::MasterKey;
use mael_core::secrets::put_secret;
use mael_imap::ImapFactory;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::conformance::sample_message;
use mael_sync::supervisor::{Supervisor, SupervisorConfig};
use support::{TestServer, TestUser};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// A TCP forwarder whose live connections can be cut, to simulate a dropped link.
struct Proxy {
    port: u16,
    conns: Arc<Mutex<Vec<JoinHandle<()>>>>,
    _accept: JoinHandle<()>,
}

impl Proxy {
    async fn start(target_host: String, target_port: u16) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let conns: Arc<Mutex<Vec<JoinHandle<()>>>> = Arc::default();
        let list = conns.clone();
        let accept = tokio::spawn(async move {
            while let Ok((mut client, _)) = listener.accept().await {
                let host = target_host.clone();
                let h = tokio::spawn(async move {
                    if let Ok(mut upstream) =
                        tokio::net::TcpStream::connect((host.as_str(), target_port)).await
                    {
                        let _ = tokio::io::copy_bidirectional(&mut client, &mut upstream).await;
                    }
                });
                list.lock().unwrap().push(h);
            }
        });
        Self {
            port,
            conns,
            _accept: accept,
        }
    }

    /// Aborts every open connection (the listener keeps accepting new ones).
    fn cut(&self) {
        for h in self.conns.lock().unwrap().drain(..) {
            h.abort();
        }
    }
}

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    sup: Supervisor,
    user: TestUser,
}

async fn env(port_override: Option<u16>, user: TestUser, poll: Duration) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let key = MasterKey::from_bytes([3; 32]);
    let port = port_override.unwrap_or(user.server.imap_port);
    let rec = AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "T".into(),
        email: user.email.clone(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({
            "imap_host": user.server.host, "imap_port": port, "imap_security": "plain",
            "smtp_host": user.server.host, "smtp_port": user.server.smtp_port, "smtp_security": "plain",
            "username": user.login,
        }),
        status: AccountStatus::Syncing,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &rec).await.unwrap();
    put_secret(
        &mut conn,
        &key,
        "u1",
        "a1",
        "password",
        user.password.as_bytes(),
    )
    .await
    .unwrap();
    drop(conn);
    // `poll` is the cycle for changes IDLE does not announce (flags, other mailboxes).
    let cfg = SupervisorConfig {
        backoff_min: Duration::from_millis(200),
        backoff_max: Duration::from_secs(1),
        idle_wait: poll,
        auth_retry: Duration::from_secs(60),
        body_window_days: 3650,
        body_batch: 100,
    };
    let sup = Supervisor::new(store.clone(), blobs, key, Arc::new(ImapFactory), cfg);
    Env {
        _dir: dir,
        store,
        sup,
        user,
    }
}

async fn count(store: &Store, sql: &str) -> i64 {
    mael_store::sqlx::query_scalar(mael_store::sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(store.pool())
        .await
        .unwrap()
}

async fn until(store: &Store, sql: &str, want: i64, within: Duration) -> bool {
    let end = tokio::time::Instant::now() + within;
    while tokio::time::Instant::now() < end {
        if count(store, sql).await == want {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

const ALL: &str = "SELECT COUNT(*) FROM message WHERE deleted = 0";
const UNREAD: &str = "SELECT COUNT(*) FROM message WHERE seen = 0 AND deleted = 0";

#[tokio::test]
async fn new_mail_from_another_client_arrives_via_idle() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed("INBOX", &[(&sample_message(1, "first"), false)])
        .await;
    // A one-minute poll cycle: only IDLE can explain an update within seconds.
    let e = env(None, user, Duration::from_secs(60)).await;
    e.sup.start("a1");
    assert!(
        until(&e.store, ALL, 1, Duration::from_secs(10)).await,
        "initial sync"
    );
    assert!(
        until(
            &e.store,
            "SELECT COUNT(*) FROM account WHERE status = 'ok'",
            1,
            Duration::from_secs(5)
        )
        .await
    );
    // Let the session reach IDLE.
    tokio::time::sleep(Duration::from_millis(500)).await;

    let started = std::time::Instant::now();
    e.user
        .seed("INBOX", &[(&sample_message(2, "second"), false)])
        .await;
    assert!(
        until(&e.store, ALL, 2, Duration::from_secs(5)).await,
        "new mail not seen"
    );
    eprintln!("new mail visible after {:?}", started.elapsed());
    e.sup.shutdown();
}

#[tokio::test]
async fn flag_changes_and_expunges_arrive_within_one_poll_cycle() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed(
        "INBOX",
        &[
            (&sample_message(1, "first"), false),
            (&sample_message(2, "second"), false),
        ],
    )
    .await;
    let e = env(None, user, Duration::from_secs(2)).await;
    e.sup.start("a1");
    assert!(
        until(&e.store, ALL, 2, Duration::from_secs(10)).await,
        "initial sync"
    );
    assert_eq!(count(&e.store, UNREAD).await, 2);

    let mut c = e.user.imap().await;
    c.select("INBOX").await;
    c.ok("STORE 1:2 +FLAGS.SILENT (\\Seen)").await;
    c.logout().await;
    assert!(
        until(&e.store, UNREAD, 0, Duration::from_secs(6)).await,
        "flag change not seen within a poll cycle"
    );

    let mut c = e.user.imap().await;
    c.select("INBOX").await;
    c.ok("STORE 1 +FLAGS.SILENT (\\Deleted)").await;
    c.ok("EXPUNGE").await;
    c.logout().await;
    assert!(
        until(&e.store, ALL, 1, Duration::from_secs(6)).await,
        "expunge not seen within a poll cycle"
    );
    e.sup.shutdown();
}

#[tokio::test]
async fn a_dropped_connection_recovers_by_itself() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed("INBOX", &[(&sample_message(1, "first"), false)])
        .await;
    let proxy = Proxy::start(server.host.clone(), server.imap_port).await;
    let e = env(Some(proxy.port), user, Duration::from_secs(60)).await;
    e.sup.start("a1");
    assert!(until(&e.store, ALL, 1, Duration::from_secs(10)).await);
    tokio::time::sleep(Duration::from_millis(500)).await;

    proxy.cut();
    // Mail that arrives while the link is down is picked up after the reconnect.
    e.user
        .seed("INBOX", &[(&sample_message(2, "while down"), false)])
        .await;
    assert!(
        until(&e.store, ALL, 2, Duration::from_secs(15)).await,
        "did not recover after the connection was cut"
    );
    e.sup.shutdown();
}
