//! A 200 MB file goes up and down without the server's memory growing with it.
//!
//! Alone in its own test binary: peak memory is per process, so other tests running beside it
//! would disturb the reading.

mod common;

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use common::TestApp;
use futures_util::StreamExt;
use http_body_util::BodyExt;
use serde_json::json;

const MB: usize = 1024 * 1024;

/// Peak resident memory of this process in KB (`VmHWM`).
fn peak_kb() -> Option<u64> {
    let s = std::fs::read_to_string("/proc/self/status").ok()?;
    s.lines()
        .find(|l| l.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

#[tokio::test]
async fn two_hundred_megabytes_up_and_down_with_flat_memory() {
    let app = TestApp::with_shares(1024 * MB as u64, 5 * 1024 * MB as u64).await;
    let (_, t) = app.login("198.51.100.60").await;
    let t = t["access_token"].as_str().unwrap().to_owned();
    let before = peak_kb();

    // 200 chunks of 1 MB, each a different byte so the content is not one repeated block.
    let chunks = (0..200u32).map(|i| Ok::<_, std::io::Error>(vec![(i % 251) as u8; MB]));
    let (s, up) = app
        .json(
            Request::post("/api/v1/uploads/large?filename=big.bin")
                .header("authorization", format!("Bearer {t}"))
                .header(header::CONTENT_LENGTH, 200 * MB)
                .body(Body::from_stream(futures_util::stream::iter(chunks)))
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{up}");
    assert_eq!(up["size"], 200 * MB);
    let (s, v) = app
        .json(
            Request::post("/api/v1/shares")
                .header("authorization", format!("Bearer {t}"))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"upload_id": up["id"], "expires_in_days": 14}).to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::CREATED, "{v}");
    let token = v["url"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .to_owned();

    // Full download, read chunk by chunk and discarded.
    let (s, res) = app
        .send(
            Request::get(format!("/s/{token}"))
                .header("x-forwarded-for", "203.0.113.70")
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    let mut got = 0usize;
    let mut stream = res.into_body().into_data_stream();
    while let Some(c) = stream.next().await {
        got += c.unwrap().len();
    }
    assert_eq!(got, 200 * MB);

    // A range from the middle returns exactly those bytes.
    let (s, res) = app
        .send(
            Request::get(format!("/s/{token}"))
                .header("x-forwarded-for", "203.0.113.70")
                .header(
                    header::RANGE,
                    format!("bytes={}-{}", 150 * MB + 5, 150 * MB + 9),
                )
                .body(Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::PARTIAL_CONTENT);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    assert_eq!(body.as_ref(), &[150u8; 5]);

    if let (Some(b), Some(a)) = (before, peak_kb()) {
        let grew_mb = (a.saturating_sub(b)) / 1024;
        eprintln!("peak RSS grew by {grew_mb} MB for a 200 MB upload and download (before {} MB, after {} MB)", b / 1024, a / 1024);
        assert!(grew_mb < 64, "memory grew by {grew_mb} MB");
    }
}
