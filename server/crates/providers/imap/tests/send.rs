//! Sending through SMTP against GreenMail: replies thread, Bcc stays hidden, errors are typed.
#![cfg(feature = "imap-it")]

mod support;

use mael_imap::{ImapAdapter, ImapConfig};
use mael_mime::{build, OutgoingMessage};
use mael_proto::{AccountStatus, Address, ConnectionSecurity, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::adapter::{IdentityInfo, ProviderAdapter, ProviderError, SyncPolicy};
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

fn identity(u: &TestUser) -> IdentityInfo {
    IdentityInfo {
        email: u.email.clone(),
        name: "Sender".into(),
    }
}

fn addr(email: &str) -> Address {
    Address {
        name: None,
        email: email.to_owned(),
    }
}

#[tokio::test]
async fn a_reply_threads_in_the_recipients_mailbox() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let alice = server.new_user();
    let bob = server.new_user();
    // Bob already holds the message Alice replies to.
    let original = format!(
        "From: {b} <{b}>\r\nTo: {a}\r\nSubject: Plan\r\nMessage-ID: <orig-1@example.org>\r\n\
         Date: Mon, 02 Jan 2023 10:00:00 +0000\r\nContent-Type: text/plain\r\n\r\nShall we?\r\n",
        a = alice.email,
        b = bob.email
    );
    bob.seed("INBOX", &[(original.as_bytes(), true)]).await;

    let from = addr(&alice.email);
    let to = [addr(&bob.email)];
    let bcc = [addr(&server.new_user().email)];
    let refs = vec!["orig-1@example.org".to_owned()];
    let raw = build(&OutgoingMessage {
        message_id: "reply-1@example.org",
        date: 1_700_000_000,
        from: &from,
        to: &to,
        cc: &[],
        bcc: &bcc,
        subject: "Re: Plan",
        body_html: "<p>Yes, <a href=\"https://example.com\">let's</a>.</p>",
        body_text: "",
        in_reply_to: Some("orig-1@example.org"),
        references: &refs,
        attachments: &[],
    })
    .unwrap();

    let mut a = adapter_for(&alice);
    a.connect().await.unwrap();
    let out = a.send(&raw, &identity(&alice)).await.expect("send");
    assert!(!out.saved_to_sent);

    // Bob's mailbox: both messages, one thread, and the Bcc recipient is not revealed.
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let account = AccountRecord {
        id: "b1".into(),
        user_id: "u1".into(),
        name: "Bob".into(),
        email: bob.email.clone(),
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
    let mut b = adapter_for(&bob);
    b.connect().await.unwrap();
    sync_account(
        &mut b,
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
    let msgs: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
            .fetch_one(store.pool())
            .await
            .unwrap();
    let threads: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(DISTINCT thread_id) FROM message WHERE deleted = 0",
    )
    .fetch_one(store.pool())
    .await
    .unwrap();
    assert_eq!(
        (msgs, threads),
        (2, 1),
        "reply must join the original's thread"
    );

    let mut c = bob.imap().await;
    c.select("INBOX").await;
    let raw_in = String::from_utf8_lossy(&c.fetch_raw(2).await).to_lowercase();
    c.logout().await;
    assert!(!raw_in.contains("bcc:"), "{raw_in}");
    assert!(
        raw_in.contains("in-reply-to: <orig-1@example.org>"),
        "{raw_in}"
    );
    assert!(
        raw_in.contains("text/plain") && raw_in.contains("text/html"),
        "{raw_in}"
    );
    assert!(
        raw_in.contains("(https://example.com)"),
        "plain part has the link: {raw_in}"
    );
}

#[tokio::test]
async fn send_errors_are_typed() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let alice = server.new_user();
    let mut a = adapter_for(&alice);
    a.connect().await.unwrap();

    // From does not match the chosen identity.
    let from = addr("someone-else@example.com");
    let to = [addr("bob@example.org")];
    let raw = build(&OutgoingMessage {
        message_id: "x@example.org",
        date: 1,
        from: &from,
        to: &to,
        cc: &[],
        bcc: &[],
        subject: "s",
        body_html: "<p>x</p>",
        body_text: "x",
        in_reply_to: None,
        references: &[],
        attachments: &[],
    })
    .unwrap();
    let err = a.send(&raw, &identity(&alice)).await.expect_err("mismatch");
    assert!(matches!(err, ProviderError::Rejected(_)), "{err:?}");

    // Nothing listens on the SMTP port.
    let mut cfg = ImapConfig {
        host: alice.server.host.clone(),
        port: alice.server.imap_port,
        security: ConnectionSecurity::Plain,
        smtp_host: "127.0.0.1".into(),
        smtp_port: 1,
        smtp_security: ConnectionSecurity::Plain,
        username: alice.login.clone(),
        password: alice.password.clone(),
    };
    cfg.smtp_port = 1;
    let mut dead = ImapAdapter::new(cfg);
    let from = addr(&alice.email);
    let raw = build(&OutgoingMessage {
        message_id: "y@example.org",
        date: 1,
        from: &from,
        to: &to,
        cc: &[],
        bcc: &[],
        subject: "s",
        body_html: "<p>x</p>",
        body_text: "x",
        in_reply_to: None,
        references: &[],
        attachments: &[],
    })
    .unwrap();
    let err = dead.send(&raw, &identity(&alice)).await.expect_err("down");
    assert!(matches!(err, ProviderError::Offline(_)), "{err:?}");
}
