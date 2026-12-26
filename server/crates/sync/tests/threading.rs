use std::collections::BTreeSet;

use mael_proto::{Address, MessageFlags, MessageHeaders, Timestamp};
use mael_store::messages::{set_thread_key, upsert_message, MessageRecord, Placement};
use mael_store::threads::get_thread;
use mael_store::Store;
use mael_sync::threading::{
    assign_thread, normalize_subject, recompute_thread, rethread_account, thread_batch, ThreadMsg,
    SUBJECT_WINDOW_MS,
};

fn msg(
    id: &str,
    mid: Option<&str>,
    refs: &[&str],
    irt: Option<&str>,
    subject: &str,
    date: i64,
) -> ThreadMsg {
    ThreadMsg::new(
        id,
        mid.map(str::to_owned),
        refs.iter().map(|s| (*s).to_owned()).collect(),
        irt.map(str::to_owned),
        subject,
        date,
    )
}

fn partition(groups: Vec<Vec<String>>) -> BTreeSet<Vec<String>> {
    groups
        .into_iter()
        .map(|mut g| {
            g.sort();
            g
        })
        .collect()
}

fn expect(groups: &[&[&str]]) -> BTreeSet<Vec<String>> {
    groups
        .iter()
        .map(|g| {
            let mut v: Vec<String> = g.iter().map(|s| (*s).to_owned()).collect();
            v.sort();
            v
        })
        .collect()
}

#[test]
fn subject_normalization_table() {
    let cases = [
        ("Hello", "hello", false),
        ("Re: Hello", "hello", true),
        ("RE: RE: Hello", "hello", true),
        ("Re[2]: Hello", "hello", true),
        ("Fwd: Hello", "hello", true),
        ("FW: Re: Hello", "hello", true),
        ("AW: Hallo Welt", "hallo welt", true),
        ("WG: AW: Hallo Welt", "hallo welt", true),
        ("RES: Olá mundo", "olá mundo", true),
        ("SV: Hej", "hej", true),
        ("VS: Hej", "hej", true),
        ("ENC: Contrato", "contrato", true),
        ("TR: Bonjour", "bonjour", true),
        ("RE : Spaced", "spaced", true),
        ("[dev-list] Re: Build broken", "build broken", true),
        ("Re: [dev-list] Build broken", "build broken", true),
        ("[dev-list] Build broken", "build broken", false),
        ("  Lots   of   space  ", "lots of space", false),
        ("Message (fwd)", "message", true),
        ("Re: ", "", true),
        ("", "", false),
        ("Regarding: your order", "regarding: your order", false),
        ("Reminder: pay", "reminder: pay", false),
        ("[2] items", "[2] items", false),
        ("Resumé: draft", "resumé: draft", false),
    ];
    for (input, want, reply) in cases {
        assert_eq!(
            normalize_subject(input),
            (want.to_owned(), reply),
            "input {input:?}"
        );
    }
}

#[test]
fn simple_chain_and_out_of_order_arrival() {
    let a = msg("a", Some("A"), &[], None, "Plan", 1);
    let b = msg("b", Some("B"), &["A"], Some("A"), "Re: Plan", 2);
    let c = msg("c", Some("C"), &["A", "B"], Some("B"), "Re: Plan", 3);
    let want = expect(&[&["a", "b", "c"]]);
    assert_eq!(
        partition(thread_batch(&[a.clone(), b.clone(), c.clone()])),
        want
    );
    assert_eq!(partition(thread_batch(&[c, a, b])), want);
}

#[test]
fn unrelated_messages_with_identical_original_subjects_stay_apart() {
    let x = msg("x", Some("X"), &[], None, "Invoice", 1);
    let y = msg("y", Some("Y"), &[], None, "Invoice", 2);
    assert_eq!(partition(thread_batch(&[x, y])), expect(&[&["x"], &["y"]]));
}

#[test]
fn broken_references_fall_back_to_in_reply_to_and_subject() {
    // Reply with In-Reply-To only.
    let a = msg("a", Some("A"), &[], None, "Dinner", 1);
    let b = msg("b", Some("B"), &[], Some("A"), "Re: Dinner", 2);
    // Reply whose headers were stripped entirely: only the subject links it.
    let c = msg("c", Some("C"), &[], None, "Re: Dinner", 3);
    // Same words but not a reply and nothing links it: stays separate from a *different* subject.
    let d = msg("d", Some("D"), &[], None, "Lunch", 4);
    assert_eq!(
        partition(thread_batch(&[a, b, c, d])),
        expect(&[&["a", "b", "c"], &["d"]])
    );
}

#[test]
fn siblings_replying_to_an_absent_parent_share_a_thread() {
    let b = msg("b", Some("B"), &["P"], Some("P"), "Re: Gone", 2);
    let c = msg("c", Some("C"), &["P"], Some("P"), "Re: Gone", 3);
    assert_eq!(partition(thread_batch(&[b, c])), expect(&[&["b", "c"]]));
    // Different subjects, same absent parent: references still win.
    let d = msg("d", Some("D"), &["P"], Some("P"), "Totally renamed", 4);
    let b = msg("b", Some("B"), &["P"], Some("P"), "Re: Gone", 2);
    assert_eq!(partition(thread_batch(&[b, d])), expect(&[&["b", "d"]]));
}

#[test]
fn copies_in_inbox_and_sent_share_a_thread() {
    let inbox = msg("m1", Some("SAME"), &[], None, "Hello", 1);
    let sent = msg("m2", Some("SAME"), &[], None, "Hello", 1);
    assert_eq!(
        partition(thread_batch(&[inbox, sent])),
        expect(&[&["m1", "m2"]])
    );
}

#[test]
fn multilingual_prefixes_merge_with_the_original() {
    let orig = msg("o", Some("O"), &[], None, "Orçamento 2025", 1);
    let r1 = msg("r1", Some("R1"), &[], None, "RES: Orçamento 2025", 2);
    let r2 = msg("r2", Some("R2"), &[], None, "AW: Orçamento 2025", 3);
    let other = msg("z", Some("Z"), &[], None, "Orçamento 2026", 4);
    assert_eq!(
        partition(thread_batch(&[orig, r1, r2, other])),
        expect(&[&["o", "r1", "r2"], &["z"]])
    );
}

#[test]
fn hostile_headers_do_not_loop_or_panic() {
    let a = msg("a", Some("A"), &["B"], Some("B"), "x", 1);
    let b = msg("b", Some("B"), &["A"], Some("A"), "x", 2);
    let selfref = msg("s", Some("S"), &["S", "", "S"], Some("S"), "", 3);
    let nomid = msg("n", None, &["", ""], None, "", 4);
    let groups = thread_batch(&[a, b, selfref, nomid]);
    assert_eq!(partition(groups), expect(&[&["a", "b"], &["s"], &["n"]]));
}

#[test]
fn mailing_list_tags_do_not_split_threads() {
    let a = msg("a", Some("A"), &[], None, "[dev] Build broken", 1);
    let b = msg("b", Some("B"), &[], None, "Re: [dev] Build broken", 2);
    let c = msg("c", Some("C"), &[], None, "Re: Build broken", 3);
    assert_eq!(
        partition(thread_batch(&[a, b, c])),
        expect(&[&["a", "b", "c"]])
    );
}

const DAY: i64 = 86_400_000;

/// The real-world case: every bounce has the same subject and cites the mail that bounced.
/// One bounce arrived as "Re: Delivery Status Notification". That must not fuse every
/// conversation that ever bounced.
#[test]
fn bounces_with_one_subject_do_not_chain_conversations() {
    let a = msg("a", Some("A"), &[], None, "Project kickoff", 0);
    let a_dsn = msg(
        "ad",
        Some("AD"),
        &["A"],
        Some("A"),
        "Delivery Status Notification (Failure)",
        DAY,
    );
    let b = msg("b", Some("B"), &[], None, "Venue booking", 2 * DAY);
    let b_dsn = msg(
        "bd",
        Some("BD"),
        &["B"],
        Some("B"),
        "Delivery Status Notification (Failure)",
        2 * DAY + 1,
    );
    let odd = msg(
        "od",
        Some("OD"),
        &["B"],
        Some("B"),
        "Re: Delivery Status Notification (Failure)",
        3 * DAY,
    );
    assert_eq!(
        partition(thread_batch(&[a, a_dsn, b, b_dsn, odd])),
        expect(&[&["a", "ad"], &["b", "bd", "od"]])
    );
}

/// The same subject every year (a yearly meeting notice): replies that cite their mail stay in
/// their own year, even with a "Re:" prefix.
#[test]
fn recurring_subjects_with_headers_stay_apart() {
    let y1 = msg("y1", Some("Y1"), &[], None, "Annual general meeting", 0);
    let r1 = msg(
        "r1",
        Some("R1"),
        &["Y1"],
        Some("Y1"),
        "Re: Annual general meeting",
        DAY,
    );
    let y2 = msg(
        "y2",
        Some("Y2"),
        &[],
        None,
        "Annual general meeting",
        365 * DAY,
    );
    let r2 = msg(
        "r2",
        Some("R2"),
        &["Y2"],
        Some("Y2"),
        "Re: Annual general meeting",
        366 * DAY,
    );
    assert_eq!(
        partition(thread_batch(&[y1, r1, y2, r2])),
        expect(&[&["y1", "r1"], &["y2", "r2"]])
    );
}

/// A header-less reply only looks back a few weeks for its conversation.
#[test]
fn headerless_replies_only_match_recent_mail_by_subject() {
    let old = msg("old", Some("O"), &[], None, "Venue booking", 0);
    let new = msg("new", Some("N"), &[], None, "Venue booking", 300 * DAY);
    let reply = msg("re", Some("R"), &[], None, "Re: Venue booking", 301 * DAY);
    let late = msg(
        "late",
        Some("L"),
        &[],
        None,
        "Re: Venue booking",
        301 * DAY + SUBJECT_WINDOW_MS + 1,
    );
    assert_eq!(
        partition(thread_batch(&[old, new, reply, late])),
        expect(&[&["old"], &["new", "re"], &["late"]])
    );
}

/// Provider conversation ids decide alone: headers and subjects are ignored for those messages.
#[test]
fn provider_conversation_ids_decide_alone() {
    let a = msg("a", Some("A"), &[], None, "Hello", 1).with_thread_key("T1");
    let b = msg("b", Some("B"), &["A"], Some("A"), "Re: Hello", 2).with_thread_key("T2");
    let c = msg("c", Some("C"), &[], None, "Something else", 3).with_thread_key("T1");
    let d = msg("d", Some("D"), &[], None, "Re: Hello", 4);
    assert_eq!(
        partition(thread_batch(&[a, b, c, d])),
        expect(&[&["a", "c"], &["b"], &["d"]])
    );
}

#[test]
fn groups_are_ordered_and_sorted_by_date() {
    let late = msg("late", Some("L"), &[], None, "B", 9);
    let early = msg("early", Some("E"), &[], None, "A", 1);
    let reply = msg("reply", Some("R"), &["E"], Some("E"), "Re: A", 5);
    let groups = thread_batch(&[late, reply, early]);
    assert_eq!(
        groups,
        vec![
            vec!["early".to_owned(), "reply".to_owned()],
            vec!["late".to_owned()]
        ]
    );
}

// --- incremental against the store --------------------------------------------------------

fn record(t: &ThreadMsg, subject: &str, thread: &str) -> MessageRecord {
    MessageRecord {
        id: t.id.clone(),
        user_id: "u1".into(),
        account_id: "a1".into(),
        thread_id: thread.into(),
        headers: MessageHeaders {
            message_id: t.message_id.clone(),
            subject: subject.into(),
            from: vec![Address {
                name: None,
                email: format!("{}@example.com", t.id),
            }],
            to: vec![],
            cc: vec![],
            bcc: vec![],
            reply_to: vec![],
            date: Timestamp(t.date),
            in_reply_to: t.in_reply_to.clone(),
            references: t.references.clone(),
        },
        flags: MessageFlags {
            seen: t.id != "c",
            ..Default::default()
        },
        snippet: format!("snippet of {}", t.id),
        has_attachments: t.id == "b",
        size: 1,
        placements: vec![Placement {
            mailbox_id: "inbox".into(),
            remote_id: Some(t.date.to_string()),
        }],
        subject_norm: t.subject_norm.clone(),
        reply_like: t.reply_like,
        trackers: None,
        warnings: None,
        code: None,
    }
}

async fn ingest(store: &Store, msgs: &[(ThreadMsg, String)]) -> BTreeSet<Vec<String>> {
    let mut conn = store.pool().acquire().await.unwrap();
    for (t, subject) in msgs {
        let a = assign_thread(&mut conn, "u1", "a1", t).await.unwrap();
        upsert_message(&mut conn, &record(t, subject, &a.thread_id))
            .await
            .unwrap();
        if let Some(k) = &t.thread_key {
            set_thread_key(&mut conn, &t.id, Some(k)).await.unwrap();
        }
        recompute_thread(&mut conn, "u1", &a.thread_id)
            .await
            .unwrap();
        for m in &a.merged {
            // Merged threads are gone.
            assert!(get_thread(&mut conn, m).await.unwrap().is_none());
        }
    }
    let rows: Vec<(String, String)> =
        mael_store::sqlx::query_as("SELECT id, thread_id FROM message WHERE deleted = 0")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    let mut by_thread: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (id, th) in rows {
        by_thread.entry(th).or_default().push(id);
    }
    by_thread
        .into_values()
        .map(|mut v| {
            v.sort();
            v
        })
        .collect()
}

async fn open() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("t.db")).await.unwrap();
    (dir, store)
}

#[tokio::test]
async fn incremental_insert_merges_threads_and_updates_summary() {
    let (_d, store) = open().await;
    // Replies arrive before the original: two separate threads until the parent shows up.
    let b = msg("b", Some("B"), &["A"], Some("A"), "Re: Plan", 20);
    let c = msg("c", Some("C"), &["Z"], Some("Z"), "Re: Other", 30);
    let a = msg("a", Some("A"), &[], None, "Plan", 10);
    let bridge = msg("d", Some("D"), &["A", "Z"], Some("Z"), "Re: Plan", 40);

    let got = ingest(&store, &[(b, "Re: Plan".into()), (c, "Re: Other".into())]).await;
    assert_eq!(got.len(), 2);
    let got = ingest(&store, &[(a, "Plan".into())]).await;
    assert_eq!(got, expect(&[&["a", "b"], &["c"]]));
    let got = ingest(&store, &[(bridge, "Re: Plan".into())]).await;
    assert_eq!(got, expect(&[&["a", "b", "c", "d"]]));

    let mut conn = store.pool().acquire().await.unwrap();
    let th: String = mael_store::sqlx::query_scalar("SELECT thread_id FROM message WHERE id = 'a'")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    let t = get_thread(&mut conn, &th).await.unwrap().unwrap();
    assert_eq!(t.message_count, 4);
    assert_eq!(t.subject, "Plan");
    assert_eq!(t.last_date, 40);
    assert_eq!(t.snippet, "snippet of d");
    assert!(t.unread);
    assert!(t.has_attachments);
    assert_eq!(t.labels, ["inbox"]);
    assert_eq!(t.participants[0].email, "d@example.com");
    // Exactly one live thread remains.
    let live: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM thread WHERE deleted = 0")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(live, 1);
}

#[tokio::test]
async fn unrelated_threads_are_untouched_by_an_insert() {
    let (_d, store) = open().await;
    let x = msg("x", Some("X"), &[], None, "Alpha", 1);
    let y = msg("y", Some("Y"), &[], None, "Beta", 2);
    ingest(&store, &[(x, "Alpha".into()), (y, "Beta".into())]).await;
    let before = store.current_modseq().await.unwrap();
    let r = msg("r", Some("R"), &["X"], Some("X"), "Re: Alpha", 3);
    ingest(&store, &[(r, "Re: Alpha".into())]).await;
    let mut conn = store.pool().acquire().await.unwrap();
    let ythread: String =
        mael_store::sqlx::query_scalar("SELECT thread_id FROM message WHERE id = 'y'")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    let modseq: i64 = mael_store::sqlx::query_scalar("SELECT modseq FROM thread WHERE id = ?1")
        .bind(&ythread)
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert!(modseq as u64 <= before, "unrelated thread was rewritten");
}

mod props {
    use super::*;
    use proptest::prelude::*;

    #[derive(Debug, Clone)]
    struct Spec {
        parent: Option<usize>,
        drop_refs: bool,
        subject: u8,
        reply: bool,
    }

    fn specs() -> impl Strategy<Value = Vec<Spec>> {
        proptest::collection::vec(
            (
                proptest::option::of(0usize..12),
                any::<bool>(),
                0u8..4,
                any::<bool>(),
            )
                .prop_map(|(parent, drop_refs, subject, reply)| Spec {
                    parent,
                    drop_refs,
                    subject,
                    reply,
                }),
            2..12,
        )
    }

    fn build(specs: &[Spec]) -> Vec<(ThreadMsg, String)> {
        let mut out: Vec<(ThreadMsg, String)> = Vec::new();
        for (i, s) in specs.iter().enumerate() {
            let parent = s.parent.filter(|p| *p < i);
            let mut refs: Vec<String> = Vec::new();
            let mut irt = None;
            if let Some(p) = parent {
                // Chain of ancestors, like a mail client would write.
                let mut chain = vec![p];
                let mut cur = specs[p].parent.filter(|q| *q < p);
                while let Some(q) = cur {
                    chain.push(q);
                    cur = specs[q].parent.filter(|r| *r < q);
                }
                chain.reverse();
                refs = chain.iter().map(|k| format!("m{k}")).collect();
                irt = Some(format!("m{p}"));
                if s.drop_refs {
                    refs.clear();
                }
            }
            let subject = format!(
                "{}Topic {}",
                if s.reply || parent.is_some() {
                    "Re: "
                } else {
                    ""
                },
                s.subject
            );
            let t = ThreadMsg::new(
                format!("id{i}"),
                Some(format!("m{i}")),
                refs,
                irt,
                &subject,
                i as i64 + 1,
            );
            out.push((t, subject));
        }
        out
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(40))]

        /// Inserting messages one at a time, in any order, yields the same threads as batch threading.
        #[test]
        fn incremental_in_any_order_matches_batch(specs in specs(), seed in any::<u64>()) {
            let msgs = build(&specs);
            let batch = partition(thread_batch(&msgs.iter().map(|(t, _)| t.clone()).collect::<Vec<_>>()));
            let mut order: Vec<usize> = (0..msgs.len()).collect();
            // Deterministic shuffle.
            let mut x = seed | 1;
            for i in (1..order.len()).rev() {
                x ^= x << 13; x ^= x >> 7; x ^= x << 17;
                order.swap(i, (x as usize) % (i + 1));
            }
            let shuffled: Vec<(ThreadMsg, String)> = order.iter().map(|&i| msgs[i].clone()).collect();
            let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
            let got = rt.block_on(async {
                let (_d, store) = open().await;
                ingest(&store, &shuffled).await
            });
            prop_assert_eq!(got, batch);
        }
    }
}

#[tokio::test]
async fn incremental_follows_provider_conversation_ids() {
    let (_d, store) = open().await;
    let a = msg("a", Some("A"), &[], None, "Hello", 1).with_thread_key("T1");
    let b = msg("b", Some("B"), &["A"], Some("A"), "Re: Hello", 2).with_thread_key("T2");
    let c = msg("c", Some("C"), &[], None, "Other", 3).with_thread_key("T1");
    let got = ingest(
        &store,
        &[
            (a, "Hello".into()),
            (b, "Re: Hello".into()),
            (c, "Other".into()),
        ],
    )
    .await;
    assert_eq!(got, expect(&[&["a", "c"], &["b"]]));
}

/// Conversations merged by the old rules are split; the largest part keeps the id and its pin.
#[tokio::test]
async fn rethread_splits_wrong_merges_and_keeps_the_largest_part() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    // Everything stored in one conversation "big", as the old subject fallback left it.
    let msgs = [
        msg("a", Some("A"), &[], None, "Project kickoff", 0),
        msg(
            "a2",
            Some("A2"),
            &["A"],
            Some("A"),
            "Re: Project kickoff",
            DAY,
        ),
        msg(
            "ad",
            Some("AD"),
            &["A"],
            Some("A"),
            "Delivery Status Notification (Failure)",
            DAY,
        ),
        msg("b", Some("B"), &[], None, "Venue booking", 900 * DAY),
        msg(
            "bd",
            Some("BD"),
            &["B"],
            Some("B"),
            "Re: Delivery Status Notification (Failure)",
            900 * DAY,
        ),
    ];
    for t in &msgs {
        let subject = t.subject_norm.clone();
        upsert_message(&mut conn, &record(t, &subject, "big"))
            .await
            .unwrap();
    }
    recompute_thread(&mut conn, "u1", "big").await.unwrap();
    mael_store::sqlx::query("UPDATE thread SET category = 'newsletters' WHERE id = 'big'")
        .execute(&mut *conn)
        .await
        .unwrap();

    let report = rethread_account(&mut conn, "u1", "a1").await.unwrap();
    assert_eq!(report.moved, 2);
    assert_eq!(report.created, 1);
    let rows: Vec<(String, String)> = mael_store::sqlx::query_as(
        "SELECT id, thread_id FROM message WHERE deleted = 0 ORDER BY id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let thread_of = |id: &str| rows.iter().find(|r| r.0 == id).unwrap().1.clone();
    assert_eq!(thread_of("a"), "big");
    assert_eq!(thread_of("a2"), "big");
    assert_eq!(thread_of("ad"), "big");
    let other = thread_of("b");
    assert_ne!(other, "big");
    assert_eq!(thread_of("bd"), other);
    let big = get_thread(&mut conn, "big").await.unwrap().unwrap();
    assert_eq!(big.message_count, 3);
    let split = get_thread(&mut conn, &other).await.unwrap().unwrap();
    assert_eq!(split.message_count, 2);
    assert_eq!(split.subject, "venue booking");
    assert_eq!(big.category, mael_proto::Category::Newsletters);
    assert_eq!(split.category, big.category);

    // Running it again changes nothing.
    let again = rethread_account(&mut conn, "u1", "a1").await.unwrap();
    assert_eq!(again, Default::default());
}

/// Provider conversation ids learned after the fact (by provider message id) regroup mail.
#[tokio::test]
async fn rethread_uses_conversation_ids_recorded_by_remote_id() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    mael_store::sqlx::query(
        "INSERT INTO mailbox (id, user_id, account_id, name, role, remote_id) VALUES ('inbox', 'u1', 'a1', 'Inbox', 'inbox', 'INBOX')",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    // Same subject, no headers linking them, one a "reply": old rules merged them.
    let x = msg("x", Some("X"), &[], None, "Hello", 1);
    let y = msg("y", Some("Y"), &[], None, "Re: Hello", 2);
    for t in [&x, &y] {
        let subject = t.subject_norm.clone();
        upsert_message(&mut conn, &record(t, &subject, "t"))
            .await
            .unwrap();
    }
    // `record` uses the date as the remote id.
    let n = mael_store::messages::set_thread_keys_by_remote(
        &mut conn,
        "a1",
        &[("1".into(), "G1".into()), ("2".into(), "G2".into())],
    )
    .await
    .unwrap();
    assert_eq!(n, 2);
    let report = rethread_account(&mut conn, "u1", "a1").await.unwrap();
    assert_eq!(report.moved, 1);
}

// --- private notes ------------------------------------------------------------------------

async fn thread_of_message(conn: &mut mael_store::sqlx::SqliteConnection, id: &str) -> String {
    mael_store::sqlx::query_scalar("SELECT thread_id FROM message WHERE id = ?1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .unwrap()
}

#[tokio::test]
async fn notes_of_merged_conversations_are_joined_with_a_blank_line() {
    let (_d, store) = open().await;
    let b = msg("b", Some("B"), &["A"], Some("A"), "Re: Plan", 20);
    let c = msg("c", Some("C"), &["Z"], Some("Z"), "Re: Other", 30);
    ingest(&store, &[(b, "Re: Plan".into()), (c, "Re: Other".into())]).await;
    {
        let mut conn = store.pool().acquire().await.unwrap();
        let (tb, tc) = (
            thread_of_message(&mut conn, "b").await,
            thread_of_message(&mut conn, "c").await,
        );
        mael_store::notes::set_note(&mut conn, "u1", &tb, "about the plan", 1)
            .await
            .unwrap();
        mael_store::notes::set_note(&mut conn, "u1", &tc, "about the other", 2)
            .await
            .unwrap();
    }
    // The original and a message citing both: everything becomes one conversation.
    let a = msg("a", Some("A"), &[], None, "Plan", 10);
    let bridge = msg("d", Some("D"), &["A", "Z"], Some("Z"), "Re: Plan", 40);
    ingest(&store, &[(a, "Plan".into()), (bridge, "Re: Plan".into())]).await;
    let mut conn = store.pool().acquire().await.unwrap();
    let merged = thread_of_message(&mut conn, "a").await;
    let t = get_thread(&mut conn, &merged).await.unwrap().unwrap();
    assert_eq!(t.note.as_deref(), Some("about the plan\n\nabout the other"));
    let live: i64 =
        mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM thread_note WHERE deleted = 0")
            .fetch_one(&mut *conn)
            .await
            .unwrap();
    assert_eq!(
        live, 1,
        "the merged conversation's note moved, it was not copied"
    );
}

#[tokio::test]
async fn a_split_keeps_the_note_with_the_original_conversation() {
    let (_d, store) = open().await;
    let mut conn = store.pool().acquire().await.unwrap();
    let msgs = [
        msg("a", Some("A"), &[], None, "Project kickoff", 0),
        msg(
            "a2",
            Some("A2"),
            &["A"],
            Some("A"),
            "Re: Project kickoff",
            DAY,
        ),
        msg("b", Some("B"), &[], None, "Venue booking", 900 * DAY),
        msg(
            "bd",
            Some("BD"),
            &["B"],
            Some("B"),
            "Re: Venue booking",
            900 * DAY,
        ),
    ];
    for t in &msgs {
        let subject = t.subject_norm.clone();
        upsert_message(&mut conn, &record(t, &subject, "big"))
            .await
            .unwrap();
    }
    recompute_thread(&mut conn, "u1", "big").await.unwrap();
    mael_store::notes::set_note(&mut conn, "u1", "big", "keep me", 1)
        .await
        .unwrap();
    // Force a split: the message sets are unrelated by headers.
    mael_store::sqlx::query(
        "UPDATE message SET in_reply_to = NULL, refs = '[]' WHERE id IN ('b','bd')",
    )
    .execute(&mut *conn)
    .await
    .unwrap();
    rethread_account(&mut conn, "u1", "a1").await.unwrap();
    let other = thread_of_message(&mut conn, "b").await;
    if other != "big" {
        let big = get_thread(&mut conn, "big").await.unwrap().unwrap();
        let split = get_thread(&mut conn, &other).await.unwrap().unwrap();
        // The larger part keeps the id, so the note stays with whichever part is "big".
        assert_eq!(big.note.as_deref(), Some("keep me"));
        assert_eq!(split.note, None);
    }
}
