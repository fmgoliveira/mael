//! The Graph adapter inside the real sync engine and operations engine, against the fake API.

mod support;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_proto::{
    AccountId, AccountStatus, IdentityId, Op, OpEnvelope, OpId, OpOutcome, Provider, ThreadId,
};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::threads::{list_page, View};
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError, SyncPolicy};
use mael_sync::conformance::sample_message;
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::AdapterFactory;
use support::{adapter_for, fast, Fake};

const USER: &str = "u1";

struct Factory(Fake);

#[async_trait]
impl AdapterFactory for Factory {
    async fn create(
        &self,
        _a: &AccountRecord,
        _s: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        Ok(Box::new(adapter_for(&self.0, fast()).await))
    }
}

struct Env {
    _dir: tempfile::TempDir,
    fake: Fake,
    store: Store,
    blobs: BlobStore,
    ops: OpsEngine,
    account: AccountRecord,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let fake = Fake::default();
    let account = AccountRecord {
        id: "a1".into(),
        user_id: USER.into(),
        name: "Me".into(),
        email: "me@example.com".into(),
        provider: Provider::Graph,
        color: 1,
        config: serde_json::json!({}),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account).await.unwrap();
    upsert_identity(
        &mut conn,
        USER,
        &mael_proto::Identity {
            id: IdentityId::new("i1"),
            account_id: AccountId::new("a1"),
            name: "Me".into(),
            email: "me@example.com".into(),
            is_default: true,
            kind: Default::default(),
            signature_new: None,
            signature_reply: None,
            hidden: false,
        },
    )
    .await
    .unwrap();
    drop(conn);
    let ops = OpsEngine::new(
        store.clone(),
        blobs.clone(),
        MasterKey::from_bytes([1; 32]),
        Arc::new(Factory(fake.clone())),
    );
    Env {
        _dir: dir,
        fake,
        store,
        blobs,
        ops,
        account,
    }
}

impl Env {
    async fn sync(&self) {
        let mut a = adapter_for(&self.fake, fast()).await;
        a.connect().await.unwrap();
        sync_account(
            &mut a,
            &self.store,
            &self.blobs,
            &self.account,
            &SyncPolicy::default(),
            BodyPolicy {
                since: 0,
                batch: 50,
            },
        )
        .await
        .unwrap();
    }

    async fn run(&self, op: Op) -> OpOutcome {
        let id = mael_store::new_id();
        self.ops
            .execute(
                USER,
                vec![OpEnvelope {
                    id: OpId::new(id),
                    op,
                }],
            )
            .await
            .remove(0)
            .outcome
    }

    async fn thread(&self, subject: &str) -> ThreadId {
        let id: String = mael_store::sqlx::query_scalar(
            "SELECT id FROM thread WHERE subject = ?1 AND deleted = 0",
        )
        .bind(subject)
        .fetch_one(self.store.pool())
        .await
        .unwrap();
        ThreadId::new(id)
    }

    async fn view(&self, v: View) -> Vec<String> {
        let mut conn = self.store.pool().acquire().await.unwrap();
        list_page(&mut conn, USER, &v, None, 50)
            .await
            .unwrap()
            .into_iter()
            .map(|t| t.subject)
            .collect()
    }
}

fn applied(o: &OpOutcome) -> bool {
    matches!(o, OpOutcome::Applied)
}

#[tokio::test]
async fn done_follows_graph_id_changes_and_stays_one_message() {
    let e = env().await;
    let m = e.fake.add("inbox", &sample_message(1, "one"), false);
    e.fake.add("sentitems", &sample_message(2, "mine"), true);
    e.sync().await;
    let t = e.thread("one").await;
    assert_eq!(e.view(View::AllInboxes).await, vec!["one"]);

    // Done moves it to Archive; Graph hands out a new id for the moved copy.
    assert!(applied(
        &e.run(Op::Archive {
            thread_ids: vec![t.clone()]
        })
        .await
    ));
    assert!(!e.fake.exists(&m));
    assert_eq!(e.fake.find("archive").len(), 1);
    e.sync().await;
    assert_eq!(e.view(View::Done).await, vec!["one"]);
    assert!(e.view(View::AllInboxes).await.is_empty());
    let n: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message WHERE deleted = 0 AND subject = 'one'",
    )
    .fetch_one(e.store.pool())
    .await
    .unwrap();
    assert_eq!(n, 1, "no duplicate after the id changed");

    // Undone and read/star flags round-trip.
    assert!(applied(
        &e.run(Op::Undone {
            thread_ids: vec![t.clone()]
        })
        .await
    ));
    assert_eq!(e.fake.find("inbox").len(), 1);
    assert!(applied(
        &e.run(Op::MarkRead {
            thread_ids: vec![t.clone()],
            read: true
        })
        .await
    ));
    assert!(applied(
        &e.run(Op::Star {
            thread_ids: vec![t.clone()],
            starred: true
        })
        .await
    ));
    let id = e.fake.find("inbox").remove(0);
    assert!(e.fake.is_read(&id) && e.fake.is_flagged(&id));
    e.sync().await;
    assert_eq!(e.view(View::AllInboxes).await, vec!["one"]);
}

#[tokio::test]
async fn sync_imports_proxy_addresses_and_contacts() {
    let e = env().await;
    e.fake.set_me(serde_json::json!({
        "displayName": "Me", "mail": "me@example.com", "userPrincipalName": "me@example.com",
        "proxyAddresses": ["SMTP:me@example.com", "smtp:team@example.com", "x500:/o=whatever"]
    }));
    e.fake.set_contacts(vec![serde_json::json!({
        "displayName": "Cy Contact",
        "emailAddresses": [{"name": "Cy", "address": "cy@contact.test"}]
    })]);
    e.sync().await;
    let emails: Vec<String> = mael_store::sqlx::query_scalar(
        "SELECT email FROM identity WHERE deleted = 0 ORDER BY email",
    )
    .fetch_all(e.store.pool())
    .await
    .unwrap();
    assert_eq!(emails, ["me@example.com", "team@example.com"]);
    let mut conn = e.store.pool().acquire().await.unwrap();
    let hits = mael_store::contacts::suggest(&mut conn, USER, "cy", 5)
        .await
        .unwrap();
    assert_eq!(hits.len(), 1);
}

#[tokio::test]
async fn bare_delta_items_are_fetched_whole_and_never_wipe_a_message() {
    let e = env().await;
    let first = e
        .fake
        .add("deleteditems", &sample_message(1, "kept"), false);
    // One adapter for both passes: the fake's delta links name its own address.
    let mut a = adapter_for(&e.fake, fast()).await;
    a.connect().await.unwrap();
    // No body downloads, so an envelope can only come from the adapter.
    let headers_only = BodyPolicy {
        since: i64::MAX,
        batch: 50,
    };
    let policy = SyncPolicy::default();
    sync_account(
        &mut a,
        &e.store,
        &e.blobs,
        &e.account,
        &policy,
        headers_only,
    )
    .await
    .unwrap();

    // From now on incremental delta returns only `id` and `isRead`, as Graph sometimes does.
    e.fake.hollow_deltas(true);
    e.fake.set_read(&first, true);
    e.fake
        .add("deleteditems", &sample_message(2, "arrived bare"), false);
    sync_account(
        &mut a,
        &e.store,
        &e.blobs,
        &e.account,
        &policy,
        headers_only,
    )
    .await
    .unwrap();

    let rows: Vec<(String, String, i64, bool, Option<String>)> = mael_store::sqlx::query_as(
        "SELECT subject, from_addrs, date, seen, raw_blob FROM message WHERE deleted = 0
         ORDER BY subject",
    )
    .fetch_all(e.store.pool())
    .await
    .unwrap();
    assert_eq!(rows.len(), 2);
    for (subject, from, date, _, body) in &rows {
        assert!(!subject.is_empty(), "envelope kept: {rows:?}");
        assert_ne!(from, "[]");
        assert!(*date > 0);
        // Came from the adapter, not from the repair that downloads the whole message.
        assert!(body.is_none());
    }
    assert_eq!(rows[1].0, "kept");
    assert!(rows[1].3, "the read flag still arrives");
}
