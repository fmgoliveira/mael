//! One full sync pass of an account: mailboxes, messages, then background bodies.

use std::collections::HashMap;

use mael_store::accounts::AccountRecord;
use mael_store::blobs::BlobStore;
use mael_store::mailboxes::{
    delete_mailbox, list_mailboxes, set_mailbox_cursor, upsert_mailbox, MailboxRecord,
};
use mael_store::messages::{
    count_missing_bodies, list_headerless, list_known_flags, list_missing_bodies,
};
use mael_store::settings::get_value;
use mael_store::{new_id, Store, StoreError};

use async_trait::async_trait;
use mael_proto::MessageFlags;

use crate::adapter::{
    KnownState, ProviderAdapter, ProviderError, ProviderResult, RemoteMailbox, SyncPolicy,
};
use crate::ingest::{
    clear_mailbox, refresh_mailbox_counts, store_body, Arrival, IngestCtx, IngestSink,
};
use crate::roles::infer_role;

/// A sync pass failed.
#[derive(Debug, thiserror::Error)]
pub enum SyncError {
    /// The provider failed.
    #[error(transparent)]
    Provider(#[from] ProviderError),
    /// The local database failed.
    #[error(transparent)]
    Store(#[from] StoreError),
}

impl From<mael_store::sqlx::Error> for SyncError {
    fn from(e: mael_store::sqlx::Error) -> Self {
        SyncError::Store(e.into())
    }
}

/// What one pass did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SyncReport {
    /// Messages that arrived in this pass (mailboxes that were synced before).
    pub arrivals: Vec<Arrival>,
    /// Messages inserted or changed.
    pub changed: usize,
    /// Messages removed.
    pub removed: usize,
    /// Bodies downloaded in this pass.
    pub bodies_fetched: usize,
    /// Bodies still to download (the caller should run another pass).
    pub bodies_remaining: u64,
}

/// Limits of the background body download.
#[derive(Debug, Clone, Copy)]
pub struct BodyPolicy {
    /// Only messages dated at or after this (unix ms) get bodies in the background (PLAN D3: last 12 months).
    pub since: i64,
    /// Bodies per pass, so the supervisor stays responsive.
    pub batch: u32,
}

/// [`KnownState`] backed by the database.
struct StoreKnown {
    store: Store,
    mailbox_id: String,
}

#[async_trait]
impl KnownState for StoreKnown {
    async fn messages(&self) -> ProviderResult<Vec<(String, MessageFlags)>> {
        let mut conn = self
            .store
            .pool()
            .acquire()
            .await
            .map_err(|e| ProviderError::Protocol(e.to_string()))?;
        let mut known = list_known_flags(&mut conn, &self.mailbox_id)
            .await
            .map_err(|e| ProviderError::Protocol(e.to_string()))?;
        // Copies of Mael drafts are not messages here, but a provider that compares what it
        // has with what the caller holds must still notice when one is deleted.
        let copies = mael_store::drafts::mirror_remote_ids(&mut conn, &self.mailbox_id)
            .await
            .map_err(|e| ProviderError::Protocol(e.to_string()))?;
        known.extend(copies.into_iter().map(|id| {
            (
                id,
                MessageFlags {
                    seen: true,
                    draft: true,
                    ..Default::default()
                },
            )
        }));
        Ok(known)
    }
}

/// Syncs one mailbox (initial or incremental, resyncing from scratch when the provider
/// invalidates the cursor). Returns the number of messages changed and removed.
pub async fn sync_mailbox(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    blobs: &BlobStore,
    account: &AccountRecord,
    policy: &SyncPolicy,
    rm: &RemoteMailbox,
    lm: &MailboxRecord,
) -> Result<(usize, usize), SyncError> {
    let (changed, removed, _) =
        sync_mailbox_inner(adapter, store, blobs, account, policy, rm, lm, false).await?;
    Ok((changed, removed))
}

/// Like [`sync_mailbox`] for the periodic pass: mail that is new since the last pass is
/// reported as arrivals, for the rules, the Gatekeeper and the reminders.
#[allow(clippy::too_many_arguments)]
pub async fn sync_mailbox_live(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    blobs: &BlobStore,
    account: &AccountRecord,
    policy: &SyncPolicy,
    rm: &RemoteMailbox,
    lm: &MailboxRecord,
) -> Result<(usize, usize, Vec<Arrival>), SyncError> {
    sync_mailbox_inner(adapter, store, blobs, account, policy, rm, lm, true).await
}

#[allow(clippy::too_many_arguments)]
async fn sync_mailbox_inner(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    blobs: &BlobStore,
    account: &AccountRecord,
    policy: &SyncPolicy,
    rm: &RemoteMailbox,
    lm: &MailboxRecord,
    live: bool,
) -> Result<(usize, usize, Vec<Arrival>), SyncError> {
    let gatekeeper = {
        let mut conn = store.pool().acquire().await?;
        get_value(
            &mut conn,
            &account.user_id,
            &format!("gatekeeper.{}", account.id),
        )
        .await?
        .and_then(|v| v.as_bool())
        .unwrap_or(false)
    };
    let ctx = IngestCtx {
        store: store.clone(),
        blobs: blobs.clone(),
        user_id: account.user_id.clone(),
        account_id: account.id.clone(),
        mailbox_id: lm.id.clone(),
        // Only a mailbox that was synced before has "new" mail; the first pass is history.
        live: live && lm.cursor.is_some(),
        gatekeeper,
    };
    let known = StoreKnown {
        store: store.clone(),
        mailbox_id: lm.id.clone(),
    };
    let mut sink = IngestSink::new(ctx);
    let mut cursor = lm.cursor.clone();
    let new_cursor = loop {
        let attempt = match &cursor {
            Some(c) => adapter.incremental_sync(rm, c, &known, &mut sink).await,
            None => adapter.initial_sync(rm, policy, &mut sink).await,
        };
        match attempt {
            Err(ProviderError::CursorInvalid) if cursor.is_some() => {
                tracing::info!(mailbox = %rm.name, "cursor invalid, resyncing mailbox from scratch");
                clear_mailbox(store, &account.user_id, &lm.id).await?;
                set_mailbox_cursor(&mut *store.pool().acquire().await?, &lm.id, None).await?;
                cursor = None;
            }
            other => break other?,
        }
    };
    // Persist the cursor only after every batch was applied, so a failed pass is retried in full.
    set_mailbox_cursor(
        &mut *store.pool().acquire().await?,
        &lm.id,
        Some(&new_cursor),
    )
    .await?;
    mael_store::health::touch_mailbox_synced(
        &mut *store.pool().acquire().await?,
        &lm.id,
        &account.id,
        now_ms_local(),
    )
    .await?;
    refresh_mailbox_counts(store, &lm.id).await?;
    Ok((sink.changed, sink.removed, sink.arrivals))
}

/// Syncs mailbox list, every mailbox, and a batch of bodies.
pub async fn sync_account(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    blobs: &BlobStore,
    account: &AccountRecord,
    policy: &SyncPolicy,
    bodies: BodyPolicy,
) -> Result<SyncReport, SyncError> {
    let mut report = SyncReport::default();
    crate::profile::refresh_profile(adapter, store, &account.user_id, &account.id).await;
    crate::calendar::refresh_calendar(adapter, store, &account.user_id, &account.id).await;
    let remote = adapter.list_mailboxes().await?;
    let local = reconcile_mailboxes(store, account, &remote).await?;

    for rm in remote.iter().filter(|m| m.selectable) {
        let Some(lm) = local.get(&rm.remote_id) else {
            continue;
        };
        let (changed, removed, arrivals) =
            sync_mailbox_live(adapter, store, blobs, account, policy, rm, lm).await?;
        report.changed += changed;
        report.removed += removed;
        report.arrivals.extend(arrivals);
    }

    // Background bodies, newest first.
    let by_local_id: HashMap<&str, &RemoteMailbox> = local
        .iter()
        .filter_map(|(remote_id, lm)| {
            remote
                .iter()
                .find(|r| &r.remote_id == remote_id)
                .map(|r| (lm.id.as_str(), r))
        })
        .collect();
    // Messages stored without headers come first, whatever their age: their body brings the
    // headers back (`store_body`).
    let mut pending = list_headerless(
        &mut *store.pool().acquire().await?,
        &account.id,
        bodies.batch,
    )
    .await?;
    let headerless: std::collections::HashSet<String> =
        pending.iter().map(|p| p.message_id.clone()).collect();
    pending.extend(
        list_missing_bodies(
            &mut *store.pool().acquire().await?,
            &account.id,
            bodies.since,
            bodies.batch,
        )
        .await?
        .into_iter()
        .filter(|p| !headerless.contains(&p.message_id)),
    );
    for p in pending {
        let Some(rm) = by_local_id.get(p.mailbox_id.as_str()) else {
            continue;
        };
        match adapter.fetch_body_background(rm, &p.remote_id).await {
            Ok(raw) => {
                store_body(store, blobs, &account.user_id, &p.message_id, &raw).await?;
                report.bodies_fetched += 1;
            }
            // Deleted since the listing; the next incremental sync removes it.
            Err(ProviderError::NotFound(_)) => {}
            // Throttled or offline: the mail itself is synced; the rest of the bodies wait for a
            // later pass instead of failing this one (and retrying the whole batch in a loop).
            Err(e) if e.is_transient() => {
                tracing::info!(account = %account.id, error = %e, "background bodies paused until the next pass");
                record_if_rate_limited(store, &account.id, &e).await;
                break;
            }
            Err(e) => return Err(e.into()),
        }
    }
    report.bodies_remaining = count_missing_bodies(
        &mut *store.pool().acquire().await?,
        &account.id,
        bodies.since,
    )
    .await?;
    if report.changed > 0 || report.removed > 0 {
        crate::profile::refresh_contacts(store, &account.user_id, false).await;
    }
    Ok(report)
}

/// Brings the stored mailbox list in line with the provider's. Returns local records by remote id.
async fn reconcile_mailboxes(
    store: &Store,
    account: &AccountRecord,
    remote: &[RemoteMailbox],
) -> Result<HashMap<String, MailboxRecord>, SyncError> {
    let existing = list_mailboxes(&mut *store.pool().acquire().await?, &account.id).await?;
    let mut by_remote: HashMap<String, MailboxRecord> = existing
        .into_iter()
        .map(|m| (m.remote_id.clone(), m))
        .collect();

    // First assign ids so parents can be resolved in any order.
    let ids: HashMap<&str, String> = remote
        .iter()
        .map(|r| {
            (
                r.remote_id.as_str(),
                by_remote
                    .get(&r.remote_id)
                    .map_or_else(new_id, |m| m.id.clone()),
            )
        })
        .collect();
    let overrides = role_overrides(&account.config);
    let mut tx = store.begin().await?;
    for r in remote {
        let id = ids[r.remote_id.as_str()].clone();
        let prev = by_remote.get(&r.remote_id);
        let rec = MailboxRecord {
            id,
            user_id: account.user_id.clone(),
            account_id: account.id.clone(),
            name: r.name.clone(),
            role: overrides
                .get(&r.remote_id)
                .copied()
                .unwrap_or_else(|| infer_role(r.role_hint, &r.remote_id, &r.name)),
            parent_id: r.parent.as_deref().and_then(|p| ids.get(p).cloned()),
            remote_id: r.remote_id.clone(),
            cursor: prev.and_then(|p| p.cursor.clone()),
            unread_count: prev.map_or(0, |p| p.unread_count),
            total_count: prev.map_or(0, |p| p.total_count),
        };
        upsert_mailbox(&mut tx, &rec).await?;
        by_remote.insert(r.remote_id.clone(), rec);
    }
    tx.commit().await?;

    // Mailboxes that vanished at the provider.
    let gone: Vec<String> = by_remote
        .keys()
        .filter(|k| !ids.contains_key(k.as_str()))
        .cloned()
        .collect();
    for remote_id in gone {
        if let Some(m) = by_remote.remove(&remote_id) {
            clear_mailbox(store, &account.user_id, &m.id).await?;
            let mut conn = store.pool().acquire().await?;
            delete_mailbox(&mut conn, &account.user_id, &m.id).await?;
        }
    }
    store.announce().await;
    Ok(by_remote)
}

/// Roles the user set by hand: `config.role_overrides` maps provider mailbox ids to roles.
pub fn role_overrides(config: &serde_json::Value) -> HashMap<String, mael_proto::MailboxRole> {
    config
        .get("role_overrides")
        .and_then(|v| serde_json::from_value(v.clone()).ok())
        .unwrap_or_default()
}

/// Brings an account's stored conversations up to the current threading rules, once: records
/// the provider's conversation ids (Gmail, Graph) for messages stored before Mael kept them,
/// then re-threads the account, splitting conversations that older rules merged by mistake.
/// Cheap when already done. Returns how many messages moved.
pub async fn ensure_threading(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    account: &AccountRecord,
) -> Result<usize, SyncError> {
    use crate::threading::{rethread_account, THREADING_VERSION};
    use mael_store::accounts::{set_threading_version, threading_version};
    {
        let mut conn = store.pool().acquire().await?;
        if threading_version(&mut conn, &account.id).await? >= THREADING_VERSION {
            return Ok(0);
        }
    }
    // Listing happens before the write transaction: it can take a while on a big mailbox.
    let keys = adapter.thread_keys().await?;
    let mut tx = store.begin().await?;
    if let Some(keys) = &keys {
        mael_store::messages::set_thread_keys_by_remote(&mut tx, &account.id, keys).await?;
    }
    let report = rethread_account(&mut tx, &account.user_id, &account.id).await?;
    set_threading_version(&mut tx, &account.id, THREADING_VERSION).await?;
    tx.commit().await?;
    store.announce().await;
    tracing::info!(
        account = %account.id,
        moved = report.moved,
        created = report.created,
        "conversations re-threaded"
    );
    Ok(report.moved)
}

fn now_ms_local() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Remembers a throttling or quota error for the health page. Failures to record are ignored.
pub(crate) async fn record_if_rate_limited(store: &Store, account_id: &str, e: &ProviderError) {
    if !e.is_rate_limited() {
        return;
    }
    if let Ok(mut conn) = store.pool().acquire().await {
        let _ = mael_store::health::record_sync_event(
            &mut conn,
            account_id,
            "rate_limited",
            &e.to_string(),
            now_ms_local(),
        )
        .await;
    }
}
