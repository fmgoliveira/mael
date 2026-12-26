//! Wire-format tests: serde round trips for every `Op` variant and a snapshot of `ChangesResponse`.

use mael_proto::*;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::json;

fn round_trip<T: Serialize + DeserializeOwned + PartialEq + std::fmt::Debug>(value: &T) {
    let text = serde_json::to_string(value).unwrap();
    let back: T = serde_json::from_str(&text).unwrap();
    assert_eq!(&back, value, "round trip through {text}");
}

fn threads() -> Vec<ThreadId> {
    vec![ThreadId::new("t1"), ThreadId::new("t2")]
}

fn draft() -> Draft {
    Draft {
        id: DraftId::new("d1"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: Some(MessageId::new("m1")),
        to: vec![Address {
            name: Some("Ana".into()),
            email: "ana@example.com".into(),
        }],
        cc: vec![],
        bcc: vec![],
        subject: "Hello".into(),
        body_html: "<p>Hi</p>".into(),
        body_text: "Hi".into(),
        attachments: vec![DraftAttachment {
            id: "u1".into(),
            filename: "a.pdf".into(),
            mime: "application/pdf".into(),
            size: 12,
            content_id: None,
        }],
    }
}

/// One value of every `Op` variant. The match below fails to compile when a variant is added without a case here.
fn all_ops() -> Vec<Op> {
    let ops = vec![
        Op::Archive {
            thread_ids: threads(),
        },
        Op::Undone {
            thread_ids: threads(),
        },
        Op::Trash {
            thread_ids: threads(),
        },
        Op::Spam {
            thread_ids: threads(),
        },
        Op::Move {
            thread_ids: threads(),
            mailbox_id: MailboxId::new("mb1"),
        },
        Op::Label {
            thread_ids: threads(),
            add: vec![MailboxId::new("a")],
            remove: vec![MailboxId::new("b")],
        },
        Op::MarkRead {
            thread_ids: threads(),
            read: true,
        },
        Op::Star {
            thread_ids: threads(),
            starred: false,
        },
        Op::Pin {
            thread_ids: threads(),
            pinned: true,
        },
        Op::SetCategory {
            thread_ids: threads(),
            category: Category::Newsletters,
            apply_to_sender: true,
        },
        Op::Snooze {
            thread_ids: threads(),
            until: Timestamp(1_800_000_000_000),
        },
        Op::Unsnooze {
            thread_ids: threads(),
        },
        Op::SaveDraft { draft: draft() },
        Op::DeleteDraft {
            draft_id: DraftId::new("d1"),
        },
        Op::DiscardDraftMessage {
            thread_id: ThreadId::new("t1"),
            message_id: MessageId::new("m1"),
        },
        Op::Send {
            draft_id: DraftId::new("d1"),
            send_at: Some(Timestamp(1_800_000_000_000)),
            remind_after_days: Some(3),
        },
        Op::Remind {
            thread_ids: threads(),
            after_days: None,
        },
        Op::Send {
            draft_id: DraftId::new("d1"),
            send_at: None,
            remind_after_days: None,
        },
        Op::CancelSend {
            draft_id: DraftId::new("d1"),
        },
        Op::BlockSender {
            email: "spam@example.com".into(),
        },
        Op::AllowSender {
            email: "friend@example.com".into(),
        },
        Op::SetNote {
            thread_id: ThreadId::new("t1"),
            text: "call back on Monday".into(),
        },
        Op::SetBundle {
            email: "orders@example.com".into(),
            choice: BundleChoice::Receipts,
        },
        Op::TrustSender {
            email: "friend@example.com".into(),
        },
        Op::Unsubscribe {
            thread_id: ThreadId::new("t1"),
            mark_done: true,
        },
        Op::CreateLabel {
            mailbox_id: MailboxId::new("m9"),
            account_id: AccountId::new("a1"),
            name: "Receipts".into(),
        },
        Op::SetSetting {
            key: "density".into(),
            value: json!({"mode": "compact"}),
        },
    ];
    for op in &ops {
        match op {
            Op::Archive { .. }
            | Op::Undone { .. }
            | Op::Spam { .. }
            | Op::DeleteDraft { .. }
            | Op::DiscardDraftMessage { .. }
            | Op::Trash { .. }
            | Op::Move { .. }
            | Op::Label { .. }
            | Op::CreateLabel { .. }
            | Op::MarkRead { .. }
            | Op::Star { .. }
            | Op::Pin { .. }
            | Op::SetCategory { .. }
            | Op::Snooze { .. }
            | Op::Unsnooze { .. }
            | Op::SaveDraft { .. }
            | Op::Send { .. }
            | Op::Remind { .. }
            | Op::CancelSend { .. }
            | Op::BlockSender { .. }
            | Op::AllowSender { .. }
            | Op::TrustSender { .. }
            | Op::SetNote { .. }
            | Op::SetBundle { .. }
            | Op::Unsubscribe { .. }
            | Op::SetSetting { .. } => {}
        }
    }
    ops
}

#[test]
fn every_op_variant_round_trips_bare_and_in_an_envelope() {
    for (i, op) in all_ops().into_iter().enumerate() {
        round_trip(&op);
        round_trip(&OpEnvelope {
            id: OpId::new(format!("op{i}")),
            op,
        });
    }
}

#[test]
fn op_envelope_json_is_flat() {
    let env = OpEnvelope {
        id: OpId::new("o1"),
        op: Op::Archive {
            thread_ids: vec![ThreadId::new("t1")],
        },
    };
    assert_eq!(
        serde_json::to_value(&env).unwrap(),
        json!({"id": "o1", "op": "archive", "thread_ids": ["t1"]})
    );
}

#[test]
fn op_results_round_trip() {
    for outcome in [
        OpOutcome::Applied,
        OpOutcome::Pending,
        OpOutcome::Failed {
            reason: "provider rejected".into(),
        },
    ] {
        round_trip(&OpResult {
            id: OpId::new("o1"),
            outcome,
        });
    }
    let failed = OpResult {
        id: OpId::new("o1"),
        outcome: OpOutcome::Failed {
            reason: "nope".into(),
        },
    };
    assert_eq!(
        serde_json::to_value(&failed).unwrap(),
        json!({"id": "o1", "status": "failed", "reason": "nope"})
    );
}

#[test]
fn server_event_is_tagged() {
    let ev = ServerEvent::State { state: State(1234) };
    assert_eq!(
        serde_json::to_string(&ev).unwrap(),
        r#"{"t":"state","state":1234}"#
    );
    round_trip(&ev);
    let ev = ServerEvent::AccountStatus {
        account_id: AccountId::new("a1"),
        status: AccountStatus::Offline,
    };
    assert_eq!(
        serde_json::to_string(&ev).unwrap(),
        r#"{"t":"account_status","account_id":"a1","status":"offline"}"#
    );
    round_trip(&ev);
}

#[test]
fn changes_response_snapshot() {
    let response = ChangesResponse {
        state: State(42),
        has_more: false,
        upserts: Upserts {
            threads: vec![ThreadSummary {
                id: ThreadId::new("t1"),
                account_id: AccountId::new("a1"),
                subject: "Q1 planning".into(),
                participants: vec![Address {
                    name: Some("Ana Ribeiro".into()),
                    email: "ana@example.com".into(),
                }],
                snippet: "Can you review the deck?".into(),
                last_date: Timestamp(1_796_000_000_000),
                unread: true,
                pinned: false,
                category: Category::People,
                labels: vec![MailboxId::new("inbox")],
                has_attachments: true,
                message_count: 3,
                sort_date: Timestamp(1_796_000_000_000),
                snoozed_until: None,
                reminder_at: None,
                wake_reason: None,
                screened: false,
                muted: false,
                code: None,
                note: None,
                bundle: None,
            }],
            ..Upserts::default()
        },
        deletes: Deletes {
            messages: vec![MessageId::new("m9")],
            ..Deletes::default()
        },
    };
    let expected = json!({
        "state": 42,
        "has_more": false,
        "upserts": {
            "accounts": [], "identities": [], "mailboxes": [], "messages": [], "settings": [],
            "signatures": [], "templates": [], "views": [], "outbox": [], "rules": [],
            "threads": [{
                "id": "t1",
                "account_id": "a1",
                "subject": "Q1 planning",
                "participants": [{"name": "Ana Ribeiro", "email": "ana@example.com"}],
                "snippet": "Can you review the deck?",
                "last_date": 1_796_000_000_000_i64,
                "unread": true,
                "pinned": false,
                "category": "people",
                "labels": ["inbox"],
                "has_attachments": true,
                "message_count": 3,
                "sort_date": 1_796_000_000_000_i64,
                "snoozed_until": null,
                "reminder_at": null,
                "wake_reason": null,
                "screened": false,
                "muted": false
            }]
        },
        "deletes": {"accounts": [], "identities": [], "mailboxes": [], "threads": [], "messages": ["m9"],
            "signatures": [], "templates": [], "views": [], "outbox": [], "rules": []}
    });
    assert_eq!(serde_json::to_value(&response).unwrap(), expected);
    round_trip(&response);
}

#[test]
fn library_types_round_trip_and_identities_without_new_fields_still_parse() {
    round_trip(&Signature {
        id: "s1".into(),
        name: "Work".into(),
        html: "<p>hi</p>".into(),
    });
    round_trip(&Template {
        id: "t1".into(),
        name: "Intro".into(),
        subject: Some("Hello {first_name}".into()),
        html: "<p>Hi {first_name}</p>".into(),
    });
    let v = View {
        id: "v1".into(),
        name: "VIPs".into(),
        icon: None,
        filter: "from:ann".into(),
        group_by: ViewGroup::Sender,
        sort: ViewSort::UnreadFirst,
        position: 3,
    };
    assert_eq!(
        serde_json::to_value(&v).unwrap(),
        json!({"id":"v1","name":"VIPs","icon":null,"filter":"from:ann",
               "group_by":"sender","sort":"unread_first","position":3})
    );
    round_trip(&v);
    // Older clients and stored data lack the identity extras.
    let old: Identity = serde_json::from_value(json!({
        "id":"i1","account_id":"a1","name":"Me","email":"me@example.com","is_default":true
    }))
    .unwrap();
    assert_eq!(old.kind, IdentityKind::Primary);
    assert!(old.signature_new.is_none());
}

#[test]
fn core_types_round_trip() {
    round_trip(&Account {
        id: AccountId::new("a1"),
        name: "Work".into(),
        email: "me@example.com".into(),
        provider: Provider::Graph,
        color: 2,
        status: AccountStatus::AuthError,
        status_detail: Some("token revoked".into()),
        position: 0,
    });
    round_trip(&Identity {
        id: IdentityId::new("i1"),
        account_id: AccountId::new("a1"),
        name: "Me".into(),
        email: "me@example.com".into(),
        is_default: true,
        kind: Default::default(),
        signature_new: None,
        signature_reply: None,
        hidden: false,
    });
    for role in [
        MailboxRole::Inbox,
        MailboxRole::Sent,
        MailboxRole::Drafts,
        MailboxRole::Archive,
        MailboxRole::Trash,
        MailboxRole::Spam,
        MailboxRole::Snoozed,
        MailboxRole::Custom,
    ] {
        round_trip(&Mailbox {
            id: MailboxId::new("mb"),
            account_id: AccountId::new("a1"),
            name: "x".into(),
            role,
            parent_id: None,
            unread_count: 1,
            total_count: 2,
        });
    }
    assert_eq!(
        serde_json::to_string(&MailboxRole::Inbox).unwrap(),
        "\"inbox\""
    );
    for category in [
        Category::People,
        Category::Invitations,
        Category::Notifications,
        Category::Newsletters,
    ] {
        round_trip(&category);
    }
    let headers = MessageHeaders {
        message_id: Some("abc@example.com".into()),
        subject: "Hi".into(),
        from: vec![Address {
            name: None,
            email: "a@example.com".into(),
        }],
        to: vec![],
        cc: vec![],
        bcc: vec![],
        reply_to: vec![],
        date: Timestamp(1),
        in_reply_to: None,
        references: vec!["r1".into()],
    };
    round_trip(&Message {
        id: MessageId::new("m1"),
        thread_id: ThreadId::new("t1"),
        account_id: AccountId::new("a1"),
        mailbox_ids: vec![MailboxId::new("inbox")],
        headers,
        flags: MessageFlags {
            seen: true,
            ..MessageFlags::default()
        },
        snippet: "s".into(),
        has_attachments: false,
        size: 1234,
        trackers: Some(vec![TrackerHit {
            host: "t.example.com".into(),
            kind: TrackerKind::Pixel,
        }]),
        warnings: Some(vec![MessageWarning {
            kind: WarningKind::LookalikeDomain,
            detail: Some("paypal.com".into()),
        }]),
        code: Some("482913".into()),
    });
}

#[test]
fn auth_types_round_trip_and_hide_secrets_in_debug() {
    let login = LoginRequest {
        email: "me@example.com".into(),
        password: "hunter2hunter2".into(),
        totp: "123456".into(),
        device_name: "Laptop".into(),
        platform: Platform::Windows,
    };
    round_trip(&login);
    assert!(!format!("{login:?}").contains("hunter2"));
    let pair = TokenPair {
        access_token: "a".into(),
        access_expires_in: 900,
        refresh_token: "r".into(),
        device_id: "d".into(),
    };
    round_trip(&pair);
    assert!(!format!("{pair:?}").contains("\"a\""));
    round_trip(&Device {
        id: "d".into(),
        name: "Laptop".into(),
        platform: Platform::Android,
        created_at: Timestamp(1),
        last_seen_at: None,
        current: true,
    });
    round_trip(&ApiError {
        code: "rate_limited".into(),
        message: "slow down".into(),
        retry_after: Some(30),
    });
}
