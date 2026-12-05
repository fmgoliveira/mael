//! Adapter behaviour against a scripted IMAP server: no external service needed.

use mael_imap::{ImapAdapter, ImapConfig};
use mael_proto::{ConnectionSecurity, MailboxRole};
use mael_sync::adapter::{ProviderAdapter, ProviderError};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;

/// Serves one connection: greeting, then each command answered by `answer(tag, command)`.
async fn serve(answer: impl Fn(&str, &str) -> String + Send + 'static) -> u16 {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move {
        let (sock, _) = listener.accept().await.unwrap();
        let (r, mut w) = sock.into_split();
        w.write_all(b"* OK mock ready\r\n").await.unwrap();
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            let (tag, cmd) = line.split_once(' ').unwrap_or((&line, ""));
            let reply = answer(tag, cmd);
            if w.write_all(reply.as_bytes()).await.is_err() {
                break;
            }
            if cmd.eq_ignore_ascii_case("LOGOUT") {
                break;
            }
        }
    });
    port
}

fn cfg(port: u16) -> ImapConfig {
    ImapConfig {
        host: "127.0.0.1".into(),
        port,
        security: ConnectionSecurity::Plain,
        smtp_host: "127.0.0.1".into(),
        smtp_port: 1,
        smtp_security: ConnectionSecurity::Plain,
        username: "me".into(),
        password: "wrong".into(),
    }
}

#[tokio::test]
async fn rejected_login_is_an_auth_error() {
    let port = serve(|tag, cmd| {
        if cmd.starts_with("LOGIN") {
            format!("{tag} NO [AUTHENTICATIONFAILED] Invalid credentials\r\n")
        } else if cmd.starts_with("CAPABILITY") {
            format!("* CAPABILITY IMAP4rev1\r\n{tag} OK done\r\n")
        } else {
            format!("{tag} BAD unexpected\r\n")
        }
    })
    .await;
    let mut a = ImapAdapter::new(cfg(port));
    let err = a.connect().await.expect_err("login must fail");
    assert!(matches!(err, ProviderError::Auth(_)), "{err:?}");
    assert!(!err.is_transient());
}

#[tokio::test]
async fn unreachable_server_is_offline_not_auth() {
    // A port nothing listens on.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    drop(listener);
    let mut a = ImapAdapter::new(cfg(port));
    let err = a.connect().await.expect_err("nothing listens");
    assert!(matches!(err, ProviderError::Offline(_)), "{err:?}");
    assert!(err.is_transient());
}

#[tokio::test]
async fn special_use_attributes_and_hierarchy_are_mapped() {
    let port = serve(|tag, cmd| {
        if cmd.starts_with("LOGIN") {
            format!("* CAPABILITY IMAP4rev1 IDLE SPECIAL-USE\r\n{tag} OK [CAPABILITY IMAP4rev1 IDLE MOVE UIDPLUS CONDSTORE] logged in\r\n")
        } else if cmd.starts_with("LIST") {
            format!(
                "* LIST (\\HasNoChildren) \"/\" \"INBOX\"\r\n\
                 * LIST (\\HasNoChildren \\Sent) \"/\" \"Gesendete Elemente\"\r\n\
                 * LIST (\\HasNoChildren \\Trash) \"/\" \"Papierkorb\"\r\n\
                 * LIST (\\HasNoChildren \\Junk) \"/\" \"Spam\"\r\n\
                 * LIST (\\HasNoChildren \\Drafts) \"/\" \"Entw&APw-rfe\"\r\n\
                 * LIST (\\HasNoChildren \\All) \"/\" \"Alle\"\r\n\
                 * LIST (\\Noselect \\HasChildren) \"/\" \"Projects\"\r\n\
                 * LIST (\\HasNoChildren) \"/\" \"Projects/2024\"\r\n\
                 {tag} OK done\r\n"
            )
        } else {
            format!("{tag} OK\r\n")
        }
    })
    .await;
    let mut a = ImapAdapter::new(cfg(port));
    let caps = a.connect().await.expect("connect");
    assert!(caps.push && caps.native_move, "{caps:?}");
    let boxes = a.list_mailboxes().await.expect("list");
    let find = |id: &str| boxes.iter().find(|b| b.remote_id == id).unwrap();

    assert_eq!(find("INBOX").role_hint, Some(MailboxRole::Inbox));
    assert_eq!(
        find("Gesendete Elemente").role_hint,
        Some(MailboxRole::Sent)
    );
    assert_eq!(find("Papierkorb").role_hint, Some(MailboxRole::Trash));
    assert_eq!(find("Spam").role_hint, Some(MailboxRole::Spam));
    assert_eq!(find("Entw&APw-rfe").role_hint, Some(MailboxRole::Drafts));
    assert_eq!(find("Entw&APw-rfe").name, "Entwürfe");
    assert_eq!(find("Alle").role_hint, Some(MailboxRole::Archive));
    assert!(!find("Projects").selectable);
    let child = find("Projects/2024");
    assert_eq!(child.name, "2024");
    assert_eq!(child.parent.as_deref(), Some("Projects"));
    assert!(child.selectable && child.role_hint.is_none());
}
