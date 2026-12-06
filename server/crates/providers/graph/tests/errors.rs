//! Throttling, expired tokens, bad cursors and id handling.

mod support;

use mael_sync::adapter::{
    DeltaSink, MailboxDelta, ProviderAdapter, ProviderError, ProviderOp, ProviderResult,
    RemoteMailbox, SyncPolicy,
};
use support::{adapter_for, fast, Fake};

#[derive(Default)]
struct Collect(Vec<MailboxDelta>);

#[async_trait::async_trait]
impl DeltaSink for Collect {
    async fn deliver(&mut self, d: MailboxDelta) -> ProviderResult<()> {
        self.0.push(d);
        Ok(())
    }
}

struct Nothing;
#[async_trait::async_trait]
impl mael_sync::adapter::KnownState for Nothing {
    async fn messages(&self) -> ProviderResult<Vec<(String, mael_proto::MessageFlags)>> {
        Ok(vec![])
    }
}

#[tokio::test]
async fn throttled_requests_are_retried_then_become_transient() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    fake.throttle_next(2);
    a.connect().await.expect("two 429s are survivable");
    fake.throttle_next(100);
    let err = a.connect().await.unwrap_err();
    assert!(matches!(err, ProviderError::Offline(_)), "{err:?}");
}

#[tokio::test]
async fn an_expired_access_token_is_replaced_once() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    a.connect().await.unwrap();
    fake.unauthorized_once();
    let boxes = a.list_mailboxes().await.expect("retried with a new token");
    assert!(!boxes.is_empty());
}

#[tokio::test]
async fn folders_are_listed_with_roles_nesting_and_without_outlook_internals() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    let boxes = a.list_mailboxes().await.unwrap();
    let by = |n: &str| {
        boxes
            .iter()
            .find(|m| m.name == n)
            .unwrap_or_else(|| panic!("{n}"))
    };
    use mael_proto::MailboxRole::*;
    assert_eq!(by("Inbox").role_hint, Some(Inbox));
    assert_eq!(by("Sent Items").role_hint, Some(Sent));
    assert_eq!(by("Deleted Items").role_hint, Some(Trash));
    assert_eq!(by("Junk Email").role_hint, Some(Spam));
    assert_eq!(by("Archive").role_hint, Some(Archive));
    assert_eq!(by("Clients").role_hint, Some(Custom));
    assert_eq!(by("Acme").parent.as_deref(), Some("AAF-clients="));
    assert!(boxes.iter().all(|m| m.name != "Outbox"));
}

#[tokio::test]
async fn a_cursor_pointing_elsewhere_is_never_followed() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    let mb: RemoteMailbox = a
        .list_mailboxes()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.name == "Inbox")
        .unwrap();
    let err = a
        .incremental_sync(
            &mb,
            "https://evil.example/v1.0/me/delta?x=1",
            &Nothing,
            &mut Collect::default(),
        )
        .await
        .unwrap_err();
    assert_eq!(err, ProviderError::CursorInvalid);
    assert!(
        fake.requests().iter().all(|r| !r.contains("evil")),
        "no request was made"
    );
}

#[tokio::test]
async fn initial_sync_pages_and_ids_with_special_characters_work() {
    let fake = Fake::default();
    for i in 0..7 {
        fake.add("inbox", format!("Subject: n{i}\r\n\r\nx").as_bytes(), true);
    }
    let mut a = adapter_for(&fake, fast()).await;
    let mb = a
        .list_mailboxes()
        .await
        .unwrap()
        .into_iter()
        .find(|m| m.name == "Inbox")
        .unwrap();
    let mut sink = Collect::default();
    a.initial_sync(&mb, &SyncPolicy { batch_size: 3 }, &mut sink)
        .await
        .unwrap();
    assert_eq!(sink.0.len(), 3, "7 messages in pages of 3");
    let first = sink.0[0].upserts[0].remote_id.clone();
    assert!(first.ends_with('='), "{first}");
    a.apply(&ProviderOp::SetFlags {
        mailbox: mb.remote_id.clone(),
        remote_id: first.clone(),
        seen: Some(false),
        flagged: Some(true),
        answered: None,
    })
    .await
    .unwrap();
    assert!(!fake.is_read(&first) && fake.is_flagged(&first));
}

#[tokio::test]
async fn move_reports_the_new_id_and_delete_goes_through_deleted_items() {
    let fake = Fake::default();
    let id = fake.add("inbox", b"Subject: a\r\n\r\nx", true);
    let mut a = adapter_for(&fake, fast()).await;
    let out = a
        .apply(&ProviderOp::Move {
            from: fake.folder_id("inbox"),
            to: fake.folder_id("archive"),
            remote_id: id.clone(),
        })
        .await
        .unwrap();
    let new = out.new_remote_id.expect("graph ids change on move");
    assert_ne!(new, id);
    assert!(!fake.exists(&id) && fake.exists(&new));
    a.apply(&ProviderOp::Delete {
        mailbox: fake.folder_id("archive"),
        remote_id: new.clone(),
    })
    .await
    .unwrap();
    assert_eq!(fake.find("deleteditems").len(), 1);
    let gone = a
        .apply(&ProviderOp::Delete {
            mailbox: fake.folder_id("archive"),
            remote_id: new,
        })
        .await
        .unwrap_err();
    assert!(matches!(gone, ProviderError::NotFound(_)));
}

#[tokio::test]
async fn sending_posts_mime_as_base64_text() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    let out = a
        .send(
            b"Subject: hi\r\n\r\nbody",
            &mael_sync::adapter::IdentityInfo {
                email: "me@example.com".into(),
                name: "Me".into(),
            },
        )
        .await
        .unwrap();
    assert!(out.saved_to_sent);
    assert_eq!(fake.sent(), vec![b"Subject: hi\r\n\r\nbody".to_vec()]);
}
