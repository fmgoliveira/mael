mod common;

use std::sync::{Arc, Mutex};

use axum::body::Body;
use axum::http::{header, HeaderMap, Request, StatusCode};
use common::TestApp;
use http_body_util::BodyExt;
use serde_json::{json, Value};

const MB: u64 = 1024 * 1024;

async fn token(app: &TestApp) -> String {
    let (s, t) = app.login("198.51.100.50").await;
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

fn raw_upload(uri: &str, token: &str, body: Vec<u8>) -> Request<Body> {
    Request::builder()
        .method("POST")
        .uri(uri)
        .header("authorization", format!("Bearer {token}"))
        .header("content-type", "application/pdf")
        .body(Body::from(body))
        .unwrap()
}

fn public(token_path: &str, ip: &str, range: Option<&str>) -> Request<Body> {
    let mut b = Request::get(format!("/s/{token_path}")).header("x-forwarded-for", ip);
    if let Some(r) = range {
        b = b.header(header::RANGE, r);
    }
    b.body(Body::empty()).unwrap()
}

/// Uploads `data` and makes a link for it; returns (share id, token, upload id).
async fn share(
    app: &TestApp,
    t: &str,
    name: &str,
    data: &[u8],
    days: u32,
) -> (String, String, String) {
    let (s, up) = app
        .json(raw_upload(
            &format!("/api/v1/uploads?filename={name}"),
            t,
            data.to_vec(),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{up}");
    let (s, v) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            t,
            Some(json!({"upload_id": up["id"], "expires_in_days": days})),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let url = v["url"].as_str().unwrap();
    let token = url.strip_prefix("https://mail.example.test/s/").unwrap();
    assert_eq!(token.len(), 43, "256 bits in base64url");
    (
        v["id"].as_str().unwrap().to_owned(),
        token.to_owned(),
        up["id"].as_str().unwrap().to_owned(),
    )
}

async fn fetch(app: &TestApp, req: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let (s, res) = app.send(req).await;
    let h = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (s, h, body)
}

fn sorted(h: &HeaderMap) -> Vec<(String, String)> {
    let mut v: Vec<_> = h
        .iter()
        .filter(|(k, _)| *k != "x-request-id")
        .map(|(k, v)| (k.to_string(), v.to_str().unwrap().to_owned()))
        .collect();
    v.sort();
    v
}

#[tokio::test]
async fn a_link_downloads_the_file_with_hardened_headers() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let data: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
    let (_, tok, _) = share(&app, &t, "r%C3%A9sum%C3%A9%20%22x%22.html", &data, 14).await;

    // No bearer token: the link is the credential.
    let (s, h, body) = fetch(&app, public(&tok, "203.0.113.1", None)).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, data);
    assert_eq!(h[header::CONTENT_TYPE], "application/octet-stream");
    assert_eq!(h[header::CACHE_CONTROL], "no-store");
    assert_eq!(h["x-robots-tag"], "noindex, nofollow, noarchive");
    assert_eq!(h[header::X_CONTENT_TYPE_OPTIONS], "nosniff");
    assert_eq!(h[header::ACCEPT_RANGES], "bytes");
    assert_eq!(h[header::CONTENT_LENGTH], "5000");
    let cd = h[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(cd.starts_with("attachment; filename=\""), "{cd}");
    assert!(
        cd.contains("filename*=UTF-8''r%C3%A9sum%C3%A9%20x.html"),
        "{cd}"
    );

    // The list counts the download and shows no address.
    let (_, v) = app.json(authed("GET", "/api/v1/shares", &t, None)).await;
    assert_eq!(v["shares"][0]["downloads"], 1);
    assert_eq!(v["used"], 5000);
    assert_eq!(v["cap"], 20 * MB);
    assert!(v["shares"][0].get("url").is_none());
}

#[tokio::test]
async fn range_requests() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let data: Vec<u8> = (0..=255u8).cycle().take(1000).collect();
    let (_, tok, _) = share(&app, &t, "a.bin", &data, 7).await;

    let (s, h, body) = fetch(&app, public(&tok, "203.0.113.2", Some("bytes=100-199"))).await;
    assert_eq!(s, StatusCode::PARTIAL_CONTENT);
    assert_eq!(body, &data[100..200]);
    assert_eq!(h[header::CONTENT_RANGE], "bytes 100-199/1000");
    assert_eq!(h[header::CONTENT_LENGTH], "100");

    let (s, _, body) = fetch(&app, public(&tok, "203.0.113.2", Some("bytes=-10"))).await;
    assert_eq!(
        (s, body),
        (StatusCode::PARTIAL_CONTENT, data[990..].to_vec())
    );
    let (s, _, body) = fetch(&app, public(&tok, "203.0.113.2", Some("bytes=995-"))).await;
    assert_eq!(
        (s, body),
        (StatusCode::PARTIAL_CONTENT, data[995..].to_vec())
    );
    let (s, h, _) = fetch(&app, public(&tok, "203.0.113.2", Some("bytes=1000-"))).await;
    assert_eq!(s, StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(h[header::CONTENT_RANGE], "bytes */1000");
    // A ranged read in the middle is not a new download.
    let (_, v) = app.json(authed("GET", "/api/v1/shares", &t, None)).await;
    assert_eq!(v["shares"][0]["downloads"], 0);
    let (s, _, body) = fetch(&app, public(&tok, "203.0.113.2", Some("bytes=0-9"))).await;
    assert_eq!((s, body.len()), (StatusCode::PARTIAL_CONTENT, 10));
    let (_, v) = app.json(authed("GET", "/api/v1/shares", &t, None)).await;
    assert_eq!(v["shares"][0]["downloads"], 1);
}

#[tokio::test]
async fn unknown_expired_and_revoked_links_look_the_same() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let (_, expired, _) = share(&app, &t, "a.bin", b"aaa", 1).await;
    let (revoked_id, revoked, _) = share(&app, &t, "b.bin", b"bbb", 1).await;
    let (_, live, _) = share(&app, &t, "c.bin", b"ccc", 1).await;
    mael_store::sqlx::query("UPDATE shared_file SET expires_at = 1 WHERE filename = 'a.bin'")
        .execute(app.state.store.pool())
        .await
        .unwrap();
    let (s, _) = app
        .send(authed(
            "DELETE",
            &format!("/api/v1/shares/{revoked_id}"),
            &t,
            None,
        ))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);

    let unknown = "A".repeat(43);
    let answers = [
        fetch(&app, public(&expired, "203.0.113.3", None)).await,
        fetch(&app, public(&revoked, "203.0.113.3", None)).await,
        fetch(&app, public(&unknown, "203.0.113.3", None)).await,
        fetch(&app, public("short", "203.0.113.3", None)).await,
        fetch(&app, public("..%2F..%2Fetc%2Fpasswd", "203.0.113.3", None)).await,
    ];
    for (s, h, body) in &answers {
        assert_eq!(*s, StatusCode::NOT_FOUND);
        assert_eq!(sorted(h), sorted(&answers[0].1));
        assert_eq!(body, &answers[0].2);
    }
    assert_eq!(answers[0].1[header::CACHE_CONTROL], "no-store");
    // Next to them the live link still works, and a revoked link is not served again by a retry.
    assert_eq!(
        fetch(&app, public(&live, "203.0.113.4", None)).await.0,
        StatusCode::OK
    );
    assert_eq!(
        fetch(&app, public(&revoked, "203.0.113.4", None)).await.0,
        StatusCode::NOT_FOUND
    );
    // Revoking something that is not yours or does not exist.
    let (s, _) = app
        .send(authed("DELETE", "/api/v1/shares/nope", &t, None))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn guessing_tokens_is_rate_limited_per_address() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let (_, live, _) = share(&app, &t, "a.bin", b"aaa", 1).await;
    for i in 0..mael_server::shares::MISSES_PER_MINUTE {
        let guess = format!("{i:0>43}");
        let (s, _, _) = fetch(&app, public(&guess, "203.0.113.9", None)).await;
        assert_eq!(s, StatusCode::NOT_FOUND, "{i}");
    }
    let (s, h, _) = fetch(&app, public(&live, "203.0.113.9", None)).await;
    assert_eq!(
        s,
        StatusCode::TOO_MANY_REQUESTS,
        "even a right token waits once the guessing starts"
    );
    assert_eq!(h[header::RETRY_AFTER], "60");
    assert_eq!(
        fetch(&app, public(&live, "203.0.113.10", None)).await.0,
        StatusCode::OK
    );
}

#[tokio::test]
async fn limits_are_enforced_by_the_server() {
    let app = TestApp::with_shares(100, 150).await;
    let t = token(&app).await;
    let mk = |data: Vec<u8>| raw_upload("/api/v1/uploads?filename=f.bin", &t, data);
    let (_, big) = app.json(mk(vec![1; 120])).await;
    let (s, v) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            &t,
            Some(json!({"upload_id": big["id"], "expires_in_days": 7})),
        ))
        .await;
    assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "{v}");
    assert_eq!(v["code"], "too_large");

    let (_, a) = app.json(mk(vec![2; 90])).await;
    let (_, b) = app.json(mk(vec![3; 90])).await;
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            &t,
            Some(json!({"upload_id": a["id"], "expires_in_days": 7})),
        ))
        .await;
    assert_eq!(s, StatusCode::CREATED);
    let (s, v) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            &t,
            Some(json!({"upload_id": b["id"], "expires_in_days": 7})),
        ))
        .await;
    assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "the storage cap: {v}");
    assert!(v["message"].as_str().unwrap().contains("revoke"));

    // Expiry choices are fixed; other values, unknown uploads and a missing public URL are refused.
    for days in [0, 2, 365] {
        let (s, _) = app
            .json(authed(
                "POST",
                "/api/v1/shares",
                &t,
                Some(json!({"upload_id": b["id"], "expires_in_days": days})),
            ))
            .await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{days}");
    }
    let (s, _) = app
        .json(authed(
            "POST",
            "/api/v1/shares",
            &t,
            Some(json!({"upload_id": "nope", "expires_in_days": 7})),
        ))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let plain = TestApp::new().await;
    let t2 = token(&plain).await;
    let (_, up) = plain.json(mk_plain(&t2)).await;
    let (s, v) = plain
        .json(authed(
            "POST",
            "/api/v1/shares",
            &t2,
            Some(json!({"upload_id": up["id"], "expires_in_days": 7})),
        ))
        .await;
    assert_eq!(s, StatusCode::CONFLICT, "{v}");
    assert_eq!(v["code"], "no_public_url");
}

fn mk_plain(t: &str) -> Request<Body> {
    raw_upload("/api/v1/uploads?filename=f.bin", t, vec![1; 10])
}

#[tokio::test]
async fn the_streaming_upload_stops_at_the_file_limit_and_leaves_nothing_behind() {
    let app = TestApp::with_shares(1000, 10_000).await;
    let t = token(&app).await;
    let req = |len: usize, declare: bool| {
        let chunks: Vec<Result<Vec<u8>, std::io::Error>> =
            vec![Ok(vec![7u8; len / 2]), Ok(vec![7u8; len - len / 2])];
        let mut b = Request::post("/api/v1/uploads/large?filename=big.bin")
            .header("authorization", format!("Bearer {t}"));
        if declare {
            b = b.header(header::CONTENT_LENGTH, len);
        }
        b.body(Body::from_stream(futures_util::stream::iter(chunks)))
            .unwrap()
    };
    // Declared too large: refused before reading anything. Not declared: stopped part-way.
    for declare in [true, false] {
        let (s, v) = app.json(req(2000, declare)).await;
        assert_eq!(s, StatusCode::PAYLOAD_TOO_LARGE, "{v}");
    }
    let tmp = std::fs::read_dir(app._dir.path().join("blobs").join("tmp"))
        .unwrap()
        .count();
    assert_eq!(tmp, 0, "no partial file is left");
    let (s, v) = app.json(req(900, false)).await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    assert_eq!(v["size"], 900);
    let (s, _) = app.json(req(0, false)).await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_janitor_removes_dead_links_but_never_a_blob_something_else_uses() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let user: String = mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    let (_, tok_only, _) = share(&app, &t, "only.bin", b"only a link has this", 1).await;
    let (_, tok_att, _) = share(&app, &t, "att.bin", b"also a mail attachment", 1).await;
    let (_, tok_live, _) = share(&app, &t, "live.bin", b"still shared", 30).await;
    let hash_of = |name: &'static str| {
        let pool = app.state.store.pool().clone();
        async move {
            mael_store::sqlx::query_scalar::<_, String>(
                "SELECT blob_hash FROM shared_file WHERE filename = ?1",
            )
            .bind(name)
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    let (h_only, h_att, h_live) = (
        hash_of("only.bin").await,
        hash_of("att.bin").await,
        hash_of("live.bin").await,
    );
    mael_store::sqlx::query(
        "INSERT INTO attachment (id, user_id, message_id, part_id, mime, blob_hash) VALUES ('at1', ?1, 'm1', '2', 'application/pdf', ?2)",
    )
    .bind(&user)
    .bind(&h_att)
    .execute(app.state.store.pool())
    .await
    .unwrap();
    mael_store::sqlx::query(
        "UPDATE shared_file SET expires_at = 1 WHERE filename IN ('only.bin', 'att.bin')",
    )
    .execute(app.state.store.pool())
    .await
    .unwrap();

    // Three days on: the one-day links are dead, the thirty-day one is not.
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64
        + 3 * 86_400_000;
    // Expired rows are not served before the sweep either.
    assert_eq!(
        fetch(&app, public(&tok_only, "203.0.113.20", None)).await.0,
        StatusCode::NOT_FOUND
    );
    let removed = mael_server::shares::sweep(&app.state.store, &app.state.blobs, now)
        .await
        .unwrap();
    assert_eq!(removed, 1);
    assert!(
        !app.state.blobs.exists(&h_only).await,
        "only a link used it"
    );
    assert!(
        app.state.blobs.exists(&h_att).await,
        "a mail attachment still does"
    );
    assert!(app.state.blobs.exists(&h_live).await);
    let n: i64 = mael_store::sqlx::query_scalar("SELECT COUNT(*) FROM shared_file")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    assert_eq!(n, 1, "the live link is untouched");
    let _ = (tok_att, tok_live);
    // Revoked links go the same way.
    let (id, _, _) = share(&app, &t, "gone.bin", b"revoked soon", 14).await;
    let (s, _) = app
        .send(authed("DELETE", &format!("/api/v1/shares/{id}"), &t, None))
        .await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    let h_gone = hash_of("gone.bin").await;
    mael_server::shares::sweep(&app.state.store, &app.state.blobs, now)
        .await
        .unwrap();
    assert!(!app.state.blobs.exists(&h_gone).await);
}

#[tokio::test]
async fn deleting_an_unsent_draft_revokes_its_links_and_sending_keeps_them() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let mk = |name: &str, draft: &str| {
        let t = t.clone();
        let name = name.to_owned();
        let draft = draft.to_owned();
        let app = &app;
        async move {
            let (_, up) = app
                .json(raw_upload(
                    &format!("/api/v1/uploads?filename={name}"),
                    &t,
                    name.clone().into_bytes(),
                ))
                .await;
            let (s, v) = app
                .json(authed(
                    "POST",
                    "/api/v1/shares",
                    &t,
                    Some(json!({"upload_id": up["id"], "expires_in_days": 7, "draft_id": draft})),
                ))
                .await;
            assert_eq!(s, StatusCode::CREATED, "{v}");
            v["url"]
                .as_str()
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_owned()
        }
    };
    let unsent = mk("unsent.bin", "d1").await;
    let kept = mk("kept.bin", "d2").await;
    // d2 was sent.
    let user: String = mael_store::sqlx::query_scalar("SELECT id FROM user")
        .fetch_one(app.state.store.pool())
        .await
        .unwrap();
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    mael_store::shares::mark_sent(&mut conn, &user, "d2", 1)
        .await
        .unwrap();
    drop(conn);

    let op = |draft: &str| {
        Request::post("/api/v1/ops")
            .header("authorization", format!("Bearer {t}"))
            .header("content-type", "application/json")
            .body(Body::from(json!({"ops": [{"id": format!("o-{draft}"), "op": "delete_draft", "draft_id": draft}]}).to_string()))
            .unwrap()
    };
    for d in ["d1", "d2"] {
        let (s, v) = app.json(op(d)).await;
        assert_eq!(s, StatusCode::OK, "{v}");
    }
    assert_eq!(
        fetch(&app, public(&unsent, "203.0.113.30", None)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        fetch(&app, public(&kept, "203.0.113.30", None)).await.0,
        StatusCode::OK
    );
}

/// Captures what the request logging writes.
#[derive(Clone, Default)]
struct Capture(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Capture {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Capture {
    type Writer = Capture;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

#[tokio::test]
async fn the_token_never_reaches_the_logs() {
    let app = TestApp::with_shares(10 * MB, 20 * MB).await;
    let t = token(&app).await;
    let (_, tok, _) = share(&app, &t, "a.bin", b"secret", 1).await;
    let cap = Capture::default();
    let sub = tracing_subscriber::fmt()
        .with_writer(cap.clone())
        .with_max_level(tracing::Level::TRACE)
        .finish();
    let guard = tracing::subscriber::set_default(sub);
    // Other tests in this process may have cached "nobody listens" for these call sites.
    tracing::callsite::rebuild_interest_cache();
    let (s, _, _) = fetch(&app, public(&tok, "203.0.113.40", None)).await;
    assert_eq!(s, StatusCode::OK);
    let (s, _, _) = fetch(&app, public(&"B".repeat(43), "203.0.113.40", None)).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    drop(guard);
    let log = String::from_utf8(cap.0.lock().unwrap().clone()).unwrap();
    assert!(
        log.contains("/s/[token]"),
        "the request was logged, without its secret:\n{log}"
    );
    assert!(!log.contains(&tok), "token in the log:\n{log}");
    assert!(!log.contains(&"B".repeat(43)), "guess in the log");
}
