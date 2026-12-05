//! Transport: TCP, TLS (rustls with the system CA bundle) and STARTTLS.

use std::io;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, OnceLock};
use std::task::{Context, Poll};
use std::time::Duration;

use async_imap::Client;
use mael_proto::ConnectionSecurity;
use mael_sync::adapter::ProviderError;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName};
use tokio_rustls::rustls::{ClientConfig, RootCertStore};
use tokio_rustls::TlsConnector;

use crate::config::ImapConfig;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(20);

/// A plain or TLS-wrapped connection.
#[derive(Debug)]
pub enum ImapStream {
    /// Unencrypted (loopback and tests only; also the state before STARTTLS).
    Plain(TcpStream),
    /// TLS.
    Tls(Box<TlsStream<TcpStream>>),
}

impl AsyncRead for ImapStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        match self.get_mut() {
            ImapStream::Plain(s) => Pin::new(s).poll_read(cx, buf),
            ImapStream::Tls(s) => Pin::new(s.as_mut()).poll_read(cx, buf),
        }
    }
}

impl AsyncWrite for ImapStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            ImapStream::Plain(s) => Pin::new(s).poll_write(cx, buf),
            ImapStream::Tls(s) => Pin::new(s.as_mut()).poll_write(cx, buf),
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            ImapStream::Plain(s) => Pin::new(s).poll_flush(cx),
            ImapStream::Tls(s) => Pin::new(s.as_mut()).poll_flush(cx),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            ImapStream::Plain(s) => Pin::new(s).poll_shutdown(cx),
            ImapStream::Tls(s) => Pin::new(s.as_mut()).poll_shutdown(cx),
        }
    }
}

fn offline(what: &str, e: impl std::fmt::Display) -> ProviderError {
    ProviderError::Offline(format!("{what}: {e}"))
}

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

/// The shared TLS client configuration.
pub fn tls_config() -> Result<Arc<ClientConfig>, ProviderError> {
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
        .map_err(ProviderError::Protocol)
}

/// Opens a TCP connection with a timeout.
pub async fn tcp(host: &str, port: u16) -> Result<TcpStream, ProviderError> {
    let stream = tokio::time::timeout(CONNECT_TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| ProviderError::Offline(format!("connecting to {host}:{port} timed out")))?
        .map_err(|e| offline(&format!("cannot connect to {host}:{port}"), e))?;
    let _ = stream.set_nodelay(true);
    Ok(stream)
}

/// Performs the TLS handshake over `tcp`.
pub async fn upgrade(tcp: TcpStream, host: &str) -> Result<TlsStream<TcpStream>, ProviderError> {
    let name = ServerName::try_from(host.to_owned())
        .map_err(|e| ProviderError::Protocol(format!("invalid host name {host}: {e}")))?;
    let connector = TlsConnector::from(tls_config()?);
    tokio::time::timeout(CONNECT_TIMEOUT, connector.connect(name, tcp))
        .await
        .map_err(|_| ProviderError::Offline("TLS handshake timed out".into()))?
        .map_err(|e| offline("TLS handshake failed", e))
}

/// Connects according to the account's security setting and returns a client positioned after
/// the server greeting (and after STARTTLS when used).
pub async fn open(cfg: &ImapConfig) -> Result<Client<ImapStream>, ProviderError> {
    let tcp = tcp(&cfg.host, cfg.port).await?;
    match cfg.security {
        ConnectionSecurity::Tls => {
            let tls = upgrade(tcp, &cfg.host).await?;
            let mut client = Client::new(ImapStream::Tls(Box::new(tls)));
            greeting(&mut client).await?;
            Ok(client)
        }
        ConnectionSecurity::Plain => {
            let mut client = Client::new(ImapStream::Plain(tcp));
            greeting(&mut client).await?;
            Ok(client)
        }
        ConnectionSecurity::Starttls => {
            let mut client = Client::new(ImapStream::Plain(tcp));
            greeting(&mut client).await?;
            client
                .run_command_and_check_ok("STARTTLS", None)
                .await
                .map_err(|e| ProviderError::Protocol(format!("STARTTLS refused: {e}")))?;
            let ImapStream::Plain(tcp) = client.into_inner() else {
                return Err(ProviderError::Protocol("unexpected stream state".into()));
            };
            let tls = upgrade(tcp, &cfg.host).await?;
            // No second greeting after STARTTLS.
            Ok(Client::new(ImapStream::Tls(Box::new(tls))))
        }
    }
}

async fn greeting(client: &mut Client<ImapStream>) -> Result<(), ProviderError> {
    match tokio::time::timeout(CONNECT_TIMEOUT, client.read_response()).await {
        Err(_) => Err(ProviderError::Offline("no greeting from server".into())),
        Ok(Ok(Some(_))) => Ok(()),
        Ok(Ok(None)) => Err(ProviderError::Offline(
            "connection closed before greeting".into(),
        )),
        Ok(Err(e)) => Err(offline("reading greeting failed", e)),
    }
}
