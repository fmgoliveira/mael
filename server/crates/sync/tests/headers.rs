//! Stored headers survive header-less updates, and wiped headers come back.

use mael_proto::{AccountStatus, MessageFlags, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::messages::get_message;
use mael_store::Store;
use mael_sync::adapter::{MailboxDelta, ProviderAdapter, RawContent, RemoteMessage, SyncPolicy};
use mael_sync::conformance::sample_message;
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ingest::{apply_delta, message_id_for, restore_missing_headers, IngestCtx};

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

    async fn inbox(&self) -> String {
        mael_store::sqlx::query_scalar("SELECT id FROM mailbox WHERE remote_id = 'INBOX'")
            .fetch_one(&mut *self.store.pool().acquire().await.unwrap())
            .await
            .unwrap()
    }

    async fn exec(&self, sql: &str) {
        mael_store::sqlx::query(mael_store::sqlx::AssertSqlSafe(sql.to_owned()))
            .execute(&mut *self.store.pool().acquire().await.unwrap())
            .await
            .unwrap();
    }

    async fn subject_and_date(&self, id: &str) -> (String, i64, usize) {
        let m = get_message(&mut self.store.pool().acquire().await.unwrap(), id)
            .await
            .unwrap()
            .unwrap();
        (m.headers.subject, m.headers.date.0, m.headers.from.len())
    }
}

#[tokio::test]
async fn a_flags_only_update_keeps_the_stored_headers() {
    let env = env().await;
    let uid = env
        .server
        .add_message("INBOX", &sample_message(1, "Quarterly numbers"), false);
    env.sync(false).await;
    let inbox = env.inbox().await;
    let id = message_id_for("a1", &inbox, &uid);
    let before = env.subject_and_date(&id).await;
    assert_eq!(before.0, "Quarterly numbers");

    // What an IMAP server's unsolicited `* n FETCH (UID u FLAGS (\Seen))` turns into.
    let ctx = IngestCtx {
        store: env.store.clone(),
        blobs: env.blobs.clone(),
        user_id: "u1".into(),
        account_id: "a1".into(),
        mailbox_id: inbox,
        live: true,
        gatekeeper: false,
    };
    apply_delta(
        &ctx,
        MailboxDelta {
            upserts: vec![RemoteMessage {
                remote_id: uid,
                flags: MessageFlags {
                    seen: true,
                    ..Default::default()
                },
                internal_date: 0,
                size: 0,
                raw: RawContent::Headers(Vec::new()),
                thread_key: None,
                scheduled: false,
            }],
            removed: vec![],
        },
    )
    .await
    .unwrap();

    assert_eq!(env.subject_and_date(&id).await, before);
    let m = get_message(&mut env.store.pool().acquire().await.unwrap(), &id)
        .await
        .unwrap()
        .unwrap();
    assert!(m.flags.seen, "the flags still change");
}

#[tokio::test]
async fn sync_fetches_the_body_of_a_headerless_message_of_any_age_to_restore_it() {
    let env = env().await;
    let uid = env
        .server
        .add_message("INBOX", &sample_message(2, "Lunch on Friday"), false);
    env.sync(false).await;
    let id = message_id_for("a1", &env.inbox().await, &uid);
    // The damage as found in a real database: no headers, date 0, no body cached.
    env.exec(&format!(
        "UPDATE message SET subject = '', from_addrs = '[]', to_addrs = '[]', msgid_header = NULL,
             date = 0, raw_blob = NULL WHERE id = '{id}'"
    ))
    .await;

    env.sync(false).await;

    let (subject, date, from) = env.subject_and_date(&id).await;
    assert_eq!(subject, "Lunch on Friday");
    assert!(date > 0);
    assert_eq!(from, 1);
}

#[tokio::test]
async fn start_up_restores_headers_from_a_cached_body() {
    let env = env().await;
    let uid = env
        .server
        .add_message("INBOX", &sample_message(3, "Invoice 42"), false);
    env.sync(true).await;
    let id = message_id_for("a1", &env.inbox().await, &uid);
    env.exec(&format!(
        "UPDATE message SET subject = '', from_addrs = '[]', to_addrs = '[]', msgid_header = NULL,
             date = 0 WHERE id = '{id}'"
    ))
    .await;

    assert_eq!(
        restore_missing_headers(&env.store, &env.blobs)
            .await
            .unwrap(),
        1
    );
    let (subject, date, from) = env.subject_and_date(&id).await;
    assert_eq!(subject, "Invoice 42");
    assert!(date > 0);
    assert_eq!(from, 1);
    // Nothing left to do on the next start.
    assert_eq!(
        restore_missing_headers(&env.store, &env.blobs)
            .await
            .unwrap(),
        0
    );
}
