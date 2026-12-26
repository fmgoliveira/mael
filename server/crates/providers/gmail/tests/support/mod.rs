//! A small stateful fake of the Gmail REST API: enough behaviour (labels, history, trash,
//! pagination, throttling) to run the shared adapter conformance suite and the error-path tests
//! without Google.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use axum::body::Bytes;
use axum::extract::{Path, Query, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::{json, Value};

#[derive(Clone)]
pub struct Msg {
    pub labels: BTreeSet<String>,
    pub raw: Vec<u8>,
    pub internal_date: i64,
}

#[derive(Clone)]
pub enum Event {
    Added(String, Vec<String>),
    Deleted(String, Vec<String>),
    LabelsAdded(String, Vec<String>, Vec<String>),
    LabelsRemoved(String, Vec<String>, Vec<String>),
}

#[derive(Default)]
pub struct Inner {
    pub messages: BTreeMap<String, Msg>,
    pub history: Vec<(u64, Event)>,
    pub counter: u64,
    pub next_id: u64,
    pub history_floor: u64,
    pub sent: Vec<Vec<u8>>,
    pub throttle: u32,
    pub unauthorized_once: bool,
    pub requests: Vec<String>,
    pub list_calls: u32,
    pub get_calls: u32,
    pub user_labels: Vec<(String, String)>,
    pub send_as: Vec<Value>,
    pub people: Vec<Value>,
}

#[derive(Clone, Default)]
pub struct Fake(pub Arc<Mutex<Inner>>);

impl Fake {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.0.lock().unwrap()
    }

    pub fn add(&self, labels: &[&str], raw: &[u8]) -> String {
        let mut s = self.lock();
        s.next_id += 1;
        s.counter += 1;
        let id = format!("m{}", s.next_id);
        let labels: BTreeSet<String> = labels.iter().map(|l| (*l).to_owned()).collect();
        let c = s.counter;
        s.history.push((
            c,
            Event::Added(id.clone(), labels.iter().cloned().collect()),
        ));
        let date = 1_733_220_000_000 + i64::from(s.counter as i32) * 1000;
        s.messages.insert(
            id.clone(),
            Msg {
                labels,
                raw: raw.to_vec(),
                internal_date: date,
            },
        );
        id
    }

    pub fn change_labels(&self, id: &str, add: &[&str], remove: &[&str]) {
        let mut s = self.lock();
        change(&mut s, id, add, remove);
    }

    pub fn delete(&self, id: &str) {
        let mut s = self.lock();
        remove(&mut s, id);
    }

    pub fn labels_of(&self, id: &str) -> Vec<String> {
        self.lock()
            .messages
            .get(id)
            .map(|m| m.labels.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn exists(&self, id: &str) -> bool {
        self.lock().messages.contains_key(id)
    }

    pub fn expire_history(&self) {
        let mut s = self.lock();
        s.history_floor = s.counter + 1;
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

    pub fn count(&self, what: &str) -> u32 {
        let s = self.lock();
        match what {
            "list" => s.list_calls,
            _ => s.get_calls,
        }
    }

    pub fn add_user_label(&self, id: &str, name: &str) {
        self.lock().user_labels.push((id.into(), name.into()));
    }

    pub fn set_send_as(&self, v: Vec<Value>) {
        self.lock().send_as = v;
    }

    pub fn set_people(&self, v: Vec<Value>) {
        self.lock().people = v;
    }

    pub fn requests(&self) -> Vec<String> {
        self.lock().requests.clone()
    }
}

fn change(s: &mut Inner, id: &str, add: &[&str], rem: &[&str]) {
    let Some(m) = s.messages.get_mut(id) else {
        return;
    };
    let added: Vec<String> = add
        .iter()
        .filter(|l| m.labels.insert((**l).to_owned()))
        .map(|l| (*l).to_owned())
        .collect();
    let removed: Vec<String> = rem
        .iter()
        .filter(|l| m.labels.remove(**l))
        .map(|l| (*l).to_owned())
        .collect();
    let now: Vec<String> = m.labels.iter().cloned().collect();
    if !added.is_empty() {
        s.counter += 1;
        let c = s.counter;
        s.history
            .push((c, Event::LabelsAdded(id.to_owned(), now.clone(), added)));
    }
    if !removed.is_empty() {
        s.counter += 1;
        let c = s.counter;
        s.history
            .push((c, Event::LabelsRemoved(id.to_owned(), now, removed)));
    }
}

fn remove(s: &mut Inner, id: &str) {
    if let Some(m) = s.messages.remove(id) {
        s.counter += 1;
        let c = s.counter;
        s.history.push((
            c,
            Event::Deleted(id.to_owned(), m.labels.into_iter().collect()),
        ));
    }
}

fn err(status: u16, reason: &str, message: &str) -> Response {
    (
        StatusCode::from_u16(status).unwrap(),
        Json(
            json!({"error": {"code": status, "message": message, "errors": [{"reason": reason}]}}),
        ),
    )
        .into_response()
}

/// Applies the knobs that make a request fail on purpose. Returns the failure, if any.
fn gate(f: &Fake, uri: &str) -> Option<Response> {
    let mut s = f.lock();
    s.requests.push(uri.to_owned());
    if s.unauthorized_once {
        s.unauthorized_once = false;
        return Some(err(401, "authError", "Invalid Credentials"));
    }
    if s.throttle > 0 {
        s.throttle -= 1;
        return Some(err(429, "rateLimitExceeded", "Too many requests"));
    }
    None
}

fn header_value(raw: &[u8], name: &str) -> Option<(String, String)> {
    let text = String::from_utf8_lossy(raw);
    let head = text.split("\r\n\r\n").next().unwrap_or("");
    head.lines()
        .find_map(|l| {
            l.split_once(':')
                .filter(|(n, _)| n.eq_ignore_ascii_case(name))
        })
        .map(|(n, v)| (n.to_owned(), v.trim().to_owned()))
}

fn message_json(id: &str, m: &Msg, format: &str, wanted: &[String]) -> Value {
    let mut v = json!({
        "id": id, "threadId": format!("t-{id}"),
        "labelIds": m.labels.iter().collect::<Vec<_>>(),
        "internalDate": m.internal_date.to_string(),
        "sizeEstimate": m.raw.len(),
    });
    if format == "raw" {
        v["raw"] = json!(URL_SAFE_NO_PAD.encode(&m.raw));
    } else {
        // Real Gmail returns names as they appear in the message; lower-casing them here
        // proves the adapter does not depend on that.
        let headers: Vec<Value> = wanted
            .iter()
            .filter_map(|w| header_value(&m.raw, w))
            .map(|(n, val)| json!({"name": n.to_ascii_lowercase(), "value": val}))
            .collect();
        let mime = header_value(&m.raw, "Content-Type")
            .map(|(_, v)| v)
            .unwrap_or_else(|| "text/plain".into());
        v["payload"] =
            json!({"mimeType": mime.split(';').next().unwrap_or(""), "headers": headers});
    }
    v
}

fn pairs(q: &str) -> Vec<(String, String)> {
    q.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (k.to_owned(), v.replace('+', " "))
        })
        .collect()
}

pub async fn serve(fake: Fake) -> String {
    let app = Router::new()
        .route("/token", post(token))
        .route("/gmail/v1/users/me/profile", get(profile))
        .route("/gmail/v1/users/me/labels", get(labels))
        .route("/gmail/v1/users/me/messages", get(list).post(insert))
        .route(
            "/gmail/v1/users/me/messages/{id}",
            get(get_message).delete(delete_message),
        )
        .route("/gmail/v1/users/me/messages/{id}/modify", post(modify))
        .route("/gmail/v1/users/me/messages/{id}/trash", post(trash))
        .route("/gmail/v1/users/me/messages/{id}/untrash", post(untrash))
        .route("/gmail/v1/users/me/history", get(history))
        .route("/gmail/v1/users/me/drafts", post(draft))
        .route("/gmail/v1/users/me/settings/sendAs", get(send_as))
        .route("/people/v1/people/me/connections", get(people))
        .route("/upload/gmail/v1/users/me/messages/send", post(send))
        .with_state(fake);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    format!("http://{addr}")
}

async fn token() -> Json<Value> {
    Json(json!({"access_token": "fake-access", "expires_in": 3600}))
}

async fn profile(State(f): State<Fake>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let s = f.lock();
    Json(json!({"emailAddress": "me@example.com", "historyId": s.counter.to_string()}))
        .into_response()
}

async fn labels(State(f): State<Fake>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let s = f.lock();
    let mut l: Vec<Value> = [
        "INBOX",
        "SENT",
        "DRAFT",
        "TRASH",
        "SPAM",
        "UNREAD",
        "STARRED",
        "IMPORTANT",
        "CATEGORY_PROMOTIONS",
    ]
    .iter()
    .map(|id| json!({"id": id, "name": id, "type": "system"}))
    .collect();
    for (id, name) in &s.user_labels {
        l.push(json!({"id": id, "name": name, "type": "user"}));
    }
    Json(json!({"labels": l})).into_response()
}

async fn list(State(f): State<Fake>, uri: axum::http::Uri, RawQuery(q): RawQuery) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let q = pairs(&q.unwrap_or_default());
    let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
    let label = get("labelIds");
    let max: usize = get("maxResults")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100)
        .min(500);
    let offset: usize = get("pageToken").and_then(|v| v.parse().ok()).unwrap_or(0);
    let include_all = get("includeSpamTrash").is_some();
    let mut s = f.lock();
    s.list_calls += 1;
    let ids: Vec<&String> = s
        .messages
        .iter()
        .filter(|(_, m)| match &label {
            Some(l) => m.labels.contains(l),
            None => include_all || !(m.labels.contains("TRASH") || m.labels.contains("SPAM")),
        })
        .map(|(id, _)| id)
        .collect();
    let page: Vec<Value> = ids
        .iter()
        .skip(offset)
        .take(max)
        .map(|id| json!({"id": id, "threadId": format!("t-{id}")}))
        .collect();
    let mut out = json!({"messages": page});
    if offset + max < ids.len() {
        out["nextPageToken"] = json!((offset + max).to_string());
    }
    Json(out).into_response()
}

async fn get_message(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    RawQuery(q): RawQuery,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let q = pairs(&q.unwrap_or_default());
    let format = q
        .iter()
        .find(|(k, _)| k == "format")
        .map_or("metadata", |(_, v)| v.as_str())
        .to_owned();
    let wanted: Vec<String> = q
        .iter()
        .filter(|(k, _)| k == "metadataHeaders")
        .map(|(_, v)| v.clone())
        .collect();
    let mut s = f.lock();
    s.get_calls += 1;
    match s.messages.get(&id) {
        Some(m) => Json(message_json(&id, m, &format, &wanted)).into_response(),
        None => err(404, "notFound", "Requested entity was not found."),
    }
}

async fn delete_message(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let mut s = f.lock();
    if !s.messages.contains_key(&id) {
        return err(404, "notFound", "Requested entity was not found.");
    }
    remove(&mut s, &id);
    StatusCode::NO_CONTENT.into_response()
}

async fn modify(
    State(f): State<Fake>,
    Path(id): Path<String>,
    uri: axum::http::Uri,
    Json(b): Json<Value>,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let list = |k: &str| -> Vec<String> {
        b[k].as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default()
    };
    let (add, rem) = (list("addLabelIds"), list("removeLabelIds"));
    let mut s = f.lock();
    if !s.messages.contains_key(&id) {
        return err(404, "notFound", "Requested entity was not found.");
    }
    let a: Vec<&str> = add.iter().map(String::as_str).collect();
    let r: Vec<&str> = rem.iter().map(String::as_str).collect();
    change(&mut s, &id, &a, &r);
    Json(json!({"id": id})).into_response()
}

async fn trash(State(f): State<Fake>, Path(id): Path<String>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let mut s = f.lock();
    if !s.messages.contains_key(&id) {
        return err(404, "notFound", "Requested entity was not found.");
    }
    change(&mut s, &id, &["TRASH"], &["INBOX"]);
    Json(json!({"id": id})).into_response()
}

async fn untrash(State(f): State<Fake>, Path(id): Path<String>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let mut s = f.lock();
    if !s.messages.contains_key(&id) {
        return err(404, "notFound", "Requested entity was not found.");
    }
    change(&mut s, &id, &[], &["TRASH"]);
    Json(json!({"id": id})).into_response()
}

async fn history(State(f): State<Fake>, uri: axum::http::Uri, RawQuery(q): RawQuery) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let q = pairs(&q.unwrap_or_default());
    let start: u64 = match q
        .iter()
        .find(|(k, _)| k == "startHistoryId")
        .and_then(|(_, v)| v.parse().ok())
    {
        Some(s) => s,
        None => return err(400, "invalidArgument", "Invalid startHistoryId"),
    };
    let s = f.lock();
    if start < s.history_floor {
        return err(404, "notFound", "Requested entity was not found.");
    }
    let msg = |id: &String, labels: &Vec<String>| json!({"id": id, "threadId": format!("t-{id}"), "labelIds": labels});
    let records: Vec<Value> = s
        .history
        .iter()
        .filter(|(h, _)| *h > start)
        .map(|(h, e)| {
            let mut r = json!({"id": h.to_string()});
            match e {
                Event::Added(id, l) => r["messagesAdded"] = json!([{"message": msg(id, l)}]),
                Event::Deleted(id, l) => r["messagesDeleted"] = json!([{"message": msg(id, l)}]),
                Event::LabelsAdded(id, l, c) => {
                    r["labelsAdded"] = json!([{"message": msg(id, l), "labelIds": c}])
                }
                Event::LabelsRemoved(id, l, c) => {
                    r["labelsRemoved"] = json!([{"message": msg(id, l), "labelIds": c}])
                }
            }
            r
        })
        .collect();
    let mut out = json!({"historyId": s.counter.to_string()});
    if !records.is_empty() {
        out["history"] = json!(records);
    }
    Json(out).into_response()
}

async fn insert(State(f): State<Fake>, uri: axum::http::Uri, Json(b): Json<Value>) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let raw = URL_SAFE_NO_PAD
        .decode(b["raw"].as_str().unwrap_or(""))
        .unwrap_or_default();
    let labels: Vec<String> = b["labelIds"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let l: Vec<&str> = labels.iter().map(String::as_str).collect();
    let id = f.add(&l, &raw);
    Json(json!({"id": id, "labelIds": labels})).into_response()
}

async fn draft(State(f): State<Fake>, uri: axum::http::Uri, Json(b): Json<Value>) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    let raw = URL_SAFE_NO_PAD
        .decode(b["message"]["raw"].as_str().unwrap_or(""))
        .unwrap_or_default();
    let id = f.add(&["DRAFT"], &raw);
    Json(json!({"id": format!("r{id}"), "message": {"id": id}})).into_response()
}

async fn send(
    State(f): State<Fake>,
    uri: axum::http::Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    if headers.get("content-type").and_then(|v| v.to_str().ok()) != Some("message/rfc822") {
        return err(400, "invalidArgument", "bad content type");
    }
    f.lock().sent.push(body.to_vec());
    let id = f.add(&["SENT"], &body);
    Json(json!({"id": id, "labelIds": ["SENT"]})).into_response()
}

pub fn _unused(_: Query<()>) {}

use async_trait::async_trait;
use mael_core::oauth::{
    ClientCredentials, Endpoints as OAuthEndpoints, OAuthClient, OAuthProvider, RefreshTokenStore,
    TokenSource,
};
use mael_gmail::{Client, Endpoints, GmailAdapter, Tuning};

pub struct NoStore;

#[async_trait]
impl RefreshTokenStore for NoStore {
    async fn save(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
}

/// A Gmail adapter talking to `fake` over a local socket.
pub async fn adapter_for(fake: &Fake, tuning: Tuning) -> GmailAdapter {
    let base = serve(fake.clone()).await;
    let mut ep = OAuthEndpoints::production("common");
    ep.google_token = format!("{base}/token");
    let oauth = OAuthClient::new(
        mael_core::tls::test_http_client(),
        Some(ClientCredentials {
            client_id: "id".into(),
            client_secret: "secret".into(),
        }),
        None,
        ep,
    );
    let tokens = TokenSource::new(
        oauth,
        OAuthProvider::Google,
        "refresh".into(),
        Arc::new(NoStore),
    );
    GmailAdapter::new(Client::new(
        tokens,
        Endpoints {
            api: format!("{base}/gmail/v1/users/me"),
            upload: format!("{base}/upload/gmail/v1/users/me"),
            people: format!("{base}/people/v1"),
            calendar: format!("{base}/calendar/v3"),
        },
        tuning,
    ))
}

/// No rate limiting and tiny retry delays.
pub fn fast() -> Tuning {
    Tuning {
        units_per_second: 1_000_000.0,
        backoff: std::time::Duration::from_millis(2),
        retries: 4,
    }
}

async fn send_as(State(f): State<Fake>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    Json(json!({"sendAs": f.lock().send_as.clone()})).into_response()
}

async fn people(State(f): State<Fake>, uri: axum::http::Uri) -> Response {
    if let Some(r) = gate(&f, &uri.to_string()) {
        return r;
    }
    Json(json!({"connections": f.lock().people.clone()})).into_response()
}
