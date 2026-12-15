//! A small stateful fake of the Microsoft Graph mail API: folders, per-folder delta queries,
//! id changes on move, throttling. Runs the shared conformance suite without Microsoft.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::body::Bytes;
use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use mael_core::oauth::{
    ClientCredentials, Endpoints as OAuthEndpoints, OAuthClient, OAuthProvider, RefreshTokenStore,
    TokenSource,
};
use mael_graph::{Client, Endpoints, GraphAdapter, Tuning};
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Msg {
    pub folder: String,
    pub raw: Vec<u8>,
    pub read: bool,
    pub flagged: bool,
    pub draft: bool,
    pub received: i64,
}

pub struct Folder {
    pub id: String,
    pub name: String,
    pub alias: Option<&'static str>,
    pub parent: Option<String>,
}

#[derive(Default)]
pub struct Inner {
    pub folders: Vec<Folder>,
    pub messages: BTreeMap<String, Msg>,
    /// (version, folder, message id, removed)
    pub log: Vec<(u64, String, String, bool)>,
    pub version: u64,
    pub floor: u64,
    pub next_id: u64,
    pub sent: Vec<Vec<u8>>,
    pub throttle: u32,
    pub unauthorized_once: bool,
    pub requests: Vec<String>,
    pub base: String,
    pub me: Value,
    pub contacts: Vec<Value>,
    /// Incremental delta answers with bare items (`id` and `isRead` only), as Graph sometimes does.
    pub hollow: bool,
}

#[derive(Clone)]
pub struct Fake(pub Arc<Mutex<Inner>>);

impl Default for Fake {
    fn default() -> Self {
        let mut i = Inner::default();
        for (alias, name) in [
            ("inbox", "Inbox"),
            ("sentitems", "Sent Items"),
            ("drafts", "Drafts"),
            ("deleteditems", "Deleted Items"),
            ("junkemail", "Junk Email"),
            ("archive", "Archive"),
        ] {
            i.folders.push(Folder {
                id: format!("AAF-{alias}="),
                name: name.into(),
                alias: Some(alias),
                parent: None,
            });
        }
        i.folders.push(Folder {
            id: "AAF-outbox=".into(),
            name: "Outbox".into(),
            alias: None,
            parent: None,
        });
        i.folders.push(Folder {
            id: "AAF-clients=".into(),
            name: "Clients".into(),
            alias: None,
            parent: None,
        });
        i.folders.push(Folder {
            id: "AAF-acme=".into(),
            name: "Acme".into(),
            alias: None,
            parent: Some("AAF-clients=".into()),
        });
        Self(Arc::new(Mutex::new(i)))
    }
}

fn resolve(s: &Inner, id_or_alias: &str) -> Option<String> {
    s.folders
        .iter()
        .find(|f| f.id == id_or_alias || f.alias == Some(id_or_alias))
        .map(|f| f.id.clone())
}

fn bump(s: &mut Inner, folder: &str, id: &str, removed: bool) {
    s.version += 1;
    let v = s.version;
    s.log.push((v, folder.to_owned(), id.to_owned(), removed));
}

impl Fake {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap()
    }

    pub fn folder_id(&self, alias: &str) -> String {
        resolve(&self.lock(), alias).expect("folder")
    }

    pub fn add(&self, folder: &str, raw: &[u8], seen: bool) -> String {
        let mut s = self.lock();
        let folder = resolve(&s, folder).expect("folder");
        s.next_id += 1;
        let id = format!("AAMk{}=", s.next_id);
        let received = 1_733_220_000_000 + s.next_id as i64 * 1000;
        s.messages.insert(
            id.clone(),
            Msg {
                folder: folder.clone(),
                raw: raw.to_vec(),
                read: seen,
                flagged: false,
                draft: false,
                received,
            },
        );
        bump(&mut s, &folder, &id, false);
        id
    }

    pub fn set_read(&self, id: &str, read: bool) {
        let mut s = self.lock();
        let folder = {
            let m = s.messages.get_mut(id).expect("message");
            m.read = read;
            m.folder.clone()
        };
        bump(&mut s, &folder, id, false);
    }

    pub fn hollow_deltas(&self, on: bool) {
        self.lock().hollow = on;
    }

    pub fn delete(&self, id: &str) {
        let mut s = self.lock();
        if let Some(m) = s.messages.remove(id) {
            bump(&mut s, &m.folder, id, true);
        }
    }

    pub fn expire_deltas(&self) {
        let mut s = self.lock();
        s.floor = s.version + 1;
    }

    pub fn throttle_next(&self, n: u32) {
        self.lock().throttle = n;
    }

    pub fn unauthorized_once(&self) {
        self.lock().unauthorized_once = true;
    }

    pub fn sent(&self) -> Vec<Vec<u8>> {
        self.lock().sent.clone()
    }

    pub fn exists(&self, id: &str) -> bool {
        self.lock().messages.contains_key(id)
    }

    pub fn find(&self, folder: &str) -> Vec<String> {
        let s = self.lock();
        let f = resolve(&s, folder).expect("folder");
        s.messages
            .iter()
            .filter(|(_, m)| m.folder == f)
            .map(|(i, _)| i.clone())
            .collect()
    }

    pub fn is_read(&self, id: &str) -> bool {
        self.lock().messages[id].read
    }

    pub fn is_flagged(&self, id: &str) -> bool {
        self.lock().messages[id].flagged
    }

    pub fn set_me(&self, v: Value) {
        self.lock().me = v;
    }

    pub fn set_contacts(&self, v: Vec<Value>) {
        self.lock().contacts = v;
    }

    pub fn requests(&self) -> Vec<String> {
        self.lock().requests.clone()
    }
}

fn err(status: u16, code: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(json!({"error": {"code": code, "message": message}})),
    )
        .into_response()
}

fn gate(f: &Fake, uri: &str, headers: &HeaderMap) -> Option<Response> {
    let mut s = f.lock();
    s.requests.push(uri.to_owned());
    if headers.get("authorization").is_none() {
        return Some(err(401, "InvalidAuthenticationToken", "no token"));
    }
    if s.unauthorized_once {
        s.unauthorized_once = false;
        return Some(err(401, "InvalidAuthenticationToken", "expired"));
    }
    if s.throttle > 0 {
        s.throttle -= 1;
        return Some(err(429, "ApplicationThrottled", "Too many requests"));
    }
    None
}

fn raw_headers(raw: &[u8]) -> Vec<Value> {
    let text = String::from_utf8_lossy(raw);
    let head = text.split("\r\n\r\n").next().unwrap_or("");
    head.lines()
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| json!({"name": n, "value": v.trim()}))
        .collect()
}

fn message_json(id: &str, m: &Msg) -> Value {
    json!({
        "id": id,
        "isRead": m.read,
        "isDraft": m.draft,
        "flag": {"flagStatus": if m.flagged { "flagged" } else { "notFlagged" }},
        "receivedDateTime": "2024-12-03T10:00:00Z",
        "internetMessageHeaders": raw_headers(&m.raw),
    })
}

fn query(q: &Option<String>, key: &str) -> Option<String> {
    q.as_deref()?.split('&').find_map(|p| {
        let (k, v) = p.split_once('=')?;
        (k == key).then(|| v.to_owned())
    })
}

pub async fn serve(fake: Fake) -> String {
    let app = Router::new()
        .route("/token", post(token))
        .route("/v1.0/me", get(me))
        .route("/v1.0/me/contacts", get(contacts))
        .route("/v1.0/me/mailFolders", get(folders))
        .route("/v1.0/me/mailFolders/{id}", get(folder))
        .route("/v1.0/me/mailFolders/{id}/childFolders", get(children))
        .route("/v1.0/me/mailFolders/{id}/messages/delta", get(delta))
        .route("/v1.0/me/mailFolders/{id}/messages", post(create))
        .route(
            "/v1.0/me/messages/{id}",
            get(one).patch(patch).delete(remove),
        )
        .route("/v1.0/me/messages/{id}/$value", get(value))
        .route("/v1.0/me/messages/{id}/move", post(move_to))
        .route("/v1.0/me/messages/{id}/copy", post(copy_to))
        .route("/v1.0/me/sendMail", post(send))
        .with_state(fake.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let base = format!("http://{addr}");
    fake.lock().base = base.clone();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    base
}

async fn token() -> Json<Value> {
    Json(json!({"access_token": "fake-access", "expires_in": 3600}))
}

fn folder_json(s: &Inner, f: &Folder) -> Value {
    let kids = s
        .folders
        .iter()
        .filter(|c| c.parent.as_deref() == Some(&f.id))
        .count();
    json!({"id": f.id, "displayName": f.name, "childFolderCount": kids})
}

async fn folders(State(f): State<Fake>, uri: axum::http::Uri, h: HeaderMap) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let s = f.lock();
    let v: Vec<Value> = s
        .folders
        .iter()
        .filter(|x| x.parent.is_none())
        .map(|x| folder_json(&s, x))
        .collect();
    Json(json!({"value": v})).into_response()
}

async fn children(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let s = f.lock();
    let v: Vec<Value> = s
        .folders
        .iter()
        .filter(|x| x.parent.as_deref() == Some(&id))
        .map(|x| folder_json(&s, x))
        .collect();
    Json(json!({"value": v})).into_response()
}

async fn folder(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let s = f.lock();
    match s
        .folders
        .iter()
        .find(|x| x.id == id || x.alias == Some(id.as_str()))
    {
        Some(x) => Json(folder_json(&s, x)).into_response(),
        None => err(
            404,
            "ErrorItemNotFound",
            "The specified folder could not be found.",
        ),
    }
}

async fn delta(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    RawQuery(q): RawQuery,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let s = f.lock();
    let Some(fid) = resolve(&s, &id) else {
        return err(404, "ErrorItemNotFound", "folder");
    };
    let page: usize = h
        .get("prefer")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split('=').nth(1))
        .and_then(|v| v.parse().ok())
        .unwrap_or(10);
    let link = |extra: &str| format!("{}/v1.0/me/mailFolders/{id}/messages/delta?{extra}", s.base);
    if let Some(tok) = query(&q, "$deltatoken") {
        let since: u64 = tok.parse().unwrap_or(0);
        if since < s.floor {
            return err(410, "SyncStateNotFound", "expired");
        }
        let mut ids: Vec<(String, bool)> = Vec::new();
        for (v, folder, mid, removed) in &s.log {
            if *v > since && *folder == fid {
                ids.retain(|(i, _)| i != mid);
                ids.push((mid.clone(), *removed));
            }
        }
        let value: Vec<Value> = ids
            .iter()
            .map(|(mid, removed)| match s.messages.get(mid) {
                Some(m) if !*removed && m.folder == fid && s.hollow => {
                    json!({"id": mid, "isRead": m.read})
                }
                Some(m) if !*removed && m.folder == fid => message_json(mid, m),
                _ => json!({"id": mid, "@removed": {"reason": "deleted"}}),
            })
            .collect();
        return Json(json!({
            "value": value,
            "@odata.deltaLink": link(&format!("$deltatoken={}", s.version)),
        }))
        .into_response();
    }
    let skip: usize = query(&q, "$skiptoken")
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let all: Vec<(&String, &Msg)> = s.messages.iter().filter(|(_, m)| m.folder == fid).collect();
    let chunk: Vec<Value> = all
        .iter()
        .skip(skip)
        .take(page)
        .map(|(i, m)| message_json(i, m))
        .collect();
    if skip + page < all.len() {
        Json(json!({
            "value": chunk,
            "@odata.nextLink": link(&format!("$skiptoken={}", skip + page)),
        }))
        .into_response()
    } else {
        Json(json!({
            "value": chunk,
            "@odata.deltaLink": link(&format!("$deltatoken={}", s.version)),
        }))
        .into_response()
    }
}

async fn one(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    match f.lock().messages.get(&id) {
        Some(m) => Json(message_json(&id, m)).into_response(),
        None => err(
            404,
            "ErrorItemNotFound",
            "The specified object was not found in the store.",
        ),
    }
}

async fn value(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    match f.lock().messages.get(&id) {
        Some(m) => m.raw.clone().into_response(),
        None => err(404, "ErrorItemNotFound", "not found"),
    }
}

async fn patch(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let mut s = f.lock();
    let folder = {
        let Some(m) = s.messages.get_mut(&id) else {
            return err(404, "ErrorItemNotFound", "not found");
        };
        if let Some(r) = b.get("isRead").and_then(Value::as_bool) {
            m.read = r;
        }
        if let Some(st) = b.pointer("/flag/flagStatus").and_then(Value::as_str) {
            m.flagged = st == "flagged";
        }
        m.folder.clone()
    };
    bump(&mut s, &folder, &id, false);
    let m = s.messages[&id].clone();
    Json(message_json(&id, &m)).into_response()
}

/// Real Graph moves a deleted message to Deleted Items, unless it is already there.
async fn remove(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let mut s = f.lock();
    let Some(m) = s.messages.get(&id).cloned() else {
        return err(404, "ErrorItemNotFound", "not found");
    };
    let trash = resolve(&s, "deleteditems").unwrap();
    if m.folder == trash {
        s.messages.remove(&id);
        bump(&mut s, &m.folder, &id, true);
    } else {
        relocate(&mut s, &id, &trash, true);
    }
    StatusCode::NO_CONTENT.into_response()
}

fn relocate(s: &mut Inner, id: &str, to: &str, remove_old: bool) -> String {
    let mut m = s.messages.get(id).cloned().expect("message");
    let old = m.folder.clone();
    s.next_id += 1;
    let new_id = format!("AAMk{}=", s.next_id);
    m.folder = to.to_owned();
    s.messages.insert(new_id.clone(), m);
    if remove_old {
        s.messages.remove(id);
        bump(s, &old, id, true);
    }
    bump(s, to, &new_id, false);
    new_id
}

async fn move_to(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    relocate_route(f, id, uri, h, b, true).await
}

async fn copy_to(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
    Json(b): Json<Value>,
) -> Response {
    relocate_route(f, id, uri, h, b, false).await
}

async fn relocate_route(
    f: Fake,
    id: String,
    uri: axum::http::Uri,
    h: HeaderMap,
    b: Value,
    remove_old: bool,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let mut s = f.lock();
    if !s.messages.contains_key(&id) {
        return err(404, "ErrorItemNotFound", "not found");
    }
    let Some(dest) = b
        .get("destinationId")
        .and_then(Value::as_str)
        .and_then(|d| resolve(&s, d))
    else {
        return err(400, "ErrorInvalidIdMalformed", "bad destination");
    };
    let new_id = relocate(&mut s, &id, &dest, remove_old);
    (StatusCode::CREATED, Json(json!({"id": new_id}))).into_response()
}

async fn create(
    State(f): State<Fake>,
    Path(folder): Path<String>,
    uri: axum::http::Uri,
    h: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    if h.get("content-type").and_then(|v| v.to_str().ok()) != Some("text/plain") {
        return err(415, "BadContentType", "MIME must be sent as text/plain");
    }
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(body.as_ref()) else {
        return err(400, "ErrorMimeContentInvalidBase64String", "not base64");
    };
    drop(h);
    let id = f.add(&folder, &raw, false);
    {
        let mut s = f.lock();
        s.messages.get_mut(&id).unwrap().draft = true;
    }
    (StatusCode::CREATED, Json(json!({"id": id}))).into_response()
}

async fn send(State(f): State<Fake>, uri: axum::http::Uri, h: HeaderMap, body: Bytes) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    let Ok(raw) = base64::engine::general_purpose::STANDARD.decode(body.as_ref()) else {
        return err(400, "ErrorMimeContentInvalidBase64String", "not base64");
    };
    f.lock().sent.push(raw.clone());
    f.add("sentitems", &raw, true);
    StatusCode::ACCEPTED.into_response()
}

pub struct NoStore;

#[async_trait]
impl RefreshTokenStore for NoStore {
    async fn save(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A Graph adapter talking to `fake` over a local socket.
pub async fn adapter_for(fake: &Fake, tuning: Tuning) -> GraphAdapter {
    let base = serve(fake.clone()).await;
    let mut ep = OAuthEndpoints::production("common");
    ep.microsoft_token = format!("{base}/token");
    let oauth = OAuthClient::new(
        mael_core::tls::test_http_client(),
        None,
        Some(ClientCredentials {
            client_id: "id".into(),
            client_secret: "secret".into(),
        }),
        ep,
    );
    let tokens = TokenSource::new(
        oauth,
        OAuthProvider::Microsoft,
        "refresh".into(),
        Arc::new(NoStore),
    );
    GraphAdapter::new(Client::new(
        tokens,
        Endpoints {
            api: format!("{base}/v1.0/me"),
        },
        tuning,
    ))
}

/// Tiny retry delays.
pub fn fast() -> Tuning {
    Tuning {
        concurrency: 4,
        backoff: std::time::Duration::from_millis(2),
        retries: 4,
    }
}

async fn me(State(f): State<Fake>, uri: axum::http::Uri, h: HeaderMap) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    Json(f.lock().me.clone()).into_response()
}

async fn contacts(State(f): State<Fake>, uri: axum::http::Uri, h: HeaderMap) -> Response {
    if let Some(r) = gate(&f, &uri.to_string(), &h) {
        return r;
    }
    Json(json!({"value": f.lock().contacts.clone()})).into_response()
}
