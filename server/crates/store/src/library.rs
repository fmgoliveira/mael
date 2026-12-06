//! Signatures, templates and saved views: small user-owned documents that sync to every device.

use mael_proto::{Signature, Template, View, ViewGroup, ViewSort};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str};
use crate::{touch, Result, Upsert};

/// Largest signature or template body (inline images are CID parts, not part of it).
pub const MAX_HTML: usize = 256 * 1024;

fn upsert_result(existed: Option<i64>, changed: bool) -> Upsert {
    match (existed, changed) {
        (_, false) => Upsert::Unchanged,
        (Some(0), true) => Upsert::Updated,
        _ => Upsert::Inserted,
    }
}

async fn owner_clash(
    conn: &mut SqliteConnection,
    table: &'static str,
    user_id: &str,
    id: &str,
) -> Result<Option<i64>> {
    // `table` is a compile-time constant of this module.
    let sql = format!("SELECT deleted FROM {table} WHERE id = ?1 AND user_id = ?2");
    let existed: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(existed)
}

/// Whether a row id belongs to somebody else (so a client cannot overwrite it).
async fn taken_by_other(
    conn: &mut SqliteConnection,
    table: &'static str,
    user_id: &str,
    id: &str,
) -> Result<bool> {
    let sql = format!("SELECT 1 FROM {table} WHERE id = ?1 AND user_id != ?2");
    let other: Option<i64> = sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .bind(id)
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(other.is_some())
}

/// Creates or updates a signature. Returns `None` if the id belongs to another user.
pub async fn put_signature(
    conn: &mut SqliteConnection,
    user_id: &str,
    s: &Signature,
) -> Result<Option<Upsert>> {
    if taken_by_other(conn, "signature", user_id, &s.id).await? {
        return Ok(None);
    }
    let existed = owner_clash(conn, "signature", user_id, &s.id).await?;
    let res = sqlx::query(
        "INSERT INTO signature (id, user_id, name, html) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, html = excluded.html
         WHERE signature.deleted = 1 OR signature.name IS NOT excluded.name
             OR signature.html IS NOT excluded.html",
    )
    .bind(&s.id)
    .bind(user_id)
    .bind(&s.name)
    .bind(&s.html)
    .execute(&mut *conn)
    .await?;
    let changed = res.rows_affected() > 0;
    if changed {
        touch(conn, "signature", "signature", user_id, &s.id, false).await?;
    }
    Ok(Some(upsert_result(existed, changed)))
}

/// Deletes a signature and clears it from identity defaults. Returns whether it existed.
pub async fn delete_signature(
    conn: &mut SqliteConnection,
    user_id: &str,
    id: &str,
) -> Result<bool> {
    if owner_clash(conn, "signature", user_id, id).await? != Some(0) {
        return Ok(false);
    }
    touch(conn, "signature", "signature", user_id, id, true).await?;
    let users: Vec<String> = sqlx::query_scalar(
        "SELECT id FROM identity WHERE user_id = ?1 AND deleted = 0
           AND (signature_new = ?2 OR signature_reply = ?2)",
    )
    .bind(user_id)
    .bind(id)
    .fetch_all(&mut *conn)
    .await?;
    for ident in users {
        sqlx::query(
            "UPDATE identity SET
               signature_new = CASE WHEN signature_new = ?2 THEN NULL ELSE signature_new END,
               signature_reply = CASE WHEN signature_reply = ?2 THEN NULL ELSE signature_reply END
             WHERE id = ?1",
        )
        .bind(&ident)
        .bind(id)
        .execute(&mut *conn)
        .await?;
        touch(conn, "identity", "identity", user_id, &ident, false).await?;
    }
    Ok(true)
}

fn signature_from_row(r: &sqlx::sqlite::SqliteRow) -> Signature {
    Signature {
        id: r.get("id"),
        name: r.get("name"),
        html: r.get("html"),
    }
}

/// Loads one live signature by id (changes feed).
pub(crate) async fn signature_by_id(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<Option<Signature>> {
    Ok(
        sqlx::query("SELECT * FROM signature WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .as_ref()
            .map(signature_from_row),
    )
}

/// Every live signature of a user.
pub async fn list_signatures(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<Signature>> {
    let rows =
        sqlx::query("SELECT * FROM signature WHERE user_id = ?1 AND deleted = 0 ORDER BY name, id")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows.iter().map(signature_from_row).collect())
}

/// Creates or updates a template. Returns `None` if the id belongs to another user.
pub async fn put_template(
    conn: &mut SqliteConnection,
    user_id: &str,
    t: &Template,
) -> Result<Option<Upsert>> {
    if taken_by_other(conn, "template", user_id, &t.id).await? {
        return Ok(None);
    }
    let existed = owner_clash(conn, "template", user_id, &t.id).await?;
    let res = sqlx::query(
        "INSERT INTO template (id, user_id, name, subject, html) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, subject = excluded.subject,
             html = excluded.html
         WHERE template.deleted = 1 OR template.name IS NOT excluded.name
             OR template.subject IS NOT excluded.subject OR template.html IS NOT excluded.html",
    )
    .bind(&t.id)
    .bind(user_id)
    .bind(&t.name)
    .bind(&t.subject)
    .bind(&t.html)
    .execute(&mut *conn)
    .await?;
    let changed = res.rows_affected() > 0;
    if changed {
        touch(conn, "template", "template", user_id, &t.id, false).await?;
    }
    Ok(Some(upsert_result(existed, changed)))
}

/// Deletes a template. Returns whether it existed.
pub async fn delete_template(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    if owner_clash(conn, "template", user_id, id).await? != Some(0) {
        return Ok(false);
    }
    touch(conn, "template", "template", user_id, id, true).await?;
    Ok(true)
}

fn template_from_row(r: &sqlx::sqlite::SqliteRow) -> Template {
    Template {
        id: r.get("id"),
        name: r.get("name"),
        subject: r.get("subject"),
        html: r.get("html"),
    }
}

pub(crate) async fn template_by_id(
    conn: &mut SqliteConnection,
    id: &str,
) -> Result<Option<Template>> {
    Ok(
        sqlx::query("SELECT * FROM template WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .as_ref()
            .map(template_from_row),
    )
}

/// Every live template of a user.
pub async fn list_templates(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<Template>> {
    let rows =
        sqlx::query("SELECT * FROM template WHERE user_id = ?1 AND deleted = 0 ORDER BY name, id")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    Ok(rows.iter().map(template_from_row).collect())
}

/// Creates or updates a view. Returns `None` if the id belongs to another user.
pub async fn put_view(
    conn: &mut SqliteConnection,
    user_id: &str,
    v: &View,
) -> Result<Option<Upsert>> {
    if taken_by_other(conn, "view", user_id, &v.id).await? {
        return Ok(None);
    }
    let existed = owner_clash(conn, "view", user_id, &v.id).await?;
    let group = enum_to_str(&v.group_by);
    let sort = enum_to_str(&v.sort);
    let res = sqlx::query(
        "INSERT INTO view (id, user_id, name, query, icon, group_by, sort, position)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, query = excluded.query,
             icon = excluded.icon, group_by = excluded.group_by, sort = excluded.sort,
             position = excluded.position
         WHERE view.deleted = 1 OR view.name IS NOT excluded.name OR view.query IS NOT excluded.query
             OR view.icon IS NOT excluded.icon OR view.group_by IS NOT excluded.group_by
             OR view.sort IS NOT excluded.sort OR view.position IS NOT excluded.position",
    )
    .bind(&v.id)
    .bind(user_id)
    .bind(&v.name)
    .bind(&v.filter)
    .bind(&v.icon)
    .bind(&group)
    .bind(&sort)
    .bind(v.position)
    .execute(&mut *conn)
    .await?;
    let changed = res.rows_affected() > 0;
    if changed {
        touch(conn, "view", "view", user_id, &v.id, false).await?;
    }
    Ok(Some(upsert_result(existed, changed)))
}

/// Deletes a view. Returns whether it existed.
pub async fn delete_view(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    if owner_clash(conn, "view", user_id, id).await? != Some(0) {
        return Ok(false);
    }
    touch(conn, "view", "view", user_id, id, true).await?;
    Ok(true)
}

fn view_from_row(r: &sqlx::sqlite::SqliteRow) -> View {
    View {
        id: r.get("id"),
        name: r.get("name"),
        icon: r.get("icon"),
        filter: r.get("query"),
        group_by: enum_from_str::<ViewGroup>(r.get::<&str, _>("group_by")).unwrap_or_default(),
        sort: enum_from_str::<ViewSort>(r.get::<&str, _>("sort")).unwrap_or_default(),
        position: r.get("position"),
    }
}

pub(crate) async fn view_by_id(conn: &mut SqliteConnection, id: &str) -> Result<Option<View>> {
    Ok(
        sqlx::query("SELECT * FROM view WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(conn)
            .await?
            .as_ref()
            .map(view_from_row),
    )
}

/// Every live view of a user, in sidebar order.
pub async fn list_views(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<View>> {
    let rows = sqlx::query(
        "SELECT * FROM view WHERE user_id = ?1 AND deleted = 0 ORDER BY position, name, id",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    Ok(rows.iter().map(view_from_row).collect())
}
