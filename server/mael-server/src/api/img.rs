//! Image proxy: remote images in mail load through the server, so the sender never sees the
//! reader's IP address, cookies or referrer, and known tracking pixels are dropped.
//!
//! URLs are signed with an HMAC over the target URL. Only the server hands out signed URLs
//! (the body endpoint rewrites `data-mael-src` attributes), so the proxy cannot be used to fetch
//! arbitrary addresses. Even signed targets are checked: only public hosts on ports 80 and 443.

use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::Router;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, KeyInit, Mac};
use mael_core::crypto::MasterKey;
use mael_store::images::{get_cached, put_cached, CachedImage};
use serde::Deserialize;
use sha2::{Digest, Sha256};

use super::error::ApiError;
use crate::state::AppState;

/// Largest image the proxy forwards.
pub const MAX_BYTES: usize = 10 * 1024 * 1024;
const MAX_REDIRECTS: usize = 3;
const FETCH_TIMEOUT: Duration = Duration::from_secs(15);
const CACHE_TTL_MS: i64 = 7 * 24 * 3600 * 1000;

/// Media types the proxy forwards. SVG is excluded on purpose: it can carry script.
const ALLOWED_TYPES: &[&str] = &[
    "image/png",
    "image/jpeg",
    "image/gif",
    "image/webp",
    "image/avif",
    "image/bmp",
    "image/x-icon",
    "image/vnd.microsoft.icon",
];

/// Hosts (and optionally a path prefix) of well-known tracking pixels and analytics beacons.
const TRACKERS: &[(&str, &str)] = &[
    ("google-analytics.com", ""),
    ("googletagmanager.com", ""),
    ("doubleclick.net", ""),
    ("facebook.com", "/tr"),
    ("list-manage.com", "/track"),
    ("mandrillapp.com", "/track"),
    ("sendgrid.net", "/wf/open"),
    ("convertkit.com", "/open"),
    ("mailtrack.io", ""),
    ("mixpanel.com", ""),
    ("track.hubspot.com", ""),
    ("hubspotemail.net", "/e2t"),
    ("sidekickopen", ""),
    ("pixel.watch", ""),
    ("open.mailgun", ""),
    ("email.mailchimpapp.com", "/track"),
    ("links.iterable.com", "/api/track"),
    ("cmail19.com", "/t/"),
];

/// Route of the proxy. Public: the signature is the credential, because `<img>` cannot send a
/// bearer token.
pub fn routes() -> Router<AppState> {
    Router::new().route("/img", get(proxy))
}

fn mac(key: &MasterKey) -> Hmac<Sha256> {
    Hmac::<Sha256>::new_from_slice(&key.derive("img")).expect("HMAC accepts any key length")
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) || !s.is_ascii() {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok())
        .collect()
}

/// The signature for `url`, as hex.
pub fn sign(key: &MasterKey, url: &str) -> String {
    let mut m = mac(key);
    m.update(url.as_bytes());
    hex(&m.finalize().into_bytes())
}

/// Whether `sig` is the signature of `url` (constant time).
pub fn verify(key: &MasterKey, url: &str, sig: &str) -> bool {
    let Some(sig) = unhex(sig) else {
        return false;
    };
    let mut m = mac(key);
    m.update(url.as_bytes());
    m.verify_slice(&sig).is_ok()
}

/// The path and query a client requests to see `url` through the proxy.
pub fn proxy_path(key: &MasterKey, url: &str) -> String {
    format!(
        "/api/v1/img?u={}&sig={}",
        URL_SAFE_NO_PAD.encode(url),
        sign(key, url)
    )
}

fn unescape(s: &str) -> String {
    s.replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

/// Replaces every `data-mael-src="<remote url>"` in sanitized HTML with a signed proxy URL.
/// Attributes with anything but an http(s) URL are removed.
pub fn sign_remote_images(key: &MasterKey, html: &str) -> String {
    const NEEDLE: &str = "data-mael-src=\"";
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find(NEEDLE) {
        out.push_str(&rest[..i]);
        let after = &rest[i + NEEDLE.len()..];
        let Some(end) = after.find('"') else {
            // Unterminated: drop the remainder rather than emit a broken attribute.
            return out;
        };
        let url = unescape(&after[..end]);
        if url.starts_with("http://") || url.starts_with("https://") {
            out.push_str(NEEDLE);
            out.push_str(&proxy_path(key, &url).replace('&', "&amp;"));
            out.push('"');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

fn is_tracker(host: &str, path: &str) -> bool {
    let host = host.to_ascii_lowercase();
    TRACKERS.iter().any(|(h, p)| {
        let host_hit = if h.contains('.') {
            host == *h || host.ends_with(&format!(".{h}"))
        } else {
            host.contains(h)
        };
        host_hit && path.starts_with(p)
    })
}

/// Whether an address is on the public internet.
pub(crate) fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            !(v.is_loopback()
                || v.is_private()
                || v.is_link_local()
                || v.is_unspecified()
                || v.is_broadcast()
                || v.is_multicast()
                || v.is_documentation()
                || o[0] == 0
                || (o[0] == 100 && (o[1] & 0xc0) == 64)
                || (o[0] == 192 && o[1] == 0 && o[2] == 0)
                || (o[0] == 198 && (o[1] & 0xfe) == 18)
                || o[0] >= 240)
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return is_public(IpAddr::V4(v4));
            }
            let s = v.segments();
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_multicast()
                || (s[0] & 0xfe00) == 0xfc00
                || (s[0] & 0xffc0) == 0xfe80
                || (s[0] == 0x2001 && s[1] == 0x0db8))
        }
    }
}

#[derive(Deserialize)]
struct Params {
    u: String,
    sig: String,
}

fn forbidden() -> ApiError {
    ApiError::new(
        StatusCode::FORBIDDEN,
        "forbidden",
        "invalid image signature",
    )
}

fn bad_gateway(msg: &'static str) -> ApiError {
    ApiError::new(StatusCode::BAD_GATEWAY, "image_unavailable", msg)
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn image_response(content_type: &str, bytes: Vec<u8>) -> Result<Response, ApiError> {
    let mut res = Response::new(axum::body::Body::from(bytes));
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(content_type).map_err(ApiError::internal)?,
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=604800, immutable"),
    );
    Ok(res)
}

async fn proxy(
    State(state): State<AppState>,
    Query(p): Query<Params>,
) -> Result<Response, ApiError> {
    let url = URL_SAFE_NO_PAD
        .decode(&p.u)
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .ok_or_else(forbidden)?;
    if !verify(&state.key, &url, &p.sig) {
        return Err(forbidden());
    }
    let parsed = reqwest::Url::parse(&url).map_err(|_| forbidden())?;
    if is_blocked_target(&parsed) {
        // Known tracker: answer "no content" so the mail renders without the beacon.
        let mut res = Response::new(axum::body::Body::empty());
        *res.status_mut() = StatusCode::NO_CONTENT;
        return Ok(res);
    }

    let url_hash = hex(&Sha256::digest(url.as_bytes()));
    {
        let mut conn = state.store.pool().acquire().await?;
        if let Some(hit) = get_cached(&mut conn, &url_hash, now_ms() - CACHE_TTL_MS).await? {
            if let Ok(bytes) = state.blobs.get_bytes(&hit.blob_hash).await {
                return image_response(&hit.content_type, bytes);
            }
        }
    }

    let host = parsed.host_str().unwrap_or_default().to_owned();
    let (content_type, bytes) = fetch(&state, parsed).await.inspect_err(|e| {
        // The host only: the full URL can identify the reader to the sender.
        tracing::info!(
            host,
            reason = e.message(),
            "image proxy could not load an image"
        );
    })?;
    let blob_hash = state
        .blobs
        .put_bytes(&bytes)
        .await
        .map_err(ApiError::internal)?;
    let mut conn = state.store.pool().acquire().await?;
    put_cached(
        &mut conn,
        &url_hash,
        &CachedImage {
            blob_hash,
            content_type: content_type.clone(),
        },
        now_ms(),
    )
    .await?;
    image_response(&content_type, bytes)
}

fn is_blocked_target(url: &reqwest::Url) -> bool {
    url.host_str().is_some_and(|h| is_tracker(h, url.path()))
}

/// Resolves `url`'s host and returns every address that may be contacted, in resolver order.
/// All of them are kept so a host whose first answer is unreachable (an IPv6 address in a
/// container without IPv6, say) is still reached through the next one.
async fn allowed_addrs(state: &AppState, url: &reqwest::Url) -> Result<Vec<SocketAddr>, ApiError> {
    if !matches!(url.scheme(), "http" | "https") {
        return Err(bad_gateway("unsupported scheme"));
    }
    let host = url.host_str().ok_or_else(|| bad_gateway("no host"))?;
    let port = url
        .port_or_known_default()
        .ok_or_else(|| bad_gateway("no port"))?;
    if !state.img_allow_private && port != 80 && port != 443 {
        return Err(bad_gateway("port not allowed"));
    }
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((host.trim_matches(['[', ']']), port))
        .await
        .map_err(|_| bad_gateway("host not found"))?
        .filter(|a| state.img_allow_private || is_public(a.ip()))
        .collect();
    if addrs.is_empty() {
        return Err(bad_gateway("address not allowed"));
    }
    Ok(addrs)
}

/// Media types that say nothing about the content; the bytes decide.
const GENERIC_TYPES: &[&str] = &[
    "",
    "application/octet-stream",
    "binary/octet-stream",
    "application/binary",
    "application/unknown",
    "image/jpg",
    "image/pjpeg",
    "image/x-png",
];

/// The image type the bytes start with, for raster formats the proxy forwards.
pub(crate) fn sniff(bytes: &[u8]) -> Option<&'static str> {
    let at = |i: usize, sig: &[u8]| bytes.get(i..i + sig.len()) == Some(sig);
    if at(0, b"\x89PNG\r\n\x1a\n") {
        Some("image/png")
    } else if at(0, b"\xff\xd8\xff") {
        Some("image/jpeg")
    } else if at(0, b"GIF87a") || at(0, b"GIF89a") {
        Some("image/gif")
    } else if at(0, b"RIFF") && at(8, b"WEBP") {
        Some("image/webp")
    } else if at(4, b"ftypavif") || at(4, b"ftypavis") {
        Some("image/avif")
    } else if at(0, b"BM") {
        Some("image/bmp")
    } else if at(0, b"\x00\x00\x01\x00") {
        Some("image/x-icon")
    } else {
        None
    }
}

/// Browsers announce what they render; some CDNs refuse requests that look like bots.
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36";
const ACCEPT: &str = "image/avif,image/webp,image/png,image/jpeg,image/*;q=0.8";

/// Downloads an image, following up to three redirects, re-checking every hop.
async fn fetch(state: &AppState, mut url: reqwest::Url) -> Result<(String, Vec<u8>), ApiError> {
    for _ in 0..=MAX_REDIRECTS {
        if is_blocked_target(&url) {
            return Err(bad_gateway("blocked"));
        }
        let addrs = allowed_addrs(state, &url).await?;
        let host = url.host_str().unwrap_or_default().to_owned();
        // Pin the connection to the addresses we just vetted, so DNS cannot change its mind.
        let tls = mael_imap::stream::tls_config()
            .map_err(|_| bad_gateway("no CA certificates available"))?;
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured((*tls).clone())
            .redirect(reqwest::redirect::Policy::none())
            .resolve_to_addrs(host.trim_matches(['[', ']']), &addrs)
            .timeout(FETCH_TIMEOUT)
            .user_agent(USER_AGENT)
            .no_proxy()
            .build()
            .map_err(ApiError::internal)?;
        let mut res = client
            .get(url.clone())
            .header(header::ACCEPT, ACCEPT)
            .send()
            .await
            .map_err(|_| bad_gateway("fetch failed"))?;
        if res.status().is_redirection() {
            let next = res
                .headers()
                .get(header::LOCATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|l| url.join(l).ok())
                .ok_or_else(|| bad_gateway("bad redirect"))?;
            url = next;
            continue;
        }
        if !res.status().is_success() {
            return Err(bad_gateway("upstream error"));
        }
        let ctype = res
            .headers()
            .get(header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .map(|v| {
                v.split(';')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .to_ascii_lowercase()
            })
            .unwrap_or_default();
        let declared_ok = ALLOWED_TYPES.contains(&ctype.as_str());
        if !declared_ok && !GENERIC_TYPES.contains(&ctype.as_str()) {
            return Err(bad_gateway("not an allowed image type"));
        }
        if res.content_length().is_some_and(|n| n > MAX_BYTES as u64) {
            return Err(bad_gateway("image too large"));
        }
        let mut bytes = Vec::new();
        while let Some(chunk) = res.chunk().await.map_err(|_| bad_gateway("fetch failed"))? {
            if bytes.len() + chunk.len() > MAX_BYTES {
                return Err(bad_gateway("image too large"));
            }
            bytes.extend_from_slice(&chunk);
        }
        // Many mail CDNs label images `application/octet-stream` or `image/jpg`: serve those by
        // what the bytes are, and only if they are a raster format we forward.
        let ctype = if declared_ok {
            ctype
        } else {
            sniff(&bytes)
                .ok_or_else(|| bad_gateway("not an allowed image type"))?
                .to_owned()
        };
        return Ok((ctype, bytes));
    }
    Err(bad_gateway("too many redirects"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> MasterKey {
        MasterKey::from_bytes([9; 32])
    }

    #[test]
    fn signature_round_trips_and_rejects_tampering() {
        let k = key();
        let sig = sign(&k, "https://example.com/a.png");
        assert!(verify(&k, "https://example.com/a.png", &sig));
        assert!(!verify(&k, "https://example.com/b.png", &sig));
        assert!(!verify(&k, "https://example.com/a.png", "00"));
        assert!(!verify(&k, "https://example.com/a.png", "zz"));
        assert!(!verify(
            &MasterKey::from_bytes([1; 32]),
            "https://example.com/a.png",
            &sig
        ));
    }

    #[test]
    fn rewrites_remote_images_to_signed_urls() {
        let k = key();
        let html = r#"<p><img data-mael-src="https://e.com/a.png?x=1&amp;y=2" alt="a"><img data-mael-src="javascript:alert(1)"></p>"#;
        let out = sign_remote_images(&k, html);
        assert!(out.contains("data-mael-src=\"/api/v1/img?u="));
        assert!(!out.contains("javascript"));
        assert!(!out.contains("e.com"));
        let u = out
            .split("u=")
            .nth(1)
            .unwrap()
            .split("&amp;")
            .next()
            .unwrap();
        let sig = out.split("sig=").nth(1).unwrap().split('"').next().unwrap();
        let url = String::from_utf8(URL_SAFE_NO_PAD.decode(u).unwrap()).unwrap();
        assert_eq!(url, "https://e.com/a.png?x=1&y=2");
        assert!(verify(&k, &url, sig));
    }

    #[test]
    fn knows_trackers_and_private_addresses() {
        assert!(is_tracker("www.google-analytics.com", "/collect"));
        assert!(is_tracker("www.facebook.com", "/tr"));
        assert!(!is_tracker("www.facebook.com", "/photo.png"));
        assert!(!is_tracker("example.com", "/logo.png"));
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "192.168.0.1",
            "169.254.169.254",
            "::1",
            "fd00::1",
            "::ffff:127.0.0.1",
            "100.64.0.1",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in ["93.184.216.34", "2606:2800:220:1::1"] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
    }
}
