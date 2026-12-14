//! Accounts and send-as identities.

use mael_proto::{
    Account, AccountId, AccountStatus, Identity, IdentityId, IdentityKind, IdentityPatch, Provider,
};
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
    /// Label shown only to the owner.
    pub name: String,
    /// Primary address.
    pub email: String,
    /// Provider family.
    pub provider: Provider,
    /// Colour index 1..=12.
    pub color: u8,
    /// Provider-specific connection settings (hosts, ports, usernames). Never holds secrets.
    pub config: serde_json::Value,
    /// Sync health.
    pub status: AccountStatus,
    /// Human-readable detail for the status (e.g. the last error), never mail content.
    pub status_detail: Option<String>,
    /// Creation time (unix ms).
    pub created_at: i64,
    /// Place in the person's own ordering (read from the database; [`set_account_order`] changes it).
    pub position: i64,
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
            position: self.position.max(0) as u32,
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
            position: r.get("position"),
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
        "INSERT INTO account (id, user_id, name, email, provider, color, config, status, status_detail, created_at, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10,
                 (SELECT COALESCE(MAX(position) + 1, 0) FROM account WHERE user_id = ?2))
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
        "SELECT * FROM account WHERE user_id = ?1 AND deleted = 0 ORDER BY position, created_at, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(AccountRecord::from_row).collect()
}

/// Lists live accounts of every user (the sync supervisor starts one task per account).
pub async fn list_all_accounts(conn: &mut SqliteConnection) -> Result<Vec<AccountRecord>> {
    let rows =
        sqlx::query("SELECT * FROM account WHERE deleted = 0 ORDER BY position, created_at, id")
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
        "INSERT INTO identity (id, user_id, account_id, name, email, is_default, kind) VALUES (?1,?2,?3,?4,?5,?6,?7)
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
    .bind(kind_str(i.kind))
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

fn kind_str(k: IdentityKind) -> &'static str {
    match k {
        IdentityKind::Primary => "primary",
        IdentityKind::Imported => "imported",
        IdentityKind::Manual => "manual",
    }
}

pub(crate) fn identity_from_row(r: &sqlx::sqlite::SqliteRow) -> Identity {
    Identity {
        id: IdentityId::new(r.get::<String, _>("id")),
        account_id: AccountId::new(r.get::<String, _>("account_id")),
        name: r.get("name"),
        email: r.get("email"),
        is_default: r.get("is_default"),
        kind: match r.get::<String, _>("kind").as_str() {
            "imported" => IdentityKind::Imported,
            "manual" => IdentityKind::Manual,
            _ => IdentityKind::Primary,
        },
        signature_new: r.get("signature_new"),
        signature_reply: r.get("signature_reply"),
        hidden: r.get("hidden"),
    }
}

/// Every live identity of a user, default first.
pub async fn list_user_identities(
    conn: &mut SqliteConnection,
    user_id: &str,
) -> Result<Vec<Identity>> {
    let rows = sqlx::query(
        "SELECT * FROM identity WHERE user_id = ?1 AND deleted = 0 ORDER BY is_default DESC, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.iter().map(identity_from_row).collect())
}

/// Applies an [`IdentityPatch`]. Returns the updated identity, or `None` if it does not exist
/// or is not the user's. Making an identity the default clears the flag on its siblings.
pub async fn patch_identity(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
    p: &IdentityPatch,
) -> Result<Option<Identity>> {
    let Some(cur) = get_identity(conn, id).await? else {
        return Ok(None);
    };
    let owner: Option<String> = sqlx::query_scalar("SELECT user_id FROM identity WHERE id = ?1")
        .bind(id)
        .fetch_optional(&mut *conn)
        .await?;
    if owner.as_deref() != Some(user_id) {
        return Ok(None);
    }
    if p.is_default == Some(true) && !cur.is_default {
        let siblings: Vec<String> = sqlx::query_scalar(
            "SELECT id FROM identity WHERE account_id = ?1 AND is_default = 1 AND deleted = 0",
        )
        .bind(cur.account_id.as_str())
        .fetch_all(&mut *conn)
        .await?;
        for s in siblings {
            sqlx::query("UPDATE identity SET is_default = 0 WHERE id = ?1")
                .bind(&s)
                .execute(&mut *conn)
                .await?;
            touch(conn, "identity", "identity", user_id, &s, false).await?;
        }
    }
    let name = p.name.clone().unwrap_or(cur.name.clone());
    let is_default = p.is_default.unwrap_or(cur.is_default);
    let pick = |patch: &Option<String>, current: &Option<String>| match patch {
        Some(s) if s.is_empty() => None,
        Some(s) => Some(s.clone()),
        None => current.clone(),
    };
    let hidden = p.hidden.unwrap_or(cur.hidden) && !is_default;
    let sig_new = pick(&p.signature_new, &cur.signature_new);
    let sig_reply = pick(&p.signature_reply, &cur.signature_reply);
    sqlx::query(
        "UPDATE identity SET name = ?2, is_default = ?3, signature_new = ?4, signature_reply = ?5, hidden = ?6
         WHERE id = ?1",
    )
    .bind(id)
    .bind(&name)
    .bind(is_default)
    .bind(&sig_new)
    .bind(&sig_reply)
    .bind(hidden)
    .execute(&mut *conn)
    .await?;
    touch(conn, "identity", "identity", user_id, id, false).await?;
    get_identity(conn, id).await
}

/// Removes a manual or imported identity. The account's own address cannot be removed.
/// Returns false when nothing was removed.
pub async fn delete_identity(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT kind, account_id FROM identity WHERE id = ?1 AND user_id = ?2 AND deleted = 0",
    )
    .bind(id)
    .bind(user_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((kind, account_id)) = row else {
        return Ok(false);
    };
    if kind == "primary" {
        return Ok(false);
    }
    let was_default: bool = sqlx::query_scalar("SELECT is_default FROM identity WHERE id = ?1")
        .bind(id)
        .fetch_one(&mut *conn)
        .await?;
    touch(conn, "identity", "identity", user_id, id, true).await?;
    if was_default {
        // The account address takes over as default again.
        let primary: Option<String> = sqlx::query_scalar(
            "SELECT id FROM identity WHERE account_id = ?1 AND kind = 'primary' AND deleted = 0",
        )
        .bind(&account_id)
        .fetch_optional(&mut *conn)
        .await?;
        if let Some(p) = primary {
            sqlx::query("UPDATE identity SET is_default = 1 WHERE id = ?1")
                .bind(&p)
                .execute(&mut *conn)
                .await?;
            touch(conn, "identity", "identity", user_id, &p, false).await?;
        }
    }
    Ok(true)
}

/// Adds or refreshes an identity the provider reported. Never touches the signature defaults or
/// the default flag the user chose; never replaces the account's own primary identity.
pub async fn import_identity(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    email: &str,
    name: &str,
) -> Result<Upsert> {
    let existing: Option<(String, String, bool)> = sqlx::query_as(
        "SELECT id, name, deleted FROM identity
         WHERE account_id = ?1 AND lower(email) = lower(?2) ORDER BY deleted LIMIT 1",
    )
    .bind(account_id)
    .bind(email)
    .fetch_optional(&mut *conn)
    .await?
    .map(|(i, n, d): (String, String, i64)| (i, n, d != 0));
    match existing {
        // Present (primary, imported or manual): leave it as the user has it. A tombstone means
        // the user removed it; do not bring it back.
        Some(_) => Ok(Upsert::Unchanged),
        None => {
            let id = crate::new_id();
            sqlx::query(
                "INSERT INTO identity (id, user_id, account_id, name, email, is_default, kind)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, 'imported')",
            )
            .bind(&id)
            .bind(user_id)
            .bind(account_id)
            .bind(name)
            .bind(email)
            .execute(&mut *conn)
            .await?;
            touch(conn, "identity", "identity", user_id, &id, false).await?;
            Ok(Upsert::Inserted)
        }
    }
}

/// Inserts a manual alias.
pub async fn add_manual_identity(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    name: &str,
    email: &str,
) -> Result<Option<Identity>> {
    let dup: Option<i64> = sqlx::query_scalar(
        "SELECT 1 FROM identity WHERE account_id = ?1 AND lower(email) = lower(?2) AND deleted = 0",
    )
    .bind(account_id)
    .bind(email)
    .fetch_optional(&mut *conn)
    .await?;
    if dup.is_some() {
        return Ok(None);
    }
    let id = crate::new_id();
    sqlx::query(
        "INSERT INTO identity (id, user_id, account_id, name, email, is_default, kind)
         VALUES (?1, ?2, ?3, ?4, ?5, 0, 'manual')",
    )
    .bind(&id)
    .bind(user_id)
    .bind(account_id)
    .bind(name)
    .bind(email)
    .execute(&mut *conn)
    .await?;
    touch(conn, "identity", "identity", user_id, &id, false).await?;
    get_identity(conn, &id).await
}

/// Puts the user's accounts in the given order (ids not listed keep their relative order, after
/// the listed ones). Bumps `modseq` for every account whose place changed.
pub async fn set_account_order(
    conn: &mut SqliteConnection,
    user_id: &str,
    ids: &[String],
) -> Result<()> {
    let current = list_accounts(&mut *conn, user_id).await?;
    let mut order: Vec<&str> = ids
        .iter()
        .filter(|i| current.iter().any(|a| &a.id == *i))
        .map(String::as_str)
        .collect();
    order.dedup();
    for a in &current {
        if !order.contains(&a.id.as_str()) {
            order.push(&a.id);
        }
    }
    for (pos, id) in order.iter().enumerate() {
        let changed = sqlx::query(
            "UPDATE account SET position = ?1 WHERE id = ?2 AND user_id = ?3 AND position IS NOT ?1",
        )
        .bind(pos as i64)
        .bind(id)
        .bind(user_id)
        .execute(&mut *conn)
        .await?
        .rows_affected();
        if changed > 0 {
            touch(conn, "account", "account", user_id, id, false).await?;
        }
    }
    Ok(())
}

/// Version of the threading rules an account's conversations were built with (0: never
/// re-threaded).
pub async fn threading_version(conn: &mut SqliteConnection, account_id: &str) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT threading_version FROM account WHERE id = ?1")
            .bind(account_id)
            .fetch_optional(conn)
            .await?
            .unwrap_or(0),
    )
}

/// Records the threading rules version of an account.
pub async fn set_threading_version(
    conn: &mut SqliteConnection,
    account_id: &str,
    version: i64,
) -> Result<()> {
    sqlx::query("UPDATE account SET threading_version = ?2 WHERE id = ?1")
        .bind(account_id)
        .bind(version)
        .execute(conn)
        .await?;
    Ok(())
}
