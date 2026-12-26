//! Client operations against the in-memory provider.

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use mael_core::crypto::MasterKey;
use mael_core::scheduler::{ManualClock, Scheduler, SchedulerConfig};
use mael_proto::{
    AccountId, AccountStatus, Address, Category, Draft, DraftId, IdentityId, MailboxRole, Op,
    OpEnvelope, OpId, OpOutcome, Provider, ThreadId,
};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError, SyncPolicy};
use mael_sync::conformance::sample_message;
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::AdapterFactory;

const USER: &str = "u1";

struct Factory(FakeServer);

#[async_trait]
impl AdapterFactory for Factory {
    async fn create(
        &self,
        _a: &AccountRecord,
        _s: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        Ok(Box::new(self.0.adapter()))
    }
}

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    blobs: BlobStore,
    server: FakeServer,
    ops: OpsEngine,
    clock: ManualClock,
    account: AccountRecord,
}

async fn env() -> Env {
    env_with(true).await
}

async fn env_with(extra_folders: bool) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let server = FakeServer::new();
    if extra_folders {
        server.add_mailbox("Archive", Some(MailboxRole::Archive));
        server.add_mailbox("Trash", Some(MailboxRole::Trash));
        server.add_mailbox("Spam", Some(MailboxRole::Spam));
    }
    let account = AccountRecord {
        id: "a1".into(),
        user_id: USER.into(),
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
    let clock = ManualClock::new(1_800_000_000_000);
    let ops = OpsEngine::new(
        store.clone(),
        blobs.clone(),
        MasterKey::from_bytes([1; 32]),
        Arc::new(Factory(server.clone())),
    )
    .with_scheduler(Scheduler::with_clock(
        store.clone(),
        Arc::new(clock.clone()),
        SchedulerConfig::default(),
    ));
    ops.register_jobs();
    Env {
        clock,
        _dir: dir,
        store,
        blobs,
        server,
        ops,
        account,
    }
}

impl Env {
    async fn sync(&self) {
        let mut a = self.server.adapter();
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

    /// A sync pass followed by the hooks for what arrived (what the supervisor does).
    async fn sync_live(&self) {
        let mut a = self.server.adapter();
        a.connect().await.unwrap();
        let report = sync_account(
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
        self.ops.after_sync(&self.account, report.arrivals).await;
    }

    /// Moves the clock on and runs whatever became due.
    async fn pass(&self, secs: u64) -> usize {
        self.clock.advance(std::time::Duration::from_secs(secs));
        self.ops.scheduler().run_due().await.unwrap()
    }

    async fn run(&self, id: &str, op: Op) -> OpOutcome {
        let mut r = self
            .ops
            .execute(
                USER,
                vec![OpEnvelope {
                    id: OpId::new(id),
                    op,
                }],
            )
            .await;
        r.remove(0).outcome
    }

    async fn thread_ids(&self) -> Vec<ThreadId> {
        let ids: Vec<String> = mael_store::sqlx::query_scalar(
            "SELECT id FROM thread WHERE deleted = 0 ORDER BY last_date",
        )
        .fetch_all(self.store.pool())
        .await
        .unwrap();
        ids.into_iter().map(ThreadId::new).collect()
    }

    async fn mailbox_id(&self, name: &str) -> String {
        mael_store::sqlx::query_scalar("SELECT id FROM mailbox WHERE name = ?1")
            .bind(name)
            .fetch_one(self.store.pool())
            .await
            .unwrap()
    }

    /// Names of the mailboxes holding live messages of a thread.
    async fn thread_boxes(&self, thread: &ThreadId) -> Vec<String> {
        mael_store::sqlx::query_scalar(
            "SELECT DISTINCT b.name FROM message m JOIN message_mailbox mm ON mm.message_id = m.id
             JOIN mailbox b ON b.id = mm.mailbox_id WHERE m.thread_id = ?1 AND m.deleted = 0 ORDER BY b.name",
        )
        .bind(thread.as_str())
        .fetch_all(self.store.pool())
        .await
        .unwrap()
    }
}

fn applied(o: &OpOutcome) -> bool {
    matches!(o, OpOutcome::Applied)
}

fn pending(o: &OpOutcome) -> bool {
    matches!(o, OpOutcome::Pending)
}

fn failed(o: &OpOutcome) -> &str {
    match o {
        OpOutcome::Failed { reason } => reason,
        other => panic!("expected failure, got {other:?}"),
    }
}

#[tokio::test]
async fn done_moves_the_thread_to_archive_and_replaying_is_a_no_op() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.server
        .add_message("INBOX", &sample_message(2, "two"), false);
    e.sync().await;
    let threads = e.thread_ids().await;
    assert_eq!(threads.len(), 2);
    let t = threads[0].clone();
    assert_eq!(e.thread_boxes(&t).await, vec!["INBOX"]);

    let out = e
        .run(
            "op-done",
            Op::Archive {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(
        e.thread_boxes(&t).await,
        vec!["Archive"],
        "left the inbox locally"
    );
    assert_eq!(e.server.list("INBOX").len(), 1, "moved at the provider");
    assert_eq!(e.server.list("Archive").len(), 1);

    // Replaying the same id changes nothing, even after the state moved on.
    let back = e
        .run(
            "op-undone",
            Op::Undone {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert!(applied(&back), "{back:?}");
    assert_eq!(e.thread_boxes(&t).await, vec!["INBOX"]);
    let again = e
        .run(
            "op-done",
            Op::Archive {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert!(applied(&again));
    assert_eq!(
        e.thread_boxes(&t).await,
        vec!["INBOX"],
        "replay must not re-archive"
    );
    assert_eq!(e.server.list("Archive").len(), 0);
}

#[tokio::test]
async fn the_next_sync_adopts_the_moved_message_without_duplicates() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    assert!(applied(
        &e.run(
            "o1",
            Op::Archive {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
    e.sync().await;
    let live: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(live, 1, "one message, not a duplicate");
    let pending: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message_mailbox WHERE remote_id IS NULL",
    )
    .fetch_one(e.store.pool())
    .await
    .unwrap();
    assert_eq!(pending, 0, "the placement learned its provider id");
    assert_eq!(e.thread_ids().await, vec![t.clone()]);
    assert_eq!(e.thread_boxes(&t).await, vec!["Archive"]);
}

#[tokio::test]
async fn provider_failure_reverts_the_local_change() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    e.server.fail_next(ProviderError::Offline("down".into()));
    let out = e
        .run(
            "o1",
            Op::Archive {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert!(failed(&out).contains("mail server"), "{out:?}");
    assert_eq!(e.thread_boxes(&t).await, vec!["INBOX"], "reverted");
    assert_eq!(e.server.list("INBOX").len(), 1);

    // Flags revert too.
    e.server.fail_next(ProviderError::Offline("down".into()));
    let out = e
        .run(
            "o2",
            Op::MarkRead {
                thread_ids: vec![t.clone()],
                read: true,
            },
        )
        .await;
    failed(&out);
    let unread: bool = mael_store::sqlx::query_scalar("SELECT unread FROM thread WHERE id = ?1")
        .bind(t.as_str())
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(unread, "still unread after the failed op");
}

#[tokio::test]
async fn read_and_star_flags_reach_the_provider() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    assert!(applied(
        &e.run(
            "r",
            Op::MarkRead {
                thread_ids: vec![t.clone()],
                read: true
            }
        )
        .await
    ));
    assert!(applied(
        &e.run(
            "s",
            Op::Star {
                thread_ids: vec![t.clone()],
                starred: true
            }
        )
        .await
    ));
    let flags = &e.server.list("INBOX")[0].1;
    assert!(flags.seen && flags.flagged, "{flags:?}");
    let (unread,): (bool,) = mael_store::sqlx::query_as("SELECT unread FROM thread WHERE id = ?1")
        .bind(t.as_str())
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(!unread);
    // Unread again.
    assert!(applied(
        &e.run(
            "u",
            Op::MarkRead {
                thread_ids: vec![t.clone()],
                read: false
            }
        )
        .await
    ));
    assert!(!e.server.list("INBOX")[0].1.seen);
}

#[tokio::test]
async fn a_draft_message_can_be_discarded_but_a_normal_one_cannot() {
    let e = env().await;
    let draft = e
        .server
        .add_message("INBOX", &sample_message(1, "one"), true);
    e.server
        .add_message("INBOX", &sample_message(2, "two"), true);
    e.server.set_draft("INBOX", &draft, true);
    e.sync().await;
    let rows: Vec<(String, String, bool)> =
        mael_store::sqlx::query_as("SELECT id, thread_id, draft FROM message ORDER BY rowid")
            .fetch_all(e.store.pool())
            .await
            .unwrap();
    let ask = |i: usize| Op::DiscardDraftMessage {
        thread_id: ThreadId::new(rows[i].1.clone()),
        message_id: mael_proto::MessageId::new(rows[i].0.clone()),
    };
    let (d, n) = if rows[0].2 { (0, 1) } else { (1, 0) };
    assert!(rows[d].2 && !rows[n].2);
    let out = e.run("bad", ask(n)).await;
    assert!(!applied(&out), "{out:?}");
    assert_eq!(e.server.list("Trash").len(), 0);
    let out = e.run("ok", ask(d)).await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.server.list("Trash").len(), 1);
    assert_eq!(e.server.list("INBOX").len(), 1);
}

#[tokio::test]
async fn trash_and_spam_go_to_their_folders() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.server
        .add_message("INBOX", &sample_message(2, "two"), false);
    e.sync().await;
    let ts = e.thread_ids().await;
    assert!(applied(
        &e.run(
            "t",
            Op::Trash {
                thread_ids: vec![ts[0].clone()]
            }
        )
        .await
    ));
    assert!(applied(
        &e.run(
            "s",
            Op::Spam {
                thread_ids: vec![ts[1].clone()]
            }
        )
        .await
    ));
    assert_eq!(e.server.list("Trash").len(), 1);
    assert_eq!(e.server.list("Spam").len(), 1);
    assert_eq!(e.server.list("INBOX").len(), 0);
    // Move to an explicit mailbox.
    let archive = e.mailbox_id("Archive").await;
    let out = e
        .run(
            "m",
            Op::Move {
                thread_ids: vec![ts[0].clone()],
                mailbox_id: mael_proto::MailboxId::new(archive),
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.server.list("Archive").len(), 1);
    assert_eq!(e.server.list("Trash").len(), 0);
}

#[tokio::test]
async fn pin_survives_provider_resync() {
    let e = env().await;
    let id = e
        .server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    assert!(applied(
        &e.run(
            "p",
            Op::Pin {
                thread_ids: vec![t.clone()],
                pinned: true
            }
        )
        .await
    ));
    // Another client changes the message; everything is re-read.
    e.server.set_seen("INBOX", &id, true);
    e.sync().await;
    // And a move + sync cycle.
    assert!(applied(
        &e.run(
            "d",
            Op::Archive {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
    e.sync().await;
    let pinned: bool = mael_store::sqlx::query_scalar("SELECT pinned FROM thread WHERE id = ?1")
        .bind(t.as_str())
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(pinned);
    assert_eq!(e.thread_ids().await, vec![t]);
}

#[tokio::test]
async fn drafts_can_be_saved_sent_and_deleted() {
    let e = env().await;
    e.sync().await;
    let draft = |id: &str| Draft {
        id: DraftId::new(id),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![Address {
            name: None,
            email: "friend@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![Address {
            name: None,
            email: "hidden@example.org".into(),
        }],
        subject: "Hello".into(),
        body_html: "<p>Hi there</p>".into(),
        body_text: String::new(),
        attachments: vec![],
    };
    assert!(applied(
        &e.run("s1", Op::SaveDraft { draft: draft("d1") }).await
    ));
    assert!(applied(
        &e.run("s2", Op::SaveDraft { draft: draft("d2") }).await
    ));
    assert!(applied(
        &e.run(
            "x",
            Op::DeleteDraft {
                draft_id: DraftId::new("d2")
            }
        )
        .await
    ));
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM draft WHERE deleted = 0")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 1);

    let out = e
        .run(
            "send",
            Op::Send {
                draft_id: DraftId::new("d1"),
                send_at: None,
                remind_after_days: None,
            },
        )
        .await;
    assert!(pending(&out), "{out:?}");
    assert!(
        e.server.sent().is_empty(),
        "nothing leaves inside the undo window"
    );
    assert_eq!(e.pass(11).await, 1);
    let sent = e.server.sent();
    assert_eq!(sent.len(), 1);
    let text = String::from_utf8_lossy(&sent[0]).to_lowercase();
    assert!(text.contains("subject: hello") && text.contains("hi there"));
    assert_eq!(e.server.list("Sent").len(), 1, "a copy is kept in Sent");
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM draft WHERE deleted = 0")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 0, "sent drafts are removed");

    // A draft that does not exist and a bad identity fail cleanly.
    assert!(failed(
        &e.run(
            "send2",
            Op::Send {
                draft_id: DraftId::new("nope"),
                send_at: None,
                remind_after_days: None
            }
        )
        .await
    )
    .contains("not found"));
    let mut bad = draft("d9");
    bad.identity_id = IdentityId::new("ghost");
    assert!(failed(&e.run("s9", Op::SaveDraft { draft: bad }).await).contains("identity"));
}

#[tokio::test]
async fn unknown_threads_fail_cleanly() {
    let e = env().await;
    let out = e
        .run(
            "a",
            Op::Archive {
                thread_ids: vec![ThreadId::new("nope")],
            },
        )
        .await;
    assert!(failed(&out).contains("not found"));
    let out = e
        .run(
            "b",
            Op::Label {
                thread_ids: vec![],
                add: vec![],
                remove: vec![],
            },
        )
        .await;
    assert!(applied(&out), "an empty label change is a no-op: {out:?}");
    let out = e
        .run(
            "c",
            Op::Unsubscribe {
                mark_done: false,
                thread_id: ThreadId::new("x"),
            },
        )
        .await;
    assert!(failed(&out).contains("not found"));
}

#[tokio::test]
async fn done_without_an_archive_folder_explains_itself_and_changes_nothing() {
    let e = env_with(false).await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    let out = e
        .run(
            "a",
            Op::Archive {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert!(failed(&out).contains("Archive"), "{out:?}");
    assert_eq!(e.thread_boxes(&t).await, vec!["INBOX"]);
}

fn mail(from: &str, subject: &str, extra_headers: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <{subject}-{from}>\r\n{extra_headers}MIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
    )
    .into_bytes()
}

impl Env {
    async fn category_of(&self, subject: &str) -> String {
        mael_store::sqlx::query_scalar("SELECT category FROM thread WHERE subject = ?1")
            .bind(subject)
            .fetch_one(self.store.pool())
            .await
            .unwrap()
    }

    async fn thread_named(&self, subject: &str) -> ThreadId {
        let id: String = mael_store::sqlx::query_scalar("SELECT id FROM thread WHERE subject = ?1")
            .bind(subject)
            .fetch_one(self.store.pool())
            .await
            .unwrap();
        ThreadId::new(id)
    }
}

#[tokio::test]
async fn new_conversations_get_a_category_when_they_are_synced() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail(
            "News <news@brand.example>",
            "weekly",
            "List-Unsubscribe: <mailto:u@brand.example>\r\n",
        ),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail("GitHub <noreply@github.com>", "ci failed", ""),
        false,
    );
    e.sync().await;
    assert_eq!(e.category_of("lunch").await, "people");
    assert_eq!(e.category_of("weekly").await, "newsletters");
    assert_eq!(e.category_of("ci failed").await, "notifications");
}

#[tokio::test]
async fn a_calendar_message_is_an_invitation() {
    let e = env().await;
    let raw = "From: Bob <bob@company.example>\r\nTo: me@example.com\r\nSubject: Planning\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <cal@x>\r\nMIME-Version: 1.0\r\nContent-Type: text/calendar; method=REQUEST\r\n\r\nBEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n";
    e.server.add_message("INBOX", raw.as_bytes(), false);
    e.sync().await;
    assert_eq!(e.category_of("Planning").await, "invitations");
}

#[tokio::test]
async fn anyone_the_user_has_written_to_stays_people() {
    let e = env().await;
    let sent = "From: me@example.com\r\nTo: shop@brand.example\r\nSubject: my question\r\nDate: Mon, 02 Dec 2024 10:00:00 +0000\r\nMessage-ID: <q@x>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nhi\r\n";
    e.server.add_message("Sent", sent.as_bytes(), true);
    e.sync().await;
    assert_eq!(e.category_of("my question").await, "people", "own mail");
    e.server.add_message(
        "INBOX",
        &mail(
            "Shop <shop@brand.example>",
            "answer",
            "List-Unsubscribe: <mailto:u@brand.example>\r\n",
        ),
        false,
    );
    e.sync().await;
    assert_eq!(e.category_of("answer").await, "people");
}

#[tokio::test]
async fn set_category_can_remember_the_sender_and_wins_over_the_rules() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "first", ""),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "second", ""),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail("Bob <bob@friend.example>", "other", ""),
        false,
    );
    e.sync().await;

    // Without apply_to_sender only the chosen thread moves.
    let first = e.thread_named("first").await;
    let out = e
        .run(
            "c1",
            Op::SetCategory {
                thread_ids: vec![first.clone()],
                category: Category::Notifications,
                apply_to_sender: false,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.category_of("first").await, "notifications");
    assert_eq!(e.category_of("second").await, "people");

    // With it, the sender's other threads follow and later mail from them too.
    let out = e
        .run(
            "c2",
            Op::SetCategory {
                thread_ids: vec![first],
                category: Category::Newsletters,
                apply_to_sender: true,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.category_of("first").await, "newsletters");
    assert_eq!(e.category_of("second").await, "newsletters");
    assert_eq!(e.category_of("other").await, "people");

    // The override wins even though nothing in this mail looks like a newsletter.
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "third", ""),
        false,
    );
    e.sync().await;
    assert_eq!(e.category_of("third").await, "newsletters");

    let out = e
        .run(
            "c3",
            Op::SetCategory {
                thread_ids: vec![ThreadId::new("missing")],
                category: Category::People,
                apply_to_sender: true,
            },
        )
        .await;
    assert!(failed(&out).contains("not found"), "{out:?}");
}

#[tokio::test]
async fn settings_sync_and_clear() {
    let e = env().await;
    let set = |id: &str, v: serde_json::Value| {
        let op = Op::SetSetting {
            key: "density".into(),
            value: v,
        };
        (id.to_owned(), op)
    };
    let (id, op) = set("s1", serde_json::json!("cozy"));
    assert!(applied(&e.run(&id, op).await));
    let mut conn = e.store.pool().acquire().await.unwrap();
    let all = mael_store::settings::list_settings(&mut conn, USER)
        .await
        .unwrap();
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].value, serde_json::json!("cozy"));
    let before = mael_store::current_modseq(&mut conn).await.unwrap();
    drop(conn);
    // Same value again: no change is logged.
    let (id, op) = set("s2", serde_json::json!("cozy"));
    assert!(applied(&e.run(&id, op).await));
    let mut conn = e.store.pool().acquire().await.unwrap();
    assert_eq!(mael_store::current_modseq(&mut conn).await.unwrap(), before);
    drop(conn);
    // `null` removes it; bad keys are refused.
    let (id, op) = set("s3", serde_json::Value::Null);
    assert!(applied(&e.run(&id, op).await));
    let mut conn = e.store.pool().acquire().await.unwrap();
    assert!(mael_store::settings::list_settings(&mut conn, USER)
        .await
        .unwrap()
        .is_empty());
    drop(conn);
    let bad = e
        .run(
            "s4",
            Op::SetSetting {
                key: "no spaces".into(),
                value: serde_json::json!(1),
            },
        )
        .await;
    assert!(failed(&bad).contains("key"));
}

#[tokio::test]
async fn labels_add_and_remove_a_copy_in_a_folder() {
    let e = env().await;
    e.server.add_mailbox("Clients", None);
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    let clients = mael_proto::MailboxId::new(e.mailbox_id("Clients").await);
    let out = e
        .run(
            "l1",
            Op::Label {
                thread_ids: vec![t.clone()],
                add: vec![clients.clone()],
                remove: vec![],
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.thread_boxes(&t).await, vec!["Clients", "INBOX"]);
    assert_eq!(e.server.list("Clients").len(), 1, "copied at the provider");
    assert_eq!(e.server.list("INBOX").len(), 1, "the original stays");

    e.sync().await;
    assert_eq!(e.thread_boxes(&t).await, vec!["Clients", "INBOX"]);
    let out = e
        .run(
            "l2",
            Op::Label {
                thread_ids: vec![t.clone()],
                add: vec![],
                remove: vec![clients.clone()],
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.thread_boxes(&t).await, vec!["INBOX"]);
    assert_eq!(e.server.list("Clients").len(), 0);

    // System mailboxes are not labels.
    let inbox = mael_proto::MailboxId::new(e.mailbox_id("INBOX").await);
    let bad = e
        .run(
            "l3",
            Op::Label {
                thread_ids: vec![t],
                add: vec![inbox],
                remove: vec![],
            },
        )
        .await;
    assert!(failed(&bad).contains("not a label"));
}

#[tokio::test]
async fn sending_includes_uploaded_files_and_pasted_images() {
    let e = env().await;
    e.sync().await;
    let hash = e.blobs.put_bytes(b"%PDF-1.4 fake").await.unwrap();
    {
        let mut conn = e.store.pool().acquire().await.unwrap();
        mael_store::uploads::insert_upload(
            &mut conn,
            &mael_store::uploads::UploadRecord {
                id: "up1".into(),
                user_id: USER.into(),
                filename: "report.pdf".into(),
                mime: "application/pdf".into(),
                size: 13,
                blob_hash: hash,
                created_at: 1,
            },
        )
        .await
        .unwrap();
    }
    let draft = Draft {
        id: DraftId::new("d1"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![Address {
            name: None,
            email: "friend@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Files".into(),
        body_html: r#"<p>See attached</p><img src="data:image/png;base64,iVBORw0KGgo=">"#.into(),
        body_text: String::new(),
        attachments: vec![mael_proto::DraftAttachment {
            id: "up1".into(),
            filename: "report.pdf".into(),
            mime: "application/pdf".into(),
            size: 13,
            content_id: None,
        }],
    };
    assert!(applied(&e.run("s", Op::SaveDraft { draft }).await));
    let out = e
        .run(
            "send",
            Op::Send {
                draft_id: DraftId::new("d1"),
                send_at: None,
                remind_after_days: None,
            },
        )
        .await;
    assert!(pending(&out), "{out:?}");
    e.pass(11).await;
    let raw = e.server.sent().remove(0);
    let parsed = mael_mime::parse(&raw);
    assert!(parsed
        .attachments
        .iter()
        .any(|a| a.filename.as_deref() == Some("report.pdf")));
    assert!(
        parsed.attachments.iter().any(|a| a.content_id.is_some()),
        "the pasted image travels as an inline part"
    );
    assert!(!String::from_utf8_lossy(&raw).contains("base64,iVBOR"));

    // A missing upload fails the send with a readable reason.
    let draft = Draft {
        id: DraftId::new("d2"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![Address {
            name: None,
            email: "friend@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Gone".into(),
        body_html: "<p>x</p>".into(),
        body_text: String::new(),
        attachments: vec![mael_proto::DraftAttachment {
            id: "missing".into(),
            filename: "gone.txt".into(),
            mime: "text/plain".into(),
            size: 1,
            content_id: None,
        }],
    };
    assert!(applied(&e.run("s2", Op::SaveDraft { draft }).await));
    let out = e
        .run(
            "send2",
            Op::Send {
                draft_id: DraftId::new("d2"),
                send_at: None,
                remind_after_days: None,
            },
        )
        .await;
    assert!(failed(&out).contains("gone.txt"));
}

#[tokio::test]
async fn role_overrides_win_over_the_guess_and_survive_resync() {
    let e = env_with(false).await;
    e.server.add_mailbox("Old stuff", None);
    let mut account = e.account.clone();
    account.config = serde_json::json!({"role_overrides": {"Old stuff": "archive"}});
    let mut a = e.server.adapter();
    a.connect().await.unwrap();
    for _ in 0..2 {
        sync_account(
            &mut a,
            &e.store,
            &e.blobs,
            &account,
            &SyncPolicy::default(),
            BodyPolicy {
                since: 0,
                batch: 10,
            },
        )
        .await
        .unwrap();
        let role: String =
            mael_store::sqlx::query_scalar("SELECT role FROM mailbox WHERE name = 'Old stuff'")
                .fetch_one(e.store.pool())
                .await
                .unwrap();
        assert_eq!(role, "archive");
    }
}

#[tokio::test]
async fn a_throttled_body_backfill_keeps_the_pass_and_resumes_later() {
    let e = env().await;
    e.server
        .add_message("INBOX", &mail("Ana <ana@friend.example>", "one", ""), false);
    e.server
        .add_message("INBOX", &mail("Rui <rui@friend.example>", "two", ""), false);
    let mut a = e.server.adapter();
    a.connect().await.unwrap();
    let policy = SyncPolicy::default();
    let bodies = BodyPolicy {
        since: 0,
        batch: 10,
    };
    // The provider throttles the first body: the pass still succeeds with the mail listed.
    e.server
        .fail_next_body(ProviderError::Offline("rate limited".into()));
    let first = sync_account(&mut a, &e.store, &e.blobs, &e.account, &policy, bodies)
        .await
        .unwrap();
    assert_eq!(first.bodies_fetched, 0);
    assert_eq!(e.thread_ids().await.len(), 2);
    // The next pass picks the bodies up.
    let second = sync_account(&mut a, &e.store, &e.blobs, &e.account, &policy, bodies)
        .await
        .unwrap();
    assert_eq!(second.bodies_fetched, 2);
}

#[tokio::test]
async fn provider_search_imports_matches_that_were_not_synced() {
    use mael_sync::adapter::RemoteSearch;
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        false,
    );
    e.sync().await;
    assert_eq!(e.thread_ids().await.len(), 1);
    // Older mail the server never fetched.
    e.server.add_message(
        "Archive",
        &mail("Old <old@past.example>", "contract 2019", ""),
        true,
    );
    e.server.add_message(
        "Archive",
        &mail("Other <other@past.example>", "invoice", ""),
        true,
    );
    let q = RemoteSearch {
        from: vec!["old@past.example".into()],
        ..Default::default()
    };
    let r = e.ops.search_remote(USER, &q, 50).await.unwrap();
    assert_eq!((r.imported, r.failed), (1, 0));
    assert_eq!(e.thread_ids().await.len(), 2);
    e.thread_named("contract 2019").await;
    // Searching again changes nothing.
    let again = e.ops.search_remote(USER, &q, 50).await.unwrap();
    assert_eq!(again.failed, 0);
    assert_eq!(e.thread_ids().await.len(), 2);
    // A provider that cannot search is reported, not fatal.
    e.server.fail_next(ProviderError::Unsupported);
    let r = e.ops.search_remote(USER, &q, 50).await.unwrap();
    assert_eq!(r.failed, 1);
}

// ---- Send later and undo send (#43) ----

fn compose(id: &str) -> Draft {
    Draft {
        id: DraftId::new(id),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![Address {
            name: None,
            email: "friend@example.org".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: format!("Subject {id}"),
        body_html: "<p>Hi</p>".into(),
        body_text: "Hi".into(),
        attachments: vec![],
    }
}

fn send_op(id: &str, at: Option<i64>) -> Op {
    Op::Send {
        draft_id: DraftId::new(id),
        send_at: at.map(mael_proto::Timestamp),
        remind_after_days: None,
    }
}

async fn outbox_states(e: &Env) -> Vec<String> {
    mael_store::sqlx::query_scalar("SELECT state FROM outbox WHERE deleted = 0 ORDER BY send_at")
        .fetch_all(e.store.pool())
        .await
        .unwrap()
}

async fn live_drafts(e: &Env) -> Vec<String> {
    let mut conn = e.store.pool().acquire().await.unwrap();
    mael_store::drafts::list_drafts(&mut conn, USER)
        .await
        .unwrap()
        .into_iter()
        .map(|d| d.draft.id.as_str().to_owned())
        .collect()
}

#[tokio::test]
async fn undo_within_the_window_prevents_sending_and_returns_the_draft() {
    let e = env().await;
    e.sync().await;
    assert!(applied(
        &e.run(
            "s",
            Op::SaveDraft {
                draft: compose("d1")
            }
        )
        .await
    ));
    assert_eq!(live_drafts(&e).await, vec!["d1"]);

    assert!(pending(&e.run("send", send_op("d1", None)).await));
    assert!(
        live_drafts(&e).await.is_empty(),
        "a queued mail is not a draft"
    );
    assert_eq!(outbox_states(&e).await, vec!["queued"]);

    e.pass(5).await;
    let out = e
        .run(
            "undo",
            Op::CancelSend {
                draft_id: DraftId::new("d1"),
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(live_drafts(&e).await, vec!["d1"]);
    assert!(outbox_states(&e).await.is_empty());
    assert_eq!(e.pass(60).await, 0, "the job is gone");
    assert!(e.server.sent().is_empty());

    // Cancelling again is harmless; the draft can be sent for real afterwards.
    assert!(applied(
        &e.run(
            "undo2",
            Op::CancelSend {
                draft_id: DraftId::new("d1")
            }
        )
        .await
    ));
    assert!(pending(&e.run("send2", send_op("d1", None)).await));
    e.pass(11).await;
    assert_eq!(e.server.sent().len(), 1);
}

#[tokio::test]
async fn a_sent_mail_asks_its_account_to_sync_now_so_its_copy_shows() {
    let e = env().await;
    e.sync().await;
    let woken = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let w = woken.clone();
    e.ops
        .on_resync(move |id| w.lock().unwrap().push(id.to_owned()));
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    e.pass(5).await;
    assert!(
        woken.lock().unwrap().is_empty(),
        "nothing is out during the undo window"
    );
    e.pass(11).await;
    assert_eq!(e.server.sent().len(), 1);
    assert_eq!(*woken.lock().unwrap(), vec!["a1".to_owned()]);
}

#[tokio::test]
async fn too_late_to_undo_once_it_has_gone_out() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    e.pass(11).await;
    let out = e
        .run(
            "undo",
            Op::CancelSend {
                draft_id: DraftId::new("d1"),
            },
        )
        .await;
    assert!(failed(&out).contains("already sent"));
    assert_eq!(e.server.sent().len(), 1);
}

#[tokio::test]
async fn the_undo_window_follows_the_setting() {
    let e = env().await;
    e.sync().await;
    assert!(applied(
        &e.run(
            "set",
            Op::SetSetting {
                key: "undo_seconds".into(),
                value: serde_json::json!(0),
            }
        )
        .await
    ));
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    assert_eq!(e.pass(0).await, 1, "no window: it goes at once");
    assert_eq!(e.server.sent().len(), 1);

    // Larger than the maximum is clamped to 30 s.
    e.run(
        "set2",
        Op::SetSetting {
            key: "undo_seconds".into(),
            value: serde_json::json!(600),
        },
    )
    .await;
    e.run(
        "s2",
        Op::SaveDraft {
            draft: compose("d2"),
        },
    )
    .await;
    e.run("send2", send_op("d2", None)).await;
    assert_eq!(e.pass(29).await, 0);
    assert_eq!(e.pass(2).await, 1);
    assert_eq!(e.server.sent().len(), 2);
}

#[tokio::test]
async fn a_scheduled_mail_goes_out_at_its_time_and_not_before() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    let tomorrow = 1_800_000_000_000 + 86_400_000;
    assert!(pending(&e.run("send", send_op("d1", Some(tomorrow))).await));
    assert_eq!(outbox_states(&e).await, vec!["queued"]);
    let scheduled: bool = mael_store::sqlx::query_scalar("SELECT scheduled FROM outbox")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(scheduled);

    assert_eq!(e.pass(86_399).await, 0);
    assert!(e.server.sent().is_empty());
    assert_eq!(e.pass(1).await, 1);
    assert_eq!(e.server.sent().len(), 1);
    assert_eq!(e.server.list("Sent").len(), 1);
    assert!(outbox_states(&e).await.is_empty());
    assert!(live_drafts(&e).await.is_empty());
    assert_eq!(e.pass(86_400).await, 0, "sent exactly once");
    assert_eq!(e.server.sent().len(), 1);
}

#[tokio::test]
async fn a_scheduled_mail_can_be_rescheduled_or_cancelled() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    let t0 = 1_800_000_000_000;
    e.run("send", send_op("d1", Some(t0 + 3_600_000))).await;
    e.run("again", send_op("d1", Some(t0 + 7_200_000))).await;
    assert_eq!(outbox_states(&e).await.len(), 1, "one entry per draft");
    assert_eq!(e.pass(3_601).await, 0);
    assert_eq!(e.pass(3_600).await, 1);
    assert_eq!(e.server.sent().len(), 1);

    e.run(
        "s2",
        Op::SaveDraft {
            draft: compose("d2"),
        },
    )
    .await;
    e.run("send2", send_op("d2", Some(t0 + 10_000_000))).await;
    assert!(applied(
        &e.run(
            "cancel",
            Op::CancelSend {
                draft_id: DraftId::new("d2")
            }
        )
        .await
    ));
    assert_eq!(e.pass(100_000).await, 0);
    assert_eq!(e.server.sent().len(), 1);
    assert_eq!(live_drafts(&e).await, vec!["d2"]);
}

#[tokio::test]
async fn a_queued_draft_cannot_be_edited_or_deleted() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    let edit = e
        .run(
            "edit",
            Op::SaveDraft {
                draft: compose("d1"),
            },
        )
        .await;
    assert!(failed(&edit).contains("cancel"));
    let del = e
        .run(
            "del",
            Op::DeleteDraft {
                draft_id: DraftId::new("d1"),
            },
        )
        .await;
    assert!(failed(&del).contains("cancel"));
}

#[tokio::test]
async fn sending_needs_a_recipient() {
    let e = env().await;
    e.sync().await;
    let mut d = compose("d1");
    d.to.clear();
    e.run("s", Op::SaveDraft { draft: d }).await;
    assert!(failed(&e.run("send", send_op("d1", None)).await).contains("recipient"));
}

#[tokio::test]
async fn a_provider_that_is_unreachable_is_retried_with_backoff() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    e.server
        .fail_next(ProviderError::Offline("no network".into()));
    assert_eq!(e.pass(11).await, 1);
    assert!(e.server.sent().is_empty());
    assert_eq!(
        outbox_states(&e).await,
        vec!["queued"],
        "waits for the retry"
    );
    assert_eq!(e.pass(31).await, 1, "retried after the first backoff");
    assert_eq!(e.server.sent().len(), 1);
    assert!(outbox_states(&e).await.is_empty());
}

#[tokio::test]
async fn a_refused_mail_fails_visibly_and_keeps_the_draft() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    e.server
        .fail_next_send(ProviderError::Rejected("recipient refused".into()));
    e.pass(11).await;
    assert_eq!(outbox_states(&e).await, vec!["failed"]);
    let err: String = mael_store::sqlx::query_scalar("SELECT last_error FROM outbox")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(err.contains("recipient refused"));
    assert_eq!(e.pass(86_400).await, 0, "no retry of a final failure");
    // The person fixes it and sends again: the failed entry makes way.
    assert!(pending(&e.run("again", send_op("d1", None)).await));
    e.pass(11).await;
    assert_eq!(e.server.sent().len(), 1);
    assert!(outbox_states(&e).await.is_empty());
}

#[tokio::test]
async fn a_crash_while_sending_never_sends_twice() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    // The process died after it moved the entry to `sending`.
    mael_store::sqlx::query("UPDATE outbox SET state = 'sending'")
        .execute(e.store.pool())
        .await
        .unwrap();
    e.pass(11).await;
    assert!(e.server.sent().is_empty());
    assert_eq!(outbox_states(&e).await, vec!["failed"]);
    let err: String = mael_store::sqlx::query_scalar("SELECT last_error FROM outbox")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(err.contains("Sent folder"));
}

#[tokio::test]
async fn queued_mail_without_a_job_is_recovered_on_start() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.run("send", send_op("d1", None)).await;
    mael_store::sqlx::query("DELETE FROM job")
        .execute(e.store.pool())
        .await
        .unwrap();
    assert_eq!(e.ops.recover_outbox().await.unwrap(), 1);
    assert_eq!(e.ops.recover_outbox().await.unwrap(), 0);
    e.pass(11).await;
    assert_eq!(e.server.sent().len(), 1);
}

#[tokio::test]
async fn the_changes_feed_carries_queued_mail_and_its_removal() {
    let e = env().await;
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    let before = e.store.current_modseq().await.unwrap();
    e.run("send", send_op("d1", Some(1_800_000_000_000 + 3_600_000)))
        .await;
    let mut conn = e.store.pool().acquire().await.unwrap();
    let page = mael_store::changes::changes_since(&mut conn, USER, before, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page.upserts.outbox.len(), 1);
    let q = &page.upserts.outbox[0];
    assert!(q.scheduled);
    assert_eq!(q.draft.subject, "Subject d1");
    let state = page.state.0;
    drop(conn);
    e.pass(3_601).await;
    let mut conn = e.store.pool().acquire().await.unwrap();
    let page = mael_store::changes::changes_since(&mut conn, USER, state, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page.deletes.outbox.len(), 1);
}

// ---- Snooze (#44) ----

async fn inbox_view(e: &Env) -> Vec<String> {
    let mut conn = e.store.pool().acquire().await.unwrap();
    mael_store::threads::list_page(
        &mut conn,
        USER,
        &mael_store::threads::View::AllInboxes,
        None,
        50,
    )
    .await
    .unwrap()
    .into_iter()
    .map(|t| t.id)
    .collect()
}

async fn thread_row(e: &Env, id: &ThreadId) -> mael_store::threads::ThreadRecord {
    let mut conn = e.store.pool().acquire().await.unwrap();
    mael_store::threads::get_thread(&mut conn, id.as_str())
        .await
        .unwrap()
        .unwrap()
}

fn snooze_op(t: &ThreadId, until: i64) -> Op {
    Op::Snooze {
        thread_ids: vec![t.clone()],
        until: mael_proto::Timestamp(until),
    }
}

const NOW: i64 = 1_800_000_000_000;

#[tokio::test]
async fn snooze_hides_the_thread_and_brings_it_back_unread_at_the_top() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "old news"), true);
    e.server
        .add_message("INBOX", &sample_message(2, "fresh"), true);
    e.sync().await;
    let threads = e.thread_ids().await;
    let t = e.thread_named("old news").await;
    assert_eq!(threads.len(), 2);

    let out = e.run("snz", snooze_op(&t, NOW + 3_600_000)).await;
    assert!(applied(&out), "{out:?}");
    // Gone from the inbox here and at the provider, which now has a snooze folder.
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert_eq!(e.server.list("INBOX").len(), 1);
    assert_eq!(e.server.list("Mael Snoozed").len(), 1);
    let row = thread_row(&e, &t).await;
    assert_eq!(row.snoozed_until, Some(NOW + 3_600_000));
    let role: String =
        mael_store::sqlx::query_scalar("SELECT role FROM mailbox WHERE name = 'Mael Snoozed'")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(role, "snoozed");
    // A sync does not undo it.
    e.sync().await;
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert_eq!(
        thread_row(&e, &t).await.snoozed_until,
        Some(NOW + 3_600_000)
    );

    assert_eq!(e.pass(3_599).await, 0);
    assert_eq!(e.pass(1).await, 1);
    assert_eq!(e.server.list("INBOX").len(), 2);
    assert!(e.server.list("Mael Snoozed").is_empty());
    let row = thread_row(&e, &t).await;
    assert_eq!(row.snoozed_until, None);
    assert!(row.unread, "it comes back unread");
    assert_eq!(row.wake_reason, Some(mael_proto::WakeReason::Snooze));
    assert!(
        row.sort_date() >= NOW + 3_600_000,
        "bumped above newer mail"
    );
    // Listed first although its mail is older.
    assert_eq!(inbox_view(&e).await.first(), Some(&t.as_str().to_owned()));
    assert_eq!(e.pass(86_400).await, 0, "wakes once");
}

#[tokio::test]
async fn snooze_needs_a_future_time_and_known_threads() {
    let e = env().await;
    e.server.add_message("INBOX", &sample_message(1, "x"), true);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    assert!(failed(&e.run("a", snooze_op(&t, NOW - 1)).await).contains("future"));
    assert!(failed(
        &e.run("b", snooze_op(&ThreadId::new("zz"), NOW + 1000))
            .await
    )
    .contains("not found"));
    assert_eq!(inbox_view(&e).await.len(), 1);
}

#[tokio::test]
async fn marking_a_snoozed_thread_done_ends_the_snooze() {
    let e = env().await;
    e.server.add_message("INBOX", &sample_message(1, "x"), true);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    e.run("snz", snooze_op(&t, NOW + 3_600_000)).await;
    assert!(applied(
        &e.run(
            "done",
            Op::Archive {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
    assert_eq!(thread_row(&e, &t).await.snoozed_until, None);
    assert_eq!(e.server.list("Archive").len(), 1);
    assert_eq!(e.pass(7_200).await, 0, "the wake-up job is gone");
    assert!(inbox_view(&e).await.is_empty());
}

#[tokio::test]
async fn unsnooze_brings_it_back_at_once() {
    let e = env().await;
    e.server.add_message("INBOX", &sample_message(1, "x"), true);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    e.run("snz", snooze_op(&t, NOW + 3_600_000)).await;
    assert!(applied(
        &e.run(
            "un",
            Op::Unsnooze {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert_eq!(e.pass(7_200).await, 0);
    // Unsnoozing something that is not snoozed is harmless.
    assert!(applied(
        &e.run(
            "un2",
            Op::Unsnooze {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
}

#[tokio::test]
async fn a_provider_failure_leaves_no_half_snoozed_thread() {
    let e = env().await;
    e.server.add_message("INBOX", &sample_message(1, "x"), true);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    e.server.fail_next(ProviderError::Offline("down".into()));
    let out = e.run("snz", snooze_op(&t, NOW + 3_600_000)).await;
    assert!(matches!(out, OpOutcome::Failed { .. }), "{out:?}");
    assert_eq!(thread_row(&e, &t).await.snoozed_until, None);
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert_eq!(e.pass(7_200).await, 0);
}

#[tokio::test]
async fn a_thread_that_was_already_done_returns_to_the_inbox() {
    let e = env().await;
    e.server.add_message("INBOX", &sample_message(1, "x"), true);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    e.run(
        "done",
        Op::Archive {
            thread_ids: vec![t.clone()],
        },
    )
    .await;
    assert!(applied(&e.run("snz", snooze_op(&t, NOW + 1_000_000)).await));
    assert_eq!(e.pass(1_000).await, 1);
    assert_eq!(e.server.list("INBOX").len(), 1);
    assert_eq!(inbox_view(&e).await.len(), 1);
}

// ---- Follow-up reminders (#45) and the hooks for new mail ----

fn reply_mail(from: &str, subject: &str, in_reply_to: &str, date: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: Re: {subject}\r\nDate: {date}\r\nMessage-ID: <reply-{in_reply_to}>\r\nIn-Reply-To: <{in_reply_to}>\r\nReferences: <{in_reply_to}>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nanswer\r\n"
    )
    .into_bytes()
}

/// The Message-ID of the one mail the server sent so far.
fn sent_message_id(e: &Env) -> String {
    let raw = e.server.sent().remove(0);
    mael_mime::parse(&raw).headers.message_id.unwrap()
}

async fn send_with_reminder(e: &Env, days: u32) -> ThreadId {
    e.sync().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    let out = e
        .run(
            "send",
            Op::Send {
                draft_id: DraftId::new("d1"),
                send_at: None,
                remind_after_days: Some(days),
            },
        )
        .await;
    assert!(pending(&out), "{out:?}");
    e.pass(11).await;
    e.sync_live().await;
    e.thread_named("Subject d1").await
}

const REPLY_DATE: &str = "Sat, 16 Jan 2027 10:00:00 +0000";
const DAY: u64 = 86_400;

#[tokio::test]
async fn a_reminder_brings_an_unanswered_mail_back_to_the_inbox() {
    let e = env().await;
    let t = send_with_reminder(&e, 3).await;
    let row = thread_row(&e, &t).await;
    assert!(
        row.reminder_at.is_some(),
        "the thread knows it is being watched"
    );
    assert!(!inbox_view(&e).await.contains(&t.as_str().to_owned()));

    assert_eq!(e.pass(3 * DAY - 20).await, 0);
    assert_eq!(e.pass(30).await, 1);
    let row = thread_row(&e, &t).await;
    assert_eq!(row.wake_reason, Some(mael_proto::WakeReason::Reminder));
    assert_eq!(row.reminder_at, None);
    assert!(inbox_view(&e).await.contains(&t.as_str().to_owned()));
    assert_eq!(e.pass(10 * DAY).await, 0, "fires once");

    // Dealing with it removes it from the inbox again.
    assert!(applied(
        &e.run(
            "done",
            Op::Archive {
                thread_ids: vec![t.clone()]
            }
        )
        .await
    ));
    assert!(!inbox_view(&e).await.contains(&t.as_str().to_owned()));
    assert_eq!(thread_row(&e, &t).await.wake_reason, None);
}

#[tokio::test]
async fn a_reply_cancels_the_reminder() {
    let e = env().await;
    let t = send_with_reminder(&e, 3).await;
    let id = sent_message_id(&e);
    e.server.add_message(
        "INBOX",
        &reply_mail("Ana <ana@friend.example>", "Subject d1", &id, REPLY_DATE),
        false,
    );
    e.sync_live().await;
    let row = thread_row(&e, &t).await;
    assert_eq!(row.reminder_at, None);
    let left: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM reminder")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert_eq!(left, 0);
    assert_eq!(e.pass(5 * DAY).await, 0);
    assert_eq!(thread_row(&e, &t).await.wake_reason, None);
}

#[tokio::test]
async fn a_reply_found_when_the_reminder_is_due_cancels_it_too() {
    let e = env().await;
    let t = send_with_reminder(&e, 2).await;
    let id = sent_message_id(&e);
    // The reply reaches the server but no live pass saw it (for example after a restart).
    e.server.add_message(
        "INBOX",
        &reply_mail("Ana <ana@friend.example>", "Subject d1", &id, REPLY_DATE),
        false,
    );
    e.sync().await;
    assert_eq!(e.pass(2 * DAY + 20).await, 1);
    assert_eq!(thread_row(&e, &t).await.wake_reason, None);
}

#[tokio::test]
async fn a_reminder_can_be_set_and_removed_on_a_sent_thread() {
    let e = env().await;
    let t = send_with_reminder(&e, 5).await;
    let remind = |_id: &str, days: Option<u32>| Op::Remind {
        thread_ids: vec![t.clone()],
        after_days: days,
    };
    assert!(applied(&e.run("r0", remind("x", None)).await));
    assert_eq!(thread_row(&e, &t).await.reminder_at, None);
    assert!(applied(&e.run("r1", remind("x", Some(2))).await));
    let due = thread_row(&e, &t)
        .await
        .reminder_at
        .expect("a reminder is set");
    assert!(
        (due - (NOW + 2 * DAY as i64 * 1000)).abs() < 60_000,
        "two days from the clock"
    );
    assert!(failed(&e.run("r2", remind("x", Some(0))).await).contains("between"));
    // Replacing it keeps a single reminder.
    assert!(applied(&e.run("r3", remind("x", Some(4))).await));
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM reminder")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 1);
    assert!(applied(&e.run("r4", remind("x", None)).await));
    assert_eq!(e.pass(10 * DAY).await, 0);

    // A conversation you never wrote in cannot be watched.
    e.server
        .add_message("INBOX", &sample_message(7, "from others"), true);
    e.sync().await;
    let other = e.thread_named("from others").await;
    let out = e
        .run(
            "r5",
            Op::Remind {
                thread_ids: vec![other],
                after_days: Some(3),
            },
        )
        .await;
    assert!(failed(&out).contains("not sent"));
}

#[tokio::test]
async fn a_reply_ends_a_snooze_early_unless_the_setting_says_otherwise() {
    for keep in [false, true] {
        let e = env().await;
        // A well-formed Message-ID, so the reply below can cite it.
        let original = String::from_utf8(mail("Ana <ana@friend.example>", "plans", ""))
            .unwrap()
            .replace(
                "Message-ID: <plans-Ana <ana@friend.example>>",
                "Message-ID: <plans@friend.example>",
            );
        e.server.add_message("INBOX", original.as_bytes(), true);
        e.sync().await;
        let t = e.thread_named("plans").await;
        assert!(applied(
            &e.run("snz", snooze_op(&t, NOW + 7 * 86_400_000)).await
        ));
        if keep {
            e.run(
                "set",
                Op::SetSetting {
                    key: "unsnooze_on_reply".into(),
                    value: serde_json::json!(false),
                },
            )
            .await;
        }
        e.server.add_message(
            "INBOX",
            &reply_mail(
                "Ana <ana@friend.example>",
                "plans",
                "plans@friend.example",
                REPLY_DATE,
            ),
            false,
        );
        e.sync_live().await;
        let row = thread_row(&e, &t).await;
        if keep {
            assert!(row.snoozed_until.is_some(), "stays snoozed");
        } else {
            assert_eq!(row.snoozed_until, None);
            assert_eq!(row.wake_reason, Some(mael_proto::WakeReason::Snooze));
            assert!(inbox_view(&e).await.contains(&t.as_str().to_owned()));
        }
    }
}

// ---- Gatekeeper (#46) ----

async fn new_senders_view(e: &Env) -> Vec<String> {
    let mut conn = e.store.pool().acquire().await.unwrap();
    mael_store::threads::list_page(
        &mut conn,
        USER,
        &mael_store::threads::View::NewSenders,
        None,
        50,
    )
    .await
    .unwrap()
    .into_iter()
    .map(|t| t.id)
    .collect()
}

async fn gatekeeper_on(e: &Env) {
    let out = e
        .run(
            "gk",
            Op::SetSetting {
                key: "gatekeeper.a1".into(),
                value: serde_json::json!(true),
            },
        )
        .await;
    assert!(applied(&out));
}

#[tokio::test]
async fn first_time_senders_wait_in_new_senders_and_history_is_not_screened() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Old Friend <old@friend.example>", "history", ""),
        true,
    );
    e.sync().await;
    gatekeeper_on(&e).await;
    // Mail that was already there is not screened.
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert!(new_senders_view(&e).await.is_empty());

    e.server.add_message(
        "INBOX",
        &mail("Old Friend <old@friend.example>", "second", ""),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "hello", ""),
        false,
    );
    e.sync_live().await;
    let stranger = e.thread_named("hello").await;
    let friend = e.thread_named("second").await;
    assert_eq!(
        new_senders_view(&e).await,
        vec![stranger.as_str().to_owned()]
    );
    let inbox = inbox_view(&e).await;
    assert!(
        inbox.contains(&friend.as_str().to_owned()),
        "known senders get through"
    );
    assert!(!inbox.contains(&stranger.as_str().to_owned()));
    assert!(thread_row(&e, &stranger).await.screened);

    // Another conversation from the same stranger is held as well: the first one was never accepted.
    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "again", ""),
        false,
    );
    e.sync_live().await;
    assert_eq!(new_senders_view(&e).await.len(), 2);
}

#[tokio::test]
async fn the_gatekeeper_is_off_unless_the_account_turns_it_on() {
    let e = env().await;
    e.sync().await;
    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "hello", ""),
        false,
    );
    e.sync_live().await;
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert!(new_senders_view(&e).await.is_empty());
}

#[tokio::test]
async fn accepting_a_sender_lets_their_mail_into_the_inbox_from_then_on() {
    let e = env().await;
    e.sync().await;
    gatekeeper_on(&e).await;
    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "hello", ""),
        false,
    );
    e.sync_live().await;
    let t = e.thread_named("hello").await;
    assert!(inbox_view(&e).await.is_empty());

    let out = e
        .run(
            "allow",
            Op::AllowSender {
                email: "Who@Stranger.example".into(),
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(inbox_view(&e).await, vec![t.as_str().to_owned()]);
    assert!(new_senders_view(&e).await.is_empty());

    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "later", ""),
        false,
    );
    e.sync_live().await;
    assert_eq!(inbox_view(&e).await.len(), 2, "straight to the inbox");
    assert!(new_senders_view(&e).await.is_empty());
    assert!(failed(
        &e.run(
            "bad",
            Op::AllowSender {
                email: "nonsense".into()
            }
        )
        .await
    )
    .contains("email"));
}

#[tokio::test]
async fn blocking_a_sender_moves_their_mail_to_spam_now_and_later() {
    let e = env().await;
    e.sync().await;
    gatekeeper_on(&e).await;
    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "hello", ""),
        false,
    );
    e.sync_live().await;
    let out = e
        .run(
            "block",
            Op::BlockSender {
                email: "who@stranger.example".into(),
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert!(new_senders_view(&e).await.is_empty());
    assert!(inbox_view(&e).await.is_empty());
    assert_eq!(e.server.list("Spam").len(), 1);

    e.server.add_message(
        "INBOX",
        &mail("Stranger <who@stranger.example>", "more", ""),
        false,
    );
    e.sync_live().await;
    assert_eq!(e.server.list("Spam").len(), 2, "moved on arrival");
    assert!(inbox_view(&e).await.is_empty());
    assert!(new_senders_view(&e).await.is_empty());
}

#[tokio::test]
async fn blocking_works_without_the_gatekeeper_and_can_go_to_trash() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Pest <pest@spam.example>", "buy now", ""),
        true,
    );
    e.sync().await;
    e.run(
        "set",
        Op::SetSetting {
            key: "gatekeeper.block_action".into(),
            value: serde_json::json!("trash"),
        },
    )
    .await;
    assert!(applied(
        &e.run(
            "block",
            Op::BlockSender {
                email: "pest@spam.example".into()
            }
        )
        .await
    ));
    assert_eq!(e.server.list("Trash").len(), 1);
    assert!(inbox_view(&e).await.is_empty());
}

#[tokio::test]
async fn people_you_have_written_to_are_not_strangers() {
    let e = env().await;
    e.sync().await;
    gatekeeper_on(&e).await;
    // Mail the user sent to Ana earlier.
    let sent = "From: me@example.com\r\nTo: Ana <ana@friend.example>\r\nSubject: hi ana\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <sent-1@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nhello\r\n";
    e.server.add_message("Sent", sent.as_bytes(), true);
    e.sync().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "re: lunch", ""),
        false,
    );
    e.sync_live().await;
    assert_eq!(inbox_view(&e).await.len(), 1);
    assert!(new_senders_view(&e).await.is_empty());
}

// ---- rules ----

fn rule(
    id: &str,
    conditions: Vec<mael_proto::Condition>,
    actions: Vec<mael_proto::Action>,
) -> mael_proto::Rule {
    mael_proto::Rule {
        id: id.into(),
        name: id.into(),
        enabled: true,
        match_any: false,
        conditions,
        actions,
        position: 0,
        origin: None,
    }
}

async fn put_rule_for_test(e: &Env, r: &mael_proto::Rule) {
    let mut tx = e.store.begin().await.unwrap();
    mael_store::rules::put_rule(&mut tx, USER, r).await.unwrap();
    tx.commit().await.unwrap();
}

#[tokio::test]
async fn a_rule_files_and_marks_new_mail_but_leaves_history_alone() {
    use mael_proto::{Action, Condition};
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Shop <shop@store.example>", "old order", ""),
        true,
    );
    e.sync().await;
    let folder = e.mailbox_id("Archive").await;
    put_rule_for_test(
        &e,
        &rule(
            "r1",
            vec![Condition::From {
                value: "store.example".into(),
            }],
            vec![
                Action::MarkRead,
                Action::Move {
                    mailbox_id: mael_proto::MailboxId::new(&folder),
                },
            ],
        ),
    )
    .await;
    e.server.add_message(
        "INBOX",
        &mail("Shop <shop@store.example>", "new order", ""),
        false,
    );
    e.server
        .add_message("INBOX", &mail("Pal <pal@friend.example>", "hi", ""), false);
    e.sync_live().await;
    let moved = e.thread_named("new order").await;
    assert_eq!(e.thread_boxes(&moved).await, vec!["Archive".to_owned()]);
    let kept = e.thread_named("hi").await;
    assert_eq!(e.thread_boxes(&kept).await, vec!["INBOX".to_owned()]);
    let old = e.thread_named("old order").await;
    assert_eq!(e.thread_boxes(&old).await, vec!["INBOX".to_owned()]);
}

#[tokio::test]
async fn disabled_rules_and_match_any_follow_their_flags() {
    use mael_proto::{Action, Condition};
    let e = env().await;
    e.sync().await;
    let mut off = rule(
        "off",
        vec![Condition::SubjectContains {
            value: "invoice".into(),
        }],
        vec![Action::Done],
    );
    off.enabled = false;
    put_rule_for_test(&e, &off).await;
    let mut any = rule(
        "any",
        vec![
            Condition::SubjectContains {
                value: "receipt".into(),
            },
            Condition::From {
                value: "nobody@nowhere.example".into(),
            },
        ],
        vec![Action::Done],
    );
    any.match_any = true;
    any.position = 1;
    put_rule_for_test(&e, &any).await;
    e.server
        .add_message("INBOX", &mail("A <a@a.example>", "your invoice", ""), false);
    e.server
        .add_message("INBOX", &mail("B <b@b.example>", "your receipt", ""), false);
    e.sync_live().await;
    let inbox = inbox_view(&e).await;
    assert!(inbox.contains(&e.thread_named("your invoice").await.as_str().to_owned()));
    assert!(!inbox.contains(&e.thread_named("your receipt").await.as_str().to_owned()));
}

#[tokio::test]
async fn category_corrections_become_rules_and_deleting_one_forgets_the_sender() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("News <news@letter.example>", "issue 1", ""),
        true,
    );
    e.sync().await;
    let t = e.thread_named("issue 1").await;
    assert!(applied(
        &e.run(
            "cat",
            Op::SetCategory {
                thread_ids: vec![t.clone()],
                category: mael_proto::Category::Newsletters,
                apply_to_sender: true,
            }
        )
        .await
    ));
    let mut conn = e.store.pool().acquire().await.unwrap();
    let rules = mael_store::rules::list_rules(&mut conn, USER)
        .await
        .unwrap();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].origin.as_deref(), Some("category"));
    assert_eq!(
        rules[0].id,
        mael_sync::rules::category_rule_id("news@letter.example")
    );
}

#[test]
fn rule_validation_rejects_bad_shapes() {
    use mael_proto::{Action, Condition};
    let ok = rule(
        "ok",
        vec![Condition::From { value: "a".into() }],
        vec![Action::Done],
    );
    assert!(mael_sync::rules::validate(&ok).is_ok());
    let mut r = ok.clone();
    r.name = "  ".into();
    assert!(mael_sync::rules::validate(&r).is_err());
    let mut r = ok.clone();
    r.conditions.clear();
    assert!(mael_sync::rules::validate(&r).is_err());
    let mut r = ok.clone();
    r.actions.clear();
    assert!(mael_sync::rules::validate(&r).is_err());
    let mut r = ok.clone();
    r.conditions = vec![Condition::From { value: " ".into() }];
    assert!(mael_sync::rules::validate(&r).is_err());
    let mut r = ok.clone();
    r.conditions = vec![Condition::From {
        value: "x".repeat(201),
    }];
    assert!(mael_sync::rules::validate(&r).is_err());
    let mut r = ok;
    r.actions = vec![
        Action::Done,
        Action::Move {
            mailbox_id: mael_proto::MailboxId::new("m"),
        },
    ];
    assert!(mael_sync::rules::validate(&r).is_err());
}

// ---- unsubscribe ----

struct FakePoster(std::sync::Mutex<Vec<String>>, bool);

#[async_trait::async_trait]
impl mael_sync::unsubscribe::OneClickPoster for FakePoster {
    async fn post(&self, url: &str) -> Result<(), String> {
        self.0.lock().unwrap().push(url.to_owned());
        if self.1 {
            Ok(())
        } else {
            Err("status 500".into())
        }
    }
}

#[tokio::test]
async fn unsubscribing_by_mail_sends_the_request_and_can_clear_the_sender() {
    let e = env().await;
    for s in ["one", "two"] {
        e.server.add_message(
            "INBOX",
            &mail(
                "News <news@brand.example>",
                s,
                "List-Unsubscribe: <mailto:leave@brand.example?subject=stop>, <https://brand.example/u>\r\n",
            ),
            true,
        );
    }
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        true,
    );
    e.sync().await;
    let t = e.thread_named("one").await;
    let out = e
        .run(
            "u",
            Op::Unsubscribe {
                thread_id: t.clone(),
                mark_done: true,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    let sent = e.server.sent();
    assert_eq!(sent.len(), 1);
    let text = String::from_utf8_lossy(&sent[0]).into_owned();
    assert!(text.contains("leave@brand.example"), "{text}");
    assert!(text.contains("Subject: stop"), "{text}");
    // Both conversations from that sender are Done; others stay.
    let inbox = inbox_view(&e).await;
    assert_eq!(
        inbox,
        vec![e.thread_named("lunch").await.as_str().to_owned()]
    );
}

#[tokio::test]
async fn one_click_posts_to_the_list_and_reports_a_refusal() {
    let mut e = env().await;
    let ok = std::sync::Arc::new(FakePoster(Default::default(), true));
    e.ops = e.ops.clone().with_poster(ok.clone());
    e.server.add_message(
        "INBOX",
        &mail(
            "News <news@brand.example>",
            "weekly",
            "List-Unsubscribe: <https://brand.example/u?t=1>\r\nList-Unsubscribe-Post: List-Unsubscribe=One-Click\r\n",
        ),
        true,
    );
    e.sync().await;
    let t = e.thread_named("weekly").await;
    let op = || Op::Unsubscribe {
        thread_id: t.clone(),
        mark_done: false,
    };
    assert!(applied(&e.run("u1", op()).await));
    assert_eq!(
        *ok.0.lock().unwrap(),
        vec!["https://brand.example/u?t=1".to_owned()]
    );
    assert!(e.server.sent().is_empty());
    assert_eq!(inbox_view(&e).await.len(), 1, "mark_done was off");

    let bad = std::sync::Arc::new(FakePoster(Default::default(), false));
    e.ops = e.ops.clone().with_poster(bad);
    let out = e.run("u2", op()).await;
    assert!(failed(&out).contains("did not accept"), "{out:?}");
}

#[tokio::test]
async fn unsubscribe_fails_clearly_without_a_usable_option() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        true,
    );
    e.server.add_message(
        "INBOX",
        &mail(
            "Web <w@web.example>",
            "page only",
            "List-Unsubscribe: <https://web.example/u>\r\n",
        ),
        true,
    );
    e.sync().await;
    let none = e.thread_named("lunch").await;
    let out = e
        .run(
            "a",
            Op::Unsubscribe {
                thread_id: none,
                mark_done: false,
            },
        )
        .await;
    assert!(failed(&out).contains("no unsubscribe option"));
    let page = e.thread_named("page only").await;
    let out = e
        .run(
            "b",
            Op::Unsubscribe {
                thread_id: page,
                mark_done: false,
            },
        )
        .await;
    assert!(failed(&out).contains("web page"));
    assert!(e.server.sent().is_empty());
}

// ---- push notifications ----

#[derive(Default, Clone)]
struct Pushes(Arc<std::sync::Mutex<Vec<(String, String, String)>>>);

#[async_trait]
impl mael_sync::notify::NewMailNotifier for Pushes {
    async fn new_mail(&self, user_id: &str, account_id: &str, thread_id: &str) {
        self.0
            .lock()
            .unwrap()
            .push((user_id.into(), account_id.into(), thread_id.into()));
    }
}

async fn env_with_pushes() -> (Env, Pushes) {
    let mut e = env().await;
    let pushes = Pushes::default();
    e.ops = e.ops.clone().with_notifier(Arc::new(pushes.clone()));
    e.sync().await;
    (e, pushes)
}

#[tokio::test]
async fn a_person_in_the_inbox_notifies_once_with_ids_only() {
    let (e, pushes) = env_with_pushes().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        false,
    );
    e.server.add_message(
        "INBOX",
        &mail(
            "Ana <ana@friend.example>",
            "lunch",
            "In-Reply-To: <lunch-Ana <ana@friend.example>>\r\n",
        ),
        false,
    );
    e.sync_live().await;
    let t = e.thread_named("lunch").await;
    let got = pushes.0.lock().unwrap().clone();
    assert_eq!(got, vec![(USER.into(), "a1".into(), t.as_str().to_owned())]);
}

#[tokio::test]
async fn newsletters_do_not_notify_by_default_but_can_be_enabled() {
    let (e, pushes) = env_with_pushes().await;
    e.server.add_message(
        "INBOX",
        &mail(
            "News <news@list.example>",
            "weekly",
            "List-Unsubscribe: <mailto:u@list.example>\r\nPrecedence: bulk\r\n",
        ),
        false,
    );
    e.sync_live().await;
    assert_ne!(e.category_of("weekly").await, "people");
    assert!(pushes.0.lock().unwrap().is_empty());

    let mut conn = e.store.pool().acquire().await.unwrap();
    mael_store::settings::set_setting(
        &mut conn,
        USER,
        mael_sync::notify::NOTIFY_CATEGORIES,
        &serde_json::json!(["people", "invitations", "newsletters", "notifications"]),
        1,
    )
    .await
    .unwrap();
    drop(conn);
    e.server.add_message(
        "INBOX",
        &mail(
            "News <news@list.example>",
            "weekly 2",
            "List-Unsubscribe: <mailto:u@list.example>\r\nPrecedence: bulk\r\n",
        ),
        false,
    );
    e.sync_live().await;
    assert_eq!(pushes.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn mail_seen_first_under_a_label_notifies_when_it_reaches_the_inbox() {
    // A provider-side filter labels the message, and the label happens to sync before the inbox:
    // the first sight is outside the inbox, which must not cost the notification.
    let (e, pushes) = env_with_pushes().await;
    e.server.add_mailbox("Lists", None);
    let raw = mail("Ana <ana@friend.example>", "labelled", "");
    e.server.add_message("Lists", &raw, false);
    e.sync_live().await;
    assert!(pushes.0.lock().unwrap().is_empty());
    e.server.add_message("INBOX", &raw, false);
    e.sync_live().await;
    let t = e.thread_named("labelled").await;
    assert_eq!(
        pushes.0.lock().unwrap().clone(),
        vec![(USER.into(), "a1".into(), t.as_str().to_owned())]
    );
    // Seen again later (a flag change), it does not notify twice.
    e.sync_live().await;
    assert_eq!(pushes.0.lock().unwrap().len(), 1);
}

#[tokio::test]
async fn mail_from_yourself_does_not_notify() {
    let (e, pushes) = env_with_pushes().await;
    e.server.add_message(
        "INBOX",
        &mail("Me <me@example.com>", "note to self", ""),
        false,
    );
    e.sync_live().await;
    assert!(pushes.0.lock().unwrap().is_empty());
}

// ---- creating labels ----

#[tokio::test]
async fn a_new_label_exists_at_the_provider_and_can_be_used_at_once() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "one"), false);
    e.sync().await;
    let t = e.thread_ids().await.remove(0);
    let id = mael_proto::MailboxId::new("new-label-1");
    for op_id in ["c1", "c2"] {
        let out = e
            .run(
                op_id,
                Op::CreateLabel {
                    mailbox_id: id.clone(),
                    account_id: AccountId::new("a1"),
                    name: "Receipts".into(),
                },
            )
            .await;
        assert!(applied(&out), "{op_id} (a retry is harmless): {out:?}");
    }
    assert_eq!(e.mailbox_id("Receipts").await, "new-label-1");

    let out = e
        .run(
            "c3",
            Op::Label {
                thread_ids: vec![t.clone()],
                add: vec![id.clone()],
                remove: vec![],
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(e.server.list("Receipts").len(), 1);
}

#[tokio::test]
async fn bad_label_names_and_duplicates_are_refused() {
    let e = env().await;
    e.sync().await;
    for (i, name) in ["", " Padded", "a/b", "back\\slash", "tab\tname"]
        .iter()
        .enumerate()
    {
        let out = e
            .run(
                &format!("b{i}"),
                Op::CreateLabel {
                    mailbox_id: mael_proto::MailboxId::new(format!("x{i}")),
                    account_id: AccountId::new("a1"),
                    name: (*name).into(),
                },
            )
            .await;
        assert!(!failed(&out).is_empty(), "{name:?} should be refused");
    }
    let long = "x".repeat(101);
    let out = e
        .run(
            "long",
            Op::CreateLabel {
                mailbox_id: mael_proto::MailboxId::new("xl"),
                account_id: AccountId::new("a1"),
                name: long,
            },
        )
        .await;
    assert!(failed(&out).contains("100"));
    // A name that exists already (any case) is refused, folders included.
    let out = e
        .run(
            "dup",
            Op::CreateLabel {
                mailbox_id: mael_proto::MailboxId::new("xd"),
                account_id: AccountId::new("a1"),
                name: "archive".into(),
            },
        )
        .await;
    assert!(failed(&out).contains("already exists"), "{out:?}");
    // Somebody else's account is not found.
    let out = e
        .run(
            "other",
            Op::CreateLabel {
                mailbox_id: mael_proto::MailboxId::new("xo"),
                account_id: AccountId::new("nope"),
                name: "Fine".into(),
            },
        )
        .await;
    assert!(failed(&out).contains("not found"));
}

const INVITE: &str = "From: Ana <ana@example.com>\r\nTo: me@example.com\r\nSubject: Invitation: Sync\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <inv-1@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"b1\"\r\n\r\n--b1\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nYou are invited.\r\n--b1\r\nContent-Type: text/calendar; method=REQUEST; charset=utf-8\r\nContent-Disposition: attachment; filename=\"invite.ics\"\r\n\r\nBEGIN:VCALENDAR\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nUID:abc@google.com\r\nDTSTART:20241205T150000Z\r\nDTEND:20241205T160000Z\r\nSUMMARY:Sync\r\nORGANIZER;CN=Ana:mailto:ana@example.com\r\nATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:me@example.com\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n\r\n--b1--\r\n";

#[tokio::test]
async fn an_invitation_is_shown_and_answered_with_an_itip_reply() {
    use mael_proto::{InviteMethod, RsvpResponse};
    let e = env().await;
    e.server.add_message("INBOX", INVITE.as_bytes(), false);
    e.sync().await;
    let message_id: String = mael_store::sqlx::query_scalar("SELECT id FROM message")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    e.ops.ensure_body(USER, &message_id).await.unwrap();

    let invite = e.ops.invite_for(USER, &message_id).await.expect("invite");
    assert_eq!(invite.method, InviteMethod::Request);
    assert_eq!(invite.title, "Sync");
    assert!(invite.can_respond);
    assert_eq!(invite.my_status, None);
    assert_eq!(invite.start.unwrap().iso, "2024-12-05T15:00:00Z");
    assert!(e.ops.invite_for("other-user", &message_id).await.is_none());

    e.ops
        .respond_to_invite(USER, &message_id, RsvpResponse::Accepted)
        .await
        .unwrap();
    let sent = e.server.sent();
    assert_eq!(sent.len(), 1);
    let raw = String::from_utf8_lossy(&sent[0]).replace("\r\n ", "");
    assert!(raw.contains("To: ana@example.com") || raw.contains("<ana@example.com>"));
    assert!(raw.contains("method=REPLY") || raw.contains("method=\"REPLY\""));
    assert!(raw.contains("METHOD:REPLY"));
    assert!(raw.contains("PARTSTAT=ACCEPTED"));
    assert!(raw.contains("UID:abc@google.com"));
    // The answer is remembered for every device.
    let again = e.ops.invite_for(USER, &message_id).await.unwrap();
    assert_eq!(again.my_status, Some(RsvpResponse::Accepted));
}

#[tokio::test]
async fn an_invitation_lists_the_events_it_overlaps() {
    use mael_proto::EventResponse;
    use mael_store::calendar::{replace_account_events, NewCalendar, NewEvent};
    let e = env().await;
    e.server.add_message("INBOX", INVITE.as_bytes(), false);
    e.sync().await;
    let message_id: String = mael_store::sqlx::query_scalar("SELECT id FROM message")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    e.ops.ensure_body(USER, &message_id).await.unwrap();
    // The invitation is 2024-12-05 15:00-16:00 UTC.
    let at = |h: i64, m: i64| 1_733_356_800_000 + (h * 60 + m) * 60_000; // 2024-12-05 00:00 UTC
    let ev = |id: &str, title: &str, s: (i64, i64), t: (i64, i64), busy: bool| NewEvent {
        provider_event_id: id.into(),
        series_id: None,
        etag: None,
        title: title.into(),
        start_ms: at(s.0, s.1),
        end_ms: at(t.0, t.1),
        tz: None,
        all_day: false,
        location: None,
        status: "confirmed".into(),
        response: EventResponse::Accepted,
        busy,
        web_link: None,
        attendee_count: 0,
    };
    let cal = NewCalendar {
        remote_id: "c".into(),
        name: "Calendar".into(),
        is_primary: true,
    };
    let mut conn = e.store.pool().acquire().await.unwrap();
    replace_account_events(
        &mut conn,
        USER,
        "a1",
        &[(
            cal,
            vec![
                ev("1", "Planning", (14, 30), (15, 30), true),
                ev("2", "Adjacent", (16, 0), (17, 0), true),
                ev("3", "Own copy", (15, 0), (16, 0), true),
                ev("4", "Sync", (15, 0), (16, 0), true),
                ev("5", "Lunch", (15, 0), (16, 0), false),
            ],
        )],
    )
    .await
    .unwrap();
    drop(conn);
    let invite = e.ops.invite_for(USER, &message_id).await.unwrap();
    let titles: Vec<_> = invite.conflicts.iter().map(|c| c.title.as_str()).collect();
    // "Sync" is the invitation's own copy; "Lunch" is marked free; "Adjacent" only touches.
    assert_eq!(titles, ["Planning", "Own copy"]);
}

#[tokio::test]
async fn a_message_without_an_invitation_has_none_and_cannot_be_answered() {
    use mael_proto::RsvpResponse;
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "plain"), false);
    e.sync().await;
    let message_id: String = mael_store::sqlx::query_scalar("SELECT id FROM message")
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    e.ops.ensure_body(USER, &message_id).await.unwrap();
    assert!(e.ops.invite_for(USER, &message_id).await.is_none());
    assert!(e
        .ops
        .respond_to_invite(USER, &message_id, RsvpResponse::Declined)
        .await
        .is_err());
    assert!(e.server.sent().is_empty());
}

// ---- Two-way draft sync ----

async fn with_drafts_folder() -> Env {
    let e = env().await;
    e.server.add_mailbox("Drafts", Some(MailboxRole::Drafts));
    e.sync().await;
    e
}

async fn message_count(e: &Env) -> i64 {
    mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
        .fetch_one(e.store.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn a_saved_draft_is_copied_to_the_provider_once_it_rests() {
    let e = with_drafts_folder().await;
    let mut d = compose("d1");
    d.to.clear(); // nobody addressed yet: still a draft worth keeping
    assert!(applied(&e.run("s", Op::SaveDraft { draft: d }).await));
    e.pass(5).await;
    assert!(
        e.server.list("Drafts").is_empty(),
        "typing does not hit the provider"
    );

    e.pass(10).await;
    let copies = e.server.list("Drafts");
    assert_eq!(copies.len(), 1);
    assert!(copies[0].1.draft);
    let raw = String::from_utf8_lossy(&e.server.raw("Drafts", &copies[0].0).unwrap()).into_owned();
    assert!(raw.contains("mael-draft-d1@example.com"), "{raw}");

    // The copy is the draft, not a second item: syncing does not turn it into a message.
    e.sync().await;
    assert_eq!(message_count(&e).await, 0);
    assert_eq!(live_drafts(&e).await, vec!["d1"]);
}

#[tokio::test]
async fn editing_replaces_the_copy_and_deleting_removes_it() {
    let e = with_drafts_folder().await;
    e.run(
        "s1",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    let first = e.server.list("Drafts");
    assert_eq!(first.len(), 1);

    let mut v2 = compose("d1");
    v2.subject = "Second version".into();
    e.run("s2", Op::SaveDraft { draft: v2 }).await;
    e.pass(13).await;
    let second = e.server.list("Drafts");
    assert_eq!(second.len(), 1, "the old copy is replaced, not kept");
    assert_ne!(second[0].0, first[0].0);
    let raw = String::from_utf8_lossy(&e.server.raw("Drafts", &second[0].0).unwrap()).into_owned();
    assert!(raw.contains("Second version"));
    e.sync().await;
    assert_eq!(message_count(&e).await, 0);

    // An unchanged draft does not touch the provider again.
    e.ops.schedule_draft_mirror(USER, "d1").await;
    e.pass(13).await;
    assert_eq!(e.server.list("Drafts")[0].0, second[0].0);

    assert!(applied(
        &e.run(
            "del",
            Op::DeleteDraft {
                draft_id: DraftId::new("d1")
            }
        )
        .await
    ));
    e.pass(13).await;
    assert!(e.server.list("Drafts").is_empty());
    e.sync().await;
    assert_eq!(message_count(&e).await, 0);
}

#[tokio::test]
async fn a_copy_deleted_at_the_provider_removes_the_draft_here() {
    let e = with_drafts_folder().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    e.sync().await;
    assert_eq!(live_drafts(&e).await, vec!["d1"]);

    let id = e.server.list("Drafts")[0].0.clone();
    e.server.expunge("Drafts", &id);
    e.sync().await;
    assert!(live_drafts(&e).await.is_empty());
    e.pass(13).await;
    assert!(e.server.list("Drafts").is_empty(), "nothing comes back");
}

#[tokio::test]
async fn a_sent_draft_leaves_no_copy_behind() {
    let e = with_drafts_folder().await;
    e.run(
        "s",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    assert_eq!(e.server.list("Drafts").len(), 1);

    e.run("send", send_op("d1", None)).await;
    e.pass(11).await; // the mail goes out
    e.pass(13).await; // and its copy is removed
    assert_eq!(e.server.sent().len(), 1);
    assert!(e.server.list("Drafts").is_empty());
}

#[tokio::test]
async fn a_draft_written_in_another_app_still_shows_as_a_message() {
    let e = with_drafts_folder().await;
    let rid = e
        .server
        .add_message("Drafts", &mail("me@example.com", "From my phone", ""), true);
    e.server.set_draft("Drafts", &rid, true);
    e.sync().await;
    assert_eq!(message_count(&e).await, 1);
    assert!(live_drafts(&e).await.is_empty());
}

// ---- Draft copies on providers that rewrite Message-ID (Gmail) ----

async fn draft_rows_in_drafts(e: &Env) -> i64 {
    mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message m JOIN message_mailbox mm ON mm.message_id = m.id
         JOIN mailbox b ON b.id = mm.mailbox_id WHERE m.deleted = 0 AND b.role = 'drafts'",
    )
    .fetch_one(e.store.pool())
    .await
    .unwrap()
}

#[tokio::test]
async fn copies_with_a_provider_message_id_never_become_messages() {
    let e = with_drafts_folder().await;
    e.server.rewrite_draft_ids(true);
    e.run(
        "s1",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    let first = e.server.list("Drafts");
    assert_eq!(first.len(), 1);
    let raw = String::from_utf8_lossy(&e.server.raw("Drafts", &first[0].0).unwrap()).into_owned();
    assert!(!raw.contains("mael-draft-"), "the fake rewrote it: {raw}");
    e.sync().await;
    assert_eq!(
        message_count(&e).await,
        0,
        "the copy is the draft, not a message"
    );

    let mut v2 = compose("d1");
    v2.subject = "Second version".into();
    e.run("s2", Op::SaveDraft { draft: v2 }).await;
    e.pass(13).await;
    e.sync().await;
    assert_eq!(message_count(&e).await, 0);
    assert_eq!(live_drafts(&e).await, vec!["d1"]);

    e.run("send", send_op("d1", None)).await;
    e.pass(11).await;
    e.pass(13).await;
    e.sync().await;
    assert!(e.server.list("Drafts").is_empty());
    assert_eq!(
        draft_rows_in_drafts(&e).await,
        0,
        "nothing lingers after sending"
    );
}

#[tokio::test]
async fn a_copy_stored_before_it_was_linked_is_dropped() {
    let e = with_drafts_folder().await;
    e.server.rewrite_draft_ids(true);
    e.run(
        "s1",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    let rid = e.server.list("Drafts")[0].0.clone();
    let mailbox: String =
        mael_store::sqlx::query_scalar("SELECT mirror_mailbox_id FROM draft WHERE id = 'd1'")
            .fetch_one(e.store.pool())
            .await
            .unwrap();

    // A sync that ran while the copy was being stored, before its id was written down.
    {
        let mut conn = e.store.pool().acquire().await.unwrap();
        mael_store::drafts::set_mirror(&mut conn, "d1", "appending", None, None, None)
            .await
            .unwrap();
    }
    e.sync().await;
    assert_eq!(draft_rows_in_drafts(&e).await, 1, "stored as a message");
    {
        let mut conn = e.store.pool().acquire().await.unwrap();
        mael_store::drafts::set_mirror(&mut conn, "d1", "linked", Some(&mailbox), Some(&rid), None)
            .await
            .unwrap();
    }

    // The next sync that sees it again drops it, and so does the start-up repair.
    e.server.set_seen("Drafts", &rid, false);
    e.sync().await;
    assert_eq!(draft_rows_in_drafts(&e).await, 0);
    assert_eq!(live_drafts(&e).await, vec!["d1"], "the draft itself stays");
}

#[tokio::test]
async fn start_up_repair_drops_stored_copies_and_resyncs_drafts_once() {
    let e = with_drafts_folder().await;
    e.server.rewrite_draft_ids(true);
    e.run(
        "s1",
        Op::SaveDraft {
            draft: compose("d1"),
        },
    )
    .await;
    e.pass(13).await;
    let rid = e.server.list("Drafts")[0].0.clone();
    let mailbox: String =
        mael_store::sqlx::query_scalar("SELECT mirror_mailbox_id FROM draft WHERE id = 'd1'")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    {
        let mut conn = e.store.pool().acquire().await.unwrap();
        mael_store::drafts::set_mirror(&mut conn, "d1", "appending", None, None, None)
            .await
            .unwrap();
    }
    e.sync().await;
    {
        let mut conn = e.store.pool().acquire().await.unwrap();
        mael_store::drafts::set_mirror(&mut conn, "d1", "linked", Some(&mailbox), Some(&rid), None)
            .await
            .unwrap();
    }
    assert_eq!(draft_rows_in_drafts(&e).await, 1);

    assert_eq!(e.ops.repair_draft_copies().await.unwrap(), 1);
    assert_eq!(draft_rows_in_drafts(&e).await, 0);
    let cursor: Option<String> =
        mael_store::sqlx::query_scalar("SELECT cursor FROM mailbox WHERE id = ?1")
            .bind(&mailbox)
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert!(
        cursor.is_none(),
        "the Drafts folder is synced again from scratch"
    );

    // A draft written elsewhere comes back with that sync; the repair does not run twice.
    let other = e
        .server
        .add_message("Drafts", &mail("me@example.com", "From my phone", ""), true);
    e.server.set_draft("Drafts", &other, true);
    e.sync().await;
    assert_eq!(draft_rows_in_drafts(&e).await, 1);
    assert_eq!(e.ops.repair_draft_copies().await.unwrap(), 0);
    assert_eq!(draft_rows_in_drafts(&e).await, 1);
}

// ---- one-time codes ----

fn code_mail(from: &str, subject: &str, body: &str, date: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: {date}\r\nMessage-ID: <{subject}-{from}>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\n{body}\r\n"
    )
    .into_bytes()
}

impl Env {
    async fn code_of(&self, subject: &str) -> Option<String> {
        mael_store::sqlx::query_scalar("SELECT code FROM message WHERE subject = ?1")
            .bind(subject)
            .fetch_one(self.store.pool())
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn a_code_in_a_fresh_notification_is_kept_for_thirty_minutes() {
    let e = env().await;
    // The first pass is the initial sync; only later passes are live arrivals.
    e.sync().await;
    // One minute before the test clock (2027-01-15 08:00 UTC).
    let now = "Fri, 15 Jan 2027 07:59:00 +0000";
    e.server.add_message(
        "INBOX",
        &code_mail(
            "Acme <noreply@acme.example>",
            "Your sign-in code",
            "Your verification code is 482913.",
            now,
        ),
        false,
    );
    e.server.add_message(
        "INBOX",
        &code_mail(
            "Acme <noreply@acme.example>",
            "Welcome aboard",
            "Nothing numeric here.",
            now,
        ),
        false,
    );
    // A person writing about codes gets none, and neither does an old notification.
    e.server.add_message(
        "INBOX",
        &code_mail(
            "Ana <ana@friend.example>",
            "Re: login",
            "My verification code is 111222, funny.",
            now,
        ),
        false,
    );
    e.server.add_message(
        "INBOX",
        &code_mail(
            "Acme <noreply@acme.example>",
            "Old code",
            "Your verification code is 999888.",
            "Tue, 03 Dec 2024 10:00:00 +0000",
        ),
        false,
    );
    e.sync_live().await;
    assert_eq!(
        e.code_of("Your sign-in code").await.as_deref(),
        Some("482913")
    );
    assert_eq!(e.code_of("Welcome aboard").await, None);
    assert_eq!(e.code_of("Re: login").await, None);
    assert_eq!(e.code_of("Old code").await, None);

    // Twenty minutes later it is still there; after thirty it is gone from the database.
    e.pass(20 * 60).await;
    assert_eq!(
        e.code_of("Your sign-in code").await.as_deref(),
        Some("482913")
    );
    e.pass(11 * 60).await;
    assert_eq!(e.code_of("Your sign-in code").await, None);
}

// ---- private notes ----

#[tokio::test]
async fn a_note_syncs_through_the_thread_and_survives_a_restart_but_never_leaves_the_server() {
    let e = env().await;
    e.sync().await;
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        false,
    );
    e.sync().await;
    let thread = e.thread_named("lunch").await;

    let before = e.store.current_modseq().await.unwrap();
    let out = e
        .run(
            "n1",
            Op::SetNote {
                thread_id: thread.clone(),
                text: "  she is vegetarian  ".into(),
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    let t = thread_row(&e, &thread).await;
    assert_eq!(t.note.as_deref(), Some("she is vegetarian"));
    assert_eq!(t.to_proto().note.as_deref(), Some("she is vegetarian"));
    assert!(
        e.store.current_modseq().await.unwrap() > before,
        "clients get it through the change feed"
    );

    // Reopening the database keeps it.
    let path = e._dir.path().join("t.db");
    let again = mael_store::Store::open(&path).await.unwrap();
    let mut conn = again.pool().acquire().await.unwrap();
    let kept = mael_store::threads::get_thread(&mut conn, thread.as_str())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kept.note.as_deref(), Some("she is vegetarian"));
    drop(conn);

    // A reply goes out without it, and nothing about the note reaches the provider.
    let draft = Draft {
        id: DraftId::new("d1"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: None,
        to: vec![Address {
            name: None,
            email: "ana@friend.example".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Re: lunch".into(),
        body_html: "<p>Sounds good</p>".into(),
        body_text: String::new(),
        attachments: vec![],
    };
    assert!(applied(&e.run("s", Op::SaveDraft { draft }).await));
    e.run(
        "send",
        Op::Send {
            draft_id: DraftId::new("d1"),
            send_at: None,
            remind_after_days: None,
        },
    )
    .await;
    e.pass(11).await;
    let raw = String::from_utf8_lossy(&e.server.sent().remove(0)).into_owned();
    assert!(!raw.contains("vegetarian"));

    // Empty text removes the note.
    assert!(applied(
        &e.run(
            "n2",
            Op::SetNote {
                thread_id: thread.clone(),
                text: "  ".into()
            }
        )
        .await
    ));
    assert_eq!(thread_row(&e, &thread).await.note, None);
    // Someone else's conversation is refused.
    let foreign = e
        .ops
        .execute(
            "u2",
            vec![OpEnvelope {
                id: OpId::new("n3"),
                op: Op::SetNote {
                    thread_id: thread,
                    text: "x".into(),
                },
            }],
        )
        .await;
    assert!(!applied(&foreign[0].outcome), "{:?}", foreign[0].outcome);
}

#[test]
fn notes_are_cut_to_ten_thousand_characters() {
    let long = "x".repeat(12_000);
    assert_eq!(mael_store::notes::clean_note(&long).chars().count(), 10_000);
    assert_eq!(mael_store::notes::clean_note("   "), "");
}

// ---- bundles ----

impl Env {
    /// `(category, bundle)` of the conversation with this subject.
    async fn bundle_of_subject(&self, subject: &str) -> (String, Option<String>) {
        mael_store::sqlx::query_as("SELECT category, bundle FROM thread WHERE subject = ?1")
            .bind(subject)
            .fetch_one(self.store.pool())
            .await
            .unwrap()
    }
}

#[tokio::test]
async fn notifications_are_bundled_and_people_never_are() {
    let e = env().await;
    e.sync().await;
    let date = "Fri, 15 Jan 2027 07:59:00 +0000";
    for (from, subject) in [
        ("GitHub <notifications@github.com>", "PR merged"),
        ("Vercel <noreply@vercel.com>", "Deployment ready"),
        ("DHL <noreply@dhl.com>", "Parcel update"),
        ("Shop <orders@shop.example>", "Your receipt from Shop"),
        ("Ana <ana@friend.example>", "Your receipt, as promised"),
    ] {
        e.server
            .add_message("INBOX", &code_mail(from, subject, "hello", date), false);
    }
    e.sync_live().await;
    let cat = |c: &str, b: &str| (c.to_owned(), Some(b.to_owned()));
    assert_eq!(
        e.bundle_of_subject("PR merged").await,
        cat("notifications", "dev")
    );
    assert_eq!(
        e.bundle_of_subject("Deployment ready").await,
        cat("notifications", "dev")
    );
    assert_eq!(
        e.bundle_of_subject("Parcel update").await,
        cat("notifications", "deliveries")
    );
    assert_eq!(
        e.bundle_of_subject("Your receipt from Shop").await,
        cat("notifications", "receipts")
    );
    // Receipts-sounding mail from a person stays in People with no bundle.
    let (category, bundle) = e.bundle_of_subject("Your receipt, as promised").await;
    assert_eq!(category, "people");
    assert!(bundle.is_none_or(|b| b.is_empty()));
}

#[tokio::test]
async fn a_sender_override_changes_the_bundle_and_syncs() {
    let e = env().await;
    e.sync().await;
    let date = "Fri, 15 Jan 2027 07:59:00 +0000";
    e.server.add_message(
        "INBOX",
        &code_mail("GitHub <notifications@github.com>", "PR merged", "x", date),
        false,
    );
    e.sync_live().await;
    let before = e.store.current_modseq().await.unwrap();
    let out = e
        .run(
            "b1",
            Op::SetBundle {
                email: "notifications@github.com".into(),
                choice: mael_proto::BundleChoice::Never,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    let (_, bundle) = e.bundle_of_subject("PR merged").await;
    assert_eq!(bundle.as_deref(), Some(""));
    // Clients learn about it through the thread change.
    assert!(e.store.current_modseq().await.unwrap() > before);

    let out = e
        .run(
            "b2",
            Op::SetBundle {
                email: "notifications@github.com".into(),
                choice: mael_proto::BundleChoice::Receipts,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    assert_eq!(
        e.bundle_of_subject("PR merged").await.1.as_deref(),
        Some("receipts")
    );

    // Automatic again: back to the rules.
    e.run(
        "b3",
        Op::SetBundle {
            email: "notifications@github.com".into(),
            choice: mael_proto::BundleChoice::Auto,
        },
    )
    .await;
    assert_eq!(
        e.bundle_of_subject("PR merged").await.1.as_deref(),
        Some("dev")
    );
}

#[tokio::test]
async fn moving_a_conversation_out_of_notifications_clears_its_bundle_and_repair_fills_gaps() {
    let e = env().await;
    e.sync().await;
    let date = "Fri, 15 Jan 2027 07:59:00 +0000";
    e.server.add_message(
        "INBOX",
        &code_mail(
            "Shop <orders@shop.example>",
            "Your receipt from Shop",
            "x",
            date,
        ),
        false,
    );
    e.sync_live().await;
    let thread = e.thread_named("Your receipt from Shop").await;
    let out = e
        .run(
            "c1",
            Op::SetCategory {
                thread_ids: vec![thread.clone()],
                category: mael_proto::Category::People,
                apply_to_sender: false,
            },
        )
        .await;
    assert!(applied(&out), "{out:?}");
    let (category, bundle) = e.bundle_of_subject("Your receipt from Shop").await;
    assert_eq!(category, "people");
    assert!(bundle.is_none());

    // Back into Notifications: worked out again at once.
    e.run(
        "c2",
        Op::SetCategory {
            thread_ids: vec![thread],
            category: mael_proto::Category::Notifications,
            apply_to_sender: false,
        },
    )
    .await;
    assert_eq!(
        e.bundle_of_subject("Your receipt from Shop")
            .await
            .1
            .as_deref(),
        Some("receipts")
    );

    // A conversation stored before bundles existed is picked up by the start-up repair.
    mael_store::sqlx::query("UPDATE thread SET bundle = NULL")
        .execute(e.store.pool())
        .await
        .unwrap();
    let n = mael_sync::bundles::assign_existing(&e.store).await.unwrap();
    assert_eq!(n, 1);
    assert_eq!(
        e.bundle_of_subject("Your receipt from Shop")
            .await
            .1
            .as_deref(),
        Some("receipts")
    );
}

// ---- newsletter cleanup ----

fn dated_mail(from: &str, subject: &str, date: &str) -> Vec<u8> {
    format!(
        "From: {from}\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: {date}\r\nMessage-ID: <{subject}-{from}>\r\nList-Unsubscribe: <mailto:leave@list.example?subject=stop>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nbody\r\n"
    )
    .into_bytes()
}

const RECENT: &str = "Fri, 15 Jan 2027 07:00:00 +0000";
const OLD: &str = "Tue, 03 Dec 2024 10:00:00 +0000";

/// Three senders: Daily (4 mails, 1 read), Weekly (2 mails, both read) and an old one (2 mails
/// from 2024), plus a friend who is not a newsletter.
async fn seed_newsletters(e: &Env) {
    for (i, seen) in [(1, true), (2, false), (3, false), (4, false)] {
        e.server.add_message(
            "INBOX",
            &dated_mail("Daily <daily@a.example>", &format!("daily {i}"), RECENT),
            seen,
        );
    }
    for i in 1..=2 {
        e.server.add_message(
            "INBOX",
            &dated_mail("Weekly <weekly@b.example>", &format!("weekly {i}"), RECENT),
            true,
        );
    }
    for i in 1..=2 {
        e.server.add_message(
            "INBOX",
            &dated_mail("Old <old@c.example>", &format!("old {i}"), OLD),
            false,
        );
    }
    e.server.add_message(
        "INBOX",
        &mail("Ana <ana@friend.example>", "lunch", ""),
        false,
    );
    e.sync().await;
}

fn list_req(
    window: Option<u32>,
    sort: mael_proto::NewsletterSort,
) -> mael_sync::cleanup::ListRequest {
    mael_sync::cleanup::ListRequest {
        window_days: window,
        sort,
        ..Default::default()
    }
}

#[tokio::test]
async fn the_newsletter_list_counts_volume_and_open_rate_sorts_and_filters_by_window() {
    use mael_proto::NewsletterSort::*;
    let e = env().await;
    seed_newsletters(&e).await;

    let all = e
        .ops
        .newsletter_page(USER, &list_req(None, Volume))
        .await
        .unwrap();
    let names: Vec<_> = all.senders.iter().map(|s| s.email.as_str()).collect();
    assert_eq!(
        names,
        ["daily@a.example", "old@c.example", "weekly@b.example"]
    );
    let daily = &all.senders[0];
    assert_eq!((daily.received, daily.read, daily.unread), (4, 1, 3));
    assert!((daily.open_rate - 0.25).abs() < 1e-9);
    assert_eq!(daily.domain, "a.example");
    assert_eq!(daily.name.as_deref(), Some("Daily"));
    assert_eq!(daily.conversations, 4);
    assert_eq!(all.total, 3);
    assert!(all.next_cursor.is_none());

    // Open rate, lowest first: the old sender has opened none.
    let by_open = e
        .ops
        .newsletter_page(USER, &list_req(None, OpenRate))
        .await
        .unwrap();
    assert_eq!(by_open.senders[0].email, "old@c.example");
    assert_eq!(by_open.senders.last().unwrap().email, "weekly@b.example");

    // Newest first.
    let by_last = e
        .ops
        .newsletter_page(USER, &list_req(None, LastReceived))
        .await
        .unwrap();
    assert_eq!(by_last.senders.last().unwrap().email, "old@c.example");

    // A 90 day window leaves out 2024 mail, and the friend is never listed.
    let recent = e
        .ops
        .newsletter_page(USER, &list_req(Some(90), Volume))
        .await
        .unwrap();
    let names: Vec<_> = recent.senders.iter().map(|s| s.email.as_str()).collect();
    assert_eq!(names, ["daily@a.example", "weekly@b.example"]);
    assert!((recent.senders[0].per_month - 4.0 / 3.0).abs() < 1e-9);
}

#[tokio::test]
async fn people_you_write_to_are_left_out_unless_asked_for() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &dated_mail("Daily <daily@a.example>", "daily 1", RECENT),
        false,
    );
    e.sync().await;
    // Later the user writes to that address; the conversation stays a newsletter.
    e.server.add_message(
        "Sent",
        b"From: me@example.com\r\nTo: Daily <daily@a.example>\r\nSubject: hello\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <sent1@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: text/plain\r\n\r\nhi\r\n",
        true,
    );
    e.sync().await;
    let hidden = e
        .ops
        .newsletter_page(USER, &list_req(None, mael_proto::NewsletterSort::Volume))
        .await
        .unwrap();
    assert!(hidden.senders.is_empty());
    let shown = e
        .ops
        .newsletter_page(
            USER,
            &mael_sync::cleanup::ListRequest {
                include_people: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(shown.senders.len(), 1);
}

#[tokio::test]
async fn cleanup_unsubscribes_and_moves_to_trash_across_senders_and_can_be_repeated() {
    use mael_proto::{CleanupRequest, CleanupStep};
    let e = env().await;
    seed_newsletters(&e).await;
    let req = CleanupRequest {
        senders: vec![
            "daily@a.example".into(),
            "weekly@b.example".into(),
            "Old@C.example".into(),
            // Asked twice, handled once.
            "daily@a.example".into(),
        ],
        unsubscribe: true,
        trash: true,
        trash_future: true,
    };
    let res = e.ops.cleanup_senders(USER, &req).await.unwrap();
    assert_eq!(res.results.len(), 3);
    for r in &res.results {
        assert_eq!(r.unsubscribe, CleanupStep::Done, "{r:?}");
        assert!(r.rule);
        assert!(r.reason.is_none(), "{r:?}");
    }
    let counts: Vec<_> = res.results.iter().map(|r| r.trashed.len()).collect();
    assert_eq!(counts, [4, 2, 2]);
    assert_eq!(e.server.sent().len(), 3, "one unsubscribe mail per sender");

    // Everything is in Trash, nothing is gone, and the friend is untouched.
    let trash: String =
        mael_store::sqlx::query_scalar("SELECT id FROM mailbox WHERE role = 'trash'")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    let in_trash: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM thread WHERE deleted = 0 AND instr(labels, '\"' || ?1 || '\"') > 0",
    )
    .bind(&trash)
    .fetch_one(e.store.pool())
    .await
    .unwrap();
    assert_eq!(in_trash, 8);
    let messages_alive: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(messages_alive, 9);
    assert_eq!(
        e.server.list("Trash").len(),
        8,
        "moved to the provider's Trash, not expunged"
    );
    assert_eq!(inbox_view(&e).await.len(), 1);

    // The undo information carries the labels each conversation had.
    let first = &res.results[0].trashed[0];
    let inbox: String =
        mael_store::sqlx::query_scalar("SELECT id FROM mailbox WHERE role = 'inbox'")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(first.labels, vec![mael_proto::MailboxId::new(inbox)]);

    // A rule now sends future mail to Trash.
    let rules = mael_store::rules::list_rules(&mut e.store.pool().acquire().await.unwrap(), USER)
        .await
        .unwrap();
    let rule = rules
        .iter()
        .find(|r| r.id == "cleanup:daily@a.example")
        .unwrap();
    assert_eq!(rule.actions, vec![mael_proto::Action::Trash]);

    // Repeating the request is harmless: already unsubscribed, nothing left to move.
    let again = e.ops.cleanup_senders(USER, &req).await.unwrap();
    for r in &again.results {
        assert_eq!(r.unsubscribe, CleanupStep::Already);
        assert!(r.trashed.is_empty());
    }
    assert_eq!(e.server.sent().len(), 3);
    let rules_after =
        mael_store::rules::list_rules(&mut e.store.pool().acquire().await.unwrap(), USER)
            .await
            .unwrap();
    assert_eq!(rules_after.len(), rules.len());
}

#[tokio::test]
async fn cleanup_keeps_going_when_one_sender_cannot_be_left_and_reports_web_pages() {
    use mael_proto::{CleanupRequest, CleanupStep};
    let e = env().await;
    // A list that only has a web page, and one with nothing to unsubscribe with.
    e.server.add_message(
        "INBOX",
        b"From: Page <p@page.example>\r\nTo: me@example.com\r\nSubject: page 1\r\nDate: Fri, 15 Jan 2027 07:00:00 +0000\r\nMessage-ID: <p1@x>\r\nList-Unsubscribe: <https://page.example/leave>\r\n\r\nbody\r\n",
        false,
    );
    e.server.add_message(
        "INBOX",
        b"From: Bare <b@bare.example>\r\nTo: me@example.com\r\nSubject: bare 1\r\nDate: Fri, 15 Jan 2027 07:00:00 +0000\r\nMessage-ID: <b1@x>\r\nList-Id: <bare.example>\r\n\r\nbody\r\n",
        false,
    );
    e.server.add_message(
        "INBOX",
        &dated_mail("Daily <daily@a.example>", "daily 1", RECENT),
        false,
    );
    e.sync().await;
    let res = e
        .ops
        .cleanup_senders(
            USER,
            &CleanupRequest {
                senders: vec![
                    "p@page.example".into(),
                    "b@bare.example".into(),
                    "daily@a.example".into(),
                ],
                unsubscribe: true,
                trash: true,
                trash_future: false,
            },
        )
        .await
        .unwrap();
    assert_eq!(res.results[0].unsubscribe, CleanupStep::Page);
    assert_eq!(
        res.results[0].page_url.as_deref(),
        Some("https://page.example/leave")
    );
    assert_eq!(res.results[1].unsubscribe, CleanupStep::Failed);
    assert!(res.results[1]
        .reason
        .as_deref()
        .unwrap()
        .contains("no unsubscribe option"));
    assert_eq!(res.results[2].unsubscribe, CleanupStep::Done);
    // Mail of the failed senders still went to Trash: that part was asked for.
    assert!(res.results.iter().all(|r| r.trashed.len() == 1));
    // A page-only sender is not marked as unsubscribed, so it can be tried again.
    let page = e
        .ops
        .newsletter_page(USER, &list_req(None, mael_proto::NewsletterSort::Volume))
        .await
        .unwrap();
    let marks: Vec<_> = page
        .senders
        .iter()
        .map(|s| (s.email.as_str(), s.unsubscribed_at.is_some()))
        .collect();
    assert!(marks.contains(&("daily@a.example", true)));
    assert!(marks.contains(&("p@page.example", false)));
}

#[tokio::test]
async fn cleanup_only_ever_targets_trash_and_rejects_empty_requests() {
    use mael_proto::CleanupRequest;
    let e = env().await;
    seed_newsletters(&e).await;
    // The request has no way to name another destination or ask for permanent deletion: its only
    // outputs are an unsubscribe and a move to Trash (checked on the provider in the test above).
    let none = CleanupRequest {
        senders: vec!["daily@a.example".into()],
        unsubscribe: false,
        trash: false,
        trash_future: false,
    };
    assert!(e.ops.cleanup_senders(USER, &none).await.is_err());
    let empty = CleanupRequest {
        senders: vec![],
        unsubscribe: true,
        trash: true,
        trash_future: false,
    };
    assert!(e.ops.cleanup_senders(USER, &empty).await.is_err());
    let too_many = CleanupRequest {
        senders: (0..101).map(|i| format!("s{i}@x.example")).collect(),
        unsubscribe: false,
        trash: true,
        trash_future: false,
    };
    assert!(e.ops.cleanup_senders(USER, &too_many).await.is_err());
    // Nothing was touched.
    assert_eq!(inbox_view(&e).await.len(), 9);
    // A rule that trashes is accepted as one move, like Done or Move.
    let r = mael_proto::Rule {
        id: "r".into(),
        name: "x".into(),
        enabled: true,
        match_any: false,
        conditions: vec![mael_proto::Condition::From { value: "x".into() }],
        actions: vec![mael_proto::Action::Trash, mael_proto::Action::Done],
        position: 0,
        origin: None,
    };
    assert!(mael_sync::rules::validate(&r).is_err());
}

#[tokio::test]
async fn the_conversation_count_covers_all_the_sender_mail_not_only_the_window() {
    use mael_proto::NewsletterSort::Volume;
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &dated_mail("Mixed <mixed@d.example>", "new", RECENT),
        false,
    );
    for i in 1..=2 {
        e.server.add_message(
            "INBOX",
            &dated_mail("Mixed <mixed@d.example>", &format!("old {i}"), OLD),
            false,
        );
    }
    e.sync().await;
    let page = e
        .ops
        .newsletter_page(USER, &list_req(Some(90), Volume))
        .await
        .unwrap();
    let mixed = &page.senders[0];
    // One message in the window, but moving the sender to Trash touches all three conversations,
    // and the confirmation shows that number.
    assert_eq!((mixed.received, mixed.conversations), (1, 3));
}
