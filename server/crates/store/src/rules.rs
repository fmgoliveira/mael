//! Rules for incoming mail. A rule is one JSON document (`rule.body`) holding everything but
//! its owner; ordering is the `position` field.

use mael_proto::Rule;
use sqlx::SqliteConnection;

use crate::codec::{from_json, to_json};
use crate::{touch, Result, Upsert};

/// Most rules a user can have.
pub const MAX_RULES: usize = 200;

/// Creates or updates a rule. Returns `None` when the id belongs to another user.
pub async fn put_rule(
    conn: &mut SqliteConnection,
    user_id: &str,
    r: &Rule,
) -> Result<Option<Upsert>> {
    let owner: Option<(String, i64)> =
        sqlx::query_as("SELECT user_id, deleted FROM rule WHERE id = ?1")
            .bind(&r.id)
            .fetch_optional(&mut *conn)
            .await?;
    if matches!(&owner, Some((u, _)) if u != user_id) {
        return Ok(None);
    }
    let body = to_json(r);
    let res = sqlx::query(
        "INSERT INTO rule (id, user_id, body) VALUES (?1, ?2, ?3)
         ON CONFLICT(id) DO UPDATE SET body = excluded.body
         WHERE rule.deleted = 1 OR rule.body IS NOT excluded.body",
    )
    .bind(&r.id)
    .bind(user_id)
    .bind(&body)
    .execute(&mut *conn)
    .await?;
    if res.rows_affected() == 0 {
        return Ok(Some(Upsert::Unchanged));
    }
    touch(conn, "rule", "rule", user_id, &r.id, false).await?;
    Ok(Some(match owner {
        Some((_, 0)) => Upsert::Updated,
        _ => Upsert::Inserted,
    }))
}

/// Deletes a rule. Returns whether it existed.
pub async fn delete_rule(conn: &mut SqliteConnection, user_id: &str, id: &str) -> Result<bool> {
    let live: Option<i64> =
        sqlx::query_scalar("SELECT 1 FROM rule WHERE id = ?1 AND user_id = ?2 AND deleted = 0")
            .bind(id)
            .bind(user_id)
            .fetch_optional(&mut *conn)
            .await?;
    if live.is_none() {
        return Ok(false);
    }
    touch(conn, "rule", "rule", user_id, id, true).await?;
    Ok(true)
}

pub(crate) async fn rule_by_id(conn: &mut SqliteConnection, id: &str) -> Result<Option<Rule>> {
    let body: Option<String> =
        sqlx::query_scalar("SELECT body FROM rule WHERE id = ?1 AND deleted = 0")
            .bind(id)
            .fetch_optional(conn)
            .await?;
    body.map(|b| from_json(&b)).transpose()
}

/// Every live rule of a user in running order.
pub async fn list_rules(conn: &mut SqliteConnection, user_id: &str) -> Result<Vec<Rule>> {
    let rows: Vec<String> =
        sqlx::query_scalar("SELECT body FROM rule WHERE user_id = ?1 AND deleted = 0")
            .bind(user_id)
            .fetch_all(conn)
            .await?;
    let mut rules = rows
        .iter()
        .map(|b| from_json::<Rule>(b))
        .collect::<Result<Vec<_>>>()?;
    rules.sort_by(|a, b| a.position.cmp(&b.position).then_with(|| a.id.cmp(&b.id)));
    Ok(rules)
}
