//! Query semantics against an in-memory index.

use mael_search::query::parse;
use mael_search::{DocInput, SearchIndex};

const U: &str = "u1";
const DAY: i64 = 86_400_000;
const D0: i64 = 1_733_184_000_000; // 2024-12-03

fn doc(id: &str, thread: &str, day: i64) -> DocInput {
    DocInput {
        user_id: U.into(),
        id: id.into(),
        thread_id: thread.into(),
        account_keys: vec!["a1".into(), "me@example.com".into()],
        boxes: vec!["inbox".into()],
        category: "people".into(),
        flags: vec!["read".into()],
        date: D0 + day * DAY,
        ..Default::default()
    }
}

fn fixture() -> std::sync::Arc<SearchIndex> {
    let ix = SearchIndex::in_ram().unwrap();
    let mut a = doc("m1", "t1", 0);
    a.from = "Ann Lee ann@acme.test".into();
    a.to = "me@example.com".into();
    a.subject = "Q1 budget plan".into();
    a.body = "Please review the attached budget before Friday".into();
    a.attachments = "budget-q1.xlsx".into();
    a.flags = vec!["unread".into(), "attachment".into()];
    a.note = "Waiting for finance sign-off, call Marta on Monday".into();
    let mut b = doc("m2", "t2", 1);
    b.from = "Bob Stone bob@other.test".into();
    b.to = "me@example.com ann@acme.test".into();
    b.subject = "Lunch on Friday?".into();
    b.body = "Are you free for lunch".into();
    b.flags = vec!["read".into(), "starred".into(), "pinned".into()];
    b.category = "people".into();
    let mut c = doc("m3", "t3", 2);
    c.from = "Shop noreply@shop.test".into();
    c.subject = "Your order has shipped".into();
    c.body = "Track your parcel".into();
    c.category = "notifications".into();
    c.boxes = vec!["inbox".into(), "orders".into()];
    let mut d = doc("m4", "t4", 3);
    d.from = "Spammer spam@bad.test".into();
    d.subject = "Cheap budget loans".into();
    d.boxes = vec!["spam".into()];
    let mut e = doc("m5", "t1", 4); // a later reply in thread t1
    e.from = "me@example.com".into();
    e.to = "Ann Lee ann@acme.test".into();
    e.subject = "Re: Q1 budget plan".into();
    e.body = "Looks good, approved".into();
    e.boxes = vec!["sent".into()];
    e.account_keys = vec!["a2".into()];
    ix.upsert(&[a, b, c, d, e]).unwrap();
    ix.commit().unwrap();
    ix
}

fn find(ix: &SearchIndex, q: &str) -> Vec<String> {
    ix.search_threads(U, &parse(q), 0, 50)
        .unwrap()
        .hits
        .into_iter()
        .map(|h| h.thread_id)
        .collect()
}

#[test]
fn free_text_matches_subject_people_body_and_attachment_names() {
    let ix = fixture();
    assert_eq!(
        find(&ix, "budget"),
        ["t1"],
        "the spam copy is hidden by default"
    );
    assert_eq!(find(&ix, "parcel"), ["t3"]);
    assert_eq!(find(&ix, "xlsx"), ["t1"]);
    assert_eq!(find(&ix, "acme"), ["t1", "t2"], "newest thread first");
    assert_eq!(find(&ix, "BUDGET Friday"), ["t1"], "all words must match");
}

#[test]
fn phrases_need_the_words_next_to_each_other() {
    let ix = fixture();
    assert_eq!(find(&ix, "\"budget plan\""), ["t1"]);
    assert!(find(&ix, "\"plan budget\"").is_empty());
}

#[test]
fn from_to_and_subject_operators() {
    let ix = fixture();
    assert_eq!(find(&ix, "from:ann"), ["t1"]);
    assert_eq!(find(&ix, "from:ann@acme.test"), ["t1"]);
    assert_eq!(
        find(&ix, "to:ann"),
        ["t1", "t2"],
        "the reply in t1 is newer"
    );
    assert_eq!(find(&ix, "subject:lunch"), ["t2"]);
    assert!(
        find(&ix, "subject:parcel").is_empty(),
        "parcel is only in the body"
    );
    assert_eq!(find(&ix, "from:\"Ann Lee\""), ["t1"]);
}

#[test]
fn flags_mailboxes_accounts_and_categories() {
    let ix = fixture();
    assert_eq!(find(&ix, "is:unread"), ["t1"]);
    assert_eq!(find(&ix, "is:pinned"), ["t2"]);
    assert_eq!(find(&ix, "is:starred"), ["t2"]);
    assert_eq!(find(&ix, "has:attachment"), ["t1"]);
    assert_eq!(find(&ix, "in:sent"), ["t1"]);
    assert_eq!(find(&ix, "label:orders"), ["t3"]);
    assert_eq!(find(&ix, "category:notifications"), ["t3"]);
    assert_eq!(find(&ix, "account:a2"), ["t1"]);
    assert_eq!(find(&ix, "account:ME@example.com is:unread"), ["t1"]);
}

#[test]
fn spam_and_trash_appear_only_when_asked_for() {
    let ix = fixture();
    assert!(!find(&ix, "loans").contains(&"t4".to_owned()));
    assert_eq!(find(&ix, "in:spam loans"), ["t4"]);
    assert_eq!(find(&ix, "in:spam"), ["t4"]);
}

#[test]
fn negation_and_dates() {
    let ix = fixture();
    // Terms apply to one message: the reply in t1 matches "budget" without being from Ann.
    assert_eq!(find(&ix, "budget -from:ann"), ["t1"]);
    assert_eq!(find(&ix, "acme -lunch"), ["t1"]);
    assert_eq!(find(&ix, "-is:read"), ["t1"]);
    assert_eq!(
        find(&ix, "after:2024-12-05"),
        ["t1", "t3"],
        "m5 (t1) is on the 7th, m3 on the 5th"
    );
    assert_eq!(find(&ix, "after:2024-12-05 before:2024-12-06"), ["t3"]);
}

#[test]
fn a_thread_is_listed_once_with_its_newest_matching_message() {
    let ix = fixture();
    let page = ix.search_threads(U, &parse("budget"), 0, 10).unwrap();
    assert_eq!(page.hits.len(), 1);
    assert_eq!(
        page.hits[0].message_id, "m5",
        "the reply matches 'budget' via its subject"
    );
}

#[test]
fn pages_continue_where_the_last_one_ended() {
    let ix = SearchIndex::in_ram().unwrap();
    let docs: Vec<DocInput> = (0..25)
        .map(|i| {
            let mut d = doc(&format!("m{i}"), &format!("t{i}"), i);
            d.subject = "report".into();
            d
        })
        .collect();
    ix.upsert(&docs).unwrap();
    ix.commit().unwrap();
    let q = parse("report");
    let p1 = ix.search_threads(U, &q, 0, 10).unwrap();
    assert_eq!(p1.hits.len(), 10);
    assert_eq!(p1.hits[0].thread_id, "t24");
    let p2 = ix.search_threads(U, &q, p1.next.unwrap(), 10).unwrap();
    assert_eq!(p2.hits[0].thread_id, "t14");
    let p3 = ix.search_threads(U, &q, p2.next.unwrap(), 10).unwrap();
    assert_eq!(p3.hits.len(), 5);
    assert!(p3.next.is_none());
}

#[test]
fn other_users_mail_never_matches() {
    let ix = fixture();
    let page = ix
        .search_threads("someone-else", &parse("budget"), 0, 10)
        .unwrap();
    assert!(page.hits.is_empty());
}

#[test]
fn updating_and_deleting_replace_documents() {
    let ix = fixture();
    let mut a = doc("m3", "t3", 2);
    a.subject = "Your order has been delivered".into();
    ix.upsert(&[a]).unwrap();
    ix.delete(&["m2".to_owned()]).unwrap();
    ix.commit().unwrap();
    assert!(find(&ix, "shipped").is_empty());
    assert_eq!(find(&ix, "delivered"), ["t3"]);
    assert!(find(&ix, "lunch").is_empty());
    assert_eq!(ix.len(), 4);
}

#[test]
fn an_empty_query_lists_everything_visible() {
    let ix = fixture();
    assert_eq!(
        find(&ix, "").len(),
        3,
        "t1, t2, t3; the spam thread is hidden"
    );
    assert_eq!(find(&ix, "!!!").len(), 3, "punctuation alone asks nothing");
}

#[test]
fn notes_are_found_by_the_operator_and_by_plain_search() {
    let ix = fixture();
    assert_eq!(find(&ix, "note:marta"), ["t1"]);
    assert_eq!(find(&ix, "note:\"call marta\""), ["t1"]);
    assert_eq!(find(&ix, "finance"), ["t1"]);
    // Operators on the note never match the subject or body of another thread.
    assert!(find(&ix, "note:lunch").is_empty());
}
