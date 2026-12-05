//! Proves the harness itself: seeding, delivery over SMTP and an IMAP round trip.
//! Needs a GreenMail server; see README.md. Run with `--features imap-it`.
#![cfg(feature = "imap-it")]

mod support;

use support::{message, TestServer};

#[tokio::test]
async fn imap_round_trip_with_seeded_mailbox() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    let raw = message(1, "Round trip");
    let count = user
        .seed("INBOX", &[(&raw, false), (&message(2, "Second"), true)])
        .await;
    assert_eq!(count, 2);

    let mut c = user.imap().await;
    assert_eq!(c.select("INBOX").await, 2);
    let fetched = c.fetch_raw(1).await;
    let text = String::from_utf8_lossy(&fetched);
    assert!(text.contains("Subject: Round trip"), "{text}");
    assert!(text.contains("Hello 1"));
    // Flags survive the round trip.
    let flags = c.ok("FETCH 1:2 FLAGS").await.join("\n");
    assert!(flags.contains("\\Seen"), "{flags}");
    c.logout().await;
}

#[tokio::test]
async fn creates_extra_folders_and_isolates_users() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let a = server.new_user();
    let b = server.new_user();
    a.seed("Archive", &[(&message(3, "Old"), true)]).await;
    let mut ca = a.imap().await;
    assert!(ca
        .ok("LIST \"\" \"*\"")
        .await
        .join("\n")
        .contains("Archive"));
    ca.logout().await;
    let mut cb = b.imap().await;
    assert!(!cb
        .ok("LIST \"\" \"*\"")
        .await
        .join("\n")
        .contains("Archive"));
    cb.logout().await;
}

#[tokio::test]
async fn delivers_through_smtp() {
    let Some(server) = TestServer::connect().await else {
        return;
    };
    let user = server.new_user();
    user.deliver("carol@example.net", "Via SMTP", "delivered body")
        .await;
    let mut c = user.imap().await;
    // GreenMail delivers synchronously, but allow a short moment.
    let mut n = 0;
    for _ in 0..20 {
        n = c.select("INBOX").await;
        if n > 0 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
    assert_eq!(n, 1);
    let raw = String::from_utf8_lossy(&c.fetch_raw(1).await).into_owned();
    assert!(
        raw.contains("Subject: Via SMTP") && raw.contains("delivered body"),
        "{raw}"
    );
    c.logout().await;
}
