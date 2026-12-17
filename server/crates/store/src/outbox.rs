//! The outbox: mail the server sends by itself, either at a time the user chose or after the
//! short undo window of a plain send. The draft stays in the `draft` table while queued (so
//! cancelling simply brings it back); it is hidden from the drafts list meanwhile.

use mael_proto::{AccountId, ScheduledSend, SendState, Timestamp};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str};
use crate::drafts::get_draft;
use crate::{touch, Result};

/// A queued send as stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutboxRecord {
    /// Queue entry id (also the job key).
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Account it leaves from.
    pub account_id: String,
    /// The queued draft.
    pub draft_id: String,
    /// When it goes out, unix ms.
    pub send_at: i64,
    /// The user picked the time (not just the undo window).
    pub scheduled: bool,
    /// Current state.
    pub state: SendState,
    /// Times a send was attempted.
    pub attempts: u32,
    /// Last failure.
    pub last_error: Option<String>,
    /// `Message-ID` the mail will carry (fixed when queued, so a retry never changes it).
    pub msgid_header: String,
    /// Follow-up reminder to create once the mail is out.
    pub remind_after_days: Option<u32>,
    /// When it was queued.
    pub created_at: i64,
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<OutboxRecord> {
    Ok(OutboxRecord {
        id: r.get("id"),
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        draft_id: r.get("draft_id"),
        send_at: r.get("send_at"),
        scheduled: r.get("scheduled"),
        state: enum_from_str(r.get::<&str, _>("state"))?,
        attempts: r.get::<i64, _>("attempts") as u32,
        last_error: r.get("last_error"),
        msgid_header: r
            .get::<Option<String>, _>("msgid_header")
            .unwrap_or_default(),
        remind_after_days: r
            .get::<Option<i64>, _>("remind_after_days")
            .map(|d| d as u32),
        created_at: r.get("created_at"),
    })
}

/// Queues a draft. Fails with a unique-constraint error when the draft is already queued.
pub async fn insert_outbox(conn: &mut SqliteConnection, o: &OutboxRecord) -> Result<()> {
    sqlx::query(
        "INSERT INTO outbox (id, user_id, account_id, draft_id, send_at, scheduled, state, attempts,
                             last_error, msgid_header, remind_after_days, created_at)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)",
    )
    .bind(&o.id)
    .bind(&o.user_id)
    .bind(&o.account_id)
    .bind(&o.draft_id)
    .bind(o.send_at)
    .bind(o.scheduled)
    .bind(enum_to_str(&o.state))
    .bind(i64::from(o.attempts))
    .bind(&o.last_error)
    .bind(&o.msgid_header)
    .bind(o.remind_after_days.map(i64::from))
    .bind(o.created_at)
    .execute(&mut *conn)
    .await?;
    touch(conn, "outbox", "outbox", &o.user_id, &o.id, false).await?;
    Ok(())
}

/// A live queue entry by id.
pub async fn get_outbox(conn: &mut SqliteConnection, id: &str) -> Result<Option<OutboxRecord>> {
    let row = sqlx::query("SELECT * FROM outbox WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(from_row).transpose()
}

/// The live queue entry of a draft.
pub async fn outbox_for_draft(
    conn: &mut SqliteConnection,
    draft_id: &str,
) -> Result<Option<OutboxRecord>> {
    let row = sqlx::query("SELECT * FROM outbox WHERE draft_id = ?1 AND deleted = 0")
        .bind(draft_id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(from_row).transpose()
}

/// Every live queue entry of a user, soonest first.
pub async fn list_outbox(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<OutboxRecord>> {
    let rows =
        sqlx::query("SELECT * FROM outbox WHERE user_id = ?1 AND deleted = 0 ORDER BY send_at, id")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    rows.iter().map(from_row).collect()
}

/// Moves `queued` to `sending` for exactly one caller. Returns false when the entry is gone or
/// was cancelled (or another run already took it).
pub async fn begin_sending(conn: &mut SqliteConnection, id: &str) -> Result<bool> {
    let res = sqlx::query(
        "UPDATE outbox SET state = 'sending', attempts = attempts + 1
         WHERE id = ?1 AND deleted = 0 AND state = 'queued'",
    )
    .bind(id)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(false);
    }
    let user: String = sqlx::query_scalar("SELECT user_id FROM outbox WHERE id = ?1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    touch(conn, "outbox", "outbox", &user, id, false).await?;
    Ok(true)
}

/// Records the new state of a live entry (back to `queued` for a retry, or `failed`).
pub async fn set_outbox_state(
    conn: &mut SqliteConnection,
    id: &str,
    state: SendState,
    error: Option<&str>,
) -> Result<()> {
    let user: Option<String> =
        sqlx::query_scalar("SELECT user_id FROM outbox WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    let Some(user) = user else { return Ok(()) };
    sqlx::query("UPDATE outbox SET state = ?2, last_error = ?3 WHERE id = ?1")
        .bind(id)
        .bind(enum_to_str(&state))
        .bind(error)
        .execute(&mut *conn)
        .await?;
    touch(conn, "outbox", "outbox", &user, id, false).await?;
    Ok(())
}

/// Removes an entry unless it is being sent right now. Returns false in that case (and when
/// there was no entry).
pub async fn remove_outbox(conn: &mut SqliteConnection, id: &str) -> Result<bool> {
    let user: Option<String> = sqlx::query_scalar(
        "SELECT user_id FROM outbox WHERE id = ?1 AND deleted = 0 AND state != 'sending'",
    )
    .bind(id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some(user) = user else { return Ok(false) };
    touch(conn, "outbox", "outbox", &user, id, true).await?;
    Ok(true)
}

/// Removes an entry whatever its state (the mail went out).
pub async fn finish_outbox(conn: &mut SqliteConnection, id: &str) -> Result<()> {
    let user: Option<String> =
        sqlx::query_scalar("SELECT user_id FROM outbox WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(&mut *conn)
            .await?;
    if let Some(user) = user {
        touch(conn, "outbox", "outbox", &user, id, true).await?;
    }
    Ok(())
}

/// The client-facing view of an entry (changes feed and `GET /scheduled`).
pub async fn scheduled_send(
    conn: &mut SqliteConnection,
    o: &OutboxRecord,
) -> Result<Option<ScheduledSend>> {
    let Some(draft) = get_draft(conn, &o.draft_id).await? else {
        return Ok(None);
    };
    Ok(Some(ScheduledSend {
        id: o.id.clone(),
        account_id: AccountId::new(&o.account_id),
        draft: draft.draft,
        send_at: Timestamp(o.send_at),
        scheduled: o.scheduled,
        state: o.state,
        error: o.last_error.clone(),
        provider: false,
    }))
}

/// Loads one live entry as the client sees it.
pub(crate) async fn scheduled_send_by_id(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<Option<ScheduledSend>> {
    match get_outbox(conn, id).await? {
        Some(o) => scheduled_send(conn, &o).await,
        None => Ok(None),
    }
}

/// Whether Mael queued a mail with this `Message-ID` (it sent the message itself).
pub async fn is_own_message_id(conn: &mut SqliteConnection, message_id: &str) -> Result<bool> {
    let found: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM outbox WHERE msgid_header = ?1 LIMIT 1")
            .bind(message_id)
            .fetch_optional(conn)
            .await?;
    Ok(found.is_some())
}
