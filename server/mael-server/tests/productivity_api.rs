mod common;

use axum::http::{Request, StatusCode};
use common::{get, TestApp};
use serde_json::{json, Value};

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.40").await;
    assert_eq!(s, StatusCode::OK);
    t["access_token"].as_str().unwrap().to_owned()
}

fn send(method: &str, uri: &str, token: &str, body: Value) -> Request<axum::body::Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/json")
        .body(axum::body::Body::from(body.to_string()))
        .unwrap()
}

fn rule(id: &str, name: &str) -> Value {
    json!({
        "id": id, "name": name, "enabled": true, "match_any": false,
        "conditions": [{"field": "from", "value": "shop.example"}],
        "actions": [{"action": "mark_read"}],
        "position": 99,
    })
}

#[tokio::test]
async fn rules_need_a_token() {
    let app = TestApp::new().await;
    let (s, _) = app.json(get("/api/v1/rules", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
    let (s, _) = app.json(get("/api/v1/scheduled", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn rules_can_be_created_listed_reordered_and_deleted() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    for (id, name) in [("a", "First"), ("b", "Second")] {
        let (s, body) = app
            .json(send(
                "PUT",
                &format!("/api/v1/rules/{id}"),
                &t,
                rule(id, name),
            ))
            .await;
        assert_eq!(s, StatusCode::OK, "{body}");
    }
    let (_, list) = app.json(get("/api/v1/rules", Some(&t))).await;
    let ids: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["id"].as_str().unwrap())
        .collect();
    // The server decides the position: new rules go last whatever the client says.
    assert_eq!(ids, ["a", "b"]);

    let (s, _) = app
        .json(send(
            "POST",
            "/api/v1/rules/order",
            &t,
            json!({"ids": ["b", "a"]}),
        ))
        .await;
    assert!(s.is_success());
    let (_, list) = app.json(get("/api/v1/rules", Some(&t))).await;
    assert_eq!(list[0]["id"], "b");

    let (s, _) = app
        .json(send("DELETE", "/api/v1/rules/b", &t, json!(null)))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let (s, _) = app
        .json(send("DELETE", "/api/v1/rules/b", &t, json!(null)))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (_, list) = app.json(get("/api/v1/rules", Some(&t))).await;
    assert_eq!(list.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn bad_rules_are_refused() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    // Path and body disagree.
    let (s, _) = app
        .json(send("PUT", "/api/v1/rules/x", &t, rule("y", "n")))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // Empty name.
    let (s, _) = app
        .json(send("PUT", "/api/v1/rules/x", &t, rule("x", " ")))
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    // A folder that is not the user's.
    let mut r = rule("x", "n");
    r["actions"] = json!([{"action": "move", "mailbox_id": "nope"}]);
    let (s, _) = app.json(send("PUT", "/api/v1/rules/x", &t, r)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn testing_a_rule_counts_matches_and_scheduled_starts_empty() {
    let app = TestApp::new().await;
    let t = token(&app).await;
    let (s, body) = app
        .json(send("POST", "/api/v1/rules/test", &t, rule("x", "n")))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body["matches"], 0);
    let (s, body) = app.json(get("/api/v1/scheduled", Some(&t))).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, json!([]));
}
