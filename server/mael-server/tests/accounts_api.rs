mod common;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{get, post_json, TestApp};
use serde_json::{json, Value};

fn imap_body(email: &str) -> Value {
    json!({
        "provider": "imap",
        "name": "Work",
        "email": email,
        "imap": {
            "imap_host": "imap.example.com", "imap_port": 993, "imap_security": "tls",
            "smtp_host": "smtp.example.com", "smtp_port": 465, "smtp_security": "tls",
            "username": email, "password": "hunter2-secret"
        }
    })
}

fn authed(method: &str, uri: &str, token: &str, body: Option<Value>) -> Request<Body> {
    let b = Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json");
    b.body(match body {
        Some(v) => Body::from(v.to_string()),
        None => Body::empty(),
    })
    .unwrap()
}

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.20").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn requires_authentication() {
    let app = TestApp::new().await;
    let (s, _) = app.json(get("/api/v1/accounts", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app
        .json(post_json("/api/v1/accounts", imap_body("a@b.c"), None))
        .await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn create_list_patch_delete() {
    let app = TestApp::new().await;
    let t = token(&app).await;

    let (s, acc) = app
        .json(authed(
            "POST",
            "/api/v1/accounts",
            &t,
            Some(imap_body("me@work.test")),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{acc}");
    assert_eq!(acc["provider"], "imap");
    assert_eq!(acc["color"], 1);
    assert!(
        !acc.to_string().contains("hunter2"),
        "credentials must not be returned"
    );
    let id = acc["id"].as_str().unwrap().to_owned();

    // Second account gets the next free colour.
    let (_, acc2) = app
        .json(authed(
            "POST",
            "/api/v1/accounts",
            &t,
            Some(imap_body("me@home.test")),
        ))
        .await;
    assert_eq!(acc2["color"], 2);

    let (s, list) = app.json(get("/api/v1/accounts", Some(&t))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(list.as_array().unwrap().len(), 2);

    // A default identity exists, the password is stored sealed and absent from the config.
    let ident: i64 = mael_store::sqlx::query_scalar(
        "SELECT COUNT(*) FROM identity WHERE account_id = ?1 AND is_default = 1",
    )
    .bind(&id)
    .fetch_one(app.state.store.pool())
    .await
    .unwrap();
    assert_eq!(ident, 1);
    let sealed: Vec<u8> =
        mael_store::sqlx::query_scalar("SELECT sealed FROM account_secret WHERE account_id = ?1")
            .bind(&id)
            .fetch_one(app.state.store.pool())
            .await
            .unwrap();
    assert!(!String::from_utf8_lossy(&sealed).contains("hunter2"));
    let config: String = mael_store::sqlx::query_scalar("SELECT config FROM account WHERE id = ?1")
        .bind(&id)
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    assert!(!config.contains("hunter2"));
    assert!(config.contains("imap.example.com"));

    let (s, p) = app
        .json(authed(
            "PATCH",
            &format!("/api/v1/accounts/{id}"),
            &t,
            Some(json!({"name": "Renamed", "color": 5})),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{p}");
    assert_eq!(p["name"], "Renamed");
    assert_eq!(p["color"], 5);

    let (s, _) = app
        .json(authed(
            "DELETE",
            &format!("/api/v1/accounts/{id}"),
            &t,
            None,
        ))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = app
        .json(get(&format!("/api/v1/accounts/{id}"), Some(&t)))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    assert!(!app.state.supervisor.running().contains(&id));
    for table in ["identity", "account_secret"] {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE account_id = ?1");
        let n: i64 = mael_store::sqlx::query_scalar(mael_store::sqlx::AssertSqlSafe(sql))
            .bind(&id)
            .fetch_one(app.state.store.pool())
            .await
            .unwrap();
        assert_eq!(n, 0, "{table}");
    }
    let (_, list) = app.json(get("/api/v1/accounts", Some(&t))).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn rejects_bad_input() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let post = |b: Value| authed("POST", "/api/v1/accounts", &t, Some(b));

    let mut gmail = imap_body("a@b.c");
    gmail["provider"] = json!("gmail");
    let (s, e) = app.json(post(gmail)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    assert_eq!(e["code"], "unsupported_provider");

    let mut no_imap = imap_body("a@b.c");
    no_imap["imap"] = Value::Null;
    assert_eq!(app.json(post(no_imap)).await.0, StatusCode::BAD_REQUEST);

    assert_eq!(
        app.json(post(imap_body("not-an-email"))).await.0,
        StatusCode::BAD_REQUEST
    );

    let mut plain = imap_body("a@b.c");
    plain["imap"]["imap_security"] = json!("plain");
    assert_eq!(app.json(post(plain)).await.0, StatusCode::BAD_REQUEST);

    let mut local = imap_body("a@b.c");
    local["imap"]["imap_host"] = json!("127.0.0.1");
    local["imap"]["imap_security"] = json!("plain");
    assert_eq!(app.json(post(local)).await.0, StatusCode::CREATED);

    let mut colour = imap_body("c@d.e");
    colour["color"] = json!(13);
    assert_eq!(app.json(post(colour)).await.0, StatusCode::BAD_REQUEST);

    // Duplicate address.
    assert_eq!(
        app.json(post(imap_body("a@b.c"))).await.0,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn label_and_sender_name_are_separate_and_twelve_colours_exist() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let mut body = imap_body("me@work.test");
    body["name"] = json!("Work");
    body["sender_name"] = json!("Ana Silva");
    body["color"] = json!(12);
    let (s, acc) = app
        .json(authed("POST", "/api/v1/accounts", &t, Some(body)))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{acc}");
    assert_eq!(acc["name"], "Work");
    assert_eq!(acc["color"], 12);
    let (_, ids) = app
        .json(authed("GET", "/api/v1/identities", &t, None))
        .await;
    assert_eq!(ids[0]["name"], "Ana Silva", "{ids}");
}

#[tokio::test]
async fn accounts_can_be_put_in_the_persons_own_order() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let mut ids = Vec::new();
    for (n, email) in ["a@x.test", "b@x.test", "c@x.test"].iter().enumerate() {
        let mut body = imap_body(email);
        body["name"] = json!(format!("Acc{n}"));
        let (s, acc) = app
            .json(authed("POST", "/api/v1/accounts", &t, Some(body)))
            .await;
        assert_eq!(s, StatusCode::CREATED, "{acc}");
        ids.push(acc["id"].as_str().unwrap().to_owned());
    }
    let (_, list) = app.json(authed("GET", "/api/v1/accounts", &t, None)).await;
    let order = |l: &serde_json::Value| -> Vec<String> {
        l.as_array()
            .unwrap()
            .iter()
            .map(|a| a["id"].as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(order(&list), ids, "new accounts go last");
    let want = vec![ids[2].clone(), ids[0].clone(), ids[1].clone()];
    let (s, out) = app
        .json(authed(
            "PUT",
            "/api/v1/accounts/order",
            &t,
            Some(json!({ "ids": want })),
        ))
        .await;
    assert_eq!(s, StatusCode::OK, "{out}");
    assert_eq!(order(&out), want);
    let (_, list) = app.json(authed("GET", "/api/v1/accounts", &t, None)).await;
    assert_eq!(order(&list), want);
    assert_eq!(list[0]["position"], 0);
}
