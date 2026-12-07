mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::http::StatusCode;
use common::{get, TestApp};
use http_body_util::BodyExt;
use mael_server::api::img::proxy_path;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

/// Serves `response` (a full HTTP response) to every connection; counts hits.
async fn upstream(response: Vec<u8>) -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    let hits = Arc::new(AtomicUsize::new(0));
    let h = hits.clone();
    tokio::spawn(async move {
        loop {
            let Ok((mut s, _)) = l.accept().await else {
                return;
            };
            h.fetch_add(1, Ordering::SeqCst);
            let r = response.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 2048];
                let _ = s.read(&mut buf).await;
                let _ = s.write_all(&r).await;
                let _ = s.shutdown().await;
            });
        }
    });
    (format!("http://{addr}"), hits)
}

fn http(ctype: &str, body: &[u8]) -> Vec<u8> {
    let mut r = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    r.extend_from_slice(body);
    r
}

fn app_allowing_private(mut app: TestApp) -> TestApp {
    app.state.img_allow_private = true;
    app.router = mael_server::api::router(app.state.clone());
    app
}

async fn fetch(app: &TestApp, path: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let (s, res) = app.send(get(path, None)).await;
    let h = res.headers().clone();
    (
        s,
        h,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[tokio::test]
async fn unsigned_or_tampered_urls_are_forbidden() {
    let app = TestApp::new().await;
    let good = proxy_path(&app.state.key, "https://example.com/a.png");
    for bad in [
        "/api/v1/img".to_owned(),
        "/api/v1/img?u=aHR0cHM6Ly9leGFtcGxlLmNvbS9hLnBuZw&sig=".to_owned(),
        "/api/v1/img?u=aHR0cHM6Ly9leGFtcGxlLmNvbS9hLnBuZw&sig=00".to_owned(),
        // Valid signature of another URL.
        good.replace(
            "u=aHR0cHM6Ly9leGFtcGxlLmNvbS9hLnBuZw",
            "u=aHR0cHM6Ly9ldmlsLmNvbS9hLnBuZw",
        ),
        good.replace("sig=", "sig=0"),
        "/api/v1/img?u=%21%21&sig=00".to_owned(),
    ] {
        let (s, _, _) = fetch(&app, &bad).await;
        assert!(
            s == StatusCode::FORBIDDEN || s == StatusCode::BAD_REQUEST,
            "{bad} -> {s}"
        );
    }
    let (s, _, _) = fetch(&app, "/api/v1/img?u=aHR0cHM6Ly9ldmlsLmNvbS9hLnBuZw&sig=00").await;
    assert_eq!(s, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn proxies_caches_and_hardens_an_image() {
    let app = app_allowing_private(TestApp::new().await);
    let (base, hits) = upstream(http("image/png", b"\x89PNG-bytes")).await;
    let url = format!("{base}/logo.png");
    let path = proxy_path(&app.state.key, &url);

    let (s, h, body) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"\x89PNG-bytes");
    assert_eq!(h["content-type"], "image/png");
    assert_eq!(h["x-content-type-options"], "nosniff");
    assert!(h.get("set-cookie").is_none());

    let (s, _, body) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"\x89PNG-bytes");
    assert_eq!(
        hits.load(Ordering::SeqCst),
        1,
        "second request is served from the cache"
    );
}

#[tokio::test]
async fn refuses_bad_types_and_oversized_images() {
    let app = app_allowing_private(TestApp::new().await);
    let (svg, _) = upstream(http("image/svg+xml", b"<svg onload=alert(1)/>")).await;
    let (html, _) = upstream(http("text/html", b"<script>")).await;
    let big = vec![0u8; 10 * 1024 * 1024 + 1];
    let (huge, _) = upstream(http("image/png", &big)).await;
    for base in [svg, html, huge] {
        let path = proxy_path(&app.state.key, &format!("{base}/x.png"));
        let (s, _, _) = fetch(&app, &path).await;
        assert_eq!(s, StatusCode::BAD_GATEWAY, "{base}");
    }
}

#[tokio::test]
async fn private_addresses_are_not_reachable_in_production_mode() {
    let app = TestApp::new().await;
    let (base, hits) = upstream(http("image/png", b"x")).await;
    let path = proxy_path(&app.state.key, &format!("{base}/x.png"));
    let (s, _, _) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
    assert_eq!(hits.load(Ordering::SeqCst), 0, "nothing was contacted");
    let path = proxy_path(&app.state.key, "http://169.254.169.254/latest/meta-data");
    let (s, _, _) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn known_trackers_get_no_content() {
    let app = TestApp::new().await;
    let path = proxy_path(
        &app.state.key,
        "https://www.google-analytics.com/collect?x=1",
    );
    let (s, _, body) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::NO_CONTENT);
    assert!(body.is_empty());
}

#[tokio::test]
async fn mislabelled_images_are_served_by_their_bytes() {
    let app = app_allowing_private(TestApp::new().await);
    let jpeg = b"\xff\xd8\xff\xe0jpeg-bytes";
    for ctype in [
        "application/octet-stream",
        "binary/octet-stream",
        "image/jpg",
    ] {
        let (base, _) = upstream(http(ctype, jpeg)).await;
        let path = proxy_path(&app.state.key, &format!("{base}/photo"));
        let (s, h, body) = fetch(&app, &path).await;
        assert_eq!(s, StatusCode::OK, "{ctype}");
        assert_eq!(h["content-type"], "image/jpeg", "{ctype}");
        assert_eq!(body, jpeg);
    }
    // A generic label does not let through bytes that are not a raster image.
    let (base, _) = upstream(http("application/octet-stream", b"<svg onload=alert(1)/>")).await;
    let path = proxy_path(&app.state.key, &format!("{base}/x"));
    let (s, _, _) = fetch(&app, &path).await;
    assert_eq!(s, StatusCode::BAD_GATEWAY);
}
