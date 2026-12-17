//! Delta sync: everything that changed after a given state.

use mael_proto::{
    AccountId, ChangesResponse, Deletes, IdentityId, MailboxId, MessageId, State, ThreadId, Upserts,
};
use sqlx::{Row, SqliteConnection};

use crate::accounts::{get_account, identity_from_row};
use crate::mailboxes::get_mailbox;
use crate::messages::get_message;
use crate::threads::get_thread;
use crate::Result;

/// Why a `since` state cannot be served.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resync {
    /// `since` is older than the oldest retained tombstone; the client must refetch everything.
    TooOld,
}

/// Tombstones are kept for 30 days; the server's maintenance task calls [`prune_tombstones`].
pub const TOMBSTONE_RETENTION_DAYS: i64 = 30;

/// Returns up to `limit` changed entities after `since`, oldest change first, each entity once
/// in its current state. `state` in the response is the modseq to pass as the next `since`.
///
/// Fails with [`Resync::TooOld`] (wrapped in `Ok(Err(..))`) when tombstones needed to serve
/// `since` were already pruned.
pub async fn changes_since(
    conn: &mut SqliteConnection,
    user_id: &str,
    since: u64,
    limit: u32,
) -> Result<std::result::Result<ChangesResponse, Resync>> {
    let floor: i64 = sqlx::query_scalar("SELECT value FROM counter WHERE name = 'pruned_floor'")
        .fetch_optional(&mut *conn)
        .await?
        .unwrap_or(0);
    if (since as i64) < floor {
        return Ok(Err(Resync::TooOld));
    }
    let limit = limit.clamp(1, 1000);
    let rows = sqlx::query(
        "SELECT entity, id, modseq, deleted FROM change_log WHERE user_id = ?1 AND modseq > ?2
         ORDER BY modseq LIMIT ?3",
    )
    .bind(user_id)
    .bind(since as i64)
    .bind(i64::from(limit) + 1)
    .fetch_all(&mut *conn)
    .await?;

    let has_more = rows.len() > limit as usize;
    let page = &rows[..rows.len().min(limit as usize)];
    let mut upserts = Upserts::default();
    let mut deletes = Deletes::default();
    let mut state = since;

    for r in page {
        let entity: String = r.get("entity");
        let id: String = r.get("id");
        let deleted: bool = r.get("deleted");
        state = r.get::<i64, _>("modseq") as u64;
        match (entity.as_str(), deleted) {
            ("account", true) => deletes.accounts.push(AccountId::new(id)),
            ("identity", true) => deletes.identities.push(IdentityId::new(id)),
            ("mailbox", true) => deletes.mailboxes.push(MailboxId::new(id)),
            ("thread", true) => deletes.threads.push(ThreadId::new(id)),
            ("message", true) => deletes.messages.push(MessageId::new(id)),
            ("account", false) => {
                if let Some(a) = get_account(conn, &id).await? {
                    upserts.accounts.push(a.to_proto());
                }
            }
            ("identity", false) => {
                if let Some(r) = sqlx::query("SELECT * FROM identity WHERE id = ?1 AND deleted = 0")
                    .bind(&id)
                    .fetch_optional(&mut *conn)
                    .await?
                {
                    upserts.identities.push(identity_from_row(&r));
                }
            }
            ("mailbox", false) => {
                if let Some(m) = get_mailbox(conn, &id).await? {
                    upserts.mailboxes.push(m.to_proto());
                }
            }
            ("thread", false) => {
                if let Some(t) = get_thread(conn, &id).await? {
                    upserts.threads.push(t.to_proto());
                }
            }
            ("message", false) => {
                if let Some(m) = get_message(conn, &id).await? {
                    upserts.messages.push(m.to_proto());
                }
            }
            ("outbox", true) => deletes.outbox.push(id),
            ("outbox", false) => {
                let found = if id.starts_with(crate::provider_scheduled::ID_PREFIX) {
                    crate::provider_scheduled::by_id(conn, &id).await?
                } else {
                    crate::outbox::scheduled_send_by_id(conn, &id).await?
                };
                if let Some(x) = found {
                    upserts.outbox.push(x);
                }
            }
            ("rule", true) => deletes.rules.push(id),
            ("rule", false) => {
                if let Some(x) = crate::rules::rule_by_id(conn, &id).await? {
                    upserts.rules.push(x);
                }
            }
            ("signature", true) => deletes.signatures.push(id),
            ("template", true) => deletes.templates.push(id),
            ("view", true) => deletes.views.push(id),
            ("signature", false) => {
                if let Some(x) = crate::library::signature_by_id(conn, &id).await? {
                    upserts.signatures.push(x);
                }
            }
            ("template", false) => {
                if let Some(x) = crate::library::template_by_id(conn, &id).await? {
                    upserts.templates.push(x);
                }
            }
            ("view", false) => {
                if let Some(x) = crate::library::view_by_id(conn, &id).await? {
                    upserts.views.push(x);
                }
            }
            ("setting", false) => {
                if let Some(st) = crate::settings::get_by_id(conn, &id).await? {
                    upserts.settings.push(st);
                }
            }
            _ => {}
        }
    }
    if !has_more && page.is_empty() {
        state = since;
    }
    // When more pages follow, the next call starts after the last modseq returned.
    Ok(Ok(ChangesResponse {
        state: State(state),
        has_more,
        upserts,
        deletes,
    }))
}

/// Deletes tombstones older than `older_than_modseq` and remembers the pruning floor so that
/// clients holding an older state are told to resync instead of silently missing deletions.
pub async fn prune_tombstones(conn: &mut SqliteConnection, older_than_modseq: u64) -> Result<u64> {
    let res = sqlx::query("DELETE FROM change_log WHERE deleted = 1 AND modseq <= ?1")
        .bind(older_than_modseq as i64)
        .execute(&mut *conn)
        .await?;
    if res.rows_affected() > 0 {
        sqlx::query(
            "INSERT INTO counter (name, value) VALUES ('pruned_floor', ?1)
             ON CONFLICT(name) DO UPDATE SET value = MAX(value, excluded.value)",
        )
        .bind(older_than_modseq as i64)
        .execute(&mut *conn)
        .await?;
    }
    for table in [
        "message",
        "thread",
        "mailbox",
        "identity",
        "account",
        "setting",
        "signature",
        "template",
        "view",
    ] {
        let sql = format!("DELETE FROM {table} WHERE deleted = 1 AND modseq <= ?1");
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .bind(older_than_modseq as i64)
            .execute(&mut *conn)
            .await?;
    }
    Ok(res.rows_affected())
}
