//! SMTP submission (implicit TLS, STARTTLS or plain on loopback) with authentication.

use std::time::Duration;

use mael_proto::ConnectionSecurity;
use mael_sync::adapter::{IdentityInfo, ProviderError, ProviderResult};
use mail_send::smtp::message::Message;
use mail_send::SmtpClientBuilder;
use tokio_rustls::TlsConnector;

use crate::config::ImapConfig;
use crate::stream::tls_config;

const SMTP_TIMEOUT: Duration = Duration::from_secs(60);

/// Submits `raw` (a complete built message) through the account's SMTP server.
///
/// The envelope comes from the message itself: `From` is the sender, `To`, `Cc` and `Bcc` are
/// the recipients, and `Bcc` is removed before the message goes out. Errors are typed so the
/// caller can tell a bad password from a rejected recipient from a network problem.
pub async fn submit(cfg: &ImapConfig, identity: &IdentityInfo, raw: &[u8]) -> ProviderResult<()> {
    let sub =
        mael_mime::prepare_submission(raw).map_err(|e| ProviderError::Rejected(e.to_string()))?;
    // The envelope sender is the identity the user chose; it must match the From header.
    if !sub.sender.eq_ignore_ascii_case(&identity.email) {
        return Err(ProviderError::Rejected(format!(
            "From address {} does not match identity {}",
            sub.sender, identity.email
        )));
    }
    let message = Message::new(
        sub.sender.as_str(),
        sub.recipients.iter().map(String::as_str),
        sub.data.as_slice(),
    );
    let connector = TlsConnector::from(tls_config()?);
    let builder =
        SmtpClientBuilder::new_with_tls_connector(cfg.smtp_host.clone(), cfg.smtp_port, connector)
            .implicit_tls(cfg.smtp_security == ConnectionSecurity::Tls)
            .timeout(SMTP_TIMEOUT)
            .credentials((cfg.username.clone(), cfg.password.clone()));

    let result = match cfg.smtp_security {
        ConnectionSecurity::Plain => {
            let mut client = builder.connect_plain().await.map_err(map_err)?;
            let r = client.send(message).await;
            let _ = client.quit().await;
            r
        }
        _ => {
            let mut client = builder.connect().await.map_err(map_err)?;
            let r = client.send(message).await;
            let _ = client.quit().await;
            r
        }
    };
    result.map(|_| ()).map_err(map_err)
}

/// Maps an SMTP failure to the provider error kinds.
fn map_err(e: mail_send::Error) -> ProviderError {
    use mail_send::Error as E;
    match e {
        E::AuthenticationFailed(r) => ProviderError::Auth(format!("{} {}", r.code, r.message)),
        E::MissingCredentials | E::UnsupportedAuthMechanism | E::Auth(_) => {
            ProviderError::Auth(e.to_string())
        }
        // 4xx: try again later. 5xx: the server will never accept it.
        E::UnexpectedReply(r) if (400..500).contains(&r.code) => {
            ProviderError::Offline(format!("{} {}", r.code, r.message))
        }
        E::UnexpectedReply(r) => ProviderError::Rejected(format!("{} {}", r.code, r.message)),
        E::MissingMailFrom | E::MissingRcptTo => ProviderError::Rejected(e.to_string()),
        E::Io(_) | E::Timeout | E::Tls(_) | E::InvalidTLSName | E::MissingStartTls => {
            ProviderError::Offline(e.to_string())
        }
        other => ProviderError::Protocol(other.to_string()),
    }
}

/// Connects and authenticates against the SMTP server without sending anything.
pub async fn check(cfg: &ImapConfig) -> ProviderResult<()> {
    let connector = TlsConnector::from(tls_config()?);
    let builder =
        SmtpClientBuilder::new_with_tls_connector(cfg.smtp_host.clone(), cfg.smtp_port, connector)
            .implicit_tls(cfg.smtp_security == ConnectionSecurity::Tls)
            .timeout(SMTP_TIMEOUT)
            .credentials((cfg.username.clone(), cfg.password.clone()));
    match cfg.smtp_security {
        ConnectionSecurity::Plain => {
            let client = builder.connect_plain().await.map_err(map_err)?;
            let _ = client.quit().await;
        }
        _ => {
            let client = builder.connect().await.map_err(map_err)?;
            let _ = client.quit().await;
        }
    }
    Ok(())
}
