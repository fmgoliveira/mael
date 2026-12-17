//! Mail the provider will send later is listed as Scheduled, not as Sent.

use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::provider_scheduled;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, SyncPolicy};
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ingest::move_scheduled_out_of_sent;

fn mail(subject: &str, date: &str, id: &str) -> Vec<u8> {
    format!(
        "From: me@example.com\r\nTo: bob@example.com\r\nSubject: {subject}\r\nDate: {date}\r\nMessage-ID: <{id}@example.com>\r\n\r\nHi\r\n"
    )
    .into_bytes()
}

async fn setup(
    raw: Vec<u8>,
) -> (
    tempfile::TempDir,
    Store,
    BlobStore,
    AccountRecord,
    FakeServer,
) {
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
    let server = FakeServer::new();
    server.add_message("Sent", &raw, true);
    (dir, store, blobs, account, server)
}

async fn sync(store: &Store, blobs: &BlobStore, account: &AccountRecord, server: &FakeServer) {
    let mut a = server.adapter();
    a.connect().await.unwrap();
    sync_account(
        &mut a,
        store,
        blobs,
        account,
        &SyncPolicy::default(),
        BodyPolicy {
            since: i64::MAX,
            batch: 50,
        },
    )
    .await
    .unwrap();
}

async fn count(store: &Store, sql: &str) -> i64 {
    mael_store::sqlx::query_scalar(mael_store::sqlx::AssertSqlSafe(sql.to_owned()))
        .fetch_one(&mut *store.pool().acquire().await.unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn future_dated_sent_mail_is_scheduled_not_sent() {
    let (_d, store, blobs, account, server) =
        setup(mail("Later", "Tue, 03 Dec 2999 10:00:00 +0000", "s1")).await;
    sync(&store, &blobs, &account, &server).await;
    assert_eq!(count(&store, "SELECT COUNT(*) FROM message").await, 0);
    let list = provider_scheduled::list(&mut store.pool().acquire().await.unwrap(), "u1")
        .await
        .unwrap();
    assert_eq!(list.len(), 1);
    assert!(list[0].provider && list[0].scheduled);
    assert_eq!(list[0].draft.subject, "Later");
}

#[tokio::test]
async fn ordinary_sent_mail_stays_in_sent() {
    let (_d, store, blobs, account, server) =
        setup(mail("Now", "Tue, 03 Dec 2024 10:00:00 +0000", "s2")).await;
    sync(&store, &blobs, &account, &server).await;
    assert_eq!(count(&store, "SELECT COUNT(*) FROM message").await, 1);
    assert_eq!(
        count(&store, "SELECT COUNT(*) FROM provider_scheduled").await,
        0
    );
}

#[tokio::test]
async fn already_stored_future_mail_is_moved_at_start_up() {
    let (_d, store, blobs, account, server) =
        setup(mail("Old", "Tue, 03 Dec 2024 10:00:00 +0000", "s3")).await;
    sync(&store, &blobs, &account, &server).await;
    // The state older versions left behind: the same mail, dated in the future.
    mael_store::sqlx::query("UPDATE message SET date = 32503680000000")
        .execute(&mut *store.pool().acquire().await.unwrap())
        .await
        .unwrap();
    assert_eq!(move_scheduled_out_of_sent(&store).await.unwrap(), 1);
    assert_eq!(
        count(&store, "SELECT COUNT(*) FROM message_mailbox").await,
        0
    );
    assert_eq!(
        count(
            &store,
            "SELECT COUNT(*) FROM provider_scheduled WHERE deleted = 0"
        )
        .await,
        1
    );
    assert_eq!(move_scheduled_out_of_sent(&store).await.unwrap(), 0);
}
