//! Canonical JSON fixtures shared with the Android client.
//!
//! Each fixture is the exact `serde_json` output for a representative value. The Android unit test
//! `ProtoFixturesTest` decodes the same files into its Kotlin types and re-encodes them, so a field
//! renamed or added here without a Kotlin change fails there.
//!
//! Regenerate after a deliberate wire change: `UPDATE_FIXTURES=1 cargo test -p mael-proto --test fixtures`.

use std::path::PathBuf;

use mael_proto::*;
use serde::Serialize;
use serde_json::{json, Value};

fn addr(name: Option<&str>, email: &str) -> Address {
    Address {
        name: name.map(Into::into),
        email: email.into(),
    }
}

fn thread() -> ThreadSummary {
    ThreadSummary {
        id: ThreadId::new("t1"),
        account_id: AccountId::new("a1"),
        subject: "Q1 planning".into(),
        participants: vec![
            addr(Some("Ana Ribeiro"), "ana@example.com"),
            addr(None, "me@example.com"),
        ],
        snippet: "Can you review the deck?".into(),
        last_date: Timestamp(1_796_000_000_000),
        unread: true,
        pinned: true,
        category: Category::People,
        labels: vec![MailboxId::new("inbox"), MailboxId::new("mb-work")],
        has_attachments: true,
        message_count: 3,
        sort_date: Timestamp(1_796_000_100_000),
        snoozed_until: Some(Timestamp(1_796_100_000_000)),
        reminder_at: None,
        wake_reason: Some(WakeReason::Snooze),
        screened: false,
        muted: true,
        code: Some("482913".into()),
        note: Some("call back on Monday".into()),
        bundle: Some(Bundle::Receipts),
    }
}

fn message() -> Message {
    Message {
        id: MessageId::new("m1"),
        thread_id: ThreadId::new("t1"),
        account_id: AccountId::new("a1"),
        mailbox_ids: vec![MailboxId::new("inbox")],
        headers: MessageHeaders {
            message_id: Some("abc@example.com".into()),
            subject: "Q1 planning".into(),
            from: vec![addr(Some("Ana Ribeiro"), "ana@example.com")],
            to: vec![addr(None, "me@example.com")],
            cc: vec![addr(Some("Bo"), "bo@example.com")],
            bcc: vec![],
            reply_to: vec![],
            date: Timestamp(1_796_000_000_000),
            in_reply_to: Some("prev@example.com".into()),
            references: vec!["prev@example.com".into()],
        },
        flags: MessageFlags {
            seen: false,
            flagged: true,
            draft: false,
            answered: true,
        },
        snippet: "Can you review the deck?".into(),
        has_attachments: true,
        size: 48_213,
        trackers: Some(vec![TrackerHit {
            host: "track.example.com".into(),
            kind: TrackerKind::Pixel,
        }]),
        warnings: Some(vec![MessageWarning {
            kind: WarningKind::AuthFailed,
            detail: Some("DKIM".into()),
        }]),
        code: Some("482913".into()),
    }
}

fn draft() -> Draft {
    Draft {
        id: DraftId::new("d1"),
        identity_id: IdentityId::new("i1"),
        in_reply_to: Some(MessageId::new("m1")),
        to: vec![addr(Some("Ana"), "ana@example.com")],
        cc: vec![],
        bcc: vec![addr(None, "me@example.com")],
        subject: "Re: Q1 planning".into(),
        body_html: "<p>Looks good.</p>".into(),
        body_text: "Looks good.".into(),
        attachments: vec![DraftAttachment {
            id: "u1".into(),
            filename: "notes.pdf".into(),
            mime: "application/pdf".into(),
            size: 12_345,
            content_id: None,
        }],
    }
}

fn changes() -> ChangesResponse {
    ChangesResponse {
        state: State(4242),
        has_more: true,
        upserts: Upserts {
            accounts: vec![Account {
                id: AccountId::new("a1"),
                name: "Work".into(),
                email: "me@example.com".into(),
                provider: Provider::Gmail,
                color: 3,
                status: AccountStatus::AuthError,
                status_detail: Some("Sign in again".into()),
                position: 0,
            }],
            identities: vec![Identity {
                id: IdentityId::new("i1"),
                account_id: AccountId::new("a1"),
                name: "Me".into(),
                email: "me@example.com".into(),
                is_default: true,
                kind: IdentityKind::Manual,
                signature_new: Some("s1".into()),
                signature_reply: None,
                hidden: false,
            }],
            mailboxes: vec![Mailbox {
                id: MailboxId::new("mb-work"),
                account_id: AccountId::new("a1"),
                name: "Work".into(),
                role: MailboxRole::Custom,
                parent_id: Some(MailboxId::new("mb-root")),
                unread_count: 2,
                total_count: 40,
            }],
            threads: vec![thread()],
            messages: vec![message()],
            settings: vec![Setting {
                key: "swipe".into(),
                value: json!({"right_short": "done", "nested": [1, true, null]}),
            }],
            signatures: vec![Signature {
                id: "s1".into(),
                name: "Work".into(),
                html: "<p>— Me</p>".into(),
            }],
            templates: vec![Template {
                id: "tp1".into(),
                name: "Intro".into(),
                subject: Some("Hello {first_name}".into()),
                html: "<p>Hi {first_name}</p>".into(),
            }],
            views: vec![View {
                id: "v1".into(),
                name: "VIPs".into(),
                icon: None,
                filter: "from:ann".into(),
                group_by: ViewGroup::Sender,
                sort: ViewSort::UnreadFirst,
                position: 1,
            }],
            outbox: vec![ScheduledSend {
                id: "q1".into(),
                account_id: AccountId::new("a1"),
                draft: draft(),
                send_at: Timestamp(1_796_000_010_000),
                scheduled: false,
                state: SendState::Queued,
                error: None,
                provider: false,
            }],
            rules: vec![Rule {
                id: "r1".into(),
                name: "Receipts".into(),
                enabled: true,
                match_any: false,
                conditions: vec![
                    Condition::From {
                        value: "shop.example".into(),
                    },
                    Condition::HasAttachment { value: true },
                    Condition::Account {
                        account_id: AccountId::new("a1"),
                    },
                    Condition::Category {
                        category: Category::Notifications,
                    },
                ],
                actions: vec![
                    Action::Label {
                        mailbox_id: MailboxId::new("mb-work"),
                    },
                    Action::Done,
                    Action::SetCategory {
                        category: Category::Newsletters,
                    },
                ],
                position: 0,
                origin: Some("category".into()),
            }],
        },
        deletes: Deletes {
            accounts: vec![AccountId::new("a9")],
            identities: vec![],
            mailboxes: vec![MailboxId::new("mb9")],
            threads: vec![ThreadId::new("t9")],
            messages: vec![MessageId::new("m9")],
            signatures: vec!["s9".into()],
            templates: vec![],
            views: vec![],
            outbox: vec!["q9".into()],
            rules: vec![],
        },
    }
}

fn ops() -> OpsRequest {
    let t = || vec![ThreadId::new("t1"), ThreadId::new("t2")];
    let ops = vec![
        Op::Archive { thread_ids: t() },
        Op::Undone { thread_ids: t() },
        Op::Trash { thread_ids: t() },
        Op::Spam { thread_ids: t() },
        Op::Move {
            thread_ids: t(),
            mailbox_id: MailboxId::new("mb1"),
        },
        Op::Label {
            thread_ids: t(),
            add: vec![MailboxId::new("a")],
            remove: vec![MailboxId::new("b")],
        },
        Op::CreateLabel {
            mailbox_id: MailboxId::new("mb-new"),
            account_id: AccountId::new("a1"),
            name: "Receipts".into(),
        },
        Op::MarkRead {
            thread_ids: t(),
            read: true,
        },
        Op::Star {
            thread_ids: t(),
            starred: false,
        },
        Op::SetCategory {
            thread_ids: t(),
            category: Category::Invitations,
            apply_to_sender: true,
        },
        Op::Pin {
            thread_ids: t(),
            pinned: true,
        },
        Op::Snooze {
            thread_ids: t(),
            until: Timestamp(1_800_000_000_000),
        },
        Op::Unsnooze { thread_ids: t() },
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
            thread_ids: t(),
            after_days: Some(5),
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
        Op::SetSetting {
            key: "density".into(),
            value: json!({"mode": "compact"}),
        },
    ];
    OpsRequest {
        ops: ops
            .into_iter()
            .enumerate()
            .map(|(i, op)| OpEnvelope {
                id: OpId::new(format!("o{i}")),
                op,
            })
            .collect(),
    }
}

fn status() -> StatusResponse {
    let t = Timestamp(1_796_000_000_000);
    StatusResponse {
        attention: Attention {
            level: AttentionLevel::Error,
            reasons: vec![AttentionReason {
                code: "auth_error".into(),
                message: "Work needs to be reconnected.".into(),
                account_id: Some(AccountId::new("a1")),
            }],
        },
        server: ServerHealth {
            version: "1.0.0".into(),
            uptime_seconds: 3600,
            db_bytes: 4096,
            blob_bytes: None,
            search_index_bytes: 1024,
            message_count: 12,
            public_host: Some("mail.example.com".into()),
        },
        accounts: vec![AccountHealth {
            id: AccountId::new("a1"),
            name: "Work".into(),
            email: "me@work.example".into(),
            provider: Provider::Gmail,
            status: AccountStatus::AuthError,
            status_detail: Some("Google rejected the token".into()),
            last_synced_at: Some(t),
            mailboxes: vec![MailboxSyncHealth {
                name: "INBOX".into(),
                role: MailboxRole::Inbox,
                last_synced_at: Some(t),
            }],
            bodies_missing: 5,
            backfill: BackfillState::Paused,
            quota_events_24h: 1,
            recent_quota_events: vec![SyncEventInfo {
                kind: "rate_limited".into(),
                detail: "rate limited".into(),
                at: t,
            }],
        }],
        jobs: JobsHealth {
            by_kind: vec![JobKindHealth {
                kind: "reminder".into(),
                pending: 2,
                retrying: 1,
                failed: 0,
            }],
            oldest_due_age_seconds: 90,
            recent_failures: vec![JobFailure {
                kind: "reminder".into(),
                error: "boom".into(),
                at: t,
                permanent: false,
            }],
        },
        outbox: OutboxHealth {
            pending: 0,
            scheduled: 1,
            failed: 0,
        },
        push: PushHealth {
            fcm_configured: true,
            devices: vec![PushDeviceHealth {
                device: "Pixel".into(),
                platform: "android".into(),
                last_success_at: None,
                last_failure_at: Some(t),
                last_failure_reason: Some("FCM answered 500".into()),
            }],
            skipped_24h: vec![PushSkipCount {
                reason: "muted".into(),
                count: 3,
            }],
        },
    }
}

fn fixtures() -> Vec<(&'static str, Value)> {
    fn v<T: Serialize>(value: T) -> Value {
        serde_json::to_value(value).unwrap()
    }
    vec![
        ("changes_response", v(changes())),
        ("ops_request", v(ops())),
        (
            "ops_response",
            v(OpsResponse {
                results: vec![
                    OpResult {
                        id: OpId::new("o0"),
                        outcome: OpOutcome::Applied,
                    },
                    OpResult {
                        id: OpId::new("o1"),
                        outcome: OpOutcome::Pending,
                    },
                    OpResult {
                        id: OpId::new("o2"),
                        outcome: OpOutcome::Failed {
                            reason: "Thread is gone".into(),
                        },
                    },
                ],
            }),
        ),
        (
            "thread_page",
            v(ThreadPage {
                threads: vec![thread()],
                next_cursor: Some("c2".into()),
            }),
        ),
        (
            "thread_detail",
            v(ThreadDetail {
                thread: thread(),
                messages: vec![message()],
            }),
        ),
        (
            "message_body",
            v(MessageBody {
                message_id: MessageId::new("m1"),
                html: Some("<p>Hi <img data-mael-src=\"/api/v1/img?u=x&amp;sig=y\"></p>".into()),
                text: Some("Hi".into()),
                attachments: vec![AttachmentInfo {
                    id: "att1".into(),
                    filename: Some("deck.pdf".into()),
                    mime: "application/pdf".into(),
                    size: 1_048_576,
                    content_id: Some("cid1".into()),
                    inline: false,
                }],
                unsubscribe: Some(UnsubscribeInfo {
                    method: UnsubscribeMethod::OneClick,
                    url: None,
                }),
                invite: Some(Invite {
                    method: InviteMethod::Request,
                    title: "Sync".into(),
                    start: Some(InviteTime {
                        iso: "2024-12-05T15:00:00Z".into(),
                        time_zone: None,
                        all_day: false,
                    }),
                    end: Some(InviteTime {
                        iso: "2024-12-05T16:00:00".into(),
                        time_zone: Some("Europe/Lisbon".into()),
                        all_day: false,
                    }),
                    location: Some("Room 4".into()),
                    description: None,
                    organizer: Some(Address {
                        name: Some("Ana".into()),
                        email: "ana@example.com".into(),
                    }),
                    attendees: vec![InviteAttendee {
                        address: Address {
                            name: None,
                            email: "me@example.com".into(),
                        },
                        status: Some(RsvpResponse::Tentative),
                    }],
                    recurring: false,
                    my_status: Some(RsvpResponse::Tentative),
                    can_respond: true,
                    conflicts: vec![],
                }),
            }),
        ),
        (
            "server_events",
            v(vec![
                ServerEvent::State { state: State(7) },
                ServerEvent::AccountStatus {
                    account_id: AccountId::new("a1"),
                    status: AccountStatus::Syncing,
                },
            ]),
        ),
        (
            "draft_list",
            v(DraftList {
                drafts: vec![draft()],
            }),
        ),
        ("status_response", v(status())),
        (
            "token_pair",
            v(TokenPair {
                access_token: "acc".into(),
                access_expires_in: 900,
                refresh_token: "ref".into(),
                device_id: "dev1".into(),
            }),
        ),
    ]
}

#[test]
fn fixtures_match_serde_output() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let update = std::env::var_os("UPDATE_FIXTURES").is_some();
    let mut stale = Vec::new();
    for (name, value) in fixtures() {
        let path = dir.join(format!("{name}.json"));
        let text = serde_json::to_string_pretty(&value).unwrap() + "\n";
        if update {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, &text).unwrap();
        } else if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
            stale.push(name);
        }
    }
    assert!(
        stale.is_empty(),
        "stale fixtures {stale:?}; run UPDATE_FIXTURES=1 cargo test -p mael-proto --test fixtures"
    );
}
