//! Client operations against a real IMAP server (GreenMail): Done moves to Archive, pins and
//! flags survive resyncs, replayed ids do nothing.
#![cfg(feature = "imap-it")]

mod support;

use std::sync::Arc;

use mael_core::crypto::MasterKey;
use mael_core::secrets::put_secret;
use mael_imap::{ImapAdapter, ImapConfig, ImapFactory};
use mael_proto::{
    AccountId, AccountStatus, ConnectionSecurity, Identity, IdentityId, Op, OpEnvelope, OpId,
    OpOutcome, Provider, ThreadId,
};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::Store;
use mael_sync::adapter::{ProviderAdapter, SyncPolicy};
use mael_sync::conformance::sample_message;
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::ops::OpsEngine;
use support::{TestServer, TestUser};

struct Env {
    _dir: tempfile::TempDir,
    store: Store,
    blobs: BlobStore,
    ops: OpsEngine,
    account: AccountRecord,
    user: TestUser,
}

async fn env(user: TestUser) -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    let blobs = BlobStore::open(dir.path()).await.unwrap();
    let key = MasterKey::from_bytes([9; 32]);
    let account = AccountRecord {
        id: "a1".into(),
        user_id: "u1".into(),
        name: "T".into(),
        email: user.email.clone(),
        provider: Provider::Imap,
        color: 1,
        config: serde_json::json!({
            "imap_host": user.server.host, "imap_port": user.server.imap_port, "imap_security": "plain",
            "smtp_host": user.server.host, "smtp_port": user.server.smtp_port, "smtp_security": "plain",
            "username": user.login,
        }),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut conn = store.pool().acquire().await.unwrap();
    upsert_account(&mut conn, &account).await.unwrap();
    put_secret(
        &mut conn,
        &key,
        "u1",
        "a1",
        "password",
        user.password.as_bytes(),
    )
    .await
    .unwrap();
    upsert_identity(
        &mut conn,
        "u1",
        &Identity {
            id: IdentityId::new("i1"),
            account_id: AccountId::new("a1"),
            name: "Me".into(),
            email: user.email.clone(),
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
    let ops = OpsEngine::new(store.clone(), blobs.clone(), key, Arc::new(ImapFactory));
    Env {
        _dir: dir,
        store,
        blobs,
        ops,
        account,
        user,
    }
}

impl Env {
    async fn sync(&self) {
        let mut a = ImapAdapter::new(ImapConfig {
            host: self.user.server.host.clone(),
            port: self.user.server.imap_port,
            security: ConnectionSecurity::Plain,
            smtp_host: self.user.server.host.clone(),
            smtp_port: self.user.server.smtp_port,
            smtp_security: ConnectionSecurity::Plain,
            username: self.user.login.clone(),
            password: self.user.password.clone(),
        });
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

    async fn run(&self, id: &str, op: Op) -> OpOutcome {
        self.ops
            .execute(
                "u1",
                vec![OpEnvelope {
                    id: OpId::new(id),
                    op,
                }],
            )
            .await
            .remove(0)
            .outcome
    }

    async fn count(&self, folder: &str) -> u32 {
        let mut c = self.user.imap().await;
        let n = c.select(folder).await;
        c.logout().await;
        n
    }

    async fn threads_in(&self, mailbox: &str) -> Vec<String> {
        mael_store::sqlx::query_scalar(
            "SELECT DISTINCT m.thread_id FROM message m JOIN message_mailbox mm ON mm.message_id = m.id
             JOIN mailbox b ON b.id = mm.mailbox_id WHERE b.name = ?1 AND m.deleted = 0",
        )
        .bind(mailbox)
        .fetch_all(self.store.pool())
        .await
        .unwrap()
    }
}

#[tokio::test]
async fn done_moves_to_archive_on_the_server_and_leaves_the_inbox_view() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed(
        "INBOX",
        &[
            (&sample_message(1, "one"), false),
            (&sample_message(2, "two"), false),
        ],
    )
    .await;
    user.seed("Archive", &[]).await;
    let e = env(user).await;
    e.sync().await;
    let inbox = e.threads_in("INBOX").await;
    assert_eq!(inbox.len(), 2);

    let t = ThreadId::new(inbox[0].clone());
    let out = e
        .run(
            "done-1",
            Op::Archive {
                thread_ids: vec![t.clone()],
            },
        )
        .await;
    assert_eq!(out, OpOutcome::Applied);
    assert_eq!(
        e.threads_in("INBOX").await.len(),
        1,
        "thread left the inbox view"
    );
    assert_eq!(e.threads_in("Archive").await, vec![t.as_str().to_owned()]);
    assert_eq!(e.count("INBOX").await, 1, "moved on the server");
    assert_eq!(e.count("Archive").await, 1);

    // Replaying the id does nothing.
    assert_eq!(
        e.run(
            "done-1",
            Op::Archive {
                thread_ids: vec![t.clone()]
            }
        )
        .await,
        OpOutcome::Applied
    );
    assert_eq!(e.count("Archive").await, 1);

    // Resync: no duplicates, still archived, and pinning it sticks across the resync.
    assert_eq!(
        e.run(
            "pin-1",
            Op::Pin {
                thread_ids: vec![t.clone()],
                pinned: true
            }
        )
        .await,
        OpOutcome::Applied
    );
    e.sync().await;
    e.sync().await;
    let live: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM message WHERE deleted = 0")
            .fetch_one(e.store.pool())
            .await
            .unwrap();
    assert_eq!(live, 2);
    assert_eq!(e.threads_in("Archive").await, vec![t.as_str().to_owned()]);
    let pinned: bool = mael_store::sqlx::query_scalar("SELECT pinned FROM thread WHERE id = ?1")
        .bind(t.as_str())
        .fetch_one(e.store.pool())
        .await
        .unwrap();
    assert!(pinned, "pin survives the provider resync");

    // Undone brings it back (the moved message now has its Archive uid, found by the sync).
    assert_eq!(
        e.run(
            "undone-1",
            Op::Undone {
                thread_ids: vec![t.clone()]
            }
        )
        .await,
        OpOutcome::Applied
    );
    assert_eq!(e.count("INBOX").await, 2);
    assert_eq!(e.count("Archive").await, 0);
}

#[tokio::test]
async fn read_flag_and_trash_reach_the_imap_server() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.seed("INBOX", &[(&sample_message(1, "one"), false)])
        .await;
    user.seed("Trash", &[]).await;
    let e = env(user).await;
    e.sync().await;
    let t = ThreadId::new(e.threads_in("INBOX").await.remove(0));

    assert_eq!(
        e.run(
            "r",
            Op::MarkRead {
                thread_ids: vec![t.clone()],
                read: true
            }
        )
        .await,
        OpOutcome::Applied
    );
    let mut c = e.user.imap().await;
    c.select("INBOX").await;
    let flags = c.ok("FETCH 1 FLAGS").await.join(" ");
    c.logout().await;
    assert!(flags.contains("\\Seen"), "{flags}");

    assert_eq!(
        e.run(
            "t",
            Op::Trash {
                thread_ids: vec![t.clone()]
            }
        )
        .await,
        OpOutcome::Applied
    );
    assert_eq!(e.count("INBOX").await, 0);
    assert_eq!(e.count("Trash").await, 1);
}
