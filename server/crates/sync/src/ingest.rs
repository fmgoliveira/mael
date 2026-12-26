//! Writing provider data into the store: messages, threads, bodies.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use mael_core::crypto::sha256_hex;
use mael_mime::phishing;
use mael_mime::{parse, sanitize_html, trackers, ParsedMessage, SanitizeOptions};
use mael_proto::{MailboxRole, MessageHeaders, Timestamp, TrackerHit};
use mael_store::accounts::{get_account, list_identities};
use mael_store::attachments::{replace_attachments, AttachmentRecord};
use mael_store::blobs::BlobStore;
use mael_store::drafts::{claim_mirror, mirror_owner, mirror_removed};
use mael_store::mailboxes::get_mailbox;
use mael_store::messages::{
    find_by_header_id, find_by_remote_id, find_pending_placement, get_body_refs, get_message,
    is_own_message, list_headerless_with_body, list_unanalysed, list_unwarned, remove_placement,
    set_body_refs, set_thread_key, set_trackers, set_warnings, upsert_message, BodyRefs,
    MessageRecord, Placement,
};
use mael_store::provider_scheduled::{self, ProviderScheduled, ID_PREFIX};
use mael_store::senders::{
    category_override, has_written_to, is_known_sender, is_trusted_sender, known_domains,
    sender_policy, SenderPolicy,
};
use mael_store::sqlx::SqliteConnection;
use mael_store::threads::{get_thread, set_category, set_screened};
use mael_store::{new_id, Store, StoreError};

use crate::adapter::{
    DeltaSink, MailboxDelta, ProviderError, ProviderResult, RawContent, RemoteMessage,
};
use crate::categorize::{categorize, Context, Signals};
use crate::threading::{assign_thread, recompute_thread, ThreadMsg};

/// Deterministic internal id of the message at `(mailbox, remote_id)`, so re-syncs update rows
/// in place instead of duplicating them.
pub fn message_id_for(account_id: &str, mailbox_id: &str, remote_id: &str) -> String {
    sha256_hex(format!("{account_id}\0{mailbox_id}\0{remote_id}").as_bytes())[..32].to_owned()
}

/// Everything an ingest of one mailbox needs.
#[derive(Clone)]
pub struct IngestCtx {
    /// Database.
    pub store: Store,
    /// Blob store for bodies.
    pub blobs: BlobStore,
    /// Owner.
    pub user_id: String,
    /// Account being synced.
    pub account_id: String,
    /// Local id of the mailbox being synced.
    pub mailbox_id: String,
    /// A mailbox that has been synced before: messages that appear now are mail that just
    /// arrived, so rules, the Gatekeeper and reminders look at them. False during a first sync
    /// (a year of old mail must not be "screened").
    pub live: bool,
    /// The account holds first-time senders back (the Gatekeeper setting).
    pub gatekeeper: bool,
}

/// A message that appeared in a live sync. The hooks of [`crate::hooks`] work from these.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Arrival {
    /// The stored message.
    pub message_id: String,
    /// Its conversation.
    pub thread_id: String,
    /// The conversation did not exist before this message.
    pub new_thread: bool,
    /// Role of the mailbox it arrived in.
    pub role: MailboxRole,
    /// The sender's policy says block: the hook moves it out of the way.
    pub blocked: bool,
    /// A message already stored from another mailbox (a label, All Mail) that has just reached the
    /// inbox. It may notify, which it could not when first seen outside the inbox; the other hooks
    /// already ran for it then.
    pub late: bool,
}

fn store_err(e: impl std::fmt::Display) -> ProviderError {
    ProviderError::Protocol(format!("storage failure: {e}"))
}

/// Blob hashes produced for a fully fetched message.
struct StoredBody {
    refs: BodyRefs,
    trackers: Vec<TrackerHit>,
    attachments: Vec<AttachmentRecord>,
}

async fn put_body_blobs(
    blobs: &BlobStore,
    message_id: &str,
    raw: &[u8],
    parsed: &ParsedMessage,
) -> std::io::Result<StoredBody> {
    let raw_hash = blobs.put_bytes(raw).await?;
    let mut found = Vec::new();
    let html_hash = match &parsed.html {
        Some(h) => {
            let clean = sanitize_html(h, &SanitizeOptions { message_id });
            found = trackers::analyse(&clean);
            Some(blobs.put_bytes(clean.as_bytes()).await?)
        }
        None => None,
    };
    let text_hash = match &parsed.text {
        Some(t) => Some(blobs.put_bytes(t.as_bytes()).await?),
        None => None,
    };
    let mut attachments = Vec::new();
    for a in &parsed.attachments {
        attachments.push(AttachmentRecord {
            id: new_id(),
            message_id: message_id.to_owned(),
            part_id: a.part_id.clone(),
            filename: a.filename.clone(),
            mime: a.mime.clone(),
            size: a.size,
            content_id: a.content_id.clone(),
            inline: a.inline,
            blob_hash: Some(blobs.put_bytes(&a.data).await?),
        });
    }
    Ok(StoredBody {
        trackers: found,
        refs: BodyRefs {
            raw: Some(raw_hash),
            html: html_hash,
            text: text_hash,
        },
        attachments,
    })
}

fn guess_has_attachments(parsed: &ParsedMessage, full: bool) -> bool {
    if full {
        parsed.has_attachments()
    } else {
        parsed
            .content_type
            .as_deref()
            .is_some_and(|c| c.starts_with("multipart/mixed") || c.starts_with("application/"))
    }
}

fn to_record(
    ctx: &IngestCtx,
    id: &str,
    thread_id: &str,
    m: &RemoteMessage,
    parsed: &ParsedMessage,
    full: bool,
) -> MessageRecord {
    let mut headers = parsed.headers.clone();
    if headers.date.0 <= 0 {
        headers.date = Timestamp(m.internal_date);
    }
    let (subject_norm, reply_like) = crate::threading::normalize_subject(&headers.subject);
    MessageRecord {
        id: id.to_owned(),
        user_id: ctx.user_id.clone(),
        account_id: ctx.account_id.clone(),
        thread_id: thread_id.to_owned(),
        headers,
        flags: m.flags,
        snippet: parsed.snippet.clone(),
        has_attachments: guess_has_attachments(parsed, full),
        size: m.size,
        placements: vec![Placement {
            mailbox_id: ctx.mailbox_id.clone(),
            remote_id: Some(m.remote_id.clone()),
        }],
        subject_norm,
        reply_like,
        trackers: None,
        warnings: None,
        code: None,
    }
}

/// Applies one batch of provider changes to the store in a single transaction. Returns the
/// number of messages inserted or changed and removed.
pub async fn apply_delta(
    ctx: &IngestCtx,
    delta: MailboxDelta,
) -> Result<(usize, usize), StoreError> {
    let (changed, removed, _) = apply_delta_with_arrivals(ctx, delta).await?;
    Ok((changed, removed))
}

/// Like [`apply_delta`], and also reports the messages that are new (only when `ctx.live`).
pub async fn apply_delta_with_arrivals(
    ctx: &IngestCtx,
    delta: MailboxDelta,
) -> Result<(usize, usize, Vec<Arrival>), StoreError> {
    // Phase 1, no database lock held: parse and write blobs for fully fetched messages.
    struct Prepared {
        id: String,
        remote: RemoteMessage,
        parsed: ParsedMessage,
        body: Option<StoredBody>,
    }
    let mut prepared = Vec::with_capacity(delta.upserts.len());
    // Provider copies of Mael drafts that may have been stored as messages before they were
    // linked: dropped in phase 2.
    let mut copies: Vec<String> = Vec::new();
    // Mail the provider will send later: kept apart from messages (see `provider_scheduled`).
    let mut held: Vec<ProviderScheduled> = Vec::new();
    let mut delivered: Vec<String> = Vec::new();
    let in_sent = {
        let mut conn = ctx.store.pool().acquire().await?;
        get_mailbox(&mut conn, &ctx.mailbox_id)
            .await?
            .is_some_and(|m| m.role == MailboxRole::Sent)
    };
    for remote in delta.upserts {
        // A known copy of a Mael draft, by provider id (Gmail replaces the Message-ID).
        {
            let mut conn = ctx.store.pool().acquire().await?;
            if mirror_owner(&mut conn, &ctx.mailbox_id, &remote.remote_id)
                .await?
                .is_some()
            {
                copies.push(remote.remote_id);
                continue;
            }
        }
        let parsed = parse(remote.raw.bytes());
        // Mail Mael sent itself is never one the provider is holding.
        let own = match parsed.headers.message_id.as_deref() {
            Some(mid) if in_sent => {
                let mut conn = ctx.store.pool().acquire().await?;
                mael_store::outbox::is_own_message_id(&mut conn, mid).await?
            }
            _ => false,
        };
        if let Some(send_at) = scheduled_for(&remote, &parsed, in_sent).filter(|_| !own) {
            held.push(ProviderScheduled {
                id: format!(
                    "{ID_PREFIX}{}",
                    message_id_for(&ctx.account_id, &ctx.mailbox_id, &remote.remote_id)
                ),
                user_id: ctx.user_id.clone(),
                account_id: ctx.account_id.clone(),
                mailbox_id: ctx.mailbox_id.clone(),
                remote_id: remote.remote_id,
                send_at,
                headers: parsed.headers,
                snippet: parsed.snippet,
            });
            continue;
        }
        delivered.push(remote.remote_id.clone());
        // The provider-side copy of a Mael draft is the draft itself, not a message.
        if let Some(draft_id) = parsed
            .headers
            .message_id
            .as_deref()
            .and_then(crate::draft_mirror::mirror_draft_id)
        {
            let mut conn = ctx.store.pool().acquire().await?;
            if claim_mirror(
                &mut conn,
                &ctx.account_id,
                &ctx.mailbox_id,
                draft_id,
                &remote.remote_id,
            )
            .await?
            {
                continue;
            }
        }
        // A message the user just moved here is already stored (placed without a remote id):
        // adopt the provider's copy instead of creating a duplicate.
        let mut id = message_id_for(&ctx.account_id, &ctx.mailbox_id, &remote.remote_id);
        {
            let mut conn = ctx.store.pool().acquire().await?;
            if let Some(known) =
                find_by_remote_id(&mut conn, &ctx.mailbox_id, &remote.remote_id).await?
            {
                // Already stored (possibly under the id of the copy in another mailbox).
                id = known;
            } else if let Some(header_id) = &parsed.headers.message_id {
                if let Some(pending) =
                    find_pending_placement(&mut conn, &ctx.account_id, &ctx.mailbox_id, header_id)
                        .await?
                {
                    id = pending;
                } else {
                    // The same message may live in another mailbox (a label, a copy): one
                    // record, several placements. Never merge two copies in one mailbox.
                    let mut candidates =
                        find_by_header_id(&mut conn, &ctx.account_id, header_id).await?;
                    candidates.sort();
                    for other in candidates {
                        if let Some(m) = get_message(&mut conn, &other).await? {
                            if m.placements
                                .iter()
                                .all(|pl| pl.mailbox_id != ctx.mailbox_id)
                            {
                                id = other;
                                break;
                            }
                        }
                    }
                }
            }
        }
        let body = match &remote.raw {
            RawContent::Full(raw) => Some(
                put_body_blobs(&ctx.blobs, &id, raw, &parsed)
                    .await
                    .map_err(|e| StoreError::Codec(format!("blob store: {e}")))?,
            ),
            RawContent::Headers(_) => None,
        };
        prepared.push(Prepared {
            id,
            remote,
            parsed,
            body,
        });
    }

    // Phase 2: one write transaction.
    let mut tx = ctx.store.begin().await?;
    let mut touched: BTreeSet<String> = BTreeSet::new();
    // New conversations and the signals of their oldest message in this batch.
    let mut fresh: BTreeMap<String, (i64, Signals)> = BTreeMap::new();
    let mut new_messages: Vec<(String, String)> = Vec::new();
    // Messages seen before in another mailbox that now reach this one, when this is the inbox.
    let mut late_inbox: Vec<(String, String)> = Vec::new();
    let role = get_mailbox(&mut tx, &ctx.mailbox_id)
        .await?
        .map_or(MailboxRole::Custom, |m| m.role);
    let mut changed = 0;
    for p in &prepared {
        let existing = get_message(&mut tx, &p.id).await?;
        let thread_id = match &existing {
            Some(e) => e.thread_id.clone(),
            None => {
                let (subject_norm, reply_like) =
                    crate::threading::normalize_subject(&p.parsed.headers.subject);
                let date = if p.parsed.headers.date.0 > 0 {
                    p.parsed.headers.date.0
                } else {
                    p.remote.internal_date
                };
                let tm = ThreadMsg {
                    id: p.id.clone(),
                    message_id: p.parsed.headers.message_id.clone(),
                    references: p.parsed.headers.references.clone(),
                    in_reply_to: p.parsed.headers.in_reply_to.clone(),
                    subject_norm,
                    reply_like,
                    date,
                    thread_key: p.remote.thread_key.clone().filter(|k| !k.is_empty()),
                };
                let thread_id = assign_thread(&mut tx, &ctx.user_id, &ctx.account_id, &tm)
                    .await?
                    .thread_id;
                if get_thread(&mut tx, &thread_id).await?.is_none() {
                    let older = fresh.get(&thread_id).is_none_or(|(d, _)| date < *d);
                    if older {
                        fresh.insert(thread_id.clone(), (date, Signals::of(&p.parsed)));
                    }
                }
                thread_id
            }
        };
        match &existing {
            None => new_messages.push((p.id.clone(), thread_id.clone())),
            Some(e)
                if role == MailboxRole::Inbox
                    && e.placements
                        .iter()
                        .all(|pl| pl.mailbox_id != ctx.mailbox_id) =>
            {
                late_inbox.push((p.id.clone(), thread_id.clone()));
            }
            Some(_) => {}
        }
        let mut record = to_record(
            ctx,
            &p.id,
            &thread_id,
            &p.remote,
            &p.parsed,
            p.body.is_some(),
        );
        if let Some(e) = &existing {
            // Keep the placements in other mailboxes; this mailbox's entry is refreshed.
            let mut placements: Vec<Placement> = e
                .placements
                .iter()
                .filter(|pl| pl.mailbox_id != ctx.mailbox_id)
                .cloned()
                .collect();
            placements.extend(record.placements.clone());
            // A message in several mailboxes has one set of flags; only its first mailbox
            // (smallest id) is allowed to change them, so copies cannot fight over them.
            let primary = placements.iter().map(|pl| &pl.mailbox_id).min();
            if placements.len() > 1 && primary != Some(&ctx.mailbox_id) {
                record.flags = e.flags;
            }
            record.placements = placements;
        }
        if let Some(e) = &existing {
            // A header block without a single header (an IMAP server's flags-only FETCH, say)
            // says nothing about the envelope: keep what is stored.
            if headers_missing(&p.parsed.headers) && !headers_missing(&e.headers) {
                record.headers = e.headers.clone();
                record.subject_norm = e.subject_norm.clone();
                record.reply_like = e.reply_like;
            }
        }
        if let (Some(e), None) = (&existing, &p.body) {
            // A header-only refresh (flags changed) must not wipe what a body fetch learned.
            record.snippet = e.snippet.clone();
            record.has_attachments = e.has_attachments;
            record.size = e.size.max(record.size);
        }
        if let Some(body) = &p.body {
            record.size = p.remote.raw.bytes().len() as u64;
            upsert_message(&mut tx, &record)
                .await?
                .changed()
                .then(|| changed += 1);
            set_body_refs(&mut tx, &p.id, &body.refs).await?;
            set_trackers(&mut tx, &p.id, &body.trackers).await?;
            store_warnings(&mut tx, &ctx.user_id, &p.id, &p.parsed).await?;
            replace_attachments(&mut tx, &ctx.user_id, &p.id, &body.attachments).await?;
        } else if upsert_message(&mut tx, &record).await?.changed() {
            changed += 1;
        }
        if let Some(key) = p.remote.thread_key.as_deref().filter(|k| !k.is_empty()) {
            set_thread_key(&mut tx, &p.id, Some(key)).await?;
        }
        touched.insert(thread_id);
    }
    for h in &held {
        // Stored as a message before it was known to be scheduled: take it out of Sent.
        if let Some(mid) = find_by_remote_id(&mut tx, &ctx.mailbox_id, &h.remote_id).await? {
            if let Some(m) = get_message(&mut tx, &mid).await? {
                touched.insert(m.thread_id);
            }
            remove_placement(&mut tx, &ctx.user_id, &mid, &ctx.mailbox_id).await?;
        }
        provider_scheduled::put(&mut tx, h).await?;
    }
    for remote_id in delivered.iter().chain(&delta.removed) {
        provider_scheduled::remove(&mut tx, &ctx.mailbox_id, remote_id).await?;
    }
    for remote_id in &copies {
        if let Some(mid) = find_by_remote_id(&mut tx, &ctx.mailbox_id, remote_id).await? {
            if let Some(m) = get_message(&mut tx, &mid).await? {
                touched.insert(m.thread_id);
            }
            remove_placement(&mut tx, &ctx.user_id, &mid, &ctx.mailbox_id).await?;
        }
    }
    let mut removed = 0;
    for remote_id in &delta.removed {
        // A copy of a Mael draft deleted at the provider: the draft goes, too.
        if mirror_removed(&mut tx, &ctx.mailbox_id, remote_id)
            .await?
            .is_some()
        {
            removed += 1;
            continue;
        }
        if let Some(mid) = find_by_remote_id(&mut tx, &ctx.mailbox_id, remote_id).await? {
            if let Some(m) = get_message(&mut tx, &mid).await? {
                touched.insert(m.thread_id);
            }
            remove_placement(&mut tx, &ctx.user_id, &mid, &ctx.mailbox_id).await?;
            removed += 1;
        }
    }
    for t in touched {
        recompute_thread(&mut tx, &ctx.user_id, &t).await?;
    }
    let blocked = categorize_new_threads(ctx, &mut tx, fresh.clone(), role).await?;
    let arrivals = if ctx.live {
        new_messages
            .into_iter()
            .map(|(message_id, thread_id)| Arrival {
                new_thread: fresh.contains_key(&thread_id),
                blocked: blocked.contains(&thread_id),
                message_id,
                thread_id,
                role,
                late: false,
            })
            .chain(
                late_inbox
                    .into_iter()
                    .map(|(message_id, thread_id)| Arrival {
                        message_id,
                        thread_id,
                        new_thread: false,
                        role,
                        blocked: false,
                        late: true,
                    }),
            )
            .collect()
    } else {
        Vec::new()
    };
    tx.commit().await?;
    ctx.store.announce().await;
    Ok((changed, removed, arrivals))
}

/// How long past its time a message may sit in Sent before it is taken for a scheduled one:
/// clocks differ a little and providers stamp a mail with the moment it is handed over.
const SCHEDULED_SLACK_MS: i64 = 120_000;

/// When the provider will send this message, if it is a scheduled one: flagged by the provider
/// (Gmail's `SCHEDULED` label), or sitting in Sent with a date in the future (Outlook).
fn scheduled_for(remote: &RemoteMessage, parsed: &ParsedMessage, in_sent: bool) -> Option<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let at = parsed.headers.date.0.max(remote.internal_date);
    if remote.scheduled {
        return Some(at.max(now));
    }
    (in_sent && at > now + SCHEDULED_SLACK_MS).then_some(at)
}

/// Moves mail already stored as Sent with a date in the future over to Scheduled. Call at
/// start-up: older versions stored provider-scheduled mail as ordinary sent mail. Returns how
/// many were moved.
pub async fn move_scheduled_out_of_sent(store: &Store) -> Result<usize, StoreError> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let rows: Vec<(String, String, String, Option<String>)> = {
        let mut conn = store.pool().acquire().await?;
        mael_store::sqlx::query_as(
            "SELECT m.id, mm.mailbox_id, mb.user_id, mm.remote_id
             FROM message m
             JOIN message_mailbox mm ON mm.message_id = m.id
             JOIN mailbox mb ON mb.id = mm.mailbox_id AND mb.role = 'sent' AND mb.deleted = 0
             WHERE m.deleted = 0 AND m.date > ?1
               AND NOT EXISTS (SELECT 1 FROM outbox o WHERE o.msgid_header = m.msgid_header)",
        )
        .bind(now + SCHEDULED_SLACK_MS)
        .fetch_all(&mut *conn)
        .await?
    };
    let mut moved = 0;
    let mut tx = store.begin().await?;
    for (id, mailbox, user, remote) in rows {
        let (Some(remote), Some(m)) = (remote, get_message(&mut tx, &id).await?) else {
            continue;
        };
        provider_scheduled::put(
            &mut tx,
            &ProviderScheduled {
                id: format!("{ID_PREFIX}{id}"),
                user_id: user.clone(),
                account_id: m.account_id.clone(),
                mailbox_id: mailbox.clone(),
                remote_id: remote,
                send_at: m.headers.date.0,
                headers: m.headers.clone(),
                snippet: m.snippet.clone(),
            },
        )
        .await?;
        remove_placement(&mut tx, &user, &id, &mailbox).await?;
        recompute_thread(&mut tx, &user, &m.thread_id).await?;
        moved += 1;
    }
    tx.commit().await?;
    if moved > 0 {
        store.announce().await;
    }
    Ok(moved)
}

/// Gives every conversation created in this batch its Smart Inbox category.
///
/// With the Gatekeeper on, a new inbox conversation from somebody never seen before is held
/// back ("New senders") until accepted. Returns the conversations whose sender is blocked.
async fn categorize_new_threads(
    ctx: &IngestCtx,
    conn: &mut SqliteConnection,
    fresh: BTreeMap<String, (i64, Signals)>,
    role: MailboxRole,
) -> Result<BTreeSet<String>, StoreError> {
    let mut blocked = BTreeSet::new();
    if fresh.is_empty() {
        return Ok(blocked);
    }
    let mut own: BTreeSet<String> = BTreeSet::new();
    if let Some(a) = get_account(conn, &ctx.account_id).await? {
        own.insert(a.email.to_ascii_lowercase());
    }
    for i in list_identities(conn, &ctx.account_id).await? {
        own.insert(i.email.to_ascii_lowercase());
    }
    for (thread_id, (_, signals)) in fresh {
        let context = Context {
            override_: category_override(conn, &ctx.user_id, &signals.from).await?,
            from_self: own.contains(&signals.from),
            written_to: has_written_to(conn, &ctx.user_id, &signals.from).await?,
        };
        let from_self = context.from_self;
        let category = categorize(&signals, &context);
        set_category(conn, &ctx.user_id, &thread_id, category).await?;
        if category == mael_proto::Category::Notifications {
            crate::bundles::assign(
                conn,
                &ctx.user_id,
                &thread_id,
                &signals.from,
                &signals.subject,
            )
            .await?;
        }
        if ctx.live && role == MailboxRole::Inbox && !from_self && !signals.from.is_empty() {
            match sender_policy(conn, &ctx.user_id, &signals.from).await? {
                SenderPolicy::Block => {
                    blocked.insert(thread_id);
                }
                SenderPolicy::Allow => {}
                SenderPolicy::None => {
                    if ctx.gatekeeper
                        && !is_known_sender(conn, &ctx.user_id, &signals.from, &thread_id).await?
                    {
                        set_screened(conn, &ctx.user_id, &thread_id, true).await?;
                    }
                }
            }
        }
    }
    Ok(blocked)
}

/// Stores the full raw message of an already known message: blobs, parsed body fields,
/// attachments, snippet. Used for background body fetches and on-demand fetches.
pub async fn store_body(
    store: &Store,
    blobs: &BlobStore,
    user_id: &str,
    message_id: &str,
    raw: &[u8],
) -> Result<(), StoreError> {
    let parsed = parse(raw);
    let body = put_body_blobs(blobs, message_id, raw, &parsed)
        .await
        .map_err(|e| StoreError::Codec(format!("blob store: {e}")))?;
    let mut tx = store.begin().await?;
    let Some(mut record) = get_message(&mut tx, message_id).await? else {
        return Ok(());
    };
    fill_missing_headers(&mut record, &parsed);
    record.snippet = parsed.snippet.clone();
    record.has_attachments = parsed.has_attachments();
    record.size = raw.len() as u64;
    upsert_message(&mut tx, &record).await?;
    set_body_refs(&mut tx, message_id, &body.refs).await?;
    set_trackers(&mut tx, message_id, &body.trackers).await?;
    store_warnings(&mut tx, user_id, message_id, &parsed).await?;
    replace_attachments(&mut tx, user_id, message_id, &body.attachments).await?;
    recompute_thread(&mut tx, user_id, &record.thread_id).await?;
    tx.commit().await?;
    store.announce().await;
    Ok(())
}

/// Checks a fully parsed message for phishing hints and stores them. Mail you wrote, mail from a
/// trusted sender and mail without any headers get none: absence of evidence is never a warning.
async fn store_warnings(
    conn: &mut SqliteConnection,
    user_id: &str,
    message_id: &str,
    parsed: &ParsedMessage,
) -> Result<(), StoreError> {
    let from = parsed.headers.from.first();
    let skip = match from {
        None => true,
        Some(f) => {
            headers_missing(&parsed.headers)
                || is_own_message(conn, message_id).await?
                || is_trusted_sender(conn, user_id, &f.email).await?
        }
    };
    let warnings = if skip {
        Vec::new()
    } else {
        let known = known_domains(conn, user_id).await?;
        phishing::hints(
            &phishing::Input {
                from,
                reply_to: &parsed.headers.reply_to,
                is_list: parsed.list_id.is_some(),
                auth: parsed.auth,
            },
            &known,
        )
    };
    set_warnings(conn, message_id, &warnings).await
}

/// Checks cached messages that predate phishing hints, in small batches. Returns how many were
/// checked. Run it in the background after start-up.
pub async fn check_cached_warnings(store: &Store, blobs: &BlobStore) -> Result<usize, StoreError> {
    const BATCH: i64 = 50;
    let mut total = 0;
    loop {
        let rows = {
            let mut conn = store.pool().acquire().await?;
            list_unwarned(&mut conn, BATCH).await?
        };
        if rows.is_empty() {
            break;
        }
        let n = rows.len();
        let mut tx = store.begin().await?;
        for (id, raw_blob) in rows {
            let Some(user_id) = get_message(&mut tx, &id).await?.map(|m| m.user_id) else {
                continue;
            };
            match blobs.get_bytes(&raw_blob).await {
                Ok(raw) => store_warnings(&mut tx, &user_id, &id, &parse(&raw)).await?,
                Err(e) => {
                    tracing::warn!(error = %e, "a stored message body could not be read");
                    set_warnings(&mut tx, &id, &[]).await?;
                }
            }
        }
        tx.commit().await?;
        total += n;
        tokio::task::yield_now().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    if total > 0 {
        store.announce().await;
    }
    Ok(total)
}

/// Analyses cached bodies that predate tracker detection, in small batches that give the
/// executor room between them. Returns how many messages were analysed. Run it in the background
/// after start-up.
pub async fn analyse_cached_trackers(
    store: &Store,
    blobs: &BlobStore,
) -> Result<usize, StoreError> {
    const BATCH: i64 = 50;
    let mut total = 0;
    loop {
        let rows = {
            let mut conn = store.pool().acquire().await?;
            list_unanalysed(&mut conn, BATCH).await?
        };
        if rows.is_empty() {
            break;
        }
        let n = rows.len();
        let mut tx = store.begin().await?;
        for (id, html_blob) in rows {
            let hits = match blobs.get_bytes(&html_blob).await {
                Ok(b) => trackers::analyse(&String::from_utf8_lossy(&b)),
                Err(e) => {
                    tracing::warn!(error = %e, "a stored message body could not be read");
                    Vec::new()
                }
            };
            set_trackers(&mut tx, &id, &hits).await?;
        }
        tx.commit().await?;
        total += n;
        tokio::task::yield_now().await;
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    if total > 0 {
        store.announce().await;
    }
    Ok(total)
}

/// Whether parsed headers carry nothing at all: no subject, sender, recipients or Message-ID.
/// Matches `message_headerless` in the store.
pub fn headers_missing(h: &MessageHeaders) -> bool {
    h.message_id.is_none() && h.subject.is_empty() && h.from.is_empty() && h.to.is_empty()
}

/// Gives a message stored without headers the ones of its full message. Returns whether it did.
fn fill_missing_headers(record: &mut MessageRecord, parsed: &ParsedMessage) -> bool {
    if !headers_missing(&record.headers) || headers_missing(&parsed.headers) {
        return false;
    }
    let date = record.headers.date;
    record.headers = parsed.headers.clone();
    if record.headers.date.0 <= 0 {
        record.headers.date = date;
    }
    let (subject_norm, reply_like) = crate::threading::normalize_subject(&record.headers.subject);
    record.subject_norm = subject_norm;
    record.reply_like = reply_like;
    true
}

/// Restores the headers of messages stored without any from their cached full message (see
/// migration `0018_headerless_messages`). Messages without a cached body are healed by sync,
/// which fetches their body first. Returns how many were restored. Call at start-up.
pub async fn restore_missing_headers(
    store: &Store,
    blobs: &BlobStore,
) -> Result<usize, StoreError> {
    let rows = {
        let mut conn = store.pool().acquire().await?;
        list_headerless_with_body(&mut conn).await?
    };
    let mut restored = 0;
    for (message_id, raw_blob) in rows {
        let raw = match blobs.get_bytes(&raw_blob).await {
            Ok(raw) => raw,
            Err(e) => {
                tracing::warn!(error = %e, "a stored message body could not be read");
                continue;
            }
        };
        let parsed = parse(&raw);
        let mut tx = store.begin().await?;
        let Some(mut record) = get_message(&mut tx, &message_id).await? else {
            continue;
        };
        if fill_missing_headers(&mut record, &parsed) {
            upsert_message(&mut tx, &record).await?;
            recompute_thread(&mut tx, &record.user_id, &record.thread_id).await?;
            tx.commit().await?;
            restored += 1;
        }
    }
    if restored > 0 {
        store.announce().await;
    }
    Ok(restored)
}

/// Whether a message's body is already cached.
pub async fn has_body(conn: &mut SqliteConnection, message_id: &str) -> Result<bool, StoreError> {
    Ok(get_body_refs(conn, message_id).await?.raw.is_some())
}

/// Drops every message placement in a mailbox (used before a full resync after the provider
/// invalidated its ids). Messages left without any placement are tombstoned.
pub async fn clear_mailbox(
    store: &Store,
    user_id: &str,
    mailbox_id: &str,
) -> Result<(), StoreError> {
    let mut tx = store.begin().await?;
    let ids = mael_store::messages::list_remote_ids(&mut tx, mailbox_id).await?;
    let mut touched = BTreeSet::new();
    for (_, mid) in &ids {
        if let Some(m) = get_message(&mut tx, mid).await? {
            touched.insert(m.thread_id);
        }
        remove_placement(&mut tx, user_id, mid, mailbox_id).await?;
    }
    for t in touched {
        recompute_thread(&mut tx, user_id, &t).await?;
    }
    tx.commit().await?;
    store.announce().await;
    Ok(())
}

/// Drops the message stored for the provider item `(mailbox_id, remote_id)`, if any. Used when
/// that item turns out to be the copy of a Mael draft: a sync that ran before the copy was
/// linked stored it as a message. Returns true when something was dropped.
pub async fn drop_stored_copy(
    store: &Store,
    user_id: &str,
    mailbox_id: &str,
    remote_id: &str,
) -> Result<bool, StoreError> {
    let mut tx = store.begin().await?;
    let Some(mid) = find_by_remote_id(&mut tx, mailbox_id, remote_id).await? else {
        return Ok(false);
    };
    let thread = get_message(&mut tx, &mid).await?.map(|m| m.thread_id);
    remove_placement(&mut tx, user_id, &mid, mailbox_id).await?;
    if let Some(t) = thread {
        recompute_thread(&mut tx, user_id, &t).await?;
    }
    tx.commit().await?;
    store.announce().await;
    Ok(true)
}

/// Recomputes unread and total counters of a mailbox from its messages.
pub async fn refresh_mailbox_counts(store: &Store, mailbox_id: &str) -> Result<(), StoreError> {
    let mut tx = store.begin().await?;
    let Some(mut mb) = get_mailbox(&mut tx, mailbox_id).await? else {
        return Ok(());
    };
    let (total, unread): (i64, i64) = mael_store::sqlx::query_as(
        "SELECT COUNT(*), COALESCE(SUM(CASE WHEN m.seen = 0 AND m.draft = 0 THEN 1 ELSE 0 END), 0)
         FROM message_mailbox mm JOIN message m ON m.id = mm.message_id
         WHERE mm.mailbox_id = ?1 AND m.deleted = 0",
    )
    .bind(mailbox_id)
    .fetch_one(&mut *tx)
    .await?;
    mb.total_count = total as u32;
    mb.unread_count = unread as u32;
    mael_store::mailboxes::upsert_mailbox(&mut tx, &mb).await?;
    tx.commit().await?;
    store.announce().await;
    Ok(())
}

/// A [`DeltaSink`] that ingests every batch into the store.
pub struct IngestSink {
    ctx: IngestCtx,
    /// Messages inserted or changed so far.
    pub changed: usize,
    /// Messages removed so far.
    pub removed: usize,
    /// Messages that arrived (live syncs only).
    pub arrivals: Vec<Arrival>,
}

impl IngestSink {
    /// Creates a sink for one mailbox.
    pub fn new(ctx: IngestCtx) -> Self {
        Self {
            ctx,
            changed: 0,
            removed: 0,
            arrivals: Vec::new(),
        }
    }
}

#[async_trait]
impl DeltaSink for IngestSink {
    async fn deliver(&mut self, delta: MailboxDelta) -> ProviderResult<()> {
        let (c, r, a) = apply_delta_with_arrivals(&self.ctx, delta)
            .await
            .map_err(store_err)?;
        self.changed += c;
        self.removed += r;
        self.arrivals.extend(a);
        Ok(())
    }
}
