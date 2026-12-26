//! `GET /s/{token}`: the one route that serves a user's file to someone who is not signed in.
//!
//! * The token is 256 random bits; only its SHA-256 is in the database.
//! * Unknown, expired and revoked tokens (and malformed ones) answer with the same 404, so
//!   nothing tells them apart. Misses count against a per-address limit.
//! * The answer is always a download (`attachment`, `application/octet-stream`, `nosniff`, a
//!   sandboxing CSP): the stored media type is the sender's claim and is never trusted.
//! * Nothing here logs the token; the request span redacts the path (see `api::router`).

use std::net::IpAddr;
use std::time::Instant;

use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use futures_util::stream;
use mael_store::shares;
use tokio::io::{AsyncReadExt, AsyncSeekExt};

use crate::proxy::ClientInfo;
use crate::state::AppState;

/// The public route, to be merged outside `/api/v1`.
pub fn routes() -> Router<AppState> {
    Router::new().route("/s/{token}", get(download))
}

/// Tokens are 32 random bytes in URL-safe base64 without padding.
const TOKEN_LEN: usize = 43;
const CHUNK: usize = 64 * 1024;

fn well_formed(token: &str) -> bool {
    token.len() == TOKEN_LEN
        && token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn hardened(mut res: Response) -> Response {
    let h = res.headers_mut();
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    h.insert(
        "x-robots-tag",
        HeaderValue::from_static("noindex, nofollow, noarchive"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    res
}

/// The answer for every link that does not work, whatever the reason.
fn not_found() -> Response {
    let mut res = Response::new(Body::from("Not found"));
    *res.status_mut() = StatusCode::NOT_FOUND;
    res.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    hardened(res)
}

fn too_many() -> Response {
    let mut res = Response::new(Body::from("Too many requests"));
    *res.status_mut() = StatusCode::TOO_MANY_REQUESTS;
    res.headers_mut()
        .insert(header::RETRY_AFTER, HeaderValue::from_static("60"));
    hardened(res)
}

/// A byte range of a file of `size` bytes: `Ok(None)` for no usable header (serve it all),
/// `Err(())` for one that cannot be satisfied. Only a single range is honoured.
fn parse_range(h: &HeaderMap, size: u64) -> Result<Option<(u64, u64)>, ()> {
    let Some(v) = h.get(header::RANGE).and_then(|v| v.to_str().ok()) else {
        return Ok(None);
    };
    let Some(spec) = v.trim().strip_prefix("bytes=") else {
        return Ok(None);
    };
    if spec.contains(',') {
        return Ok(None);
    }
    let Some((a, b)) = spec.split_once('-') else {
        return Ok(None);
    };
    let (a, b) = (a.trim(), b.trim());
    if size == 0 {
        return Err(());
    }
    let (start, end) = if a.is_empty() {
        // The last `n` bytes.
        let n: u64 = b.parse().map_err(|_| ())?;
        if n == 0 {
            return Err(());
        }
        (size.saturating_sub(n), size - 1)
    } else {
        let start: u64 = a.parse().map_err(|_| ())?;
        let end: u64 = if b.is_empty() {
            size - 1
        } else {
            b.parse::<u64>().map_err(|_| ())?.min(size - 1)
        };
        (start, end)
    };
    if start > end || start >= size {
        return Err(());
    }
    Ok(Some((start, end)))
}

/// `Content-Disposition` with a plain ASCII fallback and the real name as RFC 5987.
fn disposition(name: &str) -> HeaderValue {
    let ascii: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_graphic() || c == ' ' {
                c
            } else {
                '_'
            }
        })
        .filter(|c| *c != '"' && *c != '\\')
        .collect();
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    HeaderValue::from_str(&format!(
        "attachment; filename=\"{ascii}\"; filename*=UTF-8''{encoded}"
    ))
    .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

async fn download(
    State(s): State<AppState>,
    Extension(client): Extension<ClientInfo>,
    Path(token): Path<String>,
    headers: HeaderMap,
) -> Response {
    let ip: IpAddr = client.ip;
    if !s.shares.limiter.allow(ip, Instant::now()) {
        return too_many();
    }
    let miss = |ip: IpAddr| {
        s.shares.limiter.miss(ip);
        not_found()
    };
    if !well_formed(&token) {
        return miss(ip);
    }
    let found = async {
        let mut conn = s.store.pool().acquire().await.ok()?;
        shares::by_token_hash(&mut conn, &shares::token_hash(&token))
            .await
            .ok()?
    }
    .await;
    let now = super::shares::now_ms();
    let Some(file) = found.filter(|f| f.live(now)) else {
        return miss(ip);
    };
    let Ok(mut blob) = s.blobs.get(&file.blob_hash).await else {
        return miss(ip);
    };
    let Ok(size) = blob.metadata().await.map(|m| m.len()) else {
        return miss(ip);
    };
    let range = match parse_range(&headers, size) {
        Ok(r) => r,
        Err(()) => {
            let mut res = Response::new(Body::empty());
            *res.status_mut() = StatusCode::RANGE_NOT_SATISFIABLE;
            if let Ok(v) = HeaderValue::from_str(&format!("bytes */{size}")) {
                res.headers_mut().insert(header::CONTENT_RANGE, v);
            }
            return hardened(res);
        }
    };
    let (start, end) = range.unwrap_or((0, size.saturating_sub(1)));
    let len = if size == 0 { 0 } else { end - start + 1 };
    if start > 0 && blob.seek(std::io::SeekFrom::Start(start)).await.is_err() {
        return miss(ip);
    }
    // A download counts when it starts from the beginning, so resumed or ranged reads do not inflate it.
    if start == 0 {
        if let Ok(mut conn) = s.store.pool().acquire().await {
            let _ = shares::count_download(&mut conn, &file.id).await;
        }
    }
    // Chunks are read on demand: memory stays flat whatever the size of the file.
    let body = Body::from_stream(stream::unfold((blob, len), |(mut f, left)| async move {
        if left == 0 {
            return None;
        }
        let mut buf = vec![0u8; CHUNK.min(usize::try_from(left).unwrap_or(CHUNK))];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(buf), (f, left - n as u64)))
            }
            Err(e) => Some((Err(e), (f, 0))),
        }
    }));
    let mut res = Response::new(body);
    if range.is_some() {
        *res.status_mut() = StatusCode::PARTIAL_CONTENT;
        if let Ok(v) = HeaderValue::from_str(&format!("bytes {start}-{end}/{size}")) {
            res.headers_mut().insert(header::CONTENT_RANGE, v);
        }
    }
    let h = res.headers_mut();
    h.insert(header::ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/octet-stream"),
    );
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(len));
    h.insert(header::CONTENT_DISPOSITION, disposition(&file.filename));
    hardened(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(v: &str, size: u64) -> Result<Option<(u64, u64)>, ()> {
        let mut h = HeaderMap::new();
        h.insert(header::RANGE, HeaderValue::from_str(v).unwrap());
        parse_range(&h, size)
    }

    #[test]
    fn ranges() {
        assert_eq!(range("bytes=0-9", 100), Ok(Some((0, 9))));
        assert_eq!(range("bytes=90-", 100), Ok(Some((90, 99))));
        assert_eq!(range("bytes=-10", 100), Ok(Some((90, 99))));
        assert_eq!(range("bytes=50-500", 100), Ok(Some((50, 99))));
        assert_eq!(range("bytes=100-", 100), Err(()));
        assert_eq!(range("bytes=9-3", 100), Err(()));
        assert_eq!(range("bytes=-0", 100), Err(()));
        assert_eq!(range("bytes=a-b", 100), Err(()));
        // Several ranges, other units and no header serve the whole file.
        assert_eq!(range("bytes=0-1,5-6", 100), Ok(None));
        assert_eq!(range("items=0-1", 100), Ok(None));
        assert_eq!(parse_range(&HeaderMap::new(), 100), Ok(None));
    }

    #[test]
    fn token_shape() {
        assert!(well_formed(&"a".repeat(43)));
        assert!(!well_formed(&"a".repeat(42)));
        assert!(!well_formed(&format!("{}/", "a".repeat(42))));
        assert!(!well_formed("../../etc/passwd"));
    }

    #[test]
    fn file_names_cannot_break_the_header() {
        let v = disposition("re\"po\r\nrt é.pdf");
        let s = v.to_str().unwrap();
        assert!(s.starts_with("attachment; filename=\""));
        assert!(!s.contains('\r') && !s.contains('\n'));
        assert!(s.contains("filename*=UTF-8''re%22po%0D%0Art%20%C3%A9.pdf"));
    }
}
