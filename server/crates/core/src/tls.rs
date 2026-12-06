//! TLS client configuration shared by every outgoing connection (IMAP, SMTP, HTTPS APIs).
//!
//! Roots come from the system CA bundle (`SSL_CERT_FILE` first), so the distroless runtime image
//! only needs the certificates copied in.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::CertificateDer;
use tokio_rustls::rustls::{ClientConfig, RootCertStore};

/// Where distributions keep the CA bundle. `SSL_CERT_FILE` wins.
const CA_BUNDLES: &[&str] = &[
    "/etc/ssl/certs/ca-certificates.crt",
    "/etc/pki/tls/certs/ca-bundle.crt",
    "/etc/ssl/ca-bundle.pem",
    "/etc/ssl/cert.pem",
];

fn load_roots() -> Result<RootCertStore, String> {
    let mut paths: Vec<String> = Vec::new();
    if let Ok(p) = std::env::var("SSL_CERT_FILE") {
        paths.push(p);
    }
    paths.extend(CA_BUNDLES.iter().map(|p| (*p).to_owned()));
    for p in paths {
        if !Path::new(&p).is_file() {
            continue;
        }
        let Ok(iter) = CertificateDer::pem_file_iter(&p) else {
            continue;
        };
        let mut roots = RootCertStore::empty();
        for cert in iter.flatten() {
            let _ = roots.add(cert);
        }
        if !roots.is_empty() {
            return Ok(roots);
        }
    }
    Err("no CA certificate bundle found (set SSL_CERT_FILE)".into())
}

/// The shared TLS client configuration (built once).
pub fn client_config() -> Result<Arc<ClientConfig>, String> {
    static CONFIG: OnceLock<Result<Arc<ClientConfig>, String>> = OnceLock::new();
    CONFIG
        .get_or_init(|| {
            let roots = load_roots()?;
            // Only the `ring` backend is compiled in (workspace feature selection), so the
            // builder needs no explicit provider.
            let config = ClientConfig::builder()
                .with_root_certificates(roots)
                .with_no_client_auth();
            Ok(Arc::new(config))
        })
        .clone()
}

/// An HTTPS client for provider APIs and OAuth endpoints: rustls with the system CA bundle,
/// no ambient proxy settings, sensible timeouts.
pub fn http_client() -> Result<reqwest::Client, String> {
    let tls = client_config()?;
    reqwest::Client::builder()
        .tls_backend_preconfigured((*tls).clone())
        .connect_timeout(std::time::Duration::from_secs(15))
        .timeout(std::time::Duration::from_secs(60))
        .user_agent("mael-server")
        .build()
        .map_err(|e| e.to_string())
}

/// A client for tests that talk to a local mock server over plain HTTP (no CA bundle needed).
pub fn test_http_client() -> reqwest::Client {
    let config = ClientConfig::builder()
        .with_root_certificates(RootCertStore::empty())
        .with_no_client_auth();
    reqwest::Client::builder()
        .tls_backend_preconfigured(config)
        .no_proxy()
        .build()
        .expect("test client")
}
