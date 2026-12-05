//! Mailboxes (folders / labels) and their provider sync cursors.

use mael_proto::{AccountId, Mailbox, MailboxId, MailboxRole};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str};
use crate::{touch, Result, Upsert};

/// A stored mailbox including server-only fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxRecord {
    /// Mailbox id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Owning account.
    pub account_id: String,
    /// Display name.
    pub name: String,
    /// Role hiding the folder/label difference.
    pub role: MailboxRole,
    /// Parent mailbox for nested folders.
    pub parent_id: Option<String>,
    /// Provider-side identifier (IMAP path, Gmail label id, Graph folder id).
    pub remote_id: String,
    /// Opaque provider sync cursor (JSON), e.g. UIDVALIDITY/UIDNEXT/HIGHESTMODSEQ.
    pub cursor: Option<String>,
    /// Unread message count.
    pub unread_count: u32,
    /// Total message count.
    pub total_count: u32,
}

impl MailboxRecord {
    /// The client-facing view.
    pub fn to_proto(&self) -> Mailbox {
        Mailbox {
            id: MailboxId::new(&self.id),
            account_id: AccountId::new(&self.account_id),
            name: self.name.clone(),
            role: self.role,
            parent_id: self.parent_id.as_ref().map(MailboxId::new),
            unread_count: self.unread_count,
            total_count: self.total_count,
        }
    }

    pub(crate) fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<Self> {
        Ok(Self {
            id: r.get("id"),
            user_id: r.get("user_id"),
            account_id: r.get("account_id"),
            name: r.get("name"),
            role: enum_from_str(r.get::<&str, _>("role"))?,
            parent_id: r.get("parent_id"),
            remote_id: r.get("remote_id"),
            cursor: r.get("cursor"),
            unread_count: r.get::<i64, _>("unread_count") as u32,
            total_count: r.get::<i64, _>("total_count") as u32,
        })
    }
}

/// Inserts or updates a mailbox. The sync `cursor` is not part of the comparison and is not
/// overwritten here; use [`set_mailbox_cursor`].
pub async fn upsert_mailbox(conn: &mut SqliteConnection, m: &MailboxRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM mailbox WHERE id = ?1")
        .bind(&m.id)
        .fetch_optional(&mut *conn)
        .await?;
    let res = sqlx::query(
        "INSERT INTO mailbox (id, user_id, account_id, name, role, parent_id, remote_id, unread_count, total_count)
         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, role = excluded.role,
             parent_id = excluded.parent_id, remote_id = excluded.remote_id,
             unread_count = excluded.unread_count, total_count = excluded.total_count
         WHERE mailbox.deleted = 1 OR mailbox.name IS NOT excluded.name OR mailbox.role IS NOT excluded.role
             OR mailbox.parent_id IS NOT excluded.parent_id OR mailbox.remote_id IS NOT excluded.remote_id
             OR mailbox.unread_count IS NOT excluded.unread_count OR mailbox.total_count IS NOT excluded.total_count",
    )
    .bind(&m.id)
    .bind(&m.user_id)
    .bind(&m.account_id)
    .bind(&m.name)
    .bind(enum_to_str(&m.role))
    .bind(&m.parent_id)
    .bind(&m.remote_id)
    .bind(i64::from(m.unread_count))
    .bind(i64::from(m.total_count))
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "mailbox", "mailbox", &m.user_id, &m.id, false).await?;
    Ok(if existed.is_some_and(|d| d == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Stores the provider cursor of a mailbox. Cursors are server-internal, so no modseq bump.
pub async fn set_mailbox_cursor(
    conn: &mut SqliteConnection,
    id: &str,
    cursor: Option<&str>,
) -> Result<()> {
    sqlx::query("UPDATE mailbox SET cursor = ?1 WHERE id = ?2")
        .bind(cursor)
        .bind(id)
        .execute(conn)
        .await?;
    Ok(())
}

/// Loads one live mailbox.
pub async fn get_mailbox(conn: &mut SqliteConnection, id: &str) -> Result<Option<MailboxRecord>> {
    let row = sqlx::query("SELECT * FROM mailbox WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(MailboxRecord::from_row).transpose()
}

/// Lists the live mailboxes of an account.
pub async fn list_mailboxes(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Vec<MailboxRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM mailbox WHERE account_id = ?1 AND deleted = 0 ORDER BY name, id",
    )
    .bind(account_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(MailboxRecord::from_row).collect()
}

/// Tombstones a mailbox that disappeared at the provider.
pub async fn delete_mailbox(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let res = sqlx::query("SELECT 1 FROM mailbox WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if res.is_none() {
        return Ok(false);
    }
    touch(conn, "mailbox", "mailbox", user_id, id, true).await?;
    Ok(true)
}
