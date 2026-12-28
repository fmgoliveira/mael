use mael_desktop_cache::Cache;
use serde_json::{json, Value};

async fn open() -> (Cache, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let c = Cache::open(&dir.path().join("c.db")).await.unwrap();
    (c, dir)
}

fn parse(s: String) -> Value {
    serde_json::from_str(&s).unwrap()
}

fn changes(state: i64) -> Value {
    json!({
        "state": state,
        "upserts": {
            "accounts": [{"id": "a1"}], "identities": [], "mailboxes": [{"id": "m1"}],
            "threads": [{"id": "t1", "subject": "hi"}],
            "messages": [
                {"id": "x2", "thread_id": "t1", "headers": {"date": 20}},
                {"id": "x1", "thread_id": "t1", "headers": {"date": 10}},
                {"id": "y1", "thread_id": "t2", "headers": {"date": 5}},
            ],
        },
        "deletes": {"accounts": [], "identities": [], "mailboxes": [], "threads": [], "messages": []},
    })
}

#[tokio::test]
async fn empty_cache_loads_a_zero_snapshot() {
    let (c, _d) = open().await;
    let s = parse(c.load().await.unwrap());
    assert_eq!(s["state"], 0);
    for k in [
        "accounts",
        "identities",
        "mailboxes",
        "threads",
        "drafts",
        "ops",
    ] {
        assert_eq!(s[k], json!([]), "{k}");
    }
}

#[tokio::test]
async fn changes_are_applied_and_read_back_in_order() {
    let (c, _d) = open().await;
    c.apply_changes(&changes(7)).await.unwrap();
    let s = parse(c.load().await.unwrap());
    assert_eq!(s["state"], 7);
    assert_eq!(s["threads"][0]["subject"], "hi");
    let m = parse(c.messages_of("t1").await.unwrap());
    let ids: Vec<_> = m
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["x1", "x2"], "oldest first, only this thread");
}

#[tokio::test]
async fn deletes_remove_rows_and_their_bodies() {
    let (c, _d) = open().await;
    c.apply_changes(&changes(1)).await.unwrap();
    c.put_body("x1", &json!({"html": "<p>a</p>"}), i64::MAX)
        .await
        .unwrap();
    let mut del = changes(2);
    del["upserts"] =
        json!({"accounts": [], "identities": [], "mailboxes": [], "threads": [], "messages": []});
    del["deletes"]["messages"] = json!(["x1"]);
    c.apply_changes(&del).await.unwrap();
    assert_eq!(
        parse(c.messages_of("t1").await.unwrap())
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert!(c.get_body("x1").await.unwrap().is_none());
}

#[tokio::test]
async fn data_survives_reopening() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("c.db");
    {
        let c = Cache::open(&path).await.unwrap();
        c.apply_changes(&changes(3)).await.unwrap();
        c.set_meta("k", &json!({"a": 1})).await.unwrap();
    }
    let c = Cache::open(&path).await.unwrap();
    assert_eq!(parse(c.load().await.unwrap())["state"], 3);
    assert_eq!(c.get_meta("k").await.unwrap().as_deref(), Some("{\"a\":1}"));
    assert_eq!(c.get_meta("nope").await.unwrap(), None);
}

#[tokio::test]
async fn drafts_replace_keeps_the_protected_ones() {
    let (c, _d) = open().await;
    c.put_draft(&json!({"id": "d1", "body": "local edit"}))
        .await
        .unwrap();
    c.put_draft(&json!({"id": "d2"})).await.unwrap();
    c.replace_drafts(
        &[json!({"id": "d1", "body": "server"}), json!({"id": "d3"})],
        &["d1".into()],
    )
    .await
    .unwrap();
    let s = parse(c.load().await.unwrap());
    let drafts = s["drafts"].as_array().unwrap();
    let ids: Vec<_> = drafts.iter().map(|d| d["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["d1", "d3"], "d2 dropped, d1 kept as is");
    assert_eq!(drafts[0]["body"], "local edit");
    c.delete_draft("d3").await.unwrap();
    assert_eq!(
        parse(c.load().await.unwrap())["drafts"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn ops_come_back_oldest_first_and_can_be_deleted() {
    let (c, _d) = open().await;
    c.put_op(&json!({"id": "b", "createdAt": 2})).await.unwrap();
    c.put_op(&json!({"id": "a", "createdAt": 1})).await.unwrap();
    let ids = |v: Value| {
        v.as_array()
            .unwrap()
            .iter()
            .map(|o| o["id"].as_str().unwrap().to_owned())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(parse(c.list_ops().await.unwrap())), ["a", "b"]);
    c.delete_ops(&["a".into()]).await.unwrap();
    assert_eq!(ids(parse(c.list_ops().await.unwrap())), ["b"]);
}

#[tokio::test]
async fn reset_synced_keeps_drafts_and_ops_but_clear_drops_all() {
    let (c, _d) = open().await;
    c.apply_changes(&changes(9)).await.unwrap();
    c.put_draft(&json!({"id": "d1"})).await.unwrap();
    c.put_op(&json!({"id": "o1", "createdAt": 1}))
        .await
        .unwrap();
    c.put_body("x1", &json!({}), i64::MAX).await.unwrap();
    c.reset_synced().await.unwrap();
    let s = parse(c.load().await.unwrap());
    assert_eq!(s["state"], 0);
    assert_eq!(s["threads"], json!([]));
    assert_eq!(s["drafts"].as_array().unwrap().len(), 1);
    assert_eq!(s["ops"].as_array().unwrap().len(), 1);
    assert_eq!(c.body_bytes().await.unwrap(), 0);
    c.clear().await.unwrap();
    let s = parse(c.load().await.unwrap());
    assert_eq!(s["drafts"], json!([]));
}

#[tokio::test]
async fn bodies_evict_least_recently_used_first() {
    let (c, _d) = open().await;
    let body = |n: usize| json!({"text": "x".repeat(n)});
    let one = serde_json::to_string(&body(100)).unwrap().len() as i64;
    let cap = one * 3;
    for id in ["a", "b", "c"] {
        assert_eq!(c.put_body(id, &body(100), cap).await.unwrap(), 0);
    }
    // Reading `a` makes `b` the oldest.
    assert!(c.get_body("a").await.unwrap().is_some());
    assert_eq!(c.put_body("d", &body(100), cap).await.unwrap(), 1);
    assert!(
        c.get_body("b").await.unwrap().is_none(),
        "b was least recently used"
    );
    for id in ["a", "c", "d"] {
        assert!(c.get_body(id).await.unwrap().is_some(), "{id}");
    }
    assert!(c.body_bytes().await.unwrap() <= cap);
}

#[tokio::test]
async fn lowering_the_cap_evicts_at_once_and_the_newest_survives() {
    let (c, _d) = open().await;
    for id in ["a", "b", "c"] {
        c.put_body(id, &json!({"text": "x".repeat(50)}), i64::MAX)
            .await
            .unwrap();
    }
    assert_eq!(c.set_cap(0).await.unwrap(), 2);
    assert!(
        c.get_body("c").await.unwrap().is_some(),
        "the newest is never evicted alone"
    );
    // A single body over budget is still kept.
    assert_eq!(
        c.put_body("big", &json!({"text": "y".repeat(500)}), 10)
            .await
            .unwrap(),
        1
    );
    assert!(c.get_body("big").await.unwrap().is_some());
}

#[tokio::test]
async fn rows_without_an_id_are_rejected_and_nothing_is_half_applied() {
    let (c, _d) = open().await;
    let mut bad = changes(5);
    bad["upserts"]["threads"] = json!([{"id": "t9"}, {"subject": "no id"}]);
    assert!(c.apply_changes(&bad).await.is_err());
    let s = parse(c.load().await.unwrap());
    assert_eq!(s["state"], 0);
    assert_eq!(s["accounts"], json!([]));
}

#[tokio::test]
async fn the_tray_badge_counts_unread_inbox_threads_only() {
    let (c, _d) = open().await;
    let t = |id: &str, unread: bool, screened: bool, labels: &[&str], wake: Value| json!({"id": id, "unread": unread, "screened": screened, "labels": labels, "wake_reason": wake});
    c.apply_changes(&json!({
        "state": 1,
        "upserts": {
            "accounts": [{"id": "a1", "email": "Me@Example.com"}],
            "identities": [{"id": "i1", "email": "alias@example.com"}],
            "mailboxes": [
                {"id": "inbox", "role": "inbox"},
                {"id": "arch", "role": "archive"},
            ],
            "threads": [
                t("counted", true, false, &["inbox"], Value::Null),
                t("read", false, false, &["inbox"], Value::Null),
                t("held", true, true, &["inbox"], Value::Null),
                t("archived", true, false, &["arch"], Value::Null),
                t("reminder", true, false, &["arch"], json!("reminder")),
                t("snooze", true, false, &["arch"], json!("snooze")),
            ],
        },
        "deletes": {},
    }))
    .await
    .unwrap();
    assert_eq!(c.unread_inbox_count().await.unwrap(), 2);
    let own = c.own_addresses().await.unwrap();
    assert!(own.contains("me@example.com") && own.contains("alias@example.com"));
    let found = c
        .threads_by_ids(&["counted".into(), "nope".into()])
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found["counted"]["unread"], true);
}
