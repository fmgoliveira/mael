//! The Windows app's local cache: what the web `Store` interface needs, in SQLite.
//!
//! Rows are kept as the JSON the UI already uses (`mael-proto` shapes), so the cache never has to
//! know every field, only the few it indexes. Message *bodies* live in their own table with a
//! size budget and least-recently-used eviction; everything else is small and kept whole.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::str::FromStr;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use serde_json::{json, Value};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Row, SqlitePool};

/// Default size budget for cached message bodies: 2 GB.
pub const DEFAULT_BODY_CAP: i64 = 2 * 1024 * 1024 * 1024;

/// Cache failures.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// SQLite refused.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// A stored or incoming value was not valid JSON.
    #[error("invalid json: {0}")]
    Json(#[from] serde_json::Error),
    /// The input lacked a field the cache indexes by.
    #[error("missing field `{0}`")]
    Missing(&'static str),
}

/// Result alias.
pub type Result<T> = std::result::Result<T, Error>;

/// Row kinds that make up a snapshot, in the order the UI expects them.
const KINDS: [&str; 6] = [
    "accounts",
    "identities",
    "mailboxes",
    "threads",
    "drafts",
    "ops",
];

const SCHEMA: &[&str] = &[
    "CREATE TABLE row (
        kind TEXT NOT NULL, id TEXT NOT NULL, thread_id TEXT, sort INTEGER NOT NULL DEFAULT 0,
        json TEXT NOT NULL, PRIMARY KEY (kind, id)) WITHOUT ROWID",
    "CREATE INDEX row_thread ON row (kind, thread_id, sort)",
    "CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID",
    "CREATE TABLE body (
        message_id TEXT PRIMARY KEY, json TEXT NOT NULL, bytes INTEGER NOT NULL,
        accessed INTEGER NOT NULL) WITHOUT ROWID",
    "CREATE INDEX body_lru ON body (accessed)",
];

/// Handle to one cache database.
pub struct Cache {
    pool: SqlitePool,
    /// Logical clock for LRU order: deterministic and immune to wall-clock changes.
    tick: AtomicI64,
}

fn id_of(v: &Value) -> Result<&str> {
    v.get("id")
        .and_then(Value::as_str)
        .ok_or(Error::Missing("id"))
}

impl Cache {
    /// Opens (creating and migrating) the database at `path`.
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite://")?
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .busy_timeout(Duration::from_secs(10));
        // Few connections: this is one user's cache, and every idle connection costs memory.
        let pool = SqlitePoolOptions::new()
            .max_connections(3)
            .connect_with(options)
            .await?;
        Self::migrate(&pool).await?;
        let max: Option<i64> = sqlx::query_scalar("SELECT MAX(accessed) FROM body")
            .fetch_one(&pool)
            .await?;
        Ok(Self {
            pool,
            tick: AtomicI64::new(max.unwrap_or(0) + 1),
        })
    }

    async fn migrate(pool: &SqlitePool) -> Result<()> {
        let version: i64 = sqlx::query_scalar("PRAGMA user_version")
            .fetch_one(pool)
            .await?;
        if version >= 1 {
            return Ok(());
        }
        let mut tx = pool.begin().await?;
        for &stmt in SCHEMA {
            sqlx::query(stmt).execute(&mut *tx).await?;
        }
        sqlx::query("PRAGMA user_version = 1")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    fn next_tick(&self) -> i64 {
        self.tick.fetch_add(1, Ordering::Relaxed)
    }

    /// Everything the UI needs at start-up, as one JSON document (the shape of the web `Snapshot`).
    pub async fn load(&self) -> Result<String> {
        let mut out = String::from("{");
        let state: Option<String> =
            sqlx::query_scalar("SELECT value FROM meta WHERE key = 'state'")
                .fetch_optional(&self.pool)
                .await?;
        out.push_str(&format!(
            "\"state\":{}",
            state.unwrap_or_else(|| "0".to_string())
        ));
        for kind in KINDS {
            // Ops are replayed in the order the person did them.
            let sql = if kind == "ops" {
                "SELECT json FROM row WHERE kind = ?1 ORDER BY sort, id"
            } else {
                "SELECT json FROM row WHERE kind = ?1 ORDER BY id"
            };
            let rows = sqlx::query(sql).bind(kind).fetch_all(&self.pool).await?;
            out.push_str(&format!(",\"{kind}\":["));
            for (i, r) in rows.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push_str(r.get::<&str, _>(0));
            }
            out.push(']');
        }
        out.push('}');
        Ok(out)
    }

    async fn put_rows(
        tx: &mut sqlx::SqliteConnection,
        kind: &str,
        rows: &[Value],
        sort: impl Fn(&Value) -> i64,
        thread_of: impl Fn(&Value) -> Option<String>,
    ) -> Result<()> {
        for v in rows {
            sqlx::query(
                "INSERT INTO row (kind, id, thread_id, sort, json) VALUES (?1, ?2, ?3, ?4, ?5)
                 ON CONFLICT (kind, id) DO UPDATE SET
                   thread_id = excluded.thread_id, sort = excluded.sort, json = excluded.json",
            )
            .bind(kind)
            .bind(id_of(v)?)
            .bind(thread_of(v))
            .bind(sort(v))
            .bind(serde_json::to_string(v)?)
            .execute(&mut *tx)
            .await?;
        }
        Ok(())
    }

    async fn delete_rows(tx: &mut sqlx::SqliteConnection, kind: &str, ids: &[Value]) -> Result<()> {
        for id in ids.iter().filter_map(Value::as_str) {
            sqlx::query("DELETE FROM row WHERE kind = ?1 AND id = ?2")
                .bind(kind)
                .bind(id)
                .execute(&mut *tx)
                .await?;
            if kind == "messages" {
                sqlx::query("DELETE FROM body WHERE message_id = ?1")
                    .bind(id)
                    .execute(&mut *tx)
                    .await?;
            }
        }
        Ok(())
    }

    /// Applies one page of `/changes` and the new state in a single transaction.
    pub async fn apply_changes(&self, changes: &Value) -> Result<()> {
        let none = Vec::new();
        let list = |section: &str, name: &str| -> Vec<Value> {
            changes
                .get(section)
                .and_then(|s| s.get(name))
                .and_then(Value::as_array)
                .unwrap_or(&none)
                .clone()
        };
        let mut tx = self.pool.begin().await?;
        for name in ["accounts", "identities", "mailboxes", "threads"] {
            Self::put_rows(&mut tx, name, &list("upserts", name), |_| 0, |_| None).await?;
        }
        Self::put_rows(
            &mut tx,
            "messages",
            &list("upserts", "messages"),
            |m| m["headers"]["date"].as_i64().unwrap_or(0),
            |m| m["thread_id"].as_str().map(str::to_owned),
        )
        .await?;
        for name in ["accounts", "identities", "mailboxes", "threads", "messages"] {
            Self::delete_rows(&mut tx, name, &list("deletes", name)).await?;
        }
        let state = changes.get("state").and_then(Value::as_i64).unwrap_or(0);
        Self::set_meta_in(&mut tx, "state", &json!(state)).await?;
        tx.commit().await?;
        Ok(())
    }

    /// The cached summaries of `ids` (missing ones are absent from the map).
    pub async fn threads_by_ids(&self, ids: &[String]) -> Result<HashMap<String, Value>> {
        let mut out = HashMap::new();
        for id in ids {
            let json: Option<String> =
                sqlx::query_scalar("SELECT json FROM row WHERE kind = 'threads' AND id = ?1")
                    .bind(id)
                    .fetch_optional(&self.pool)
                    .await?;
            if let Some(j) = json {
                out.insert(id.clone(), serde_json::from_str(&j)?);
            }
        }
        Ok(out)
    }

    /// Unread conversations in the inbox of any account: what the tray badge counts. Same rule as
    /// the page's "all inboxes" view (not held by the Gatekeeper, filed in an inbox or brought back
    /// by a reminder), worked out in SQL so a big mailbox is never loaded into memory.
    pub async fn unread_inbox_count(&self) -> Result<u32> {
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM row t WHERE t.kind = 'threads'
               AND json_extract(t.json, '$.unread') = 1
               AND coalesce(json_extract(t.json, '$.screened'), 0) = 0
               AND (json_extract(t.json, '$.wake_reason') = 'reminder'
                    OR EXISTS (SELECT 1 FROM json_each(t.json, '$.labels') l
                               JOIN row m ON m.kind = 'mailboxes' AND m.id = l.value
                               WHERE json_extract(m.json, '$.role') = 'inbox'))",
        )
        .fetch_one(&self.pool)
        .await?;
        Ok(u32::try_from(n).unwrap_or(0))
    }

    /// The addresses of the person's own accounts and identities, lower-cased.
    pub async fn own_addresses(&self) -> Result<HashSet<String>> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT lower(json_extract(json, '$.email')) FROM row
             WHERE kind IN ('accounts', 'identities') AND json_extract(json, '$.email') IS NOT NULL",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Messages of a thread, oldest first.
    pub async fn messages_of(&self, thread_id: &str) -> Result<String> {
        let rows = sqlx::query(
            "SELECT json FROM row WHERE kind = 'messages' AND thread_id = ?1 ORDER BY sort, id",
        )
        .bind(thread_id)
        .fetch_all(&self.pool)
        .await?;
        let parts: Vec<&str> = rows.iter().map(|r| r.get::<&str, _>(0)).collect();
        Ok(format!("[{}]", parts.join(",")))
    }

    /// Inserts or replaces thread summaries.
    pub async fn put_threads(&self, threads: &[Value]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        Self::put_rows(&mut tx, "threads", threads, |_| 0, |_| None).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Replaces all drafts with `drafts`, leaving the ones in `keep` untouched.
    pub async fn replace_drafts(&self, drafts: &[Value], keep: &[String]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        let existing: Vec<String> = sqlx::query_scalar("SELECT id FROM row WHERE kind = 'drafts'")
            .fetch_all(&mut *tx)
            .await?;
        for id in existing.iter().filter(|id| !keep.contains(id)) {
            sqlx::query("DELETE FROM row WHERE kind = 'drafts' AND id = ?1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        let fresh: Vec<Value> = drafts
            .iter()
            .filter(|d| {
                id_of(d)
                    .map(|id| !keep.iter().any(|k| k == id))
                    .unwrap_or(false)
            })
            .cloned()
            .collect();
        Self::put_rows(&mut tx, "drafts", &fresh, |_| 0, |_| None).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Inserts or replaces one draft.
    pub async fn put_draft(&self, draft: &Value) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        Self::put_rows(
            &mut tx,
            "drafts",
            std::slice::from_ref(draft),
            |_| 0,
            |_| None,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Deletes one draft.
    pub async fn delete_draft(&self, id: &str) -> Result<()> {
        sqlx::query("DELETE FROM row WHERE kind = 'drafts' AND id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Inserts or replaces a queued op (ordered by its `createdAt`).
    pub async fn put_op(&self, op: &Value) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        Self::put_rows(
            &mut tx,
            "ops",
            std::slice::from_ref(op),
            |o| o["createdAt"].as_i64().unwrap_or(0),
            |_| None,
        )
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Deletes queued ops by id.
    pub async fn delete_ops(&self, ids: &[String]) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for id in ids {
            sqlx::query("DELETE FROM row WHERE kind = 'ops' AND id = ?1")
                .bind(id)
                .execute(&mut *tx)
                .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Queued ops, oldest first.
    pub async fn list_ops(&self) -> Result<String> {
        let rows = sqlx::query("SELECT json FROM row WHERE kind = 'ops' ORDER BY sort, id")
            .fetch_all(&self.pool)
            .await?;
        let parts: Vec<&str> = rows.iter().map(|r| r.get::<&str, _>(0)).collect();
        Ok(format!("[{}]", parts.join(",")))
    }

    /// A meta value, as JSON text.
    pub async fn get_meta(&self, key: &str) -> Result<Option<String>> {
        Ok(sqlx::query_scalar("SELECT value FROM meta WHERE key = ?1")
            .bind(key)
            .fetch_optional(&self.pool)
            .await?)
    }

    async fn set_meta_in(tx: &mut sqlx::SqliteConnection, key: &str, value: &Value) -> Result<()> {
        sqlx::query(
            "INSERT INTO meta (key, value) VALUES (?1, ?2)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        )
        .bind(key)
        .bind(serde_json::to_string(value)?)
        .execute(&mut *tx)
        .await?;
        Ok(())
    }

    /// Stores a meta value.
    pub async fn set_meta(&self, key: &str, value: &Value) -> Result<()> {
        let mut conn = self.pool.acquire().await?;
        Self::set_meta_in(&mut conn, key, value).await
    }

    /// Forgets synced mail and the state, but keeps drafts and queued ops (after `resync_required`).
    pub async fn reset_synced(&self) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "DELETE FROM row WHERE kind IN ('accounts','identities','mailboxes','threads','messages')",
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM body").execute(&mut *tx).await?;
        sqlx::query("DELETE FROM meta WHERE key = 'state'")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Forgets everything (sign-out).
    pub async fn clear(&self) -> Result<()> {
        let mut tx = self.pool.begin().await?;
        for sql in ["DELETE FROM row", "DELETE FROM body", "DELETE FROM meta"] {
            sqlx::query(sql).execute(&mut *tx).await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// A cached message body (and marks it as just used), as JSON text.
    pub async fn get_body(&self, message_id: &str) -> Result<Option<String>> {
        let tick = self.next_tick();
        let json: Option<String> =
            sqlx::query_scalar("SELECT json FROM body WHERE message_id = ?1")
                .bind(message_id)
                .fetch_optional(&self.pool)
                .await?;
        if json.is_some() {
            sqlx::query("UPDATE body SET accessed = ?2 WHERE message_id = ?1")
                .bind(message_id)
                .bind(tick)
                .execute(&self.pool)
                .await?;
        }
        Ok(json)
    }

    /// Caches a body, then evicts the least recently used ones until the total fits in `cap` bytes.
    /// The body just written is never the one evicted. Returns how many bodies were dropped.
    pub async fn put_body(&self, message_id: &str, body: &Value, cap: i64) -> Result<u64> {
        let text = serde_json::to_string(body)?;
        let bytes = text.len() as i64;
        let mut tx = self.pool.begin().await?;
        sqlx::query(
            "INSERT INTO body (message_id, json, bytes, accessed) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT (message_id) DO UPDATE SET
               json = excluded.json, bytes = excluded.bytes, accessed = excluded.accessed",
        )
        .bind(message_id)
        .bind(text)
        .bind(bytes)
        .bind(self.next_tick())
        .execute(&mut *tx)
        .await?;
        let dropped = Self::evict_in(&mut tx, cap).await?;
        tx.commit().await?;
        Ok(dropped)
    }

    async fn evict_in(tx: &mut sqlx::SqliteConnection, cap: i64) -> Result<u64> {
        let mut total: i64 = sqlx::query_scalar("SELECT COALESCE(SUM(bytes), 0) FROM body")
            .fetch_one(&mut *tx)
            .await?;
        let mut dropped = 0;
        while total > cap {
            // Keep the newest row even when it alone is over budget.
            let victim = sqlx::query(
                "SELECT message_id, bytes FROM body ORDER BY accessed ASC LIMIT 1 OFFSET 0",
            )
            .fetch_optional(&mut *tx)
            .await?;
            let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM body")
                .fetch_one(&mut *tx)
                .await?;
            let Some(v) = victim else { break };
            if count <= 1 {
                break;
            }
            sqlx::query("DELETE FROM body WHERE message_id = ?1")
                .bind(v.get::<&str, _>(0))
                .execute(&mut *tx)
                .await?;
            total -= v.get::<i64, _>(1);
            dropped += 1;
        }
        Ok(dropped)
    }

    /// Applies a new budget at once (the setting was lowered). Returns how many bodies were dropped.
    pub async fn set_cap(&self, cap: i64) -> Result<u64> {
        let mut tx = self.pool.begin().await?;
        let n = Self::evict_in(&mut tx, cap).await?;
        tx.commit().await?;
        Ok(n)
    }

    /// Total bytes of cached bodies.
    pub async fn body_bytes(&self) -> Result<i64> {
        Ok(
            sqlx::query_scalar("SELECT COALESCE(SUM(bytes), 0) FROM body")
                .fetch_one(&self.pool)
                .await?,
        )
    }
}
