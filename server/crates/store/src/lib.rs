//! SQLite storage for the Mael server.
//!
//! * [`Store`] owns the connection pool (WAL mode) and applies the embedded migrations.
//! * Every synced row has a `modseq` taken from one global counter; an upsert that changes
//!   nothing never bumps it. Each bump also records the entity in `change_log`, which
//!   [`changes::changes_since`] pages through.
//! * Repository functions take a [`sqlx::SqliteConnection`], so callers can run several in one
//!   transaction obtained from [`Store::begin`].

pub mod accounts;
pub mod attachments;
pub mod avatars;
pub mod blobs;
pub mod calendar;
pub mod changes;
mod codec;
pub mod compose_check;
pub mod contacts;
pub mod drafts;
pub mod health;
pub mod images;
pub mod jobs;
pub mod library;
pub mod mailboxes;
pub mod messages;
mod migrate;
pub mod notes;
pub mod oauth_state;
pub mod oplog;
pub mod outbox;
pub mod provider_scheduled;
pub mod push;
pub mod rules;
pub mod senders;
pub mod settings;
pub mod shares;
pub mod threads;
pub mod uploads;

use std::path::Path;
use std::str::FromStr;
use std::time::Duration;

use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::{Sqlite, SqliteConnection, SqlitePool, Transaction};

pub use sqlx;

/// Errors from the storage layer.
#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    /// A database error.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
    /// A stored JSON column could not be encoded or decoded.
    #[error("stored value is malformed: {0}")]
    Codec(String),
    /// A migration failed.
    #[error("migration {name} failed: {source}")]
    Migration {
        /// Migration file name.
        name: &'static str,
        /// Underlying error.
        source: sqlx::Error,
    },
    /// The requested row does not exist.
    #[error("not found")]
    NotFound,
}

/// Result alias for this crate.
pub type Result<T> = std::result::Result<T, StoreError>;

/// A write transaction. Dereferences to the connection repository functions need.
pub type Tx = Transaction<'static, Sqlite>;

/// Handle to the database. Cheap to clone.
#[derive(Clone, Debug)]
pub struct Store {
    pool: SqlitePool,
    notify: std::sync::Arc<tokio::sync::watch::Sender<u64>>,
}

impl Store {
    /// Opens (creating if needed) the database at `path` and brings the schema up to date.
    pub async fn open(path: &Path) -> Result<Self> {
        let options = SqliteConnectOptions::from_str("sqlite://")?
            .filename(path)
            .create_if_missing(true)
            .journal_mode(SqliteJournalMode::Wal)
            .synchronous(SqliteSynchronous::Normal)
            .foreign_keys(false)
            // Writers queue behind each other; a big initial sync of several accounts holds the lock for long
            // stretches, and a short timeout turned that into "database is locked" errors.
            .busy_timeout(Duration::from_secs(30));
        let pool = SqlitePoolOptions::new()
            // Writers waiting for the lock each hold a connection; readers (the API) need free ones.
            .max_connections(16)
            .connect_with(options)
            .await?;
        let (tx, _) = tokio::sync::watch::channel(0);
        let store = Self {
            pool,
            notify: std::sync::Arc::new(tx),
        };
        migrate::run(&store.pool).await?;
        let current = store.current_modseq().await?;
        store.notify.send_replace(current);
        Ok(store)
    }

    /// The underlying pool (for read queries that do not need a transaction).
    pub fn pool(&self) -> &SqlitePool {
        &self.pool
    }

    /// Starts a write transaction. It takes the write lock at once (`BEGIN IMMEDIATE`), so a
    /// read followed by a write can never fail with `SQLITE_BUSY_SNAPSHOT` because another
    /// writer committed in between; contention waits for the busy timeout instead.
    pub async fn begin(&self) -> Result<Tx> {
        Ok(self.pool.begin_with("BEGIN IMMEDIATE").await?)
    }

    /// Publishes the current modseq to subscribers. Call after committing changes.
    pub async fn announce(&self) {
        if let Ok(m) = self.current_modseq().await {
            self.notify.send_if_modified(|v| {
                if *v == m {
                    false
                } else {
                    *v = m;
                    true
                }
            });
        }
    }

    /// Subscribes to "state changed" announcements; the value is the latest announced modseq.
    pub fn subscribe(&self) -> tokio::sync::watch::Receiver<u64> {
        self.notify.subscribe()
    }

    /// Current value of the global modseq counter.
    pub async fn current_modseq(&self) -> Result<u64> {
        let mut conn = self.pool.acquire().await?;
        current_modseq(&mut conn).await
    }

    /// Writes a consistent copy of the database to `dest` (SQLite online backup via `VACUUM INTO`).
    pub async fn backup_to(&self, dest: &Path) -> Result<()> {
        let dest = dest.to_string_lossy().into_owned();
        sqlx::query("VACUUM INTO ?1")
            .bind(dest)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Closes the pool, checkpointing the WAL.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

/// Reads the global modseq counter.
pub async fn current_modseq(conn: &mut SqliteConnection) -> Result<u64> {
    let v: i64 = sqlx::query_scalar("SELECT value FROM counter WHERE name = 'modseq'")
        .fetch_one(conn)
        .await?;
    Ok(v as u64)
}

/// Allocates the next modseq. Must run inside a transaction that also writes the change.
pub(crate) async fn next_modseq(conn: &mut SqliteConnection) -> Result<i64> {
    let v: i64 = sqlx::query_scalar(
        "UPDATE counter SET value = value + 1 WHERE name = 'modseq' RETURNING value",
    )
    .fetch_one(conn)
    .await?;
    Ok(v)
}

/// Records that `entity`/`id` changed at `modseq` (or was deleted).
pub(crate) async fn log_change(
    conn: &mut SqliteConnection,
    user_id: &str,
    entity: &str,
    id: &str,
    modseq: i64,
    deleted: bool,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO change_log (entity, id, user_id, modseq, deleted) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(entity, id) DO UPDATE SET modseq = excluded.modseq, deleted = excluded.deleted",
    )
    .bind(entity)
    .bind(id)
    .bind(user_id)
    .bind(modseq)
    .bind(deleted)
    .execute(conn)
    .await?;
    Ok(())
}

/// Result of an upsert.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Upsert {
    /// The row did not exist (or was a tombstone) and now does.
    Inserted,
    /// The row existed and at least one stored value changed.
    Updated,
    /// Nothing changed; modseq was not touched.
    Unchanged,
}

impl Upsert {
    /// Whether the call changed anything.
    pub fn changed(self) -> bool {
        self != Upsert::Unchanged
    }
}

/// Creates a fresh random identifier.
pub fn new_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

/// Bumps a row's modseq and logs it. Shared tail of every upsert/delete.
pub(crate) async fn touch(
    conn: &mut SqliteConnection,
    table: &'static str,
    entity: &str,
    user_id: &str,
    id: &str,
    deleted: bool,
) -> Result<i64> {
    let modseq = next_modseq(conn).await?;
    // `table` is always a compile-time constant from this crate.
    let sql = format!("UPDATE {table} SET modseq = ?1, deleted = ?2 WHERE id = ?3");
    sqlx::query(sqlx::AssertSqlSafe(sql))
        .bind(modseq)
        .bind(deleted)
        .bind(id)
        .execute(&mut *conn)
        .await?;
    log_change(conn, user_id, entity, id, modseq, deleted).await?;
    Ok(modseq)
}

impl Store {
    /// Every blob hash still referenced by a row (message bodies, attachments, queued mail).
    /// Feed this to [`blobs::BlobStore::gc`].
    pub async fn referenced_blobs(&self) -> Result<std::collections::HashSet<String>> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT raw_blob FROM message WHERE raw_blob IS NOT NULL AND deleted = 0
             UNION SELECT html_blob FROM message WHERE html_blob IS NOT NULL AND deleted = 0
             UNION SELECT text_blob FROM message WHERE text_blob IS NOT NULL AND deleted = 0
             UNION SELECT blob_hash FROM attachment WHERE blob_hash IS NOT NULL
             UNION SELECT mime_blob FROM outbox WHERE mime_blob IS NOT NULL AND deleted = 0
             UNION SELECT blob_hash FROM img_cache
             UNION SELECT blob_hash FROM upload
             UNION SELECT blob_hash FROM shared_file",
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows.into_iter().collect())
    }

    /// Whether any row still refers to this blob. The one check before a blob is deleted by hand.
    pub async fn blob_in_use(&self, hash: &str) -> Result<bool> {
        let n: i64 = sqlx::query_scalar(
            "SELECT
               (SELECT COUNT(*) FROM message WHERE deleted = 0 AND (raw_blob = ?1 OR html_blob = ?1 OR text_blob = ?1))
             + (SELECT COUNT(*) FROM attachment WHERE blob_hash = ?1)
             + (SELECT COUNT(*) FROM outbox WHERE deleted = 0 AND mime_blob = ?1)
             + (SELECT COUNT(*) FROM img_cache WHERE blob_hash = ?1)
             + (SELECT COUNT(*) FROM upload WHERE blob_hash = ?1)
             + (SELECT COUNT(*) FROM shared_file WHERE blob_hash = ?1)",
        )
        .bind(hash)
        .fetch_one(&self.pool)
        .await?;
        Ok(n > 0)
    }
}
