//! Accounts and send-as identities.

use mael_proto::{Account, AccountId, AccountStatus, Identity, IdentityId, Provider};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str, from_json, to_json};
use crate::{touch, Result, Upsert};

/// A stored account including server-only fields.
#[derive(Debug, Clone, PartialEq)]
pub struct AccountRecord {
    /// Account id.
    pub id: String,
    /// Owner.
    pub user_id: String,
    /// Display name.
    pub name: String,
    /// Primary address.
    pub email: String,
    /// Provider family.
    pub provider: Provider,
    /// Colour index 1..=6.
    pub color: u8,
    /// Provider-specific connection settings (hosts, ports, usernames). Never holds secrets.
    pub config: serde_json::Value,
    /// Sync health.
    pub status: AccountStatus,
    /// Human-readable detail for the status (e.g. the last error), never mail content.
    pub status_detail: Option<String>,
    /// Creation time (unix ms).
    pub created_at: i64,
}

impl AccountRecord {
    /// The client-facing view.
    pub fn to_proto(&self) -> Account {
        Account {
            id: AccountId::new(&self.id),
            name: self.name.clone(),
            email: self.email.clone(),
            provider: self.provider,
            color: self.color,
            status: self.status,
            status_detail: self.status_detail.clone(),
        }
    }

    fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<Self> {
        Ok(Self {
            id: r.get("id"),
            user_id: r.get("user_id"),
            name: r.get("name"),
            email: r.get("email"),
            provider: enum_from_str(r.get::<&str, _>("provider"))?,
            color: r.get::<i64, _>("color") as u8,
            config: from_json(r.get::<&str, _>("config"))?,
            status: enum_from_str(r.get::<&str, _>("status"))?,
            status_detail: r.get("status_detail"),
            created_at: r.get("created_at"),
        })
    }
}

/// Inserts or updates an account. Does not bump modseq when nothing changed.
pub async fn upsert_account(conn: &mut SqliteConnection, a: &AccountRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM account WHERE id = ?1")
        .bind(&a.id)
        .fetch_optional(&mut *conn)
        .await?;
    let res = sqlx::query(
        "INSERT INTO account (id, user_id, name, email, provider, color, config, status, status_detail, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, email = excluded.email,
             provider = excluded.provider, color = excluded.color, config = excluded.config,
             status = excluded.status, status_detail = excluded.status_detail
         WHERE account.deleted = 1 OR account.name IS NOT excluded.name
             OR account.email IS NOT excluded.email OR account.provider IS NOT excluded.provider
             OR account.color IS NOT excluded.color OR account.config IS NOT excluded.config
             OR account.status IS NOT excluded.status OR account.status_detail IS NOT excluded.status_detail",
    )
    .bind(&a.id)
    .bind(&a.user_id)
    .bind(&a.name)
    .bind(&a.email)
    .bind(enum_to_str(&a.provider))
    .bind(i64::from(a.color))
    .bind(to_json(&a.config))
    .bind(enum_to_str(&a.status))
    .bind(&a.status_detail)
    .bind(a.created_at)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "account", "account", &a.user_id, &a.id, false).await?;
    Ok(if existed.is_some_and(|d| d == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Loads one live account.
pub async fn get_account(conn: &mut SqliteConnection, id: &str) -> Result<Option<AccountRecord>> {
    let row = sqlx::query("SELECT * FROM account WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(AccountRecord::from_row).transpose()
}

/// Lists a user's live accounts, oldest first.
pub async fn list_accounts(
    conn: &mut SqliteConnection,
    user_id: &str,
) -> Result<Vec<AccountRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM account WHERE user_id = ?1 AND deleted = 0 ORDER BY created_at, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(AccountRecord::from_row).collect()
}

/// Lists live accounts of every user (the sync supervisor starts one task per account).
pub async fn list_all_accounts(conn: &mut SqliteConnection) -> Result<Vec<AccountRecord>> {
    let rows = sqlx::query("SELECT * FROM account WHERE deleted = 0 ORDER BY created_at, id")
        .fetch_all(conn)
        .await?;
    rows.iter().map(AccountRecord::from_row).collect()
}

/// Updates only the status fields. A no-op (no modseq bump) when they are unchanged.
pub async fn set_account_status(
    conn: &mut SqliteConnection,
    id: &str,
    status: AccountStatus,
    detail: Option<&str>,
) -> Result<Upsert> {
    let Some(mut rec) = get_account(conn, id).await? else {
        return Ok(Upsert::Unchanged);
    };
    rec.status = status;
    rec.status_detail = detail.map(str::to_owned);
    upsert_account(conn, &rec).await
}

/// Deletes an account: tombstones the account row and physically removes all of its local data
/// (identities, mailboxes, threads, messages, attachments, secrets). Clients drop everything
/// belonging to a deleted account when they see its tombstone.
pub async fn delete_account(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM account WHERE id = ?1 AND user_id = ?2 AND deleted = 0")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    for (entity, table) in [
        ("message", "message"),
        ("thread", "thread"),
        ("mailbox", "mailbox"),
        ("identity", "identity"),
    ] {
        let sql = format!(
            "DELETE FROM change_log WHERE entity = '{entity}' AND id IN (SELECT id FROM {table} WHERE account_id = ?1)"
        );
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    for (table, filter) in [
        (
            "message_mailbox",
            "message_id IN (SELECT id FROM message WHERE account_id = ?1)",
        ),
        (
            "attachment",
            "message_id IN (SELECT id FROM message WHERE account_id = ?1)",
        ),
        ("message", "account_id = ?1"),
        ("thread", "account_id = ?1"),
        ("mailbox", "account_id = ?1"),
        ("identity", "account_id = ?1"),
        ("draft", "account_id = ?1"),
        ("outbox", "account_id = ?1"),
        ("account_secret", "account_id = ?1"),
    ] {
        // `table` and `filter` are constants from this function.
        let sql = format!("DELETE FROM {table} WHERE {filter}");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(id)
            .execute(&mut *conn)
            .await?;
    }
    touch(conn, "account", "account", user_id, id, true).await?;
    Ok(true)
}

/// Inserts or updates a send-as identity.
pub async fn upsert_identity(
    conn: &mut SqliteConnection,
    user_id: &str,
    i: &Identity,
) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM identity WHERE id = ?1")
        .bind(i.id.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    let res = sqlx::query(
        "INSERT INTO identity (id, user_id, account_id, name, email, is_default) VALUES (?1,?2,?3,?4,?5,?6)
         ON CONFLICT(id) DO UPDATE SET account_id = excluded.account_id, name = excluded.name,
             email = excluded.email, is_default = excluded.is_default
         WHERE identity.deleted = 1 OR identity.account_id IS NOT excluded.account_id
             OR identity.name IS NOT excluded.name OR identity.email IS NOT excluded.email
             OR identity.is_default IS NOT excluded.is_default",
    )
    .bind(i.id.as_str())
    .bind(user_id)
    .bind(i.account_id.as_str())
    .bind(&i.name)
    .bind(&i.email)
    .bind(i.is_default)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Upsert::Unchanged);
    }
    touch(conn, "identity", "identity", user_id, i.id.as_str(), false).await?;
    Ok(if existed.is_some_and(|d| d == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

/// Loads one live identity with the account it belongs to.
pub async fn get_identity(conn: &mut SqliteConnection, id: &str) -> Result<Option<Identity>> {
    let row = sqlx::query("SELECT * FROM identity WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(identity_from_row))
}

/// Lists the live identities of an account.
pub async fn list_identities(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Vec<Identity>> {
    let rows =
        sqlx::query("SELECT * FROM identity WHERE account_id = ?1 AND deleted = 0 ORDER BY id")
            .bind(account_id)
            .fetch_all(conn)
            .await?;
    Ok(rows.iter().map(identity_from_row).collect())
}

pub(crate) fn identity_from_row(r: &sqlx::sqlite::SqliteRow) -> Identity {
    Identity {
        id: IdentityId::new(r.get::<String, _>("id")),
        account_id: AccountId::new(r.get::<String, _>("account_id")),
        name: r.get("name"),
        email: r.get("email"),
        is_default: r.get("is_default"),
    }
}
