//! Keeps the index in step with the database.
//!
//! The database's change log says which messages and threads changed since the last indexed
//! state; the indexer rebuilds exactly those documents. The last indexed state lives in a file
//! next to the index, so wiping the index directory (or changing the schema) simply starts a
//! full rebuild.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use mael_store::blobs::BlobStore;
use mael_store::sqlx::{self, Row, SqliteConnection};
use mael_store::Store;
use serde::{Deserialize, Serialize};

use crate::index::{DocInput, SearchError, SearchIndex, SCHEMA_VERSION};
use crate::query::Flag;

/// Longest body text indexed per message.
const MAX_BODY: usize = 64 * 1024;
/// Documents per commit while catching up.
const BATCH: usize = 500;

#[derive(Serialize, Deserialize, Default)]
struct State {
    schema: u32,
    modseq: i64,
}

fn store_err(e: impl std::fmt::Display) -> SearchError {
    SearchError::Store(e.to_string())
}

/// Feeds a [`SearchIndex`] from the database.
#[derive(Clone)]
pub struct Indexer {
    store: Store,
    blobs: BlobStore,
    index: Arc<SearchIndex>,
    state_file: PathBuf,
}

impl Indexer {
    /// `dir` is the index directory (its state file lives inside).
    pub fn new(store: Store, blobs: BlobStore, index: Arc<SearchIndex>, dir: &Path) -> Self {
        let _ = std::fs::create_dir_all(dir);
        Self {
            store,
            blobs,
            index,
            state_file: dir.join("mael-state.json"),
        }
    }

    fn read_state(&self) -> State {
        std::fs::read(&self.state_file)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .filter(|s: &State| s.schema == SCHEMA_VERSION)
            .unwrap_or_default()
    }

    fn write_state(&self, modseq: i64) {
        let s = State {
            schema: SCHEMA_VERSION,
            modseq,
        };
        if let Ok(b) = serde_json::to_vec(&s) {
            if let Err(e) = std::fs::write(&self.state_file, b) {
                tracing::warn!(error = %e, "could not record the search index state");
            }
        }
    }

    async fn head(&self) -> Result<i64, SearchError> {
        sqlx::query_scalar("SELECT value FROM counter WHERE name = 'modseq'")
            .fetch_optional(self.store.pool())
            .await
            .map_err(store_err)
            .map(|v: Option<i64>| v.unwrap_or(0))
    }

    /// Applies what changed since the last run. Returns how many documents were touched.
    /// Rebuilds from scratch when the index is new, was made by another schema, or has fallen
    /// behind the pruned change log.
    pub async fn catch_up(&self) -> Result<usize, SearchError> {
        let st = self.read_state();
        let floor: i64 =
            sqlx::query_scalar("SELECT value FROM counter WHERE name = 'pruned_floor'")
                .fetch_optional(self.store.pool())
                .await
                .map_err(store_err)?
                .unwrap_or(0);
        if st.schema != SCHEMA_VERSION
            || (st.modseq == 0 && self.index.is_empty())
            || st.modseq < floor
        {
            return self.rebuild().await;
        }
        let mut touched = 0;
        let mut since = st.modseq;
        loop {
            let rows = sqlx::query(
                "SELECT entity, id, modseq, deleted FROM change_log
                 WHERE modseq > ?1 AND entity IN ('message', 'thread') ORDER BY modseq LIMIT ?2",
            )
            .bind(since)
            .bind(BATCH as i64)
            .fetch_all(self.store.pool())
            .await
            .map_err(store_err)?;
            if rows.is_empty() {
                break;
            }
            let mut reindex: Vec<String> = Vec::new();
            let mut remove: Vec<String> = Vec::new();
            let mut conn = self.store.pool().acquire().await.map_err(store_err)?;
            for r in &rows {
                since = since.max(r.get::<i64, _>("modseq"));
                let id: String = r.get("id");
                let deleted: i64 = r.get("deleted");
                match (r.get::<&str, _>("entity"), deleted != 0) {
                    ("message", false) => reindex.push(id),
                    ("message", true) => remove.push(id),
                    // Pins, categories and read state live on the thread: refresh its messages.
                    ("thread", false) => {
                        let ids: Vec<String> = sqlx::query_scalar(
                            "SELECT id FROM message WHERE thread_id = ?1 AND deleted = 0",
                        )
                        .bind(&id)
                        .fetch_all(&mut *conn)
                        .await
                        .map_err(store_err)?;
                        reindex.extend(ids);
                    }
                    _ => {}
                }
            }
            reindex.sort();
            reindex.dedup();
            touched += self.apply(&mut conn, &reindex, &remove).await?;
            drop(conn);
            self.index.commit()?;
            self.write_state(since);
            if rows.len() < BATCH {
                break;
            }
        }
        // Even with nothing to index, remember how far we looked.
        let head = self.head().await?;
        if head > since {
            self.write_state(head);
        }
        Ok(touched)
    }

    async fn apply(
        &self,
        conn: &mut SqliteConnection,
        reindex: &[String],
        remove: &[String],
    ) -> Result<usize, SearchError> {
        self.index.delete(remove)?;
        let mut docs = Vec::with_capacity(reindex.len());
        let mut gone = Vec::new();
        for id in reindex {
            match self.load(conn, id).await? {
                Some(d) => docs.push(d),
                None => gone.push(id.clone()),
            }
        }
        self.index.delete(&gone)?;
        self.index.upsert(&docs)?;
        Ok(docs.len() + remove.len() + gone.len())
    }

    /// Throws the index away and indexes every message again.
    pub async fn rebuild(&self) -> Result<usize, SearchError> {
        // Taken first: changes made while rebuilding are picked up by the next catch-up.
        let head = self.head().await?;
        self.index.clear()?;
        let ids: Vec<String> =
            sqlx::query_scalar("SELECT id FROM message WHERE deleted = 0 ORDER BY id")
                .fetch_all(self.store.pool())
                .await
                .map_err(store_err)?;
        let mut conn = self.store.pool().acquire().await.map_err(store_err)?;
        let mut n = 0;
        for chunk in ids.chunks(BATCH) {
            n += self.apply(&mut conn, chunk, &[]).await?;
            self.index.commit()?;
        }
        self.index.commit()?;
        // A bulk load leaves many small segments; one merge makes the index smaller and faster.
        let index = self.index.clone();
        let _ = tokio::task::spawn_blocking(move || index.optimize()).await;
        self.write_state(head);
        tracing::info!(messages = n, "search index rebuilt");
        Ok(n)
    }

    /// Reads one message with everything the index wants. `None` if it is gone.
    async fn load(
        &self,
        conn: &mut SqliteConnection,
        id: &str,
    ) -> Result<Option<DocInput>, SearchError> {
        let Some(m) = sqlx::query(
            "SELECT m.*, a.email AS account_email, t.pinned AS t_pinned, t.category AS t_category, t.note AS t_note
             FROM message m
             JOIN account a ON a.id = m.account_id
             LEFT JOIN thread t ON t.id = m.thread_id
             WHERE m.id = ?1 AND m.deleted = 0",
        )
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(store_err)?
        else {
            return Ok(None);
        };
        let boxes_rows = sqlx::query(
            "SELECT mb.role, mb.name FROM message_mailbox mm
             JOIN mailbox mb ON mb.id = mm.mailbox_id
             WHERE mm.message_id = ?1 AND mb.deleted = 0",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(store_err)?;
        let mut boxes: Vec<String> = Vec::new();
        for r in &boxes_rows {
            boxes.push(r.get::<String, _>("role").to_lowercase());
            boxes.push(r.get::<String, _>("name").to_lowercase());
        }
        boxes.sort();
        boxes.dedup();
        let att_names: Vec<Option<String>> = sqlx::query_scalar(
            "SELECT filename FROM attachment WHERE message_id = ?1 AND inline = 0",
        )
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(store_err)?;
        let attachments = att_names
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" ");

        let people = |col: &str| -> String {
            let raw: String = m.get(col);
            let list: Vec<serde_json::Value> = serde_json::from_str(&raw).unwrap_or_default();
            list.iter()
                .map(|a| {
                    format!(
                        "{} {}",
                        a["name"].as_str().unwrap_or(""),
                        a["email"].as_str().unwrap_or("")
                    )
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        let from = people("from_addrs");
        let to = format!("{} {}", people("to_addrs"), people("cc_addrs"));

        let mut body = String::new();
        if let Some(h) = m.get::<Option<String>, _>("text_blob") {
            if let Ok(bytes) = self.blobs.get_bytes(&h).await {
                body = crate::indexable_body(&String::from_utf8_lossy(
                    &bytes[..bytes.len().min(MAX_BODY)],
                ));
            }
        }
        if body.is_empty() {
            body = m.get::<String, _>("snippet");
        }

        let mut flags: Vec<String> = Vec::new();
        let seen: bool = m.get("seen");
        flags.push(
            if seen { Flag::Read } else { Flag::Unread }
                .token()
                .to_owned(),
        );
        if m.get::<bool, _>("flagged") {
            flags.push(Flag::Starred.token().to_owned());
        }
        if m.get::<bool, _>("draft") {
            flags.push(Flag::Draft.token().to_owned());
        }
        if m.get::<bool, _>("has_attachments") {
            flags.push(Flag::Attachment.token().to_owned());
        }
        if m.get::<Option<bool>, _>("t_pinned").unwrap_or(false) {
            flags.push(Flag::Pinned.token().to_owned());
        }
        Ok(Some(DocInput {
            user_id: m.get("user_id"),
            id: id.to_owned(),
            thread_id: m.get("thread_id"),
            account_keys: vec![
                m.get::<String, _>("account_id").to_lowercase(),
                m.get::<String, _>("account_email").to_lowercase(),
            ],
            boxes,
            category: m
                .get::<Option<String>, _>("t_category")
                .unwrap_or_default()
                .to_lowercase(),
            flags,
            from,
            to,
            subject: m.get("subject"),
            body,
            attachments,
            note: m.get::<Option<String>, _>("t_note").unwrap_or_default(),
            date: m.get("date"),
        }))
    }

    /// Catches up now, then again whenever the database announces a change. Runs until the
    /// task is dropped.
    pub fn spawn(self) -> tokio::task::JoinHandle<()> {
        tokio::spawn(async move {
            let mut rx = self.store.subscribe();
            loop {
                if let Err(e) = self.catch_up().await {
                    tracing::warn!(error = %e, "indexing failed; will retry");
                    tokio::time::sleep(Duration::from_secs(10)).await;
                    continue;
                }
                if rx.changed().await.is_err() {
                    return;
                }
                // Let a burst of changes (a sync batch) settle into one pass.
                tokio::time::sleep(Duration::from_millis(400)).await;
            }
        })
    }
}
