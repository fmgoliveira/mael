//! Client address and scheme resolution behind a reverse proxy.
//!
//! `X-Forwarded-For` and `X-Forwarded-Proto` are client-controllable unless a trusted proxy
//! overwrites them, so they are only honoured when `MAEL_TRUST_PROXY=true`. With a single
//! proxy in front (the host nginx using `$proxy_add_x_forwarded_for`), the right-most
//! `X-Forwarded-For` entry is the one the proxy itself observed; left entries are
//! client-supplied and ignored.

use std::net::{IpAddr, SocketAddr};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::HeaderMap;
use axum::middleware::Next;
use axum::response::Response;

/// What the server knows about the caller of a request. Inserted as a request extension.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientInfo {
    /// Caller address (proxy-reported when trusted, else the TCP peer).
    pub ip: IpAddr,
    /// Whether the original request used HTTPS (only known behind a trusted proxy).
    pub https: bool,
}

/// Works out [`ClientInfo`] from the TCP peer and, when trusted, the forwarding headers.
pub fn resolve(peer: IpAddr, headers: &HeaderMap, trust_proxy: bool) -> ClientInfo {
    if !trust_proxy {
        return ClientInfo {
            ip: peer,
            https: false,
        };
    }
    let ip = headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.rsplit(',').next())
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(peer);
    let https = headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.trim().eq_ignore_ascii_case("https"));
    ClientInfo { ip, https }
}

/// Middleware that attaches [`ClientInfo`] to every request.
pub async fn attach_client_info(
    State(trust_proxy): State<bool>,
    mut req: Request,
    next: Next,
) -> Response {
    let peer_ip = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map_or(IpAddr::from([127, 0, 0, 1]), |c| c.0.ip());
    let info = resolve(peer_ip, req.headers(), trust_proxy);
    req.extensions_mut().insert(info);
    next.run(req).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(xff: &str, proto: &str) -> HeaderMap {
        let mut h = HeaderMap::new();
        h.insert("x-forwarded-for", xff.parse().unwrap());
        h.insert("x-forwarded-proto", proto.parse().unwrap());
        h
    }

    #[test]
    fn ignores_headers_unless_trusted() {
        let peer: IpAddr = "10.0.0.1".parse().unwrap();
        let info = resolve(peer, &headers("203.0.113.9", "https"), false);
        assert_eq!(
            info,
            ClientInfo {
                ip: peer,
                https: false
            }
        );
    }

    #[test]
    fn trusted_uses_rightmost_entry() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let info = resolve(peer, &headers("1.2.3.4, 203.0.113.9", "https"), true);
        assert_eq!(info.ip, "203.0.113.9".parse::<IpAddr>().unwrap());
        assert!(info.https);
    }

    #[test]
    fn garbage_falls_back_to_peer() {
        let peer: IpAddr = "127.0.0.1".parse().unwrap();
        let info = resolve(peer, &headers("not-an-ip", "http"), true);
        assert_eq!(info.ip, peer);
        assert!(!info.https);
    }
}
