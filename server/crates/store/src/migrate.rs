//! Embedded, ordered migrations. Applied versions are recorded in `schema_migration`.

use sqlx::SqlitePool;

use crate::{Result, StoreError};

/// `(name, sql)` in application order. Add new files at the end; never edit applied ones.
const MIGRATIONS: &[(&str, &str)] = &[
    ("0001_init", include_str!("../migrations/0001_init.sql")),
    ("0002_auth", include_str!("../migrations/0002_auth.sql")),
    (
        "0003_threading",
        include_str!("../migrations/0003_threading.sql"),
    ),
    ("0004_ops", include_str!("../migrations/0004_ops.sql")),
    (
        "0005_img_cache",
        include_str!("../migrations/0005_img_cache.sql"),
    ),
    (
        "0006_settings_uploads",
        include_str!("../migrations/0006_settings_uploads.sql"),
    ),
    (
        "0007_oauth_state",
        include_str!("../migrations/0007_oauth_state.sql"),
    ),
    (
        "0008_library",
        include_str!("../migrations/0008_library.sql"),
    ),
    (
        "0009_avatars",
        include_str!("../migrations/0009_avatars.sql"),
    ),
    (
        "0010_account_order",
        include_str!("../migrations/0010_account_order.sql"),
    ),
    (
        "0011_identity_hidden",
        include_str!("../migrations/0011_identity_hidden.sql"),
    ),
    (
        "0012_productivity",
        include_str!("../migrations/0012_productivity.sql"),
    ),
    ("0013_push", include_str!("../migrations/0013_push.sql")),
    (
        "0014_session_rotated_at",
        include_str!("../migrations/0014_session_rotated_at.sql"),
    ),
    (
        "0015_draft_mirror",
        include_str!("../migrations/0015_draft_mirror.sql"),
    ),
    (
        "0016_thread_keys",
        include_str!("../migrations/0016_thread_keys.sql"),
    ),
    (
        "0017_repair_task",
        include_str!("../migrations/0017_repair_task.sql"),
    ),
    (
        "0018_headerless_messages",
        include_str!("../migrations/0018_headerless_messages.sql"),
    ),
    (
        "0019_provider_scheduled",
        include_str!("../migrations/0019_provider_scheduled.sql"),
    ),
    ("0020_health", include_str!("../migrations/0020_health.sql")),
    (
        "0021_compose_check",
        include_str!("../migrations/0021_compose_check.sql"),
    ),
    (
        "0022_shared_file",
        include_str!("../migrations/0022_shared_file.sql"),
    ),
    (
        "0023_trackers",
        include_str!("../migrations/0023_trackers.sql"),
    ),
    (
        "0024_warnings",
        include_str!("../migrations/0024_warnings.sql"),
    ),
    ("0025_code", include_str!("../migrations/0025_code.sql")),
    ("0026_notes", include_str!("../migrations/0026_notes.sql")),
    (
        "0027_bundles",
        include_str!("../migrations/0027_bundles.sql"),
    ),
    (
        "0028_cleanup",
        include_str!("../migrations/0028_cleanup.sql"),
    ),
    (
        "0029_calendar",
        include_str!("../migrations/0029_calendar.sql"),
    ),
];

pub(crate) async fn run(pool: &SqlitePool) -> Result<()> {
    sqlx::query(
        "CREATE TABLE IF NOT EXISTS schema_migration (name TEXT PRIMARY KEY, applied_at INTEGER NOT NULL)",
    )
    .execute(pool)
    .await?;
    // All pending migrations in one transaction: a fresh database pays for one commit, not one per file.
    let mut tx = pool.begin().await?;
    let mut applied = Vec::new();
    for (name, sql) in MIGRATIONS {
        let done: Option<String> =
            sqlx::query_scalar("SELECT name FROM schema_migration WHERE name = ?1")
                .bind(*name)
                .fetch_optional(&mut *tx)
                .await?;
        if done.is_some() {
            continue;
        }
        // `raw_sql` runs a multi-statement script.
        sqlx::raw_sql(*sql)
            .execute(&mut *tx)
            .await
            .map_err(|source| StoreError::Migration { name, source })?;
        sqlx::query("INSERT INTO schema_migration (name, applied_at) VALUES (?1, unixepoch())")
            .bind(*name)
            .execute(&mut *tx)
            .await?;
        applied.push(*name);
    }
    tx.commit().await?;
    for name in applied {
        tracing::info!(migration = name, "applied migration");
    }
    Ok(())
}
