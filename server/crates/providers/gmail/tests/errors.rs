//! Throttling, expired tokens and the request budget.

mod support;

use std::time::{Duration, Instant};

use mael_gmail::Tuning;
use mael_sync::adapter::{ProviderAdapter, ProviderError, ProviderOp};
use support::{adapter_for, fast, Fake};

#[tokio::test]
async fn throttled_requests_are_retried_with_backoff() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    fake.throttle_next(2);
    a.connect().await.expect("two 429s are survivable");
    assert!(fake.requests().len() >= 3, "{:?}", fake.requests());
}

#[tokio::test]
async fn endless_throttling_becomes_a_transient_error() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    fake.throttle_next(100);
    let err = a.connect().await.unwrap_err();
    assert!(matches!(err, ProviderError::Offline(_)), "{err:?}");
    assert!(err.is_transient());
}

#[tokio::test]
async fn an_expired_access_token_is_replaced_once() {
    let fake = Fake::default();
    let mut a = adapter_for(&fake, fast()).await;
    a.connect().await.unwrap();
    fake.unauthorized_once();
    let boxes = a
        .list_mailboxes()
        .await
        .expect("retried with a fresh token");
    assert!(boxes.iter().any(|m| m.remote_id == "INBOX"));
}

#[tokio::test]
async fn a_revoked_refresh_token_is_an_auth_error() {
    use axum::routing::post;
    use mael_core::oauth::{
        ClientCredentials, Endpoints as OE, OAuthClient, OAuthProvider, TokenSource,
    };
    let app = axum::Router::new().route(
        "/token",
        post(|| async {
            (
                axum::http::StatusCode::BAD_REQUEST,
                axum::Json(serde_json::json!({"error": "invalid_grant"})),
            )
        }),
    );
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = l.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
    let mut ep = OE::production("common");
    ep.google_token = format!("http://{addr}/token");
    let oauth = OAuthClient::new(
        mael_core::tls::test_http_client(),
        Some(ClientCredentials {
            client_id: "i".into(),
            client_secret: "s".into(),
        }),
        None,
        ep,
    );
    let tokens = TokenSource::new(
        oauth,
        OAuthProvider::Google,
        "dead".into(),
        std::sync::Arc::new(support::NoStore),
    );
    let mut a = mael_gmail::GmailAdapter::new(mael_gmail::Client::new(
        tokens,
        mael_gmail::Endpoints {
            api: "http://127.0.0.1:1".into(),
            upload: "http://127.0.0.1:1".into(),
            people: "http://127.0.0.1:1".into(),
            calendar: "http://127.0.0.1:1".into(),
        },
        fast(),
    ));
    let err = a.connect().await.unwrap_err();
    assert!(
        matches!(err, ProviderError::Auth(ref m) if m.contains("revoked")),
        "{err:?}"
    );
}

#[tokio::test]
async fn requests_stay_inside_the_quota_budget() {
    let fake = Fake::default();
    // 100 units per second, a burst of 100: 40 profile reads (2 units) cost 80 -> no wait,
    // but 40 label reads (5 units) cost 200 -> at least a second.
    let mut a = adapter_for(
        &fake,
        Tuning {
            units_per_second: 100.0,
            backoff: Duration::from_millis(1),
            retries: 1,
        },
    )
    .await;
    a.connect().await.unwrap();
    let t = Instant::now();
    for _ in 0..40 {
        a.list_mailboxes().await.unwrap();
    }
    assert!(
        t.elapsed() >= Duration::from_millis(900),
        "{:?}",
        t.elapsed()
    );
}

#[tokio::test]
async fn a_send_costing_more_than_the_budget_holds_still_goes_out() {
    let fake = Fake::default();
    // The production budget (80 units) is smaller than one send (100 units). The send must not
    // wait for a bucket that can never fill.
    let mut a = adapter_for(
        &fake,
        Tuning {
            units_per_second: Tuning::default().units_per_second,
            backoff: Duration::from_millis(1),
            retries: 1,
        },
    )
    .await;
    a.connect().await.unwrap();
    let identity = mael_sync::adapter::IdentityInfo {
        email: "me@example.com".into(),
        name: "Me".into(),
    };
    let raw = b"From: me@example.com\r\nTo: you@example.org\r\nSubject: Hi\r\n\r\nHi\r\n";
    let sent = tokio::time::timeout(Duration::from_secs(5), a.send(raw, &identity)).await;
    assert!(sent.expect("the send never left the rate budget").is_ok());
    // The overdraft is paid back by the calls that follow.
    let t = Instant::now();
    a.list_mailboxes().await.unwrap();
    assert!(
        t.elapsed() >= Duration::from_millis(200),
        "{:?}",
        t.elapsed()
    );
}

#[tokio::test]
async fn delete_from_trash_is_permanent_and_from_a_label_only_unlabels() {
    let fake = Fake::default();
    let a1 = fake.add(&["TRASH"], b"Subject: x\r\n\r\n");
    let a2 = fake.add(&["INBOX", "Label_9"], b"Subject: y\r\n\r\n");
    let mut a = adapter_for(&fake, fast()).await;
    a.connect().await.unwrap();
    a.apply(&ProviderOp::Delete {
        mailbox: "TRASH".into(),
        remote_id: a1.clone(),
    })
    .await
    .unwrap();
    assert!(!fake.exists(&a1));
    a.apply(&ProviderOp::Delete {
        mailbox: "Label_9".into(),
        remote_id: a2.clone(),
    })
    .await
    .unwrap();
    assert!(fake.exists(&a2));
    assert_eq!(fake.labels_of(&a2), vec!["INBOX"]);
    // Gone messages report NotFound instead of failing the whole batch opaquely.
    let err = a
        .apply(&ProviderOp::Delete {
            mailbox: "TRASH".into(),
            remote_id: a1,
        })
        .await
        .unwrap_err();
    assert!(matches!(err, ProviderError::NotFound(_)));
}
