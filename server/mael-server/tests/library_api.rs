mod common;

use std::time::Instant;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::TestApp;
use mael_proto::{AccountStatus, Provider};
use mael_store::accounts::{upsert_account, upsert_identity, AccountRecord};
use serde_json::{json, Value};

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.40").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(match body {
            Some(v) => Body::from(v.to_string()),
            None => Body::empty(),
        })
        .unwrap()
}

async fn user_id(app: &TestApp) -> String {
    mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap()
}

async fn seed_account(app: &TestApp, user: &str, id: &str, email: &str) {
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    upsert_account(
        &mut conn,
        &AccountRecord {
            id: id.into(),
            user_id: user.into(),
            name: email.into(),
            email: email.into(),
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
            id: mael_proto::IdentityId::new(format!("{id}-main")),
            account_id: mael_proto::AccountId::new(id),
            name: "Me".into(),
            email: email.into(),
            is_default: true,
            kind: Default::default(),
            signature_new: None,
            signature_reply: None,
            hidden: false,
        },
    )
    .await
    .unwrap();
}

async fn add_message(app: &TestApp, user: &str, n: i64, from: &str, to: &str, date: i64) {
    mael_store::sqlx::query(
        "INSERT INTO message (id, user_id, account_id, thread_id, from_addrs, to_addrs, date, subject)
         VALUES (?1, ?2, 'a1', ?3, ?4, ?5, ?6, 'Hi')",
    )
    .bind(format!("m{n}"))
    .bind(user)
    .bind(format!("t{n}"))
    .bind(json!([{"name": null, "email": from}]).to_string())
    .bind(json!([{"name": null, "email": to}]).to_string())
    .bind(date)
    .execute(app.state.store.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn signatures_sync_and_deleting_one_clears_identity_defaults() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed_account(&app, &user, "a1", "me@example.com").await;

    let (s, v) = app
        .json(authed(
            "PUT",
            "/api/v1/signatures/sig1",
            &t,
            Some(json!({"id": "ignored", "name": "Work", "html": "<table><tr><td>Me</td></tr></table>"})),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["id"], "sig1");
    let (_, v) = app
        .json(authed("GET", "/api/v1/signatures", &t, None))
        .await;
    assert_eq!(v.as_array().unwrap().len(), 1);

    let (s, v) = app
        .json(authed(
            "PATCH",
            "/api/v1/identities/a1-main",
            &t,
            Some(json!({"signature_new": "sig1", "signature_reply": "sig1"})),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["signature_new"], "sig1");
    let (s, _) = app
        .json(authed(
            "PATCH",
            "/api/v1/identities/a1-main",
            &t,
            Some(json!({"signature_new": "nope"})),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST, "unknown signatures are refused");

    // Every device sees it through the changes feed.
    let (_, ch) = app
        .json(authed("GET", "/api/v1/changes?since=0", &t, None))
        .await;
    assert_eq!(ch["upserts"]["signatures"][0]["name"], "Work");
    assert_eq!(ch["upserts"]["identities"][0]["signature_new"], "sig1");

    let (s, _) = app
        .json(authed("DELETE", "/api/v1/signatures/sig1", &t, None))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, v) = app
        .json(authed("GET", "/api/v1/identities", &t, None))
        .await;
    assert!(v[0]["signature_new"].is_null(), "{v}");
    let (_, ch) = app
        .json(authed("GET", "/api/v1/changes?since=0", &t, None))
        .await;
    assert_eq!(ch["deletes"]["signatures"][0], "sig1");
}

#[tokio::test]
async fn templates_and_views_round_trip_through_the_api_and_changes_feed() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let (s, v) = app
        .json(authed(
            "PUT",
            "/api/v1/templates/tpl1",
            &t,
            Some(json!({"id":"x","name":"Intro","subject":"Hello {first_name}","html":"<p>Hi {first_name}</p>"})),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (s, v) = app
        .json(authed(
            "PUT",
            "/api/v1/views/v1",
            &t,
            Some(
                json!({"id":"x","name":"VIPs","icon":"star","filter":"from:ann is:unread",
                        "group_by":"sender","sort":"unread_first","position":2}),
            ),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, v) = app.json(authed("GET", "/api/v1/views", &t, None)).await;
    assert_eq!(v[0]["group_by"], "sender");
    assert_eq!(v[0]["filter"], "from:ann is:unread");
    let (s, _) = app
        .json(authed(
            "PUT",
            "/api/v1/views/bad%20id",
            &t,
            Some(json!({"id":"x","name":"x","icon":null,"filter":"","group_by":"none","sort":"date_desc","position":0})),
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (_, ch) = app
        .json(authed("GET", "/api/v1/changes?since=0", &t, None))
        .await;
    assert_eq!(
        ch["upserts"]["templates"][0]["subject"],
        "Hello {first_name}"
    );
    assert_eq!(ch["upserts"]["views"][0]["name"], "VIPs");
    let (s, _) = app
        .json(authed("DELETE", "/api/v1/views/v1", &t, None))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = app
        .json(authed("DELETE", "/api/v1/views/v1", &t, None))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn manual_aliases_can_be_added_made_default_and_removed() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed_account(&app, &user, "a1", "me@example.com").await;

    let (s, v) = app
        .json(authed(
            "POST",
            "/api/v1/accounts/a1/identities",
            &t,
            Some(json!({"name":"Shop","email":"shop@example.com"})),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["kind"], "manual");
    let alias = v["id"].as_str().unwrap().to_owned();
    for bad in ["nope", "a b@x.test", "a@b"] {
        let (s, _) = app
            .json(authed(
                "POST",
                "/api/v1/accounts/a1/identities",
                &t,
                Some(json!({"name":"x","email":bad})),
            ))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{bad}");
    }
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/accounts/a1/identities",
            &t,
            Some(json!({"name":"x","email":"SHOP@example.com"})),
        ))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "same address twice");

    let (s, v) = app
        .json(authed(
            "PATCH",
            &format!("/api/v1/identities/{alias}"),
            &t,
            Some(json!({"is_default": true})),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let (_, list) = app
        .json(authed("GET", "/api/v1/identities", &t, None))
        .await;
    let defaults: Vec<&Value> = list
        .as_array()
        .unwrap()
        .iter()
        .filter(|i| i["is_default"] == true)
        .collect();
    assert_eq!(defaults.len(), 1, "one default per account: {list}");
    assert_eq!(defaults[0]["email"], "shop@example.com");

    let (s, _) = app
        .json(authed("DELETE", "/api/v1/identities/a1-main", &t, None))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "the account's own address stays");
    let (s, _) = app
        .json(authed(
            "DELETE",
            &format!("/api/v1/identities/{alias}"),
            &t,
            None,
        ))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (_, list) = app
        .json(authed("GET", "/api/v1/identities", &t, None))
        .await;
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(
        list[0]["is_default"], true,
        "the main address is default again"
    );
}

#[tokio::test]
async fn contacts_rank_by_what_you_write_and_the_sidebar_lists_history() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed_account(&app, &user, "a1", "me@example.com").await;
    let now = 1_733_220_000_000i64;
    let mut n = 0;
    // Ann is written to often; Alex only writes in; a newsletter writes in a lot.
    for _ in 0..6 {
        n += 1;
        add_message(
            &app,
            &user,
            n,
            "me@example.com",
            "ann@x.test",
            now - n * 1000,
        )
        .await;
    }
    for _ in 0..2 {
        n += 1;
        add_message(
            &app,
            &user,
            n,
            "alex@x.test",
            "me@example.com",
            now - n * 1000,
        )
        .await;
    }
    for _ in 0..30 {
        n += 1;
        add_message(
            &app,
            &user,
            n,
            "noreply@shop.test",
            "me@example.com",
            now - n * 1000,
        )
        .await;
    }
    mael_store::sqlx::query(
        "INSERT INTO thread (id, user_id, account_id, subject, last_date) VALUES ('t1', ?1, 'a1', 'Lunch', ?2)",
    )
    .bind(&user)
    .bind(now)
    .execute(app.state.store.pool())
    .await
    .unwrap();
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    mael_store::contacts::rebuild(&mut conn, &user, now)
        .await
        .unwrap();
    drop(conn);

    let (s, v) = app
        .json(authed("GET", "/api/v1/contacts/suggest?q=a", &t, None))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    let emails: Vec<&str> = v["suggestions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["email"].as_str().unwrap())
        .collect();
    assert_eq!(
        emails,
        ["ann@x.test", "alex@x.test"],
        "most written-to first; noreply is skipped"
    );

    let (_, v) = app
        .json(authed("GET", "/api/v1/contacts/suggest?q=ALE", &t, None))
        .await;
    assert_eq!(v["suggestions"].as_array().unwrap().len(), 1);
    let (_, v) = app
        .json(authed("GET", "/api/v1/contacts/suggest?q=%25", &t, None))
        .await;
    assert!(
        v["suggestions"].as_array().unwrap().is_empty(),
        "wildcards are literal"
    );

    let (s, v) = app
        .json(authed(
            "GET",
            "/api/v1/contacts/summary?email=ann%40x.test",
            &t,
            None,
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{v}");
    assert_eq!(v["sent"], 6);
    assert_eq!(v["received"], 0);
    let (s, _) = app
        .json(authed(
            "GET",
            "/api/v1/contacts/summary?email=a%22%20OR%201",
            &t,
            None,
        ))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn suggest_stays_fast_with_tens_of_thousands_of_contacts() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    let mut tx = app.state.store.begin().await.unwrap();
    for i in 0..30_000 {
        mael_store::sqlx::query(
            "INSERT INTO contact (id, user_id, email, name, score) VALUES (?1, ?2, ?3, ?4, ?5)",
        )
        .bind(format!("c{i}"))
        .bind(&user)
        .bind(format!("person{i}@example.test"))
        .bind(format!("Person Number{i}"))
        .bind((i % 997) as f64)
        .execute(&mut *tx)
        .await
        .unwrap();
    }
    tx.commit().await.unwrap();
    // Warm up, then measure the typical case of two typed letters.
    app.json(authed("GET", "/api/v1/contacts/suggest?q=pe", &t, None))
        .await;
    let start = Instant::now();
    let runs = 20;
    for _ in 0..runs {
        let (s, v) = app
            .json(authed("GET", "/api/v1/contacts/suggest?q=nu", &t, None))
            .await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!(v["suggestions"].as_array().unwrap().len(), 8);
    }
    let per = start.elapsed() / runs;
    println!("suggest over 30k contacts: {per:?} per request");
    assert!(per.as_millis() < 30, "{per:?}");
}

#[tokio::test]
async fn an_alias_can_be_hidden_but_the_default_cannot() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let user = user_id(&app).await;
    seed_account(&app, &user, "a1", "me@example.com").await;
    let (_, v) = app
        .json(authed(
            "POST",
            "/api/v1/accounts/a1/identities",
            &t,
            Some(json!({"name":"Shop","email":"shop@example.com"})),
        ))
        .await;
    let alias = v["id"].as_str().unwrap().to_owned();
    let hide = |id: String, on: bool| {
        authed(
            "PATCH",
            &format!("/api/v1/identities/{id}"),
            &t,
            Some(json!({ "hidden": on })),
        )
    };
    let (s, out) = app.json(hide(alias.clone(), true)).await;
    assert_eq!(s, StatusCode::OK, "{out}");
    assert_eq!(out["hidden"], true);
    let (_, list) = app
        .json(authed("GET", "/api/v1/identities", &t, None))
        .await;
    assert!(list.as_array().unwrap().iter().any(|i| i["hidden"] == true));
    // The default address always stays in the list.
    let default = list
        .as_array()
        .unwrap()
        .iter()
        .find(|i| i["is_default"] == true)
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let (_, out) = app.json(hide(default, true)).await;
    assert_eq!(out["hidden"], false);
    // Showing it again.
    let (_, out) = app.json(hide(alias, false)).await;
    assert_eq!(out["hidden"], false);
}
