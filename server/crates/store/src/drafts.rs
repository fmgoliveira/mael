//! Drafts, stored on the server so every device sees them.

use mael_proto::Draft;
use sqlx::{Row, SqliteConnection};

use crate::codec::{from_json, to_json};
use crate::{touch, Result, Upsert};

/// A stored draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftRecord {
    /// Owner.
    pub user_id: String,
    /// Account the draft is sent from.
    pub account_id: String,
    /// The draft itself.
    pub draft: Draft,
    /// Last edit, unix ms.
    pub updated_at: i64,
}

/// Creates or replaces a draft.
pub async fn upsert_draft(conn: &mut SqliteConnection, d: &DraftRecord) -> Result<Upsert> {
    let existed: Option<i64> = sqlx::query_scalar("SELECT deleted FROM draft WHERE id = ?1")
        .bind(d.draft.id.as_str())
        .fetch_optional(&mut *conn)
        .await?;
    sqlx::query(
        "INSERT INTO draft (id, user_id, account_id, identity_id, data, updated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)
         ON CONFLICT(id) DO UPDATE SET account_id = excluded.account_id,
             identity_id = excluded.identity_id, data = excluded.data,
             updated_at = excluded.updated_at, deleted = 0",
    )
    .bind(d.draft.id.as_str())
    .bind(&d.user_id)
    .bind(&d.account_id)
    .bind(d.draft.identity_id.as_str())
    .bind(to_json(&d.draft))
    .bind(d.updated_at)
    .execute(&mut *conn)
    .await?;
    touch(
        conn,
        "draft",
        "draft",
        &d.user_id,
        d.draft.id.as_str(),
        false,
    )
    .await?;
    Ok(if existed.is_some_and(|x| x == 0) {
        Upsert::Updated
    } else {
        Upsert::Inserted
    })
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> Result<DraftRecord> {
    Ok(DraftRecord {
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        draft: from_json(r.get::<&str, _>("data"))?,
        updated_at: r.get("updated_at"),
    })
}

/// Loads one live draft.
pub async fn get_draft(conn: &mut SqliteConnection, id: &str) -> Result<Option<DraftRecord>> {
    let row = sqlx::query("SELECT * FROM draft WHERE id = ?1 AND deleted = 0")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    row.as_ref().map(from_row).transpose()
}

/// A user's live drafts, most recently edited first. Drafts waiting in the outbox are not
/// listed: they are on their way out until the send is cancelled.
pub async fn list_drafts(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<DraftRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM draft WHERE user_id = ?1 AND deleted = 0
           AND NOT EXISTS (SELECT 1 FROM outbox o WHERE o.draft_id = draft.id AND o.deleted = 0)
         ORDER BY updated_at DESC, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(from_row).collect()
}

/// Deletes a draft (tombstone). Returns false when it did not exist.
pub async fn delete_draft(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let exists: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM draft WHERE id = ?1 AND user_id = ?2 AND deleted = 0")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    if exists.is_none() {
        return Ok(false);
    }
    touch(conn, "draft", "draft", user_id, id, true).await?;
    Ok(true)
}

/// Where a draft is mirrored in the provider's Drafts folder (see `docs/PLAN.md`, draft sync).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftMirror {
    /// Owner.
    pub user_id: String,
    /// Account the draft belongs to.
    pub account_id: String,
    /// The draft is deleted locally; its copy at the provider still has to go.
    pub deleted: bool,
    /// `""`, `"appending"`, `"linked"`, `"unlinked"` or `"none"`.
    pub state: String,
    /// Local id of the mailbox holding the copy.
    pub mailbox_id: Option<String>,
    /// Id of the copy inside that mailbox.
    pub remote_id: Option<String>,
    /// `updated_at` of the draft version the copy holds.
    pub rev: i64,
    /// Last local edit, unix ms.
    pub updated_at: i64,
}

fn mirror_from_row(r: &sqlx::sqlite::SqliteRow) -> DraftMirror {
    DraftMirror {
        user_id: r.get("user_id"),
        account_id: r.get("account_id"),
        deleted: r.get::<i64, _>("deleted") != 0,
        state: r.get("mirror_state"),
        mailbox_id: r.get("mirror_mailbox_id"),
        remote_id: r.get("mirror_remote_id"),
        rev: r.get("mirror_rev"),
        updated_at: r.get("updated_at"),
    }
}

/// The mirror state of a draft, deleted ones included (their copies are removed later).
pub async fn get_mirror(conn: &mut SqliteConnection, id: &str) -> Result<Option<DraftMirror>> {
    let row = sqlx::query("SELECT * FROM draft WHERE id = ?1")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(mirror_from_row))
}

/// Records the mirror state. Not a user-visible change, so it does not touch `modseq`.
pub async fn set_mirror(
    conn: &mut SqliteConnection,
    id: &str,
    state: &str,
    mailbox_id: Option<&str>,
    remote_id: Option<&str>,
    rev: Option<i64>,
) -> Result<()> {
    sqlx::query(
        "UPDATE draft SET mirror_state = ?2, mirror_mailbox_id = ?3, mirror_remote_id = ?4,
             mirror_rev = COALESCE(?5, mirror_rev)
         WHERE id = ?1",
    )
    .bind(id)
    .bind(state)
    .bind(mailbox_id)
    .bind(remote_id)
    .bind(rev)
    .execute(conn)
    .await?;
    Ok(())
}

/// A message arrived from the provider whose `Message-ID` says it is the copy of draft
/// `draft_id`. Returns true when it is that draft's own copy (the caller must not store it as a
/// message); the copy is linked on the way. False when it is something else: a draft someone
/// edited elsewhere, or a copy of a draft that is gone.
pub async fn claim_mirror(
    conn: &mut SqliteConnection,
    account_id: &str,
    mailbox_id: &str,
    draft_id: &str,
    remote_id: &str,
) -> Result<bool> {
    let Some(m) = get_mirror(conn, draft_id).await? else {
        return Ok(false);
    };
    if m.account_id != account_id {
        return Ok(false);
    }
    let same =
        m.mailbox_id.as_deref() == Some(mailbox_id) && m.remote_id.as_deref() == Some(remote_id);
    if same {
        return Ok(true);
    }
    // While a new copy is being stored the old one is still recorded; anything else carrying
    // this draft's Message-ID then is the new copy.
    if m.state == "appending" || (m.state == "unlinked" && m.remote_id.is_none()) {
        set_mirror(
            conn,
            draft_id,
            "linked",
            Some(mailbox_id),
            Some(remote_id),
            None,
        )
        .await?;
        return Ok(true);
    }
    Ok(false)
}

/// The provider no longer has the copy `(mailbox, remote_id)`: the draft was discarded, sent
/// or replaced elsewhere, so it goes here too. Returns the id of the deleted draft.
pub async fn mirror_removed(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
    remote_id: &str,
) -> Result<Option<String>> {
    let row: Option<(String, String)> = sqlx::query_as(
        "SELECT id, user_id FROM draft WHERE mirror_mailbox_id = ?1 AND mirror_remote_id = ?2
           AND mirror_state = 'linked' AND deleted = 0",
    )
    .bind(mailbox_id)
    .bind(remote_id)
    .fetch_optional(&mut *conn)
    .await?;
    let Some((id, user_id)) = row else {
        return Ok(None);
    };
    touch(conn, "draft", "draft", &user_id, &id, true).await?;
    set_mirror(conn, &id, "", None, None, None).await?;
    Ok(Some(id))
}

/// Remote ids of the copies in a mailbox, so a provider that diffs against what the caller
/// holds (IMAP) notices when one is deleted there.
pub async fn mirror_remote_ids(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar(
        "SELECT mirror_remote_id FROM draft WHERE mirror_mailbox_id = ?1
           AND mirror_remote_id IS NOT NULL AND mirror_state = 'linked' AND deleted = 0",
    )
    .bind(mailbox_id)
    .fetch_all(conn)
    .await?)
}

/// Ids of live drafts that have no copy at the provider yet (to catch up after an upgrade).
pub async fn unmirrored_drafts(conn: &mut SqliteConnection) -> Result<Vec<(String, String)>> {
    Ok(sqlx::query_as(
        "SELECT id, user_id FROM draft WHERE deleted = 0 AND mirror_state = ''
           OR (deleted = 0 AND mirror_state = 'linked' AND mirror_rev < updated_at)
           OR (deleted = 1 AND mirror_remote_id IS NOT NULL)",
    )
    .fetch_all(conn)
    .await?)
}

/// The draft whose provider copy is `(mailbox_id, remote_id)`, deleted drafts included (their
/// copy may still be waiting to be removed). Matched by provider id, not by `Message-ID`:
/// Gmail gives a draft a `Message-ID` of its own, so the header cannot be relied on.
pub async fn mirror_owner(
    conn: &mut SqliteConnection,
    mailbox_id: &str,
    remote_id: &str,
) -> Result<Option<String>> {
    Ok(sqlx::query_scalar(
        "SELECT id FROM draft WHERE mirror_mailbox_id = ?1 AND mirror_remote_id = ?2 LIMIT 1",
    )
    .bind(mailbox_id)
    .bind(remote_id)
    .fetch_optional(conn)
    .await?)
}

/// Every known provider copy of a draft, as `(user_id, mailbox_id, remote_id)`.
pub async fn mirror_copies(conn: &mut SqliteConnection) -> Result<Vec<(String, String, String)>> {
    Ok(sqlx::query_as(
        "SELECT user_id, mirror_mailbox_id, mirror_remote_id FROM draft
         WHERE mirror_mailbox_id IS NOT NULL AND mirror_remote_id IS NOT NULL",
    )
    .fetch_all(conn)
    .await?)
}

/// One-off repairs that start-up still has to run (see migration `0016_repair_task`).
pub async fn pending_repairs(conn: &mut SqliteConnection) -> Result<Vec<String>> {
    Ok(
        sqlx::query_scalar("SELECT name FROM repair_task ORDER BY name")
            .fetch_all(conn)
            .await?,
    )
}

/// Marks a one-off repair as done.
pub async fn finish_repair(conn: &mut SqliteConnection, name: &str) -> Result<()> {
    sqlx::query("DELETE FROM repair_task WHERE name = ?1")
        .bind(name)
        .execute(conn)
        .await?;
    Ok(())
}
