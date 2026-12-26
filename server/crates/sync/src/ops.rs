//! Client operations: apply locally first, then at the provider, revert if the provider refuses.
//!
//! Every op carries a client-generated id. The outcome is stored for seven days, so replaying an
//! id returns the first outcome and changes nothing. Local changes are visible to clients at once
//! (through the changes feed); a provider failure reverts them and reports `failed(reason)`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::Duration;

use mael_core::crypto::MasterKey;
use mael_core::scheduler::Scheduler;
use mael_proto::{
    Category, Draft, MailboxRole, MessageFlags, Op, OpEnvelope, OpOutcome, OpResult, Provider,
};
use mael_store::accounts::{get_account, get_identity, list_identities, AccountRecord};
use mael_store::blobs::BlobStore;
use mael_store::drafts::{delete_draft, upsert_draft, DraftRecord};
use mael_store::mailboxes::{list_mailboxes, MailboxRecord};
use mael_store::messages::{
    add_placement, get_message, list_thread_messages, move_placement, remove_placement,
    restore_placement, set_message_flags, MessageRecord,
};
use mael_store::oplog::{get_outcome, prune, record_outcome};
use mael_store::outbox::outbox_for_draft;
use mael_store::senders::{set_category_override, threads_from_sender};
use mael_store::settings::{clear_setting, set_setting};
use mael_store::threads::{get_thread, set_pinned};
use mael_store::Store;

use crate::adapter::{
    MailboxDelta, ProviderAdapter, ProviderOp, RemoteMailbox, RemoteSearch, SyncPolicy,
};
use crate::engine::sync_mailbox;
use crate::ingest::{apply_delta, IngestCtx};
use crate::supervisor::{load_account_secrets, AdapterFactory};
use crate::threading::recompute_thread;

/// Executes batches of client operations.
#[derive(Clone)]
pub struct OpsEngine {
    pub(crate) store: Store,
    pub(crate) blobs: BlobStore,
    pub(crate) key: MasterKey,
    pub(crate) factory: Arc<dyn AdapterFactory>,
    pub(crate) scheduler: Scheduler,
    pub(crate) poster: Option<Arc<dyn crate::unsubscribe::OneClickPoster>>,
    pub(crate) notifier: Option<crate::notify::SharedNotifier>,
    /// Asks an account's sync task to run now (set by the [`crate::supervisor::Supervisor`]); shared by clones.
    pub(crate) resync: Arc<std::sync::OnceLock<Resync>>,
}

/// Wakes the sync of one account (by id).
pub type Resync = Box<dyn Fn(&str) + Send + Sync>;

/// How many of a sender's most recent threads follow a category choice.
const SENDER_RECENT_THREADS: u32 = 200;

/// A failed op: the reason shown to the user.
pub(crate) type Failure = String;

pub(crate) fn db(e: impl std::fmt::Display) -> Failure {
    tracing::error!(error = %e, "operation failed on the database");
    "internal error".to_owned()
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Connections opened during one batch, one per account.
pub(crate) struct Session<'a> {
    pub(crate) engine: &'a OpsEngine,
    pub(crate) adapters: HashMap<String, Box<dyn ProviderAdapter>>,
}

/// Why a provider connection could not be opened.
pub(crate) struct OpenError {
    /// Worth retrying later without any user action.
    pub(crate) transient: bool,
    /// Safe to show.
    pub(crate) message: String,
}

impl<'a> Session<'a> {
    pub(crate) fn new(engine: &'a OpsEngine) -> Self {
        Self {
            engine,
            adapters: HashMap::new(),
        }
    }

    /// Opens (or reuses) the connection of an account, telling transient failures from final ones.
    pub(crate) async fn open(
        &mut self,
        account: &AccountRecord,
    ) -> Result<&mut dyn ProviderAdapter, OpenError> {
        if !self.adapters.contains_key(&account.id) {
            let secrets = load_account_secrets(&self.engine.store, &self.engine.key, &account.id)
                .await
                .map_err(|e| OpenError {
                    transient: true,
                    message: e,
                })?;
            let reach = |e: crate::adapter::ProviderError| OpenError {
                transient: !matches!(e, crate::adapter::ProviderError::Auth(_)),
                message: format!("cannot reach the mail server: {e}"),
            };
            let mut a = self
                .engine
                .factory
                .create(account, &secrets)
                .await
                .map_err(reach)?;
            a.connect().await.map_err(reach)?;
            self.adapters.insert(account.id.clone(), a);
        }
        Ok(self
            .adapters
            .get_mut(&account.id)
            .expect("inserted above")
            .as_mut())
    }

    async fn adapter(
        &mut self,
        account: &AccountRecord,
    ) -> Result<&mut dyn ProviderAdapter, Failure> {
        self.open(account).await.map_err(|e| e.message)
    }

    /// Like `adapter`, for the other modules of this crate.
    pub(crate) async fn adapter_for(
        &mut self,
        account: &AccountRecord,
    ) -> Result<&mut dyn ProviderAdapter, Failure> {
        self.adapter(account).await
    }
}

/// Where a mailbox-moving op sends threads, and which current placements it moves.
#[derive(Clone)]
pub(crate) enum Kind {
    Done,
    Undone,
    Trash,
    Spam,
    To(String),
    /// Into the snooze mailbox (given by id): only what sits in the inbox moves.
    Snooze(String),
    /// Out of the snooze mailbox back into the inbox.
    Wake,
    /// One draft message the provider holds goes to the trash.
    Discard(String),
}

struct Step {
    message_id: String,
    from: MailboxRecord,
    from_remote_id: Option<String>,
    to: MailboxRecord,
}

impl OpsEngine {
    /// Creates the engine. `factory` opens provider connections for operations.
    pub fn new(
        store: Store,
        blobs: BlobStore,
        key: MasterKey,
        factory: Arc<dyn AdapterFactory>,
    ) -> Self {
        let scheduler = Scheduler::new(store.clone());
        Self {
            store,
            blobs,
            key,
            factory,
            scheduler,
            poster: None,
            notifier: None,
            resync: Arc::new(std::sync::OnceLock::new()),
        }
    }

    /// Lets the engine ask for an account to sync now, for example once a mail is out so its copy in
    /// Sent shows without waiting for the next pass. Set once; every clone of the engine shares it.
    pub fn on_resync(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        let _ = self.resync.set(Box::new(f));
    }

    /// Asks the account's sync to run now instead of at its next pass (no-op until [`OpsEngine::on_resync`] is set).
    pub fn request_sync(&self, account_id: &str) {
        if let Some(f) = self.resync.get() {
            f(account_id);
        }
    }

    /// Lets the engine make RFC 8058 one-click unsubscribe requests (the server supplies a
    /// poster that only talks to public addresses).
    #[must_use]
    pub fn with_poster(mut self, poster: Arc<dyn crate::unsubscribe::OneClickPoster>) -> Self {
        self.poster = Some(poster);
        self
    }

    /// Uses this scheduler for queued sends, snoozes and reminders (the server shares one
    /// with its job loop; tests pass one on a manual clock).
    #[must_use]
    pub fn with_scheduler(mut self, scheduler: Scheduler) -> Self {
        self.scheduler = scheduler;
        self
    }

    /// The scheduler this engine queues work on.
    pub fn scheduler(&self) -> &Scheduler {
        &self.scheduler
    }

    /// Runs `ops` in order for `user_id` and returns one result per op.
    pub async fn execute(&self, user_id: &str, ops: Vec<OpEnvelope>) -> Vec<OpResult> {
        let mut session = Session::new(self);
        let mut results = Vec::with_capacity(ops.len());
        for env in ops {
            let started = std::time::Instant::now();
            let outcome = self.execute_one(&mut session, user_id, &env).await;
            // Operation names and reasons only, never mail content.
            match &outcome {
                OpOutcome::Failed { reason } => {
                    tracing::warn!(op = env.id.as_str(), %reason, ms = started.elapsed().as_millis() as u64, "operation failed");
                }
                _ if started.elapsed().as_secs() >= 5 => {
                    tracing::warn!(
                        op = env.id.as_str(),
                        ms = started.elapsed().as_millis() as u64,
                        "operation was slow"
                    );
                }
                _ => {}
            }
            results.push(OpResult {
                id: env.id,
                outcome,
            });
        }
        // Opportunistic housekeeping of the idempotency log.
        if let Ok(mut conn) = self.store.pool().acquire().await {
            let _ = prune(&mut conn, now_ms()).await;
        }
        results
    }

    async fn execute_one(
        &self,
        session: &mut Session<'_>,
        user_id: &str,
        env: &OpEnvelope,
    ) -> OpOutcome {
        let id = env.id.as_str();
        match self.stored_outcome(user_id, id).await {
            Ok(Some(o)) => return o,
            Ok(None) => {}
            Err(f) => return OpOutcome::Failed { reason: f },
        }
        let outcome = match self.run(session, user_id, &env.op).await {
            // A queued send is accepted, not done: the scheduler sends it later.
            Ok(()) if matches!(env.op, Op::Send { .. }) => OpOutcome::Pending,
            Ok(()) => OpOutcome::Applied,
            Err(reason) => OpOutcome::Failed { reason },
        };
        if let Ok(mut conn) = self.store.pool().acquire().await {
            if let Ok(json) = serde_json::to_string(&outcome) {
                let _ = record_outcome(&mut conn, user_id, id, &json, now_ms()).await;
            }
        }
        outcome
    }

    async fn stored_outcome(&self, user_id: &str, id: &str) -> Result<Option<OpOutcome>, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let json = get_outcome(&mut conn, user_id, id).await.map_err(db)?;
        Ok(json.and_then(|j| serde_json::from_str(&j).ok()))
    }

    async fn run(&self, s: &mut Session<'_>, user_id: &str, op: &Op) -> Result<(), Failure> {
        self.run_op(s, user_id, op).await?;
        // Dealing with a thread that a reminder brought back ends the reminder's chip.
        let dealt_with: &[mael_proto::ThreadId] = match op {
            Op::Archive { thread_ids }
            | Op::Trash { thread_ids }
            | Op::Spam { thread_ids }
            | Op::Move { thread_ids, .. }
            | Op::MarkRead {
                thread_ids,
                read: true,
            } => thread_ids,
            _ => &[],
        };
        if !dealt_with.is_empty() {
            self.clear_reminder_chips(user_id, dealt_with).await?;
        }
        Ok(())
    }

    async fn clear_reminder_chips(
        &self,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
    ) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        for t in thread_ids {
            let chip = get_thread(&mut tx, t.as_str())
                .await
                .map_err(db)?
                .is_some_and(|r| r.wake_reason == Some(mael_proto::WakeReason::Reminder));
            if chip {
                mael_store::threads::clear_wake(&mut tx, user_id, t.as_str())
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    async fn run_op(&self, s: &mut Session<'_>, user_id: &str, op: &Op) -> Result<(), Failure> {
        match op {
            Op::Archive { thread_ids } => {
                self.move_threads(s, user_id, thread_ids, Kind::Done).await
            }
            Op::Undone { thread_ids } => {
                self.move_threads(s, user_id, thread_ids, Kind::Undone)
                    .await
            }
            Op::Trash { thread_ids } => {
                self.move_threads(s, user_id, thread_ids, Kind::Trash).await
            }
            Op::Spam { thread_ids } => self.move_threads(s, user_id, thread_ids, Kind::Spam).await,
            Op::DiscardDraftMessage {
                thread_id,
                message_id,
            } => {
                self.move_threads(
                    s,
                    user_id,
                    std::slice::from_ref(thread_id),
                    Kind::Discard(message_id.as_str().to_owned()),
                )
                .await
            }
            Op::Move {
                thread_ids,
                mailbox_id,
            } => {
                self.move_threads(
                    s,
                    user_id,
                    thread_ids,
                    Kind::To(mailbox_id.as_str().to_owned()),
                )
                .await
            }
            Op::MarkRead { thread_ids, read } => {
                let read = *read;
                self.set_flags(s, user_id, thread_ids, move |f| f.seen = read)
                    .await
            }
            Op::Star {
                thread_ids,
                starred,
            } => {
                let starred = *starred;
                self.set_flags(s, user_id, thread_ids, move |f| f.flagged = starred)
                    .await
            }
            Op::Pin { thread_ids, pinned } => self.pin(user_id, thread_ids, *pinned).await,
            Op::SetBundle { email, choice } => self.set_bundle(user_id, email, *choice).await,
            Op::SetNote { thread_id, text } => self.set_note(user_id, thread_id, text).await,
            Op::SetCategory {
                thread_ids,
                category,
                apply_to_sender,
            } => {
                self.set_category(user_id, thread_ids, *category, *apply_to_sender)
                    .await
            }
            Op::SaveDraft { draft } => self.save_draft(user_id, draft).await,
            Op::DeleteDraft { draft_id } => {
                let mut tx = self.store.begin().await.map_err(db)?;
                if outbox_for_draft(&mut tx, draft_id.as_str())
                    .await
                    .map_err(db)?
                    .is_some()
                {
                    return Err("this mail is waiting to be sent; cancel the send first".into());
                }
                delete_draft(&mut tx, user_id, draft_id.as_str())
                    .await
                    .map_err(db)?;
                // Download links made for a message that was never sent die with it.
                mael_store::shares::revoke_unsent_for_draft(
                    &mut tx,
                    user_id,
                    draft_id.as_str(),
                    self.scheduler.now_ms(),
                )
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
                self.schedule_draft_mirror(user_id, draft_id.as_str()).await;
                self.store.announce().await;
                Ok(())
            }
            Op::Send {
                draft_id,
                send_at,
                remind_after_days,
            } => {
                self.queue_send(user_id, draft_id.as_str(), *send_at, *remind_after_days)
                    .await?;
                // The links are in a message that will go out: they stay until they expire.
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                mael_store::shares::mark_sent(
                    &mut conn,
                    user_id,
                    draft_id.as_str(),
                    self.scheduler.now_ms(),
                )
                .await
                .map_err(db)
            }
            Op::CancelSend { draft_id } => self.cancel_send(user_id, draft_id.as_str()).await,
            Op::Label {
                thread_ids,
                add,
                remove,
            } => self.label(s, user_id, thread_ids, add, remove).await,
            Op::CreateLabel {
                mailbox_id,
                account_id,
                name,
            } => {
                self.create_label(s, user_id, mailbox_id.as_str(), account_id.as_str(), name)
                    .await
            }
            Op::SetSetting { key, value } => self.set_setting(user_id, key, value).await,
            Op::Snooze { thread_ids, until } => self.snooze(s, user_id, thread_ids, until.0).await,
            Op::Unsnooze { thread_ids } => self.unsnooze_now(s, user_id, thread_ids).await,
            Op::Remind {
                thread_ids,
                after_days,
            } => self.remind(user_id, thread_ids, *after_days).await,
            Op::AllowSender { email } => self.allow_sender(user_id, email).await,
            Op::TrustSender { email } => self.trust_sender(user_id, email).await,
            Op::BlockSender { email } => self.block_sender(s, user_id, email).await,
            Op::Unsubscribe {
                thread_id,
                mark_done,
            } => self.unsubscribe(s, user_id, thread_id, *mark_done).await,
        }
    }

    /// Loads the user's threads with their messages, rejecting unknown or foreign ids.
    pub(crate) async fn load_threads(
        &self,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
    ) -> Result<Vec<(String, String, Vec<MessageRecord>)>, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let mut out = Vec::new();
        for t in thread_ids {
            match get_thread(&mut conn, t.as_str()).await.map_err(db)? {
                Some(rec) if rec.user_id == user_id => {
                    let msgs = list_thread_messages(&mut conn, t.as_str())
                        .await
                        .map_err(db)?;
                    out.push((t.as_str().to_owned(), rec.account_id, msgs));
                }
                _ => return Err(format!("thread {} not found", t.as_str())),
            }
        }
        Ok(out)
    }

    /// Messages that were moved optimistically have no provider id yet. Sync the mailboxes that
    /// hold them first so the provider call can address them, then reload the threads.
    async fn refresh_pending(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        threads: Vec<(String, String, Vec<MessageRecord>)>,
    ) -> Result<Vec<(String, String, Vec<MessageRecord>)>, Failure> {
        let mailboxes = self.mailbox_map(&threads).await?;
        let mut pending: HashMap<String, MailboxRecord> = HashMap::new();
        for (_, _, msgs) in &threads {
            for m in msgs {
                for p in m.placements.iter().filter(|p| p.remote_id.is_none()) {
                    if let Some(mb) = mailboxes.get(&p.mailbox_id) {
                        pending.insert(mb.id.clone(), mb.clone());
                    }
                }
            }
        }
        if pending.is_empty() {
            return Ok(threads);
        }
        for lm in pending.values() {
            let account = self.account(&lm.account_id).await?;
            let adapter = s.adapter(&account).await?;
            let remote = adapter.list_mailboxes().await.map_err(|e| e.to_string())?;
            let Some(rm) = remote.iter().find(|r| r.remote_id == lm.remote_id) else {
                continue;
            };
            sync_mailbox(
                adapter,
                &self.store,
                &self.blobs,
                &account,
                &SyncPolicy::default(),
                rm,
                lm,
            )
            .await
            .map_err(|e| e.to_string())?;
        }
        self.load_threads(user_id, thread_ids).await
    }

    async fn pin(
        &self,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        pinned: bool,
    ) -> Result<(), Failure> {
        self.load_threads(user_id, thread_ids).await?;
        let mut tx = self.store.begin().await.map_err(db)?;
        for t in thread_ids {
            set_pinned(&mut tx, user_id, t.as_str(), pinned, now_ms())
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// The `set_note` operation: local only, like pins. The text is never logged.
    async fn set_note(
        &self,
        user_id: &str,
        thread_id: &mael_proto::ThreadId,
        text: &str,
    ) -> Result<(), Failure> {
        self.load_threads(user_id, std::slice::from_ref(thread_id))
            .await?;
        let mut tx = self.store.begin().await.map_err(db)?;
        mael_store::notes::set_note(&mut tx, user_id, thread_id.as_str(), text, now_ms())
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Moves threads to a category. With `apply_to_sender`, remembers the choice for the sender
    /// of each thread's first message and moves that sender's other recent threads as well.
    pub(crate) async fn set_category(
        &self,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        category: Category,
        apply_to_sender: bool,
    ) -> Result<(), Failure> {
        let threads = self.load_threads(user_id, thread_ids).await?;
        let mut tx = self.store.begin().await.map_err(db)?;
        let mut targets: Vec<String> = thread_ids.iter().map(|t| t.as_str().to_owned()).collect();
        if apply_to_sender {
            let mut own: HashSet<String> = HashSet::new();
            for (_, account_id, _) in &threads {
                if let Some(a) = get_account(&mut tx, account_id).await.map_err(db)? {
                    own.insert(a.email.to_ascii_lowercase());
                }
                for i in list_identities(&mut tx, account_id).await.map_err(db)? {
                    own.insert(i.email.to_ascii_lowercase());
                }
            }
            for (_, _, messages) in &threads {
                let sender = messages
                    .iter()
                    .flat_map(|m| m.headers.from.iter())
                    .map(|a| a.email.to_ascii_lowercase())
                    .find(|e| !own.contains(e));
                let Some(sender) = sender else {
                    return Err("this conversation has no sender to remember".into());
                };
                set_category_override(&mut tx, user_id, &sender, category)
                    .await
                    .map_err(db)?;
                self.put_category_rule(&mut tx, user_id, &sender, category)
                    .await?;
                targets.extend(
                    threads_from_sender(&mut tx, user_id, &sender, SENDER_RECENT_THREADS)
                        .await
                        .map_err(db)?,
                );
            }
        }
        for t in targets {
            mael_store::threads::set_category(&mut tx, user_id, &t, category)
                .await
                .map_err(db)?;
            if category == Category::Notifications {
                crate::bundles::assign_thread(&mut tx, user_id, &t)
                    .await
                    .map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Chooses how one sender is bundled and re-evaluates their conversations. Local only.
    async fn set_bundle(
        &self,
        user_id: &str,
        email: &str,
        choice: mael_proto::BundleChoice,
    ) -> Result<(), Failure> {
        if email.trim().is_empty() || email.len() > 320 {
            return Err("this sender has no address".into());
        }
        let mut tx = self.store.begin().await.map_err(db)?;
        crate::bundles::set_sender_bundle(&mut tx, user_id, email, choice)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    pub(crate) async fn account(&self, id: &str) -> Result<AccountRecord, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        get_account(&mut conn, id)
            .await
            .map_err(db)?
            .ok_or_else(|| "account not found".to_owned())
    }

    pub(crate) async fn set_flags(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        change: impl Fn(&mut MessageFlags),
    ) -> Result<(), Failure> {
        let threads = self.load_threads(user_id, thread_ids).await?;
        let threads = self
            .refresh_pending(s, user_id, thread_ids, threads)
            .await?;
        // (message, old flags, new flags, placements with provider ids)
        struct Item {
            message: MessageRecord,
            new: MessageFlags,
        }
        let mut items: Vec<Item> = Vec::new();
        for (_, _, msgs) in &threads {
            for m in msgs.iter().filter(|m| !m.flags.draft) {
                let mut new = m.flags;
                change(&mut new);
                if new != m.flags {
                    items.push(Item {
                        message: m.clone(),
                        new,
                    });
                }
            }
        }
        if items.is_empty() {
            return Ok(());
        }
        // Local first.
        let mut tx = self.store.begin().await.map_err(db)?;
        for i in &items {
            set_message_flags(&mut tx, user_id, &i.message.id, i.new)
                .await
                .map_err(db)?;
        }
        for (t, _, _) in &threads {
            recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;

        // Then the provider.
        let mailboxes = self.mailbox_map(&threads).await?;
        let mut failure: Option<Failure> = None;
        let mut reverted: Vec<&Item> = Vec::new();
        for i in &items {
            if failure.is_some() {
                reverted.push(i);
                continue;
            }
            let account = self.account(&i.message.account_id).await?;
            for p in &i.message.placements {
                let (Some(rid), Some(mb)) = (&p.remote_id, mailboxes.get(&p.mailbox_id)) else {
                    continue;
                };
                let old = i.message.flags;
                let diff = |a: bool, b: bool| (a != b).then_some(b);
                let op = ProviderOp::SetFlags {
                    mailbox: mb.remote_id.clone(),
                    remote_id: rid.clone(),
                    seen: diff(old.seen, i.new.seen),
                    flagged: diff(old.flagged, i.new.flagged),
                    answered: diff(old.answered, i.new.answered),
                };
                let result = match s.adapter(&account).await {
                    Ok(a) => a.apply(&op).await.map_err(|e| e.to_string()),
                    Err(f) => Err(f),
                };
                if let Err(reason) = result {
                    failure = Some(reason);
                    reverted.push(i);
                    break;
                }
            }
        }
        if let Some(reason) = failure {
            let mut tx = self.store.begin().await.map_err(db)?;
            for i in reverted {
                set_message_flags(&mut tx, user_id, &i.message.id, i.message.flags)
                    .await
                    .map_err(db)?;
            }
            for (t, _, _) in &threads {
                recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
            self.store.announce().await;
            return Err(reason);
        }
        Ok(())
    }

    pub(crate) async fn mailbox_map(
        &self,
        threads: &[(String, String, Vec<MessageRecord>)],
    ) -> Result<HashMap<String, MailboxRecord>, Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let accounts: HashSet<&String> = threads.iter().map(|(_, a, _)| a).collect();
        let mut map = HashMap::new();
        for a in accounts {
            for m in list_mailboxes(&mut conn, a).await.map_err(db)? {
                map.insert(m.id.clone(), m);
            }
        }
        Ok(map)
    }

    pub(crate) async fn move_threads(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        kind: Kind,
    ) -> Result<(), Failure> {
        let threads = self.load_threads(user_id, thread_ids).await?;
        let threads = self
            .refresh_pending(s, user_id, thread_ids, threads)
            .await?;
        let mailboxes = self.mailbox_map(&threads).await?;

        let mut steps: Vec<Step> = Vec::new();
        for (_, account_id, msgs) in &threads {
            let target = {
                let of_account = mailboxes.values().filter(|m| &m.account_id == account_id);
                let found = match &kind {
                    Kind::Done => of_account.clone().find(|m| m.role == MailboxRole::Archive),
                    Kind::Undone => of_account.clone().find(|m| m.role == MailboxRole::Inbox),
                    Kind::Trash => of_account.clone().find(|m| m.role == MailboxRole::Trash),
                    Kind::Spam => of_account.clone().find(|m| m.role == MailboxRole::Spam),
                    Kind::To(id) | Kind::Snooze(id) => of_account.clone().find(|m| &m.id == id),
                    Kind::Wake => of_account.clone().find(|m| m.role == MailboxRole::Inbox),
                    Kind::Discard(_) => of_account.clone().find(|m| m.role == MailboxRole::Trash),
                };
                found.cloned().ok_or_else(|| match &kind {
                    Kind::Done => "this account has no Archive folder".to_owned(),
                    Kind::Undone => "this account has no Inbox".to_owned(),
                    Kind::Trash => "this account has no Trash folder".to_owned(),
                    Kind::Spam => "this account has no Spam folder".to_owned(),
                    Kind::To(_) | Kind::Snooze(_) => "destination folder not found".to_owned(),
                    Kind::Wake => "this account has no Inbox".to_owned(),
                    Kind::Discard(_) => "this account has no Trash folder".to_owned(),
                })?
            };
            for m in msgs {
                if let Kind::Discard(id) = &kind {
                    if m.id != *id {
                        continue;
                    }
                    if !m.flags.draft {
                        return Err("this message is not a draft".into());
                    }
                }
                for p in &m.placements {
                    let Some(from) = mailboxes.get(&p.mailbox_id) else {
                        continue;
                    };
                    if from.id == target.id {
                        continue;
                    }
                    let take = match &kind {
                        // A snoozed thread that is marked Done leaves the snooze, too.
                        Kind::Done => {
                            matches!(from.role, MailboxRole::Inbox | MailboxRole::Snoozed)
                        }
                        Kind::Snooze(_) => from.role == MailboxRole::Inbox,
                        Kind::Wake => from.role == MailboxRole::Snoozed,
                        Kind::Undone => from.role == MailboxRole::Archive,
                        Kind::Trash => !matches!(
                            from.role,
                            MailboxRole::Trash | MailboxRole::Sent | MailboxRole::Drafts
                        ),
                        Kind::Spam => !matches!(
                            from.role,
                            MailboxRole::Spam | MailboxRole::Sent | MailboxRole::Drafts
                        ),
                        Kind::To(_) | Kind::Discard(_) => true,
                    };
                    if take {
                        steps.push(Step {
                            message_id: m.id.clone(),
                            from: from.clone(),
                            from_remote_id: p.remote_id.clone(),
                            to: target.clone(),
                        });
                    }
                }
            }
        }
        if steps.is_empty() {
            return Ok(());
        }

        // Local first: the thread leaves its old view immediately.
        let touched: Vec<String> = threads.iter().map(|(t, _, _)| t.clone()).collect();
        {
            let mut tx = self.store.begin().await.map_err(db)?;
            for st in &steps {
                move_placement(&mut tx, user_id, &st.message_id, &st.from.id, &st.to.id)
                    .await
                    .map_err(db)?;
            }
            for t in &touched {
                recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
            }
            self.clear_stale_snoozes(&mut tx, user_id, &touched, &mailboxes)
                .await?;
            tx.commit().await.map_err(db)?;
            self.store.announce().await;
        }

        // Then the provider. Steps without a remote id were never synced; nothing to tell it.
        let mut failure: Option<(usize, Failure)> = None;
        for (idx, st) in steps.iter().enumerate() {
            let Some(rid) = &st.from_remote_id else {
                continue;
            };
            let account = match self.account(&st.from.account_id).await {
                Ok(a) => a,
                Err(f) => {
                    failure = Some((idx, f));
                    break;
                }
            };
            let op = ProviderOp::Move {
                from: st.from.remote_id.clone(),
                to: st.to.remote_id.clone(),
                remote_id: rid.clone(),
            };
            let result = match s.adapter(&account).await {
                Ok(a) => a.apply(&op).await.map(|_| ()).map_err(|e| e.to_string()),
                Err(f) => Err(f),
            };
            if let Err(reason) = result {
                failure = Some((idx, reason));
                break;
            }
        }
        if let Some((first_failed, reason)) = failure {
            let mut tx = self.store.begin().await.map_err(db)?;
            for st in &steps[first_failed..] {
                restore_placement(
                    &mut tx,
                    user_id,
                    &st.message_id,
                    &st.from.id,
                    st.from_remote_id.as_deref(),
                    &st.to.id,
                )
                .await
                .map_err(db)?;
            }
            for t in &touched {
                recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
            self.store.announce().await;
            let moved = first_failed;
            return Err(if moved > 0 {
                format!("{reason} ({moved} of {} messages were moved)", steps.len())
            } else {
                reason
            });
        }
        Ok(())
    }

    async fn set_setting(
        &self,
        user_id: &str,
        key: &str,
        value: &serde_json::Value,
    ) -> Result<(), Failure> {
        if key.is_empty()
            || key.len() > 100
            || !key
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
        {
            return Err("invalid setting key".into());
        }
        if value.to_string().len() > 64 * 1024 {
            return Err("setting value is too large".into());
        }
        let mut tx = self.store.begin().await.map_err(db)?;
        if value.is_null() {
            clear_setting(&mut tx, user_id, key).await.map_err(db)?;
        } else {
            set_setting(&mut tx, user_id, key, value, now_ms())
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Adds and removes labels. Labels are mailboxes of the same account: providers with real
    /// labels (Gmail) tag the message, folder providers keep a copy per label.
    pub(crate) async fn label(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_ids: &[mael_proto::ThreadId],
        add: &[mael_proto::MailboxId],
        remove: &[mael_proto::MailboxId],
    ) -> Result<(), Failure> {
        let threads = self.load_threads(user_id, thread_ids).await?;
        let threads = self
            .refresh_pending(s, user_id, thread_ids, threads)
            .await?;
        let mailboxes = self.mailbox_map(&threads).await?;
        for id in add.iter().chain(remove) {
            let Some(mb) = mailboxes.get(id.as_str()) else {
                // The map only holds mailboxes of the accounts involved.
                return Err("label not found for this account".into());
            };
            if matches!(
                mb.role,
                MailboxRole::Inbox
                    | MailboxRole::Sent
                    | MailboxRole::Drafts
                    | MailboxRole::Trash
                    | MailboxRole::Spam
                    | MailboxRole::Archive
            ) {
                return Err(format!("{} is not a label", mb.name));
            }
        }
        enum Change {
            Add {
                msg: String,
                to: MailboxRecord,
                from: MailboxRecord,
                remote_id: String,
            },
            Remove {
                msg: String,
                mailbox: MailboxRecord,
                remote_id: String,
            },
        }
        let mut changes: Vec<Change> = Vec::new();
        for (_, account_id, msgs) in &threads {
            for m in msgs.iter().filter(|m| !m.flags.draft) {
                let placed: HashSet<&str> =
                    m.placements.iter().map(|p| p.mailbox_id.as_str()).collect();
                for id in add {
                    let to = &mailboxes[id.as_str()];
                    if &to.account_id != account_id {
                        return Err("label belongs to another account".into());
                    }
                    if placed.contains(id.as_str()) {
                        continue;
                    }
                    let Some((from, rid)) = m.placements.iter().find_map(|p| {
                        p.remote_id
                            .clone()
                            .and_then(|r| mailboxes.get(&p.mailbox_id).map(|mb| (mb.clone(), r)))
                    }) else {
                        continue;
                    };
                    changes.push(Change::Add {
                        msg: m.id.clone(),
                        to: to.clone(),
                        from,
                        remote_id: rid,
                    });
                }
                for id in remove {
                    let mb = &mailboxes[id.as_str()];
                    if &mb.account_id != account_id {
                        return Err("label belongs to another account".into());
                    }
                    let Some(p) = m.placements.iter().find(|p| p.mailbox_id == id.as_str()) else {
                        continue;
                    };
                    if m.placements.len() < 2 {
                        continue;
                    }
                    changes.push(Change::Remove {
                        msg: m.id.clone(),
                        mailbox: mb.clone(),
                        remote_id: p.remote_id.clone().unwrap_or_default(),
                    });
                }
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        {
            let mut tx = self.store.begin().await.map_err(db)?;
            for c in &changes {
                match c {
                    Change::Add { msg, to, .. } => {
                        add_placement(&mut tx, user_id, msg, &to.id, None).await
                    }
                    Change::Remove { msg, mailbox, .. } => {
                        remove_placement(&mut tx, user_id, msg, &mailbox.id)
                            .await
                            .map(|_| ())
                    }
                }
                .map_err(db)?;
            }
            for (t, _, _) in &threads {
                recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
            self.store.announce().await;
        }
        let mut failure: Option<(usize, Failure)> = None;
        for (idx, c) in changes.iter().enumerate() {
            let (account_id, op) = match c {
                Change::Add {
                    to,
                    from,
                    remote_id,
                    ..
                } => (
                    to.account_id.clone(),
                    ProviderOp::Copy {
                        from: from.remote_id.clone(),
                        to: to.remote_id.clone(),
                        remote_id: remote_id.clone(),
                    },
                ),
                Change::Remove {
                    mailbox, remote_id, ..
                } => {
                    if remote_id.is_empty() {
                        continue;
                    }
                    (
                        mailbox.account_id.clone(),
                        ProviderOp::Delete {
                            mailbox: mailbox.remote_id.clone(),
                            remote_id: remote_id.clone(),
                        },
                    )
                }
            };
            let account = match self.account(&account_id).await {
                Ok(a) => a,
                Err(f) => {
                    failure = Some((idx, f));
                    break;
                }
            };
            let result = match s.adapter(&account).await {
                Ok(a) => a.apply(&op).await.map(|_| ()).map_err(|e| e.to_string()),
                Err(f) => Err(f),
            };
            if let Err(reason) = result {
                failure = Some((idx, reason));
                break;
            }
        }
        if let Some((first_failed, reason)) = failure {
            let mut tx = self.store.begin().await.map_err(db)?;
            for c in &changes[first_failed..] {
                match c {
                    Change::Add { msg, to, .. } => remove_placement(&mut tx, user_id, msg, &to.id)
                        .await
                        .map(|_| ()),
                    Change::Remove {
                        msg,
                        mailbox,
                        remote_id,
                    } => {
                        add_placement(
                            &mut tx,
                            user_id,
                            msg,
                            &mailbox.id,
                            Some(remote_id)
                                .filter(|r| !r.is_empty())
                                .map(String::as_str),
                        )
                        .await
                    }
                }
                .map_err(db)?;
            }
            for (t, _, _) in &threads {
                recompute_thread(&mut tx, user_id, t).await.map_err(db)?;
            }
            tx.commit().await.map_err(db)?;
            self.store.announce().await;
            return Err(reason);
        }
        Ok(())
    }

    async fn save_draft(&self, user_id: &str, draft: &Draft) -> Result<(), Failure> {
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        if outbox_for_draft(&mut conn, draft.id.as_str())
            .await
            .map_err(db)?
            .is_some()
        {
            return Err("this mail is waiting to be sent; cancel the send to edit it".into());
        }
        let identity = get_identity(&mut conn, draft.identity_id.as_str())
            .await
            .map_err(db)?
            .ok_or_else(|| "unknown sender identity".to_owned())?;
        let account = get_account(&mut conn, identity.account_id.as_str())
            .await
            .map_err(db)?
            .filter(|a| a.user_id == user_id)
            .ok_or_else(|| "unknown sender identity".to_owned())?;
        drop(conn);
        let mut tx = self.store.begin().await.map_err(db)?;
        upsert_draft(
            &mut tx,
            &DraftRecord {
                user_id: user_id.to_owned(),
                account_id: account.id,
                draft: draft.clone(),
                updated_at: now_ms(),
            },
        )
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        self.schedule_draft_mirror(user_id, draft.id.as_str()).await;
        Ok(())
    }
}

/// Why a body could not be made available.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BodyError {
    /// The message is unknown, deleted, or gone from the provider.
    #[error("message not found")]
    NotFound,
    /// The provider could not be reached or refused; the reason is safe to show.
    #[error("{0}")]
    Unavailable(String),
    /// Local storage failed.
    #[error("storage error: {0}")]
    Internal(String),
}

impl OpsEngine {
    /// Makes sure the raw body of a message is cached, fetching it from the provider if it is
    /// not (old mail beyond the background window). Does nothing when it is already there.
    pub async fn ensure_body(&self, user_id: &str, message_id: &str) -> Result<(), BodyError> {
        let internal = |e: mael_store::StoreError| BodyError::Internal(e.to_string());
        let message = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| BodyError::Internal(e.to_string()))?;
            let m = get_message(&mut conn, message_id)
                .await
                .map_err(internal)?
                .filter(|m| m.user_id == user_id)
                .ok_or(BodyError::NotFound)?;
            if crate::ingest::has_body(&mut conn, message_id)
                .await
                .map_err(internal)?
            {
                return Ok(());
            }
            m
        };
        let placement = message
            .placements
            .iter()
            .find(|p| p.remote_id.is_some())
            .ok_or_else(|| BodyError::Unavailable("message is not on the server yet".into()))?;
        let remote_id = placement.remote_id.clone().unwrap_or_default();
        let (account, mailbox) = {
            let mut conn = self
                .store
                .pool()
                .acquire()
                .await
                .map_err(|e| BodyError::Internal(e.to_string()))?;
            let account = get_account(&mut conn, &message.account_id)
                .await
                .map_err(internal)?
                .ok_or(BodyError::NotFound)?;
            let mailbox = list_mailboxes(&mut conn, &account.id)
                .await
                .map_err(internal)?
                .into_iter()
                .find(|m| m.id == placement.mailbox_id)
                .ok_or(BodyError::NotFound)?;
            (account, mailbox)
        };
        let secrets = load_account_secrets(&self.store, &self.key, &account.id)
            .await
            .map_err(BodyError::Internal)?;
        let unavailable = |e: crate::adapter::ProviderError| match e {
            crate::adapter::ProviderError::NotFound(_) => BodyError::NotFound,
            e => BodyError::Unavailable(format!("cannot fetch the message: {e}")),
        };
        let mut adapter = self
            .factory
            .create(&account, &secrets)
            .await
            .map_err(unavailable)?;
        adapter.connect().await.map_err(unavailable)?;
        let remote = crate::adapter::RemoteMailbox {
            remote_id: mailbox.remote_id.clone(),
            name: mailbox.name.clone(),
            role_hint: None,
            parent: None,
            selectable: true,
        };
        let raw = adapter
            .fetch_body(&remote, &remote_id)
            .await
            .map_err(unavailable)?;
        crate::ingest::store_body(&self.store, &self.blobs, user_id, message_id, &raw)
            .await
            .map_err(internal)
    }
}

/// What a provider search brought in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RemoteSearchReport {
    /// Messages added or refreshed on the server.
    pub imported: usize,
    /// Accounts whose provider could not be searched (offline, unsupported, rejected).
    pub failed: usize,
}

/// How long one provider may take to answer a search.
const REMOTE_SEARCH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(25);

impl OpsEngine {
    /// Asks every account's provider for matches and stores them like synced mail, so the
    /// server's own search finds them afterwards. Bodies stay at the provider until opened.
    pub async fn search_remote(
        &self,
        user_id: &str,
        query: &RemoteSearch,
        limit: usize,
    ) -> Result<RemoteSearchReport, String> {
        let mut report = RemoteSearchReport::default();
        let accounts = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            mael_store::accounts::list_accounts(&mut conn, user_id)
                .await
                .map_err(db)?
        };
        for account in accounts {
            match self.search_account(&account, query, limit).await {
                Ok(n) => report.imported += n,
                Err(e) => {
                    tracing::warn!(account = %account.id, error = %e, "provider search failed");
                    report.failed += 1;
                }
            }
        }
        Ok(report)
    }

    /// A sender's picture from the providers' address books (Gmail and Outlook accounts, in turn).
    /// Answers, including "none", are cached: pictures for a week, misses for a day.
    pub async fn avatar(
        &self,
        user_id: &str,
        email: &str,
    ) -> Result<Option<crate::adapter::RemotePhoto>, String> {
        use mael_store::avatars::{self, Cached};
        const HIT_TTL: i64 = 7 * 24 * 3600 * 1000;
        const MISS_TTL: i64 = 24 * 3600 * 1000;
        let email = email.trim().to_lowercase();
        let now = now_ms();
        {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            match avatars::get(&mut conn, user_id, &email, now - HIT_TTL)
                .await
                .map_err(db)?
            {
                Some(Cached::Photo {
                    content_type,
                    bytes,
                }) => {
                    return Ok(crate::adapter::RemotePhoto::sniff(bytes)
                        .filter(|p| p.content_type == content_type))
                }
                // A miss is believed for a day only.
                Some(Cached::None)
                    if avatars::get(&mut conn, user_id, &email, now - MISS_TTL)
                        .await
                        .map_err(db)?
                        .is_some() =>
                {
                    return Ok(None)
                }
                Some(Cached::None) => {}
                None => {}
            }
        }
        let accounts = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            mael_store::accounts::list_accounts(&mut conn, user_id)
                .await
                .map_err(db)?
        };
        let mut found = None;
        let mut asked = 0;
        let mut errors = 0;
        for account in accounts {
            if !matches!(account.provider, Provider::Gmail | Provider::Graph) {
                continue;
            }
            asked += 1;
            let secrets = match load_account_secrets(&self.store, &self.key, &account.id).await {
                Ok(s) => s,
                Err(_) => {
                    errors += 1;
                    continue;
                }
            };
            let Ok(mut adapter) = self.factory.create(&account, &secrets).await else {
                errors += 1;
                continue;
            };
            let got = tokio::time::timeout(Duration::from_secs(10), async {
                adapter.connect().await?;
                adapter.photo(&email).await
            })
            .await;
            match got {
                Ok(Ok(Some(p))) => {
                    found = Some(p);
                    break;
                }
                Ok(Ok(None)) => {}
                _ => errors += 1,
            }
        }
        // A provider that failed may know the answer: do not cache "none" for a failure.
        if found.is_some() || (asked > 0 && errors == 0) || asked == 0 {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            avatars::put(
                &mut conn,
                user_id,
                &email,
                found.as_ref().map(|p| (p.content_type, p.bytes.as_slice())),
                now,
            )
            .await
            .map_err(db)?;
        }
        Ok(found)
    }

    async fn search_account(
        &self,
        account: &AccountRecord,
        query: &RemoteSearch,
        limit: usize,
    ) -> Result<usize, String> {
        let mailboxes: Vec<MailboxRecord> = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            list_mailboxes(&mut conn, &account.id).await.map_err(db)?
        }
        .into_iter()
        // What the person deleted or marked as junk stays out unless a search names it.
        .filter(|m| {
            !matches!(
                m.role,
                MailboxRole::Trash | MailboxRole::Spam | MailboxRole::Drafts
            )
        })
        .collect();
        let within: Vec<RemoteMailbox> = mailboxes
            .iter()
            .map(|m| RemoteMailbox {
                remote_id: m.remote_id.clone(),
                name: m.name.clone(),
                role_hint: None,
                parent: None,
                selectable: true,
            })
            .collect();
        let secrets = load_account_secrets(&self.store, &self.key, &account.id).await?;
        let mut adapter = self
            .factory
            .create(account, &secrets)
            .await
            .map_err(|e| e.to_string())?;
        let found = tokio::time::timeout(REMOTE_SEARCH_TIMEOUT, async {
            adapter.connect().await?;
            adapter.search(query, &within, limit).await
        })
        .await
        .map_err(|_| "the provider took too long".to_owned())?
        .map_err(|e| e.to_string())?;
        let mut by_mailbox: HashMap<String, Vec<crate::adapter::RemoteMessage>> = HashMap::new();
        for (mailbox, m) in found {
            by_mailbox.entry(mailbox).or_default().push(m);
        }
        let mut imported = 0;
        for lm in &mailboxes {
            let Some(upserts) = by_mailbox.remove(&lm.remote_id) else {
                continue;
            };
            let ctx = IngestCtx {
                store: self.store.clone(),
                blobs: self.blobs.clone(),
                user_id: account.user_id.clone(),
                account_id: account.id.clone(),
                mailbox_id: lm.id.clone(),
                live: false,
                gatekeeper: false,
            };
            let (changed, _) = apply_delta(
                &ctx,
                MailboxDelta {
                    upserts,
                    removed: Vec::new(),
                },
            )
            .await
            .map_err(|e| e.to_string())?;
            imported += changed;
        }
        Ok(imported)
    }
}
