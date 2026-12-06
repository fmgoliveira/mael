//! FCM sender against a mock Google (throwaway RSA key in `test_key.pem`, used for nothing else).

use mael_push::{Delivery, FcmClient};
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn client(server: &MockServer) -> FcmClient {
    let key = include_str!("test_key.pem");
    let json = serde_json::json!({
        "project_id": "mael-test",
        "private_key": key,
        "client_email": "push@mael-test.iam.gserviceaccount.com",
    });
    FcmClient::from_json(&json.to_string(), mael_core::tls::test_http_client())
        .unwrap()
        .with_endpoints(&format!("{}/token", server.uri()), &server.uri())
}

async fn token_ok(server: &MockServer) {
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("jwt-bearer"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"access_token": "ya29.test", "expires_in": 3600}),
            ),
        )
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn sends_a_data_only_message_and_reuses_the_access_token() {
    let server = MockServer::start().await;
    token_ok(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/mael-test/messages:send"))
        .and(header("authorization", "Bearer ya29.test"))
        .and(body_string_contains("\"thread_id\":\"t1\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"name": "m"})))
        .expect(2)
        .mount(&server)
        .await;
    let c = client(&server);
    assert_eq!(
        c.send_new_mail("tok", "a1", "t1").await.unwrap(),
        Delivery::Sent
    );
    assert_eq!(
        c.send_new_mail("tok", "a1", "t1").await.unwrap(),
        Delivery::Sent
    );

    let reqs = server.received_requests().await.unwrap();
    let body: serde_json::Value = serde_json::from_slice(&reqs[1].body).unwrap();
    let msg = &body["message"];
    assert!(msg.get("notification").is_none(), "data-only");
    assert_eq!(msg["data"]["account_id"], "a1");
    assert_eq!(msg["android"]["priority"], "HIGH");
}

#[tokio::test]
async fn an_unregistered_token_is_reported_gone() {
    let server = MockServer::start().await;
    token_ok(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/mael-test/messages:send"))
        .respond_with(ResponseTemplate::new(404).set_body_json(serde_json::json!({
            "error": {"status": "NOT_FOUND", "details": [{"errorCode": "UNREGISTERED"}]}
        })))
        .mount(&server)
        .await;
    let c = client(&server);
    assert_eq!(
        c.send_new_mail("old", "a1", "t1").await.unwrap(),
        Delivery::TokenGone
    );
}

#[tokio::test]
async fn server_errors_are_errors_not_token_removals() {
    let server = MockServer::start().await;
    token_ok(&server).await;
    Mock::given(method("POST"))
        .and(path("/v1/projects/mael-test/messages:send"))
        .respond_with(ResponseTemplate::new(503))
        .mount(&server)
        .await;
    assert!(client(&server).send_new_mail("t", "a", "t").await.is_err());
}

#[test]
fn bad_credentials_are_rejected_with_a_readable_reason() {
    let err = FcmClient::from_json("{}", mael_core::tls::test_http_client())
        .err()
        .unwrap()
        .to_string();
    assert!(err.contains("service-account"), "{err}");
}
