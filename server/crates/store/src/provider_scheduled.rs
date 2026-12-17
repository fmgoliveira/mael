//! Mail the provider holds for sending later (Gmail/Outlook "schedule send"). See migration
//! `0019_provider_scheduled`. Entries reach clients as read-only [`ScheduledSend`]s.

use mael_proto::{
    AccountId, Draft, DraftId, IdentityId, MessageHeaders, ScheduledSend, SendState, Timestamp,
};
use sqlx::{Row, SqliteConnection};

use crate::{touch, Result, StoreError};

/// Prefix of the ids of these entries in the changes feed (they share the `outbox` entity).
pub const ID_PREFIX: &str = "ps:";

/// A mail the provider will send later.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderScheduled {
    /// Entry id, `ps:` + the id its message would have had.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Owning account.
    pub account_id: String,
    /// Mailbox the provider listed it in.
    pub mailbox_id: String,
    /// Provider's id inside that mailbox.
    pub remote_id: String,
    /// When the provider will send it, unix ms.
    pub send_at: i64,
    /// Envelope.
    pub headers: MessageHeaders,
    /// Preview text.
    pub snippet: String,
}

impl ProviderScheduled {
    fn to_proto(&self) -> ScheduledSend {
        ScheduledSend {
            id: self.id.clone(),
            account_id: AccountId::new(&self.account_id),
            draft: Draft {
                id: DraftId::new(&self.id),
                identity_id: IdentityId::new(""),
                in_reply_to: None,
                to: self.headers.to.clone(),
                cc: self.headers.cc.clone(),
                bcc: self.headers.bcc.clone(),
                subject: self.headers.subject.clone(),
                body_html: String::new(),
                body_text: self.snippet.clone(),
                attachments: Vec::new(),
            },
            send_at: Timestamp(self.send_at),
            scheduled: true,
            state: SendState::Queued,
            error: None,
            provider: true,
        }
    }
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<ProviderScheduled> {
    let headers: String = r.get("headers");
    Ok(ProviderScheduled {
        id: r.get("id"),
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        mailbox_id: r.get("mailbox_id"),
        remote_id: r.get("remote_id"),
        send_at: r.get("send_at"),
        headers: serde_json::from_str(&headers).map_err(|e| StoreError::Codec(e.to_string()))?,
        snippet: r.get("snippet"),
    })
}

/// Stores or refreshes an entry.
pub async fn put(conn: &mut SqliteConnection, p: &ProviderScheduled) -> Result<()> {
    let headers =
        serde_json::to_string(&p.headers).map_err(|e| StoreError::Codec(e.to_string()))?;
    sqlx::query(
        "INSERT INTO provider_scheduled
            (id, user_id, account_id, mailbox_id, remote_id, send_at, headers, snippet)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
         ON CONFLICT(id) DO UPDATE SET send_at = excluded.send_at, headers = excluded.headers,
            snippet = excluded.snippet, deleted = 0",
    )
    .bind(&p.id)
    .bind(&p.user_id)
    .bind(&p.account_id)
    .bind(&p.mailbox_id)
    .bind(&p.remote_id)
    .bind(p.send_at)
    .bind(headers)
    .bind(&p.snippet)
    .execute(&mut *conn)
    .await?;
    touch(
        conn,
        "provider_scheduled",
        "outbox",
        &p.user_id,
        &p.id,
        false,
    )
    .await?;
    Ok(())
}

/// Drops the entry for a provider message (it was sent, or removed). Returns whether one existed.
pub async fn remove(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
    remote_id: &str,
) -> Result<bool> {
    let rows = sqlx::query(
        "SELECT id, user_id FROM provider_scheduled
         WHERE mailbox_id = ?1 AND remote_id = ?2 AND deleted = 0",
    )
    .bind(mailbox_id)
    .bind(remote_id)
    .fetch_all(&mut *conn)
    .await?;
    for r in &rows {
        let (id, user): (String, String) = (r.get("id"), r.get("user_id"));
        touch(conn, "provider_scheduled", "outbox", &user, &id, true).await?;
    }
    Ok(!rows.is_empty())
}

/// A user's live entries, soonest first.
pub async fn list(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<ScheduledSend>> {
    let rows = sqlx::query(
        "SELECT * FROM provider_scheduled WHERE user_id = ?1 AND deleted = 0 ORDER BY send_at, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(|r| Ok(from_row(r)?.to_proto())).collect()
}

/// One live entry as the client sees it.
pub async fn by_id(conn: &mut SqliteConnection, id: &str) -> Result<Option<ScheduledSend>> {
    let row = sqlx::query("SELECT * FROM provider_scheduled WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref()
        .map(|r| Ok(from_row(r)?.to_proto()))
        .transpose()
}
