//! Tracker analysis of message bodies: at ingest and for bodies cached earlier.

use mael_proto::TrackerHit;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::messages::get_message;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, SyncPolicy};
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ingest::{analyse_cached_trackers, message_id_for};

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
