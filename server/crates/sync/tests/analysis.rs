//! Analysis of message bodies and headers: trackers and phishing hints, at ingest and for mail
//! cached earlier.

use mael_proto::{AccountStatus, Provider};
use mael_proto::{MessageWarning, TrackerHit, WarningKind};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::messages::get_message;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, SyncPolicy};
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ingest::{analyse_cached_trackers, check_cached_warnings, message_id_for};

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    blobs: BlobStore,
    server: FakeServer,
    account: AccountRecord,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let account = AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "Me".into(),
        email: "me@example.com".into(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({}),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    upsert_account(&mut store.pool().acquire().await.unwrap(), &account)
        .await
        .unwrap();
    Env {
        _dir: dir,
        store,
        blobs,
        server: FakeServer::new(),
        account,
    }
}

impl Env {
    async fn sync(&self, with_bodies: bool) {
        let mut a = self.server.adapter();
        a.connect().await.unwrap();
        sync_account(
            &mut a,
            &self.store,
            &self.blobs,
            &self.account,
            &SyncPolicy::default(),
            BodyPolicy {
                // Far in the future: no ordinary body backfill.
                since: if with_bodies { 0 } else { i64::MAX },
                batch: 50,
            },
        )
        .await
        .unwrap();
    }

    async fn exec(&self, sql: &str) {
        mael_store::sqlx::query(mael_store::sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut *self.store.pool().acquire().await.unwrap())
            .await
            .unwrap();
    }

    async fn inbox(&self) -> String {
        mael_store::sqlx::query_scalar("SELECT id FROM mailbox WHERE remote_id = 'INBOX'")
            .fetch_one(&mut *self.store.pool().acquire().await.unwrap())
            .await
            .unwrap()
    }

    async fn trackers(&self, id: &str) -> Option<Vec<TrackerHit>> {
        get_message(&mut self.store.pool().acquire().await.unwrap(), id)
            .await
            .unwrap()
            .unwrap()
            .trackers
    }
}

impl Env {
    async fn warnings(&self, id: &str) -> Option<Vec<MessageWarning>> {
        get_message(&mut self.store.pool().acquire().await.unwrap(), id)
            .await
            .unwrap()
            .unwrap()
            .warnings
    }
}

fn mail_from(n: usize, from: &str, extra: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: Account {n}\r\nDate: Tue, 03 Dec 2024 10:{:02}:00 +0000\r\nMessage-ID: <w-{n}@example.com>\r\n{extra}MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nHello\r\n",
        n % 60
    )
    .into_bytes()
}

const KNOWN: &str = "INSERT INTO contact (id, user_id, email, last_used, sent_count) VALUES ('c1', 'u1', 'help@paypal.com', 5, 2)";

#[tokio::test]
async fn warnings_cover_failed_auth_lookalikes_and_clean_mail() {
    let env = env().await;
    env.sync(true).await;
    env.exec(KNOWN).await;
    let fake = env.server.add_message(
        "INBOX",
        &mail_from(1, "PayPal <service@paypa1.com>", "Authentication-Results: mx.example.net; spf=pass; dkim=fail header.d=paypa1.com; dmarc=pass\r\n"),
        false,
    );
    let clean = env.server.add_message(
        "INBOX",
        &mail_from(
            2,
            "Ana <ana@example.org>",
            "Authentication-Results: mx.example.net; spf=pass; dkim=pass; dmarc=pass\r\n",
        ),
        false,
    );
    let headerless =
        env.server
            .add_message("INBOX", &mail_from(3, "Bo <bo@example.net>", ""), false);
    env.sync(true).await;
    let inbox = env.inbox().await;
    let w = env
        .warnings(&message_id_for("a1", &inbox, &fake))
        .await
        .unwrap();
    let kinds: Vec<_> = w.iter().map(|w| w.kind).collect();
    assert_eq!(
        kinds,
        [WarningKind::AuthFailed, WarningKind::LookalikeDomain],
        "{w:?}"
    );
    assert_eq!(w[1].detail.as_deref(), Some("paypal.com"));
    assert_eq!(
        env.warnings(&message_id_for("a1", &inbox, &clean)).await,
        Some(vec![])
    );
    // No Authentication-Results at all: unknown, never a warning.
    assert_eq!(
        env.warnings(&message_id_for("a1", &inbox, &headerless))
            .await,
        Some(vec![])
    );
}

#[tokio::test]
async fn cached_mail_is_checked_once_and_a_trusted_sender_gets_nothing() {
    let env = env().await;
    env.sync(true).await;
    env.exec(KNOWN).await;
    let uid = env.server.add_message(
        "INBOX",
        &mail_from(1, "Pay <service@paypa1.com>", ""),
        false,
    );
    env.sync(true).await;
    let id = message_id_for("a1", &env.inbox().await, &uid);
    env.exec("UPDATE message SET warnings = NULL").await;
    assert_eq!(env.warnings(&id).await, None);
    assert_eq!(
        check_cached_warnings(&env.store, &env.blobs).await.unwrap(),
        1
    );
    assert_eq!(env.warnings(&id).await.unwrap().len(), 1);
    assert_eq!(
        check_cached_warnings(&env.store, &env.blobs).await.unwrap(),
        0
    );

    // Trusting the sender clears the hint now and for mail that arrives later.
    let mut conn = env.store.pool().acquire().await.unwrap();
    mael_store::senders::set_trusted_sender(&mut conn, "u1", "service@paypa1.com")
        .await
        .unwrap();
    mael_store::messages::clear_warnings_from(&mut conn, "u1", "service@paypa1.com")
        .await
        .unwrap();
    drop(conn);
    assert_eq!(env.warnings(&id).await, Some(vec![]));
    env.exec("UPDATE message SET warnings = NULL").await;
    check_cached_warnings(&env.store, &env.blobs).await.unwrap();
    assert_eq!(env.warnings(&id).await, Some(vec![]));
}

fn html_mail(n: usize, html: &str) -> Vec<u8> {
    format!(
        "From: News <news{n}@example.com>\r\nTo: me@example.com\r\nSubject: Deals {n}\r\nDate: Tue, 03 Dec 2024 10:{:02}:00 +0000\r\nMessage-ID: <trk-{n}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n",
        n % 60
    )
    .into_bytes()
}

const TRACKED: &str = r#"<p>Hi</p><img src="https://abc.list-manage.com/track/open.php?u=1" width="1" height="1"><img src="https://stats.shop.example/p.gif" width="1" height="1"><a href="https://click.list-manage.com/track/click?u=1">Shop</a>"#;

#[tokio::test]
async fn trackers_are_stored_with_the_body_and_a_plain_mail_has_none() {
    let env = env().await;
    let tracked = env
        .server
        .add_message("INBOX", &html_mail(1, TRACKED), false);
    let plain = env.server.add_message(
        "INBOX",
        &html_mail(
            2,
            r#"<p>Lunch?</p><a href="https://example.com/m">menu</a>"#,
        ),
        false,
    );
    env.sync(true).await;
    let inbox = env.inbox().await;
    let hits = env
        .trackers(&message_id_for("a1", &inbox, &tracked))
        .await
        .unwrap();
    assert_eq!(hits.len(), 3, "{hits:?}");
    assert_eq!(
        env.trackers(&message_id_for("a1", &inbox, &plain)).await,
        Some(vec![])
    );
}

#[tokio::test]
async fn a_message_without_a_cached_body_has_no_analysis_and_start_up_catches_up() {
    let env = env().await;
    let uid = env
        .server
        .add_message("INBOX", &html_mail(1, TRACKED), false);
    env.sync(true).await;
    let id = message_id_for("a1", &env.inbox().await, &uid);
    // A body cached before the column existed.
    env.exec("UPDATE message SET trackers = NULL").await;
    assert_eq!(env.trackers(&id).await, None);
    let n = analyse_cached_trackers(&env.store, &env.blobs)
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert_eq!(env.trackers(&id).await.unwrap().len(), 3);
    // Done once: nothing left to analyse.
    assert_eq!(
        analyse_cached_trackers(&env.store, &env.blobs)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn mail_in_sent_never_shows_trackers() {
    let env = env().await;
    let uid = env
        .server
        .add_message("INBOX", &html_mail(1, TRACKED), false);
    env.sync(true).await;
    let id = message_id_for("a1", &env.inbox().await, &uid);
    env.exec("UPDATE mailbox SET role = 'sent'").await;
    env.exec("UPDATE message SET trackers = NULL").await;
    analyse_cached_trackers(&env.store, &env.blobs)
        .await
        .unwrap();
    assert_eq!(env.trackers(&id).await, Some(vec![]));
}
