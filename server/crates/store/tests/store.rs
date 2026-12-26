use std::time::Instant;

use mael_proto::{
    AccountStatus, Address, Category, MailboxRole, MessageFlags, MessageHeaders, Provider,
    Timestamp,
};
use mael_store::accounts::*;
use mael_store::changes::{changes_since, prune_tombstones, Resync};
use mael_store::mailboxes::*;
use mael_store::messages::*;
use mael_store::threads::*;
use mael_store::{Store, Upsert};

const USER: &str = "u1";

async fn open() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("mael.db")).await.unwrap();
    (dir, store)
}

fn account(id: &str) -> AccountRecord {
    AccountRecord {
        id: id.into(),
        user_id: USER.into(),
        name: "Work".into(),
        email: "me@example.com".into(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({"host": "imap.example.com"}),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    }
}

fn mailbox(id: &str, account: &str) -> MailboxRecord {
    MailboxRecord {
        id: id.into(),
        user_id: USER.into(),
        account_id: account.into(),
        name: "INBOX".into(),
        role: MailboxRole::Inbox,
        parent_id: None,
        remote_id: format!("remote-{id}"),
        cursor: None,
        unread_count: 0,
        total_count: 0,
    }
}

fn thread(id: &str, account: &str, last_date: i64) -> ThreadRecord {
    ThreadRecord {
        id: id.into(),
        user_id: USER.into(),
        account_id: account.into(),
        subject: "Hello".into(),
        participants: vec![Address {
            name: None,
            email: "a@example.com".into(),
        }],
        snippet: "hi".into(),
        last_date,
        unread: true,
        pinned: false,
        category: Category::People,
        labels: vec![],
        has_attachments: false,
        message_count: 1,
        bumped_at: 0,
        wake_reason: None,
        snoozed_until: None,
        reminder_at: None,
        screened: false,
        muted: false,
        code: None,
        note: None,
        bundle: None,
    }
}

fn message(id: &str, thread: &str, mailbox: &str, uid: i64) -> MessageRecord {
    MessageRecord {
        id: id.into(),
        user_id: USER.into(),
        account_id: "a1".into(),
        thread_id: thread.into(),
        headers: MessageHeaders {
            message_id: Some(format!("<{id}@example.com>")),
            subject: "Hello".into(),
            from: vec![Address {
                name: None,
                email: "a@example.com".into(),
            }],
            to: vec![],
            cc: vec![],
            bcc: vec![],
            reply_to: vec![],
            date: Timestamp(1000),
            in_reply_to: None,
            references: vec![],
        },
        flags: MessageFlags::default(),
        snippet: "hi".into(),
        has_attachments: false,
        size: 10,
        placements: vec![Placement {
            mailbox_id: mailbox.into(),
            remote_id: Some(uid.to_string()),
        }],
        subject_norm: "hello".into(),
        reply_like: false,
        trackers: None,
        warnings: None,
        code: None,
    }
}

#[tokio::test]
async fn fresh_database_migrates_quickly() {
    let dir = tempfile::tempdir().unwrap();
    let start = Instant::now();
    let store = Store::open(&dir.path().join("mael.db")).await.unwrap();
    assert!(
        start.elapsed().as_millis() < 500,
        "migration took {:?}",
        start.elapsed()
    );
    assert_eq!(store.current_modseq().await.unwrap(), 0);
    // Reopening is idempotent.
    drop(store);
    let again = Store::open(&dir.path().join("mael.db")).await.unwrap();
    assert_eq!(again.current_modseq().await.unwrap(), 0);
}

#[tokio::test]
async fn migrations_apply_by_name_to_a_database_that_is_already_ahead() {
    // Main was deployed with later migrations before 0021 and 0022 landed: they must still apply.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("mael.db");
    let store = Store::open(&path).await.unwrap();
    for sql in [
        "DROP TABLE recipient_identity",
        "DROP TABLE trusted_recipient",
        "DROP TABLE shared_file",
        "DELETE FROM schema_migration WHERE name IN ('0021_compose_check', '0022_shared_file')",
    ] {
        sqlx::query(sql).execute(store.pool()).await.unwrap();
    }
    drop(store);
    let again = Store::open(&path).await.unwrap();
    for table in ["recipient_identity", "trusted_recipient", "shared_file"] {
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM sqlite_master WHERE name = ?1")
            .bind(table)
            .fetch_one(again.pool())
            .await
            .unwrap();
        assert_eq!(n, 1, "{table} should exist");
    }
}

#[tokio::test]
async fn unchanged_upsert_does_not_bump_modseq() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();

    assert_eq!(
        upsert_account(&mut conn, &account("a1")).await.unwrap(),
        Upsert::Inserted
    );
    let after_insert = store.current_modseq().await.unwrap();
    assert_eq!(after_insert, 1);
    assert_eq!(
        upsert_account(&mut conn, &account("a1")).await.unwrap(),
        Upsert::Unchanged
    );
    assert_eq!(store.current_modseq().await.unwrap(), after_insert);

    let mut changed = account("a1");
    changed.name = "Renamed".into();
    assert_eq!(
        upsert_account(&mut conn, &changed).await.unwrap(),
        Upsert::Updated
    );
    assert_eq!(store.current_modseq().await.unwrap(), after_insert + 1);

    // Same for the other entities.
    upsert_mailbox(&mut conn, &mailbox("m1", "a1"))
        .await
        .unwrap();
    let t = store.current_modseq().await.unwrap();
    assert!(!upsert_mailbox(&mut conn, &mailbox("m1", "a1"))
        .await
        .unwrap()
        .changed());
    upsert_thread(&mut conn, &thread("t1", "a1", 5))
        .await
        .unwrap();
    upsert_message(&mut conn, &message("x1", "t1", "m1", 1))
        .await
        .unwrap();
    let t2 = store.current_modseq().await.unwrap();
    assert_eq!(t2, t + 2);
    assert!(!upsert_thread(&mut conn, &thread("t1", "a1", 5))
        .await
        .unwrap()
        .changed());
    assert!(!upsert_message(&mut conn, &message("x1", "t1", "m1", 1))
        .await
        .unwrap()
        .changed());
    assert_eq!(store.current_modseq().await.unwrap(), t2);
}

#[tokio::test]
async fn flag_change_and_move_are_changes() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_message(&mut conn, &message("x1", "t1", "m1", 1))
        .await
        .unwrap();
    let mut m = message("x1", "t1", "m1", 1);
    m.flags.seen = true;
    assert_eq!(
        upsert_message(&mut conn, &m).await.unwrap(),
        Upsert::Updated
    );
    m.placements = vec![Placement {
        mailbox_id: "m2".into(),
        remote_id: Some("9".into()),
    }];
    assert_eq!(
        upsert_message(&mut conn, &m).await.unwrap(),
        Upsert::Updated
    );
    let got = get_message(&mut conn, "x1").await.unwrap().unwrap();
    assert!(got.flags.seen);
    assert_eq!(got.placements[0].mailbox_id, "m2");
    assert_eq!(
        find_by_remote_id(&mut conn, "m2", "9")
            .await
            .unwrap()
            .as_deref(),
        Some("x1")
    );
    assert_eq!(find_by_remote_id(&mut conn, "m1", "1").await.unwrap(), None);
}

#[tokio::test]
async fn pin_survives_provider_upserts() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 5))
        .await
        .unwrap();
    assert!(set_pinned(&mut conn, USER, "t1", true, 10)
        .await
        .unwrap()
        .changed());
    assert!(!set_pinned(&mut conn, USER, "t1", true, 11)
        .await
        .unwrap()
        .changed());
    // A provider resync rewrites the thread with pinned = false and new content.
    let mut t = thread("t1", "a1", 99);
    t.snippet = "newer".into();
    upsert_thread(&mut conn, &t).await.unwrap();
    let got = get_thread(&mut conn, "t1").await.unwrap().unwrap();
    assert!(got.pinned);
    assert_eq!(got.last_date, 99);
    // Even a tombstone then re-creation keeps the pin.
    delete_thread(&mut conn, USER, "t1").await.unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 100))
        .await
        .unwrap();
    assert!(get_thread(&mut conn, "t1").await.unwrap().unwrap().pinned);
}

#[tokio::test]
async fn changes_since_reports_upserts_and_deletes() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account("a1")).await.unwrap();
    upsert_mailbox(&mut conn, &mailbox("m1", "a1"))
        .await
        .unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 5))
        .await
        .unwrap();
    upsert_message(&mut conn, &message("x1", "t1", "m1", 1))
        .await
        .unwrap();

    let r = changes_since(&mut conn, USER, 0, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(!r.has_more);
    assert_eq!(r.state.0, 4);
    assert_eq!(r.upserts.accounts.len(), 1);
    assert_eq!(r.upserts.mailboxes.len(), 1);
    assert_eq!(r.upserts.threads.len(), 1);
    assert_eq!(r.upserts.messages.len(), 1);

    delete_message(&mut conn, USER, "x1").await.unwrap();
    let r2 = changes_since(&mut conn, USER, r.state.0, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r2.deletes.messages.len(), 1);
    assert!(r2.upserts.messages.is_empty());
    assert_eq!(r2.state.0, 5);

    // Nothing new: state stays put.
    let r3 = changes_since(&mut conn, USER, 5, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r3.state.0, 5);
    assert!(!r3.has_more);

    // Other users see nothing.
    let other = changes_since(&mut conn, "u2", 0, 100)
        .await
        .unwrap()
        .unwrap();
    assert!(other.upserts.accounts.is_empty());
}

#[tokio::test]
async fn paging_returns_every_change_exactly_once_over_10k_rows() {
    let (_d, store) = open().await;
    let mut tx = store.begin().await.unwrap();
    for i in 0..10_000 {
        upsert_thread(&mut tx, &thread(&format!("t{i:05}"), "a1", i))
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();

    let mut conn = store.pool().acquire().await.unwrap();
    let mut since = 0;
    let mut seen = std::collections::HashSet::new();
    let mut pages = 0;
    loop {
        let r = changes_since(&mut conn, USER, since, 500)
            .await
            .unwrap()
            .unwrap();
        pages += 1;
        for t in &r.upserts.threads {
            assert!(
                seen.insert(t.id.as_str().to_owned()),
                "duplicate {}",
                t.id.as_str()
            );
        }
        since = r.state.0;
        if !r.has_more {
            break;
        }
    }
    assert_eq!(seen.len(), 10_000);
    assert_eq!(pages, 20);
    assert_eq!(since, 10_000);
}

#[tokio::test]
async fn rewriting_an_entity_moves_it_to_the_head_once() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 1))
        .await
        .unwrap();
    upsert_thread(&mut conn, &thread("t2", "a1", 2))
        .await
        .unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 3))
        .await
        .unwrap();
    let r = changes_since(&mut conn, USER, 0, 100)
        .await
        .unwrap()
        .unwrap();
    let ids: Vec<_> = r.upserts.threads.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["t2", "t1"]);
}

#[tokio::test]
async fn account_delete_removes_local_data_and_old_tombstones_force_resync() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account("a1")).await.unwrap();
    upsert_mailbox(&mut conn, &mailbox("m1", "a1"))
        .await
        .unwrap();
    upsert_thread(&mut conn, &thread("t1", "a1", 5))
        .await
        .unwrap();
    upsert_message(&mut conn, &message("x1", "t1", "m1", 1))
        .await
        .unwrap();
    assert!(delete_account(&mut conn, USER, "a1").await.unwrap());
    assert!(get_thread(&mut conn, "t1").await.unwrap().is_none());
    assert!(get_message(&mut conn, "x1").await.unwrap().is_none());
    let r = changes_since(&mut conn, USER, 0, 100)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(r.deletes.accounts.len(), 1);
    assert!(r.upserts.threads.is_empty() && r.deletes.threads.is_empty());

    let cur = store.current_modseq().await.unwrap();
    prune_tombstones(&mut conn, cur).await.unwrap();
    assert_eq!(
        changes_since(&mut conn, USER, 0, 100)
            .await
            .unwrap()
            .unwrap_err(),
        Resync::TooOld
    );
    assert!(changes_since(&mut conn, USER, cur, 100)
        .await
        .unwrap()
        .is_ok());
}

#[tokio::test]
async fn status_change_is_a_change_but_repeat_is_not() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account("a1")).await.unwrap();
    assert!(
        set_account_status(&mut conn, "a1", AccountStatus::Offline, Some("timeout"))
            .await
            .unwrap()
            .changed()
    );
    assert!(
        !set_account_status(&mut conn, "a1", AccountStatus::Offline, Some("timeout"))
            .await
            .unwrap()
            .changed()
    );
    assert_eq!(
        get_account(&mut conn, "a1").await.unwrap().unwrap().status,
        AccountStatus::Offline
    );
}

#[tokio::test]
async fn backup_produces_a_readable_copy() {
    let (dir, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account("a1")).await.unwrap();
    drop(conn);
    let dest = dir.path().join("copy.db");
    store.backup_to(&dest).await.unwrap();
    let copy = Store::open(&dest).await.unwrap();
    let mut c = copy.pool().acquire().await.unwrap();
    assert!(get_account(&mut c, "a1").await.unwrap().is_some());
}

mod props {
    use super::*;
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    enum Step {
        Thread(u8, i64),
        Delete(u8),
        Pin(u8, bool),
    }

    fn step() -> impl Strategy<Value = Step> {
        prop_oneof![
            (0u8..6, 0i64..4).prop_map(|(i, d)| Step::Thread(i, d)),
            (0u8..6).prop_map(Step::Delete),
            (0u8..6, any::<bool>()).prop_map(|(i, p)| Step::Pin(i, p)),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]

        /// Modseq never decreases, grows by exactly one per real change, and never on a no-op.
        #[test]
        fn modseq_is_monotonic(steps in proptest::collection::vec(step(), 1..40)) {
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            rt.block_on(async {
                let (_d, store) = open().await;
                let mut conn = store.pool().acquire().await.unwrap();
                let mut last = 0;
                for s in steps {
                    let (changed, id) = match s {
                        Step::Thread(i, d) => {
                            let id = format!("t{i}");
                            (upsert_thread(&mut conn, &thread(&id, "a1", d)).await.unwrap().changed(), id)
                        }
                        Step::Delete(i) => {
                            let id = format!("t{i}");
                            (delete_thread(&mut conn, USER, &id).await.unwrap(), id)
                        }
                        Step::Pin(i, p) => {
                            let id = format!("t{i}");
                            (set_pinned(&mut conn, USER, &id, p, 1).await.unwrap().changed(), id)
                        }
                    };
                    let now = store.current_modseq().await.unwrap();
                    prop_assert!(now >= last);
                    prop_assert_eq!(now, last + u64::from(changed), "step on {}", id);
                    last = now;
                }
                Ok(())
            })?;
        }
    }
}
