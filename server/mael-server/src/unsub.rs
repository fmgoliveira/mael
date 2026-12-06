//! The HTTPS request of a one-click unsubscribe (RFC 8058).
//!
//! The address comes from a mail header, so it is untrusted: only https, public addresses,
//! standard port, the connection pinned to the vetted address, and no redirects (the RFC says
//! a POST must not be replayed elsewhere).

use std::time::Duration;

use async_trait::async_trait;
use mael_sync::unsubscribe::OneClickPoster;

use crate::api::img::is_public;

const TIMEOUT: Duration = Duration::from_secs(15);

/// Posts one-click unsubscribe requests.
pub struct HttpPoster {
    /// Test servers listen on loopback; real deployments never allow it.
    pub allow_private: bool,
}

#[async_trait]
impl OneClickPoster for HttpPoster {
    async fn post(&self, url: &str) -> Result<(), String> {
        let url = reqwest::Url::parse(url).map_err(|_| "bad address".to_owned())?;
        if url.scheme() != "https" && !(self.allow_private && url.scheme() == "http") {
            return Err("not an https address".into());
        }
        let host = url.host_str().ok_or("no host")?.to_owned();
        let port = url.port_or_known_default().ok_or("no port")?;
        if !self.allow_private && port != 443 {
            return Err("port not allowed".into());
        }
        let bare = host.trim_matches(['[', ']']).to_owned();
        let addr = tokio::net::lookup_host((bare.as_str(), port))
            .await
            .map_err(|_| "host not found".to_owned())?
            .find(|a| self.allow_private || is_public(a.ip()))
            .ok_or("address not allowed")?;
        let tls = mael_imap::stream::tls_config().map_err(|_| "no CA certificates".to_owned())?;
        let client = reqwest::Client::builder()
            .tls_backend_preconfigured((*tls).clone())
            .redirect(reqwest::redirect::Policy::none())
            .resolve(&bare, addr)
            .timeout(TIMEOUT)
            .user_agent("Mael")
            .no_proxy()
            .build()
            .map_err(|e| e.to_string())?;
        let res = client
            .post(url)
            .header("content-type", "application/x-www-form-urlencoded")
            .body("List-Unsubscribe=One-Click")
            .send()
            .await
            .map_err(|_| "request failed".to_owned())?;
        if res.status().is_success() {
            Ok(())
        } else {
            Err(format!("status {}", res.status().as_u16()))
        }
    }
}
