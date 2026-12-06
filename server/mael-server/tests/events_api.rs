mod common;

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use common::{get, TestApp};
use mael_proto::AccountStatus;
use mael_store::accounts::{upsert_account, AccountRecord};
use serde_json::{json, Value};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

async fn login(app: &TestApp, ip: &str) -> (String, String) {
    let (s, t) = app.login(ip).await;
    finish_login(app, s, t).await
}

async fn login_ahead(app: &TestApp, ip: &str) -> (String, String) {
    let (s, t) = app.login_ahead(ip, 1).await;
    finish_login(app, s, t).await
}

async fn finish_login(app: &TestApp, s: StatusCode, t: Value) -> (String, String) {
    assert_eq!(s, StatusCode::OK);
    let access = t["access_token"].as_str().unwrap().to_owned();
    let ctx = app.state.auth.authenticate(&access).await.unwrap();
    (access, ctx.device_id)
}

async fn add_account(app: &TestApp, access: &str, n: u32) {
    let ctx = app.state.auth.authenticate(access).await.unwrap();
    let rec = AccountRecord {
        id: format!("acc{n}"),
        user_id: ctx.user_id,
        name: format!("A{n}"),
        email: format!("a{n}@example.com"),
        provider: mael_proto::Provider::Imap,
        color: 1,
        config: json!({}),
        status: AccountStatus::Ok,
        status_detail: None,
        created_at: 1,
        position: 0,
    };
    let mut tx = app.state.store.begin().await.unwrap();
    upsert_account(&mut tx, &rec).await.unwrap();
    tx.commit().await.unwrap();
    app.state.store.announce().await;
}

/// Minimal WebSocket client: enough for text frames of under 64 KiB.
struct Ws(TcpStream);

impl Ws {
    async fn connect(addr: SocketAddr) -> Self {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.set_nodelay(true).unwrap();
        let req = format!(
            "GET /api/v1/events HTTP/1.1\r\nHost: {addr}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(req.as_bytes()).await.unwrap();
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(s.read_u8().await.unwrap());
        }
        assert!(String::from_utf8_lossy(&head).starts_with("HTTP/1.1 101"));
        Ws(s)
    }

    async fn send_text(&mut self, text: &str) {
        let payload = text.as_bytes();
        assert!(payload.len() < 126);
        let mask = [1u8, 2, 3, 4];
        let mut f = vec![0x81, 0x80 | payload.len() as u8];
        f.extend_from_slice(&mask);
        f.extend(payload.iter().enumerate().map(|(i, b)| b ^ mask[i % 4]));
        self.0.write_all(&f).await.unwrap();
    }

    /// Next data or close frame: `Ok(json)` for text, `Err(code)` for close. Pings are skipped.
    async fn recv(&mut self, within: Duration) -> Option<Result<Value, u16>> {
        tokio::time::timeout(within, async {
            loop {
                let b0 = self.0.read_u8().await.ok()?;
                let b1 = self.0.read_u8().await.ok()?;
                let mut len = u64::from(b1 & 0x7f);
                if len == 126 {
                    len = u64::from(self.0.read_u16().await.ok()?);
                } else if len == 127 {
                    len = self.0.read_u64().await.ok()?;
                }
                let mut buf = vec![0; len as usize];
                self.0.read_exact(&mut buf).await.ok()?;
                match b0 & 0x0f {
                    1 => return Some(Ok(serde_json::from_slice(&buf).unwrap())),
                    8 => return Some(Err(u16::from_be_bytes([buf[0], buf[1]]))),
                    _ => {}
                }
            }
        })
        .await
        .ok()
        .flatten()
    }
}

async fn serve(app: &TestApp) -> SocketAddr {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let router = app.router.clone();
    tokio::spawn(async move {
        axum::serve(
            listener,
            router.into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
        .unwrap();
    });
    addr
}

#[tokio::test]
async fn changes_require_authentication() {
    let app = TestApp::new().await;
    let (s, _) = app.json(get("/api/v1/changes", None)).await;
    assert_eq!(s, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn changes_page_covers_every_change_exactly_once() {
    let app = TestApp::new().await;
    let (t, _) = login(&app, "198.51.100.40").await;
    for n in 0..7 {
        add_account(&app, &t, n).await;
    }
    let mut since = 0;
    let mut seen = Vec::new();
    let mut pages = 0;
    loop {
        let (s, r) = app
            .json(get(
                &format!("/api/v1/changes?since={since}&limit=3"),
                Some(&t),
            ))
            .await;
        assert_eq!(s, StatusCode::OK, "{r}");
        for a in r["upserts"]["accounts"].as_array().unwrap() {
            seen.push(a["id"].as_str().unwrap().to_owned());
        }
        since = r["state"].as_u64().unwrap();
        pages += 1;
        if !r["has_more"].as_bool().unwrap() {
            break;
        }
    }
    assert!(pages >= 3);
    seen.sort();
    let want: Vec<_> = (0..7).map(|n| format!("acc{n}")).collect();
    assert_eq!(seen, want);
}

#[tokio::test]
async fn too_old_state_demands_a_resync() {
    let app = TestApp::new().await;
    let (t, _) = login(&app, "198.51.100.41").await;
    add_account(&app, &t, 1).await;
    let ctx = app.state.auth.authenticate(&t).await.unwrap();
    let mut conn = app.state.store.pool().acquire().await.unwrap();
    mael_store::accounts::delete_account(&mut conn, &ctx.user_id, "acc1")
        .await
        .unwrap();
    let now = mael_store::current_modseq(&mut conn).await.unwrap();
    mael_store::changes::prune_tombstones(&mut conn, now)
        .await
        .unwrap();
    drop(conn);
    let (s, e) = app.json(get("/api/v1/changes?since=0", Some(&t))).await;
    assert_eq!(s, StatusCode::GONE);
    assert_eq!(e["code"], "resync_required", "{e}");
}

#[tokio::test]
async fn socket_rejects_bad_tokens() {
    let app = TestApp::new().await;
    let addr = serve(&app).await;
    let mut ws = Ws::connect(addr).await;
    ws.send_text(r#"{"token":"nope"}"#).await;
    assert_eq!(ws.recv(Duration::from_secs(3)).await, Some(Err(4401)));
}

#[tokio::test]
async fn a_change_by_one_device_reaches_another_quickly() {
    let app = TestApp::new().await;
    let addr = serve(&app).await;
    let (ta, _) = login(&app, "198.51.100.42").await;
    let (tb, _) = login_ahead(&app, "198.51.100.43").await;
    let mut a = Ws::connect(addr).await;
    let mut b = Ws::connect(addr).await;
    for (ws, t) in [(&mut a, &ta), (&mut b, &tb)] {
        ws.send_text(&json!({ "token": t }).to_string()).await;
        let first = ws.recv(Duration::from_secs(3)).await.unwrap().unwrap();
        assert_eq!(first["t"], "state", "{first}");
    }
    let started = Instant::now();
    add_account(&app, &ta, 1).await;
    for ws in [&mut a, &mut b] {
        let ev = ws.recv(Duration::from_millis(500)).await.unwrap().unwrap();
        assert_eq!(ev["t"], "state", "{ev}");
        assert!(ev["state"].as_u64().unwrap() > 0);
    }
    assert!(started.elapsed() < Duration::from_millis(500));
}

#[tokio::test]
async fn a_revoked_device_is_disconnected() {
    let app = TestApp::new().await;
    let addr = serve(&app).await;
    let (ta, _) = login(&app, "198.51.100.44").await;
    let (tb, db) = login_ahead(&app, "198.51.100.45").await;
    let mut b = Ws::connect(addr).await;
    b.send_text(&json!({ "token": tb }).to_string()).await;
    assert!(b.recv(Duration::from_secs(3)).await.unwrap().is_ok());
    let ctx = app.state.auth.authenticate(&ta).await.unwrap();
    app.state.auth.revoke_device(&ctx, &db).await.unwrap();
    add_account(&app, &ta, 1).await;
    assert_eq!(b.recv(Duration::from_secs(3)).await, Some(Err(4401)));
}
