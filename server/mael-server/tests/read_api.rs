mod common;

use std::collections::HashMap;
use std::collections::HashSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use common::{get, TestApp};
use http_body_util::BodyExt;
use mael_proto::{AccountStatus, MailboxRole, Provider};
use mael_store::accounts::{upsert_account, AccountRecord};
use mael_sync::adapter::{ProviderAdapter, ProviderError, SyncPolicy};
use mael_sync::conformance::sample_message;
use mael_sync::engine::{sync_account, BodyPolicy};
use mael_sync::fake::FakeServer;
use mael_sync::ops::OpsEngine;
use mael_sync::supervisor::AdapterFactory;
use serde_json::{json, Value};

struct Factory(FakeServer);

#[async_trait]
impl AdapterFactory for Factory {
    async fn create(
        &self,
        _a: &AccountRecord,
        _s: &HashMap<String, Vec<u8>>,
    ) -> Result<Box<dyn ProviderAdapter>, ProviderError> {
        Ok(Box::new(self.0.adapter()))
    }
}

struct Env {
    app: TestApp,
    token: String,
    server: FakeServer,
    account: AccountRecord,
}

async fn env() -> Env {
    let mut app = TestApp::new().await;
    let (s, t) = app.login("198.51.100.60").await;
    assert_eq!(s, StatusCode::OK);
    let token = t["access_token"].as_str().unwrap().to_owned();
    let ctx = app.state.auth.authenticate(&token).await.unwrap();
    let server = FakeServer::new();
    server.add_mailbox("Archive", Some(MailboxRole::Archive));
    let account = AccountRecord {
        id: "a1".into(),
        user_id: ctx.user_id,
        name: "Me".into(),
        email: "me@example.com".into(),
        provider: Provider::Imap,
        color: 1,
        config: json!({}),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut tx = app.state.store.begin().await.unwrap();
    upsert_account(&mut tx, &account).await.unwrap();
    tx.commit().await.unwrap();
    app.state.ops = OpsEngine::new(
        app.state.store.clone(),
        app.state.blobs.clone(),
        app.state.key.clone(),
        Arc::new(Factory(server.clone())),
    );
    app.router = mael_server::api::router(app.state.clone());
    Env {
        app,
        token,
        server,
        account,
    }
}

impl Env {
    /// Syncs the account. With `bodies` false no body is downloaded in the background, as for
    /// mail older than the background window.
    async fn sync(&self, bodies: bool) {
        let mut a = self.server.adapter();
        a.connect().await.unwrap();
        sync_account(
            &mut a,
            &self.app.state.store,
            &self.app.state.blobs,
            &self.account,
            &SyncPolicy::default(),
            BodyPolicy {
                since: if bodies { 0 } else { i64::MAX },
                batch: 50,
            },
        )
        .await
        .unwrap();
    }

    async fn get(&self, uri: &str) -> (StatusCode, Value) {
        self.app.json(get(uri, Some(&self.token))).await
    }

    async fn raw(&self, uri: &str) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
        let (s, res) = self.app.send(get(uri, Some(&self.token))).await;
        let h = res.headers().clone();
        (
            s,
            h,
            res.into_body().collect().await.unwrap().to_bytes().to_vec(),
        )
    }

    async fn thread_ids(&self, view: &str) -> Vec<String> {
        let (s, r) = self.get(&format!("/api/v1/threads?view={view}")).await;
        assert_eq!(s, StatusCode::OK, "{r}");
        r["threads"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["id"].as_str().unwrap().to_owned())
            .collect()
    }

    async fn first_message(&self, view: &str) -> (String, String) {
        let tid = self.thread_ids(view).await.remove(0);
        let (_, d) = self.get(&format!("/api/v1/threads/{tid}")).await;
        (tid, d["messages"][0]["id"].as_str().unwrap().to_owned())
    }
}

fn raw_with_parts(subject: &str, html: &str) -> Vec<u8> {
    format!(
        "From: Sender <s@example.com>\r\nTo: me@example.com\r\nSubject: {subject}\r\nDate: Tue, 03 Dec 2024 10:00:00 +0000\r\nMessage-ID: <{subject}@example.com>\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"B\"\r\n\r\n\
--B\r\nContent-Type: text/html; charset=utf-8\r\n\r\n{html}\r\n\
--B\r\nContent-Type: image/png\r\nContent-Transfer-Encoding: base64\r\nContent-ID: <logo@x>\r\nContent-Disposition: inline; filename=\"logo.png\"\r\n\r\niVBORw0KGgo=\r\n\
--B\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"evil \\\"x\\\".html\"\r\n\r\nPHNjcmlwdD4=\r\n\
--B--\r\n"
    )
    .into_bytes()
}

#[tokio::test]
async fn every_endpoint_requires_authentication() {
    let e = env().await;
    for uri in [
        "/api/v1/threads",
        "/api/v1/threads/x",
        "/api/v1/messages/x/body",
        "/api/v1/messages/x/attachments/y",
        "/api/v1/messages/x/inline/y",
        "/api/v1/drafts",
    ] {
        let (s, _) = e.app.json(get(uri, None)).await;
        assert_eq!(s, StatusCode::UNAUTHORIZED, "{uri}");
    }
}

#[tokio::test]
async fn views_select_the_right_threads() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "in box"), false);
    e.server
        .add_message("Archive", &sample_message(2, "done one"), true);
    e.server
        .add_message("Sent", &sample_message(3, "sent one"), true);
    e.sync(true).await;

    assert_eq!(e.thread_ids("all_inboxes").await.len(), 1);
    assert_eq!(e.thread_ids("done").await.len(), 1);
    assert_eq!(e.thread_ids("sent").await.len(), 1);
    assert_eq!(e.thread_ids("drafts").await.len(), 0);
    assert_eq!(e.thread_ids("pinned").await.len(), 0);
    assert_eq!(e.thread_ids("account:a1").await.len(), 3);
    assert_eq!(e.thread_ids("account:other").await.len(), 0);
    assert_eq!(e.thread_ids("category:people").await.len(), 1);
    assert_eq!(e.thread_ids("category:newsletters").await.len(), 0);

    let (_, mb) = e.app.json(get("/api/v1/changes", Some(&e.token))).await;
    let inbox = mb["upserts"]["mailboxes"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["role"] == "inbox")
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(e.thread_ids(&format!("mailbox:{inbox}")).await.len(), 1);

    let (s, _) = e.get("/api/v1/threads?view=nonsense").await;
    assert_eq!(s, StatusCode::BAD_REQUEST);
    let (s, _) = e
        .get("/api/v1/threads?view=all_inboxes&cursor=%21%21")
        .await;
    assert_eq!(s, StatusCode::BAD_REQUEST);

    let tid = e.thread_ids("all_inboxes").await.remove(0);
    let (s, _) = e
        .app
        .json(
            Request::post("/api/v1/ops")
                .header("authorization", format!("Bearer {}", e.token))
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({"ops":[{"id":"p1","op":"pin","thread_ids":[tid],"pinned":true}]})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(e.thread_ids("pinned").await, vec![tid]);
}

#[tokio::test]
async fn pages_hold_fifty_newest_first_with_no_gaps_or_repeats() {
    let e = env().await;
    // Minutes repeat after 60, so many threads share a date and the tie-break matters.
    for n in 0..120 {
        e.server.add_message(
            "INBOX",
            &sample_message(n, &format!("subject number {n}")),
            true,
        );
    }
    e.sync(false).await;

    let mut seen = Vec::new();
    let mut dates = Vec::new();
    let mut cursor = String::new();
    let mut sizes = Vec::new();
    loop {
        let (s, r) = e
            .get(&format!("/api/v1/threads?view=all_inboxes&cursor={cursor}"))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        let page = r["threads"].as_array().unwrap();
        sizes.push(page.len());
        for t in page {
            seen.push(t["id"].as_str().unwrap().to_owned());
            dates.push(t["last_date"].as_i64().unwrap());
        }
        match r["next_cursor"].as_str() {
            Some(c) => cursor = c.to_owned(),
            None => break,
        }
    }
    assert_eq!(sizes, vec![50, 50, 20]);
    assert_eq!(seen.iter().collect::<HashSet<_>>().len(), 120);
    assert!(dates.windows(2).all(|w| w[0] >= w[1]), "newest first");
}

#[tokio::test]
async fn thread_detail_lists_messages_and_hides_other_ids() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(1, "hello"), true);
    e.sync(true).await;
    let (tid, mid) = e.first_message("all_inboxes").await;
    let (s, d) = e.get(&format!("/api/v1/threads/{tid}")).await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(d["thread"]["subject"], "hello");
    assert_eq!(d["messages"][0]["id"], mid.as_str());
    assert_eq!(
        d["messages"][0]["headers"]["from"][0]["email"],
        "sender1@example.com"
    );
    let (s, _) = e.get("/api/v1/threads/does-not-exist").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn an_old_body_is_fetched_on_demand_and_then_cached() {
    let e = env().await;
    e.server
        .add_message("INBOX", &sample_message(7, "old mail"), true);
    e.sync(false).await;
    let (_, mid) = e.first_message("all_inboxes").await;
    let mut conn = e.app.state.store.pool().acquire().await.unwrap();
    assert!(!mael_sync::ingest::has_body(&mut conn, &mid).await.unwrap());
    drop(conn);

    let (s, b) = e.get(&format!("/api/v1/messages/{mid}/body")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    assert!(b["text"].as_str().unwrap().contains("Body of message 7."));
    let mut conn = e.app.state.store.pool().acquire().await.unwrap();
    assert!(mael_sync::ingest::has_body(&mut conn, &mid).await.unwrap());
    drop(conn);

    // The provider no longer has it, yet the cached copy is served.
    let connects = e.server.connect_count();
    e.server.expunge("INBOX", &e.server.list("INBOX")[0].0);
    let (s, b) = e.get(&format!("/api/v1/messages/{mid}/body")).await;
    assert_eq!(s, StatusCode::OK);
    assert!(b["text"].as_str().unwrap().contains("Body of message 7."));
    assert_eq!(
        e.server.connect_count(),
        connects,
        "cache hit needs no connection"
    );

    let (s, _) = e.get("/api/v1/messages/unknown/body").await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn attachments_stream_safely_and_inline_parts_resolve_by_cid() {
    let e = env().await;
    e.server.add_message(
        "INBOX",
        &raw_with_parts(
            "parts",
            "<p>hi <img src=\"cid:logo@x\"> <img src=\"https://example.com/p.png?a=1&b=2\"></p>",
        ),
        true,
    );
    e.sync(true).await;
    let (_, mid) = e.first_message("all_inboxes").await;
    let (s, b) = e.get(&format!("/api/v1/messages/{mid}/body")).await;
    assert_eq!(s, StatusCode::OK, "{b}");
    let html = b["html"].as_str().unwrap();
    assert!(html.contains("/inline/"), "{html}");
    assert!(html.contains("data-mael-src=\"/api/v1/img?u="), "{html}");
    assert!(!html.contains("example.com/p.png"), "{html}");
    let atts = b["attachments"].as_array().unwrap();
    assert_eq!(atts.len(), 2, "{b}");

    let evil = atts.iter().find(|a| a["inline"] == false).unwrap();
    let (s, h, body) = e
        .raw(&format!(
            "/api/v1/messages/{mid}/attachments/{}",
            evil["id"].as_str().unwrap()
        ))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(body, b"<script>");
    assert_eq!(h["content-type"], "application/octet-stream");
    assert_eq!(h["x-content-type-options"], "nosniff");
    let cd = h["content-disposition"].to_str().unwrap();
    assert!(cd.starts_with("attachment; filename=\""), "{cd}");
    assert!(!cd.contains("\"x\""), "quotes must not break out: {cd}");

    let (s, h, body) = e
        .raw(&format!("/api/v1/messages/{mid}/inline/logo@x"))
        .await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(h["content-type"], "image/png");
    assert!(h["content-disposition"]
        .to_str()
        .unwrap()
        .starts_with("inline"));
    assert_eq!(&body[1..4], b"PNG");

    let (s, _) = e.get(&format!("/api/v1/messages/{mid}/inline/nope")).await;
    assert_eq!(s, StatusCode::NOT_FOUND);
    let (s, _) = e
        .get(&format!("/api/v1/messages/{mid}/attachments/nope"))
        .await;
    assert_eq!(s, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn drafts_are_listed() {
    let e = env().await;
    let (s, d) = e.get("/api/v1/drafts").await;
    assert_eq!(s, StatusCode::OK);
    assert_eq!(d["drafts"], json!([]));
}
