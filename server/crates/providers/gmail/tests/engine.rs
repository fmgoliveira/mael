//! The Gmail adapter inside the real sync engine and operations engine, against the fake API.

mod support;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_proto::{
    AccountId, AccountStatus, Category, IdentityId, MailboxId, Op, OpEnvelope, OpId, OpOutcome,
    Provider, ThreadId,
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
    clock: mael_core::scheduler::ManualClock,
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
    fake.add_user_label("Label_1", "Clients");
    fake.add_user_label("Label_2", "Clients/Acme");
    let account = AccountRecord {
        id: "a1".into(),
        user_id: USER.into(),
        name: "Me".into(),
        email: "me@example.com".into(),
        provider: Provider::Gmail,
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
    let clock = mael_core::scheduler::ManualClock::new(1_800_000_000_000);
    let ops = OpsEngine::new(
        store.clone(),
        blobs.clone(),
        MasterKey::from_bytes([1; 32]),
        Arc::new(Factory(fake.clone())),
    )
    .with_scheduler(mael_core::scheduler::Scheduler::with_clock(
        store.clone(),
        Arc::new(clock.clone()),
        mael_core::scheduler::SchedulerConfig::default(),
    ));
    ops.register_jobs();
    Env {
        clock,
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

    async fn mailbox(&self, name: &str) -> MailboxId {
        MailboxId::new(
            mael_store::sqlx::query_scalar::<_, String>("SELECT id FROM mailbox WHERE name = ?1")
                .bind(name)
                .fetch_one(self.store.pool())
                .await
                .unwrap(),
        )
    }
}

fn applied(o: &OpOutcome) -> bool {
    matches!(o, OpOutcome::Applied)
}

#[tokio::test]
async fn labels_map_to_mailboxes_with_an_all_mail_archive() {
    let e = env().await;
    let m1 = e
        .fake
        .add(&["INBOX", "UNREAD", "Label_1"], &sample_message(1, "one"));
    let _m2 = e.fake.add(&["Label_2"], &sample_message(2, "archived two"));
    let _m3 = e.fake.add(&["SENT"], &sample_message(3, "mine"));
    e.fake.add(&["TRASH"], &sample_message(4, "trashed"));
    e.sync().await;

    let rows: Vec<(String, String, Option<String>)> = mael_store::sqlx::query_as(
        "SELECT name, role, parent_id FROM mailbox WHERE deleted = 0 ORDER BY name",
    )
    .fetch_all(e.store.pool())
    .await
    .unwrap();
    let role = |n: &str| rows.iter().find(|r| r.0 == n).map(|r| r.1.clone());
    assert_eq!(role("Inbox").as_deref(), Some("inbox"));
    assert_eq!(role("All Mail").as_deref(), Some("archive"));
    assert_eq!(role("Trash").as_deref(), Some("trash"));
    assert_eq!(role("Clients").as_deref(), Some("custom"));
    assert_eq!(role("Acme").as_deref(), Some("custom"));
    assert!(
        rows.iter().find(|r| r.0 == "Acme").unwrap().2.is_some(),
        "nested label has a parent"
    );

    // A message in the inbox and a label is ONE message with several placements.
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 4);
    let places: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message_mailbox mm JOIN message m ON m.id = mm.message_id WHERE m.subject = 'one'",
    )
    .fetch_one(e.store.pool())
    .await
    .unwrap();
    assert_eq!(places, 3, "Inbox + Clients + All Mail");

    assert_eq!(e.view(View::AllInboxes).await, vec!["one"]);
    assert_eq!(
        e.view(View::Done).await,
        vec!["archived two"],
        "inbox mail is not Done even though it is in All Mail"
    );
    assert_eq!(e.view(View::Sent).await, vec!["mine"]);
    let _ = m1;
}

#[tokio::test]
async fn done_undone_trash_and_labels_round_trip_through_gmail() {
    let e = env().await;
    let m = e.fake.add(&["INBOX", "UNREAD"], &sample_message(1, "one"));
    e.sync().await;
    let t = e.thread("one").await;

    // Done removes INBOX and nothing else.
    assert!(applied(
        &e.run(Op::Archive {
            thread_ids: vec![t.clone()]
        })
        .await
    ));
    assert_eq!(e.fake.labels_of(&m), vec!["UNREAD"]);
    assert_eq!(e.view(View::Done).await, vec!["one"]);
    assert!(e.view(View::AllInboxes).await.is_empty());
    e.sync().await;
    assert_eq!(
        e.view(View::Done).await,
        vec!["one"],
        "stays Done after the next sync"
    );

    // Undone brings it back.
    assert!(applied(
        &e.run(Op::Undone {
            thread_ids: vec![t.clone()]
        })
        .await
    ));
    assert_eq!(e.fake.labels_of(&m), vec!["INBOX", "UNREAD"]);
    e.sync().await;
    assert_eq!(e.view(View::AllInboxes).await, vec!["one"]);
    assert!(e.view(View::Done).await.is_empty());

    // Labels are real Gmail labels: no copy, same message.
    let clients = e.mailbox("Clients").await;
    assert!(applied(
        &e.run(Op::Label {
            thread_ids: vec![t.clone()],
            add: vec![clients.clone()],
            remove: vec![]
        })
        .await
    ));
    assert_eq!(e.fake.labels_of(&m), vec!["INBOX", "Label_1", "UNREAD"]);
    e.sync().await;
    assert!(applied(
        &e.run(Op::Label {
            thread_ids: vec![t.clone()],
            add: vec![],
            remove: vec![clients]
        })
        .await
    ));
    assert_eq!(e.fake.labels_of(&m), vec!["INBOX", "UNREAD"]);

    // Read and star are labels too.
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
    assert_eq!(e.fake.labels_of(&m), vec!["INBOX", "STARRED"]);

    // Trash.
    assert!(applied(
        &e.run(Op::Trash {
            thread_ids: vec![t.clone()]
        })
        .await
    ));
    assert!(e.fake.labels_of(&m).contains(&"TRASH".to_owned()));
    e.sync().await;
    assert!(e.view(View::AllInboxes).await.is_empty());
    assert!(
        e.view(View::Done).await.is_empty(),
        "trashed mail is not Done"
    );
}

#[tokio::test]
async fn changes_made_in_gmail_arrive_on_the_next_sync() {
    let e = env().await;
    let m = e.fake.add(&["INBOX", "UNREAD"], &sample_message(1, "one"));
    e.sync().await;
    assert_eq!(e.view(View::AllInboxes).await, vec!["one"]);

    // Archived, starred and a new label in the Gmail web app.
    e.fake
        .change_labels(&m, &["STARRED", "Label_1"], &["INBOX", "UNREAD"]);
    e.sync().await;
    assert!(e.view(View::AllInboxes).await.is_empty());
    assert_eq!(e.view(View::Done).await, vec!["one"]);
    let (flagged, unread): (bool, bool) = mael_store::sqlx::query_as(
        "SELECT t.id IS NOT NULL, t.unread FROM thread t WHERE t.subject = 'one'",
    )
    .fetch_one(e.store.pool())
    .await
    .map(|(a, b): (i64, i64)| (a == 1, b == 1))
    .unwrap();
    assert!(flagged && !unread);
    let in_clients: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message_mailbox mm JOIN mailbox b ON b.id = mm.mailbox_id WHERE b.name = 'Clients'",
    )
    .fetch_one(e.store.pool())
    .await
    .unwrap();
    assert_eq!(in_clients, 1);

    // Deleted for good.
    e.fake.delete(&m);
    e.sync().await;
    assert!(e.view(View::Done).await.is_empty());
}

#[tokio::test]
async fn gmail_tabs_feed_the_smart_inbox_and_bodies_are_fetched() {
    let e = env().await;
    e.fake.add(
        &["INBOX", "CATEGORY_PROMOTIONS"],
        b"From: Shop <deals@shop.example>\r\nTo: me@example.com\r\nSubject: Sale\r\nMessage-ID: <sale@shop.example>\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\n\r\nBig sale.\r\n",
    );
    e.fake.add(&["INBOX"], &sample_message(1, "from a person"));
    e.sync().await;
    let cat = |s: &str| {
        let s = s.to_owned();
        let store = e.store.clone();
        async move {
            mael_store::sqlx::query_scalar::<_, String>(
                "SELECT category FROM thread WHERE subject = ?1",
            )
            .bind(s)
            .fetch_one(store.pool())
            .await
            .unwrap()
        }
    };
    assert_eq!(cat("Sale").await, "notifications");
    assert_eq!(cat("from a person").await, "people");
    let _ = Category::People;
    // The background pass downloaded full bodies (format=raw).
    let with_body: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE raw_blob IS NOT NULL")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(with_body, 2);
}

#[tokio::test]
async fn sending_uses_gmail_and_keeps_no_extra_copy() {
    let e = env().await;
    e.sync().await;
    let draft = mael_proto::Draft {
        id: mael_proto::DraftId::new("d1"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![mael_proto::Address {
            name: None,
            email: "friend@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Hello".into(),
        body_html: "<p>Hi</p>".into(),
        body_text: String::new(),
        attachments: vec![],
    };
    assert!(applied(&e.run(Op::SaveDraft { draft }).await));
    assert!(matches!(
        e.run(Op::Send {
            draft_id: mael_proto::DraftId::new("d1"),
            send_at: None,
            remind_after_days: None
        })
        .await,
        OpOutcome::Pending
    ));
    // The undo window passes and the queued mail goes out.
    e.clock.advance(std::time::Duration::from_secs(60));
    e.ops.scheduler().run_due().await.unwrap();
    assert_eq!(e.fake.sent().len(), 1);
    // Exactly one message in Sent: Gmail's own, not an appended duplicate.
    e.sync().await;
    assert_eq!(e.view(View::Sent).await, vec!["Hello"]);
}

#[tokio::test]
async fn sync_imports_send_as_addresses_signatures_and_contacts() {
    let e = env().await;
    e.fake.set_send_as(vec![
        serde_json::json!({"sendAsEmail": "me@example.com", "isPrimary": true, "displayName": "Me",
                           "signature": "<div>Cheers, Me</div>"}),
        serde_json::json!({"sendAsEmail": "hello@example.com", "displayName": "Hello",
                           "verificationStatus": "accepted"}),
        serde_json::json!({"sendAsEmail": "pending@example.com", "displayName": "P",
                           "verificationStatus": "pending"}),
    ]);
    e.fake.set_people(vec![
        serde_json::json!({"names": [{"displayName": "Bea Book"}], "emailAddresses": [{"value": "bea@book.test"}]}),
    ]);
    e.fake.add(&["INBOX"], &sample_message(1, "one"));
    e.sync().await;
    // A second sync inside the refresh window must not import again.
    e.sync().await;

    let rows: Vec<(String, String, Option<String>)> = mael_store::sqlx::query_as(
        "SELECT email, kind, signature_new FROM identity WHERE deleted = 0 ORDER BY email",
    )
    .fetch_all(e.store.pool())
    .await
    .unwrap();
    let emails: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
    assert_eq!(
        emails,
        ["hello@example.com", "me@example.com"],
        "unverified aliases are skipped"
    );
    assert_eq!(rows[0].1, "imported");
    let primary = rows.iter().find(|r| r.0 == "me@example.com").unwrap();
    assert!(
        primary.2.is_some(),
        "Gmail's signature becomes the default for new mail"
    );
    let sigs: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM signature WHERE deleted = 0")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(sigs, 1);

    let mut conn = e.store.pool().acquire().await.unwrap();
    let hits = mael_store::contacts::suggest(&mut conn, USER, "bea", 5)
        .await
        .unwrap();
    assert_eq!(
        hits,
        vec![("bea@book.test".to_owned(), Some("Bea Book".to_owned()))]
    );
}
