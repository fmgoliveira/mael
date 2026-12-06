mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use mael_store::messages::remove_placement;
use mael_store::threads::set_pinned;
use serde_json::{json, Value};

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.50").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn get(uri: &str, token: &str) -> Request<Body> {
    Request::builder()
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .body(Body::empty())
        .unwrap()
}

async fn user_id(app: &TestApp) -> String {
    mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap()
}

async fn seed(app: &TestApp, user: &str) {
    let pool = app.state.store.pool();
    let mut conn = pool.acquire().await.unwrap();
    upsert_account(
        &mut conn,
        &AccountRecord {
            id: "a1".into(),
            user_id: user.into(),
            name: "Me".into(),
            email: "me@example.com".into(),
            provider: Provider::Imap,
            color: 1,
            config: json!({}),
            status: AccountStatus::Ok,
            status_detail: None,
            created_at: 1,
            position: 0,
        },
    )
    .await
    .unwrap();
    upsert_identity(
        &mut conn,
        user,
        &mael_proto::Identity {
            id: mael_proto::IdentityId::new("i1"),
            account_id: mael_proto::AccountId::new("a1"),
            name: "Me".into(),
            email: "me@example.com".into(),
            is_default: true,
            kind: Default::default(),
            signature_new: None,
            signature_reply: None,
            hidden: false,
        },
    )
    .await
    .unwrap();
    for (id, role, name) in [
        ("mb-inbox", "inbox", "Inbox"),
        ("mb-trash", "trash", "Trash"),
    ] {
        mael_store::sqlx::query(
            "INSERT INTO mailbox (id, user_id, account_id, name, role, remote_id) VALUES (?1, ?2, 'a1', ?3, ?4, ?1)",
        )
        .bind(id)
        .bind(user)
        .bind(name)
        .bind(role)
        .execute(pool)
        .await
        .unwrap();
    }
    let rows = [
        (
            "m1",
            "t1",
            "Q1 budget plan",
            "ann@acme.test",
            1_733_200_000_000i64,
            false,
        ),
        (
            "m2",
            "t2",
            "Lunch on Friday",
            "bob@other.test",
            1_733_300_000_000,
            true,
        ),
        (
            "m3",
            "t3",
            "Budget approved",
            "cy@acme.test",
            1_733_400_000_000,
            true,
        ),
    ];
    for (m, t, subject, from, date, seen) in rows {
        mael_store::sqlx::query(
            "INSERT INTO thread (id, user_id, account_id, subject, last_date, category, message_count)
             VALUES (?1, ?2, 'a1', ?3, ?4, 'people', 1)",
        )
        .bind(t)
        .bind(user)
        .bind(subject)
        .bind(date)
        .execute(pool)
        .await
        .unwrap();
        mael_store::sqlx::query(
            "INSERT INTO message (id, user_id, account_id, thread_id, subject, from_addrs, to_addrs, date, seen, snippet)
             VALUES (?1, ?2, 'a1', ?3, ?4, ?5, '[]', ?6, ?7, 'text')",
        )
        .bind(m)
        .bind(user)
        .bind(t)
        .bind(subject)
        .bind(json!([{"name": null, "email": from}]).to_string())
        .bind(date)
        .bind(seen)
        .execute(pool)
        .await
        .unwrap();
        mael_store::sqlx::query(
            "INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id) VALUES (?1, 'mb-inbox', ?2, ?1)",
        )
        .bind(m)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn q(app: &TestApp, t: &str, query: &str) -> Vec<String> {
    let enc: String = query
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect();
    let (s, v) = app.json(get(&format!("/api/v1/search?q={enc}"), t)).await;
    assert_eq!(s, StatusCode::OK, "{v}");
    v["threads"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["id"].as_str().unwrap().to_owned())
        .collect()
}

#[tokio::test]
async fn search_follows_the_database_through_incremental_indexing() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed(&app, &user).await;
    assert_eq!(app.state.indexer.rebuild().await.unwrap(), 3);

    assert_eq!(q(&app, &t, "budget").await, ["t3", "t1"]);
    assert_eq!(q(&app, &t, "from:acme is:unread").await, ["t1"]);
    assert_eq!(q(&app, &t, "in:inbox").await.len(), 3);

    // Pinning changes the thread, not the message: the indexer must still notice.
    {
        let mut c = app.state.store.pool().acquire().await.unwrap();
        set_pinned(&mut c, &user, "t2", true, 5).await.unwrap();
    }
    assert!(app.state.indexer.catch_up().await.unwrap() >= 1);
    assert_eq!(q(&app, &t, "is:pinned").await, ["t2"]);

    // Moving a message to the trash hides it from default searches.
    {
        let mut c = app.state.store.pool().acquire().await.unwrap();
        mael_store::sqlx::query(
            "INSERT INTO message_mailbox (message_id, mailbox_id, user_id, remote_id) VALUES ('m3', 'mb-trash', ?1, 'x')",
        )
        .bind(&user)
        .execute(&mut *c)
        .await
        .unwrap();
        remove_placement(&mut c, &user, "m3", "mb-inbox")
            .await
            .unwrap();
        mael_store::sqlx::query("UPDATE message SET modseq = (SELECT value FROM counter WHERE name='modseq') + 1 WHERE id = 'm3'")
            .execute(&mut *c)
            .await
            .unwrap();
        mael_store::sqlx::query("UPDATE counter SET value = value + 1 WHERE name = 'modseq'")
            .execute(&mut *c)
            .await
            .unwrap();
        mael_store::sqlx::query("INSERT OR REPLACE INTO change_log (entity, id, user_id, modseq, deleted) VALUES ('message', 'm3', ?1, (SELECT value FROM counter WHERE name='modseq'), 0)")
            .bind(&user)
            .execute(&mut *c)
            .await
            .unwrap();
    }
    app.state.indexer.catch_up().await.unwrap();
    assert_eq!(q(&app, &t, "budget").await, ["t1"]);
    assert_eq!(q(&app, &t, "in:trash").await, ["t3"]);
}

#[tokio::test]
async fn search_is_paged_validated_and_private() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed(&app, &user).await;
    app.state.indexer.rebuild().await.unwrap();

    let (_, v) = app.json(get("/api/v1/search?q=&limit=2", &t)).await;
    assert_eq!(v["threads"].as_array().unwrap().len(), 2);
    let cursor = v["next_cursor"].as_str().unwrap().to_owned();
    let (_, v2) = app
        .json(get(
            &format!("/api/v1/search?q=&limit=2&cursor={cursor}"),
            &t,
        ))
        .await;
    assert_eq!(v2["threads"].as_array().unwrap().len(), 1);
    assert!(v2["next_cursor"].is_null());

    let (s, _) = app.json(get("/api/v1/search?q=x&cursor=abc", &t)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = app
        .send(
            Request::builder()
                .uri("/api/v1/search?q=x")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn a_saved_view_filter_is_just_a_search() {
    // Views reuse the search grammar: the filter a view stores returns what the view shows.
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed(&app, &user).await;
    app.state.indexer.rebuild().await.unwrap();
    let filter = "from:acme -is:read";
    assert_eq!(q(&app, &t, filter).await, ["t1"]);
    // A new matching message shows up after the next indexing pass: "live" views refetch on
    // every change announcement.
    mael_store::sqlx::query(
        "INSERT INTO thread (id, user_id, account_id, subject, last_date, category, message_count)
         VALUES ('t9', ?1, 'a1', 'New offer', 1733500000000, 'people', 1)",
    )
    .bind(&user)
    .execute(app.state.store.pool())
    .await
    .unwrap();
    mael_store::sqlx::query(
        "INSERT INTO message (id, user_id, account_id, thread_id, subject, from_addrs, to_addrs, date, seen)
         VALUES ('m9', ?1, 'a1', 't9', 'New offer', ?2, '[]', 1733500000000, 0)",
    )
    .bind(&user)
    .bind(json!([{"name": null, "email": "dee@acme.test"}]).to_string())
    .execute(app.state.store.pool())
    .await
    .unwrap();
    app.state.indexer.rebuild().await.unwrap();
    assert_eq!(q(&app, &t, filter).await, ["t9", "t1"]);
    let _: Value = json!(null);
}
