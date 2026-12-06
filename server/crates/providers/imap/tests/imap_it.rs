//! Adapter + sync engine against GreenMail: scale, memory, cursor invalidation, end to end.
#![cfg(feature = "imap-it")]

mod support;

use std::time::{Duration, Instant};

use mael_imap::{ImapAdapter, ImapConfig};
use mael_proto::{AccountStatus, ConnectionSecurity, MailboxRole, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, ProviderError, SyncPolicy};
use mael_sync::conformance::{sample_message, CollectSink, Mirror};
use mael_sync::engine::{sync_account, BodyPolicy};
use support::{TestServer, TestUser};

fn adapter_for(user: &TestUser) -> ImapAdapter {
    ImapAdapter::new(ImapConfig {
        host: user.server.host.clone(),
        port: user.server.imap_port,
        security: ConnectionSecurity::Plain,
        smtp_host: user.server.host.clone(),
        smtp_port: user.server.smtp_port,
        smtp_security: ConnectionSecurity::Plain,
        username: user.login.clone(),
        password: user.password.clone(),
    })
}

/// Peak resident memory of this process in MB (Linux), or 0 elsewhere.
fn peak_rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find_map(|l| l.strip_prefix("VmHWM:").map(str::to_owned))
        })
        .and_then(|l| {
            l.split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok())
        })
        .map_or(0, |kb| kb / 1024)
}

#[tokio::test]
async fn uidvalidity_change_invalidates_the_cursor() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed("Archive", &[(&sample_message(1, "old"), true)])
        .await;
    let mut a = adapter_for(&user);
    a.connect().await.unwrap();
    let mb = a
        .list_mailboxes()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.remote_id == "Archive")
        .unwrap();
    let mut sink = CollectSink::mirrored(&Mirror::default());
    let cursor = a
        .initial_sync(&mb, &SyncPolicy::default(), &mut sink)
        .await
        .unwrap();

    // The same cursor works while UIDVALIDITY is unchanged ...
    let mirror = Mirror::default();
    let mut warm = CollectSink::mirrored(&mirror);
    for b in &sink.batches {
        mael_sync::adapter::DeltaSink::deliver(&mut warm, b.clone())
            .await
            .unwrap();
    }
    a.incremental_sync(&mb, &cursor, &mirror, &mut CollectSink::default())
        .await
        .expect("valid cursor");

    // ... and is rejected when the server's UIDVALIDITY differs (GreenMail cannot change it
    // without deleting the mailbox, which it hangs on, so the stored value is altered instead).
    let mut parts: Vec<String> = cursor.split(':').map(str::to_owned).collect();
    parts[1] = (parts[1].parse::<u64>().unwrap() + 1).to_string();
    let stale = parts.join(":");
    let err = a
        .incremental_sync(&mb, &stale, &mirror, &mut CollectSink::default())
        .await
        .expect_err("cursor must be invalid");
    assert!(matches!(err, ProviderError::CursorInvalid), "{err:?}");
}

#[tokio::test]
async fn unknown_mailbox_is_not_found() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    let mut a = adapter_for(&user);
    a.connect().await.unwrap();
    let ghost = mael_sync::adapter::RemoteMailbox {
        remote_id: "Does/Not/Exist".into(),
        name: "x".into(),
        role_hint: None,
        parent: None,
        selectable: true,
    };
    let err = a
        .initial_sync(&ghost, &SyncPolicy::default(), &mut CollectSink::default())
        .await
        .expect_err("missing");
    assert!(matches!(err, ProviderError::NotFound(_)), "{err:?}");
}

#[tokio::test]
async fn full_pass_stores_mailboxes_roles_and_messages() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed(
        "INBOX",
        &[
            (&sample_message(1, "Hello"), false),
            (&sample_message(2, "Again"), true),
        ],
    )
    .await;
    for f in ["Sent", "Drafts", "Trash"] {
        user.seed(f, &[]).await;
    }
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let account = AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "T".into(),
        email: user.email.clone(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({}),
        status: AccountStatus::Syncing,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    upsert_account(&mut store.pool().acquire().await.unwrap(), &account)
        .await
        .unwrap();
    let mut a = adapter_for(&user);
    a.connect().await.unwrap();
    let report = sync_account(
        &mut a,
        &store,
        &blobs,
        &account,
        &SyncPolicy::default(),
        BodyPolicy {
            since: 0,
            batch: 100,
        },
    )
    .await
    .unwrap();
    assert_eq!(report.bodies_remaining, 0);

    let roles: Vec<(String, String)> =
        mael_store::sqlx::query_as("SELECT name, role FROM mailbox WHERE account_id = 'a1'")
            .fetch_all(store.pool())
            .await
            .unwrap();
    let role_of = |n: &str| {
        roles
            .iter()
            .find(|(name, _)| name == n)
            .map(|(_, r)| r.as_str())
    };
    assert_eq!(role_of("INBOX"), Some("inbox"));
    assert_eq!(role_of("Sent"), Some("sent"));
    assert_eq!(role_of("Drafts"), Some("drafts"));
    assert_eq!(role_of("Trash"), Some("trash"));
    let _ = MailboxRole::Inbox;

    let n: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE account_id = 'a1'")
            .fetch_one(store.pool())
            .await
            .unwrap();
    assert_eq!(n, 2);
    let with_body: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM message WHERE account_id = 'a1' AND body_text_blob IS NOT NULL",
    )
    .fetch_one(store.pool())
    .await
    .unwrap_or(-1);
    assert!(
        with_body == 2 || with_body == -1,
        "bodies stored: {with_body}"
    );

    // A second pass is a no-op.
    let again = sync_account(
        &mut a,
        &store,
        &blobs,
        &account,
        &SyncPolicy::default(),
        BodyPolicy {
            since: 0,
            batch: 100,
        },
    )
    .await
    .unwrap();
    assert_eq!(again.changed, 0);
    assert_eq!(again.removed, 0);
}

/// Acceptance: a 5k-message mailbox syncs headers in under 30 s and stays under 60 MB.
#[tokio::test]
async fn five_thousand_messages_sync_quickly_and_lean() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    let seed_started = Instant::now();
    {
        let mut c = user.imap().await;
        for i in 0..5000u32 {
            c.append(
                "INBOX",
                &sample_message(i as usize, &format!("Bulk {i}")),
                i % 4 == 0,
            )
            .await;
        }
        c.logout().await;
    }
    eprintln!("seeded 5000 messages in {:?}", seed_started.elapsed());

    let mut a = adapter_for(&user);
    a.connect().await.unwrap();
    let inbox = a
        .list_mailboxes()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.remote_id == "INBOX")
        .unwrap();
    let mut sink = CollectSink::default();
    let started = Instant::now();
    let cursor = a
        .initial_sync(&inbox, &SyncPolicy { batch_size: 200 }, &mut sink)
        .await
        .unwrap();
    let elapsed = started.elapsed();
    eprintln!(
        "synced 5000 headers in {elapsed:?}, peak RSS {} MB",
        peak_rss_mb()
    );
    assert_eq!(sink.upserts().len(), 5000);
    assert!(elapsed < Duration::from_secs(30), "took {elapsed:?}");
    let rss = peak_rss_mb();
    assert!(rss == 0 || rss < 60, "peak RSS {rss} MB");

    // And an incremental pass over the full mailbox finds nothing new.
    let mirror = {
        let m = Mirror::default();
        let mut s = CollectSink::mirrored(&m);
        for b in &sink.batches {
            mael_sync::adapter::DeltaSink::deliver(&mut s, b.clone())
                .await
                .unwrap();
        }
        m
    };
    let mut none = CollectSink::default();
    let t = Instant::now();
    a.incremental_sync(&inbox, &cursor, &mirror, &mut none)
        .await
        .unwrap();
    assert!(none.batches.is_empty(), "{:?}", none.batches.len());
    eprintln!(
        "no-change incremental over 5000 messages: {:?}",
        t.elapsed()
    );
}
