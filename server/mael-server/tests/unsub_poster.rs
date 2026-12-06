use mael_server::unsub::HttpPoster;
use mael_sync::unsubscribe::OneClickPoster;
use wiremock::matchers::{body_string, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[tokio::test]
async fn posts_the_one_click_body_and_reports_failures() {
    let mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/leave"))
        .and(header("content-type", "application/x-www-form-urlencoded"))
        .and(body_string("List-Unsubscribe=One-Click"))
        .respond_with(ResponseTemplate::new(200))
        .expect(1)
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/broken"))
        .respond_with(ResponseTemplate::new(500))
        .mount(&mock)
        .await;
    Mock::given(method("POST"))
        .and(path("/moved"))
        .respond_with(ResponseTemplate::new(302).insert_header("location", "/leave"))
        .mount(&mock)
        .await;
    let p = HttpPoster {
        allow_private: true,
    };
    assert!(p.post(&format!("{}/leave", mock.uri())).await.is_ok());
    assert!(p.post(&format!("{}/broken", mock.uri())).await.is_err());
    // Redirects are not followed, so a 302 does not count as success.
    assert!(p.post(&format!("{}/moved", mock.uri())).await.is_err());
}

#[tokio::test]
async fn refuses_private_addresses_and_plain_http_by_default() {
    let mock = MockServer::start().await;
    let p = HttpPoster {
        allow_private: false,
    };
    assert!(p.post(&format!("{}/x", mock.uri())).await.is_err());
    assert!(p.post("https://127.0.0.1/x").await.is_err());
    assert!(p.post("https://10.0.0.5/x").await.is_err());
    assert!(p.post("https://[::1]/x").await.is_err());
    assert!(p.post("ftp://example.com/x").await.is_err());
    assert!(p.post("not a url").await.is_err());
    assert_eq!(mock.received_requests().await.unwrap().len(), 0);
}
