//! Attachment metadata (content lives in the blob store).

use sqlx::{Row, SqliteConnection};

use crate::Result;

/// A stored attachment or inline part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentRecord {
    /// Attachment id.
    pub id: String,
    /// Message it belongs to.
    pub message_id: String,
    /// Position in the MIME tree.
    pub part_id: String,
    /// File name, if any.
    pub filename: Option<String>,
    /// Media type.
    pub mime: String,
    /// Size in bytes.
    pub size: u64,
    /// `Content-ID` for `cid:` references.
    pub content_id: Option<String>,
    /// Shown inline in the body rather than offered as a download.
    pub inline: bool,
    /// Blob hash of the content.
    pub blob_hash: Option<String>,
}

/// Replaces all attachments of a message.
pub async fn replace_attachments(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    attachments: &[AttachmentRecord],
) -> Result<()> {
    sqlx::query("DELETE FROM attachment WHERE message_id = ?1")
        .bind(message_id)
        .execute(&mut *conn)
        .await?;
    for a in attachments {
        sqlx::query(
            "INSERT INTO attachment (id, user_id, message_id, part_id, filename, mime, size, content_id, inline, blob_hash)
             VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
        )
        .bind(&a.id)
        .bind(user_id)
        .bind(message_id)
        .bind(&a.part_id)
        .bind(&a.filename)
        .bind(&a.mime)
        .bind(a.size as i64)
        .bind(&a.content_id)
        .bind(a.inline)
        .bind(&a.blob_hash)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

fn from_row(r: &sqlx::sqlite::SqliteRow) -> AttachmentRecord {
    AttachmentRecord {
        id: r.get("id"),
        message_id: r.get("message_id"),
        part_id: r.get("part_id"),
        filename: r.get("filename"),
        mime: r.get("mime"),
        size: r.get::<i64, _>("size") as u64,
        content_id: r.get("content_id"),
        inline: r.get("inline"),
        blob_hash: r.get("blob_hash"),
    }
}

/// Attachments of a message in MIME order.
pub async fn list_attachments(
    conn: &mut SqliteConnection,
    message_id: &str,
) -> Result<Vec<AttachmentRecord>> {
    let rows = sqlx::query(
        "SELECT * FROM attachment WHERE message_id = ?1 ORDER BY CAST(part_id AS INTEGER), id",
    )
    .bind(message_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.iter().map(from_row).collect())
}

/// One attachment by id.
pub async fn get_attachment(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<Option<AttachmentRecord>> {
    let row = sqlx::query("SELECT * FROM attachment WHERE id = ?1")
        .bind(id)
        .fetch_optional(conn)
        .await?;
    Ok(row.as_ref().map(from_row))
}

/// The inline part with a given `Content-ID` of a message.
pub async fn find_by_content_id(
    conn: &mut SqliteConnection,
    message_id: &str,
    content_id: &str,
) -> Result<Option<AttachmentRecord>> {
    let row =
        sqlx::query("SELECT * FROM attachment WHERE message_id = ?1 AND content_id = ?2 LIMIT 1")
            .bind(message_id)
            .bind(content_id)
            .fetch_optional(conn)
            .await?;
    Ok(row.as_ref().map(from_row))
}
