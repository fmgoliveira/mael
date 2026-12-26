//! Newsletter cleanup (issue #117): unsubscribe from senders and move their mail to Trash.
//!
//! Nothing here deletes mail for good: the only mailbox change is [`Kind::Trash`], which puts
//! messages in the account's Trash (Gmail label, Graph Deleted Items, IMAP Trash folder). A run
//! is idempotent: threads already in Trash are skipped, a sender Mael already left is not asked
//! again, and the "future mail" rule has a fixed id per sender.

use mael_proto::{
    Action, CleanupRequest, CleanupResponse, CleanupResult, CleanupStep, Condition, MailboxId,
    NewsletterPage, NewsletterSender, NewsletterSort, Rule, ThreadId, Timestamp, TrashedThread,
};
use mael_store::accounts::{list_accounts, list_identities};
use mael_store::senders::{
    newsletter_senders, set_unsubscribed, trashable_threads_from_sender, unsubscribed_at,
    NewsletterQuery,
};

use crate::ops::{db, now_ms, Failure, Kind, OpsEngine, Session};
use crate::unsubscribe::Left;

/// Most senders in one cleanup request.
pub const MAX_SENDERS: usize = 100;
/// Conversations moved per step (the provider is asked per chunk).
pub const CHUNK: usize = 100;
/// Most conversations one cleanup moves for one sender; run it again for the rest.
pub const MAX_THREADS_PER_SENDER: u32 = 2_000;
/// Senders per page of the list.
pub const PAGE: usize = 50;

/// The id of the rule that sends a sender's future mail to Trash.
pub fn trash_rule_id(email: &str) -> String {
    format!("cleanup:{}", email.to_ascii_lowercase())
}

/// What `GET /senders/newsletters` was asked.
#[derive(Debug, Clone, Default)]
pub struct ListRequest {
    /// Window in days; `None` is all time.
    pub window_days: Option<u32>,
    /// Only one account.
    pub account_id: Option<String>,
    /// Ordering.
    pub sort: NewsletterSort,
    /// Keep people the user writes to.
    pub include_people: bool,
    /// Offset of the first sender (the cursor).
    pub offset: usize,
}

impl OpsEngine {
    /// Subscription senders by volume and open rate, one page.
    pub async fn newsletter_page(
        &self,
        user_id: &str,
        req: &ListRequest,
    ) -> Result<NewsletterPage, Failure> {
        let now = self.scheduler.now_ms();
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let mut own = Vec::new();
        for a in list_accounts(&mut conn, user_id).await.map_err(db)? {
            own.push(a.email.clone());
            for i in list_identities(&mut conn, &a.id).await.map_err(db)? {
                own.push(i.email);
            }
        }
        let query = NewsletterQuery {
            since: req.window_days.map(|d| now - i64::from(d) * 86_400_000),
            account_id: req.account_id.clone(),
            include_people: req.include_people,
            own,
        };
        let rows = newsletter_senders(&mut conn, user_id, &query)
            .await
            .map_err(db)?;
        let mut senders: Vec<NewsletterSender> = rows
            .into_iter()
            .map(|r| {
                // Months covered: the window, or the sender's own history for "all time".
                let months = match req.window_days {
                    Some(d) => (f64::from(d) / 30.0).max(1.0),
                    None => ((now - r.first_received) as f64 / (30.0 * 86_400_000.0)).max(1.0),
                };
                let unread = r.received - r.read;
                NewsletterSender {
                    domain: r.email.rsplit('@').next().unwrap_or_default().to_owned(),
                    open_rate: if r.received > 0 {
                        r.read as f64 / r.received as f64
                    } else {
                        0.0
                    },
                    per_month: r.received as f64 / months,
                    received: r.received as u32,
                    conversations: r.conversations.max(0) as u32,
                    read: r.read as u32,
                    unread: unread.max(0) as u32,
                    last_received: Timestamp(r.last_received),
                    unsubscribed_at: r.unsubscribed_at.map(Timestamp),
                    name: r.name,
                    email: r.email,
                }
            })
            .collect();
        match req.sort {
            NewsletterSort::Volume => senders.sort_by(|a, b| {
                b.received
                    .cmp(&a.received)
                    .then_with(|| a.email.cmp(&b.email))
            }),
            NewsletterSort::OpenRate => senders.sort_by(|a, b| {
                a.open_rate
                    .total_cmp(&b.open_rate)
                    .then_with(|| b.received.cmp(&a.received))
                    .then_with(|| a.email.cmp(&b.email))
            }),
            NewsletterSort::LastReceived => senders.sort_by(|a, b| {
                b.last_received
                    .cmp(&a.last_received)
                    .then_with(|| a.email.cmp(&b.email))
            }),
        }
        let total = senders.len();
        let page: Vec<_> = senders.into_iter().skip(req.offset).take(PAGE).collect();
        let next = req.offset + page.len();
        Ok(NewsletterPage {
            senders: page,
            total: total as u32,
            next_cursor: (next < total).then(|| next.to_string()),
        })
    }

    /// Unsubscribes from and/or moves to Trash the mail of the chosen senders. One sender
    /// failing never stops the others; each gets its own result.
    pub async fn cleanup_senders(
        &self,
        user_id: &str,
        req: &CleanupRequest,
    ) -> Result<CleanupResponse, Failure> {
        if req.senders.is_empty() || req.senders.len() > MAX_SENDERS {
            return Err(format!("choose between 1 and {MAX_SENDERS} senders"));
        }
        if !req.unsubscribe && !req.trash && !req.trash_future {
            return Err("choose what to do with the senders".into());
        }
        let mut seen = std::collections::HashSet::new();
        let mut session = Session::new(self);
        let mut results = Vec::new();
        for raw in &req.senders {
            let email = raw.trim().to_ascii_lowercase();
            if email.is_empty() || email.len() > 320 || !email.contains('@') {
                return Err("a sender has no valid address".into());
            }
            if !seen.insert(email.clone()) {
                continue;
            }
            results.push(self.cleanup_one(&mut session, user_id, &email, req).await);
        }
        self.store.announce().await;
        Ok(CleanupResponse { results })
    }

    async fn cleanup_one(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        email: &str,
        req: &CleanupRequest,
    ) -> CleanupResult {
        let mut out = CleanupResult {
            email: email.to_owned(),
            unsubscribe: CleanupStep::Skipped,
            page_url: None,
            reason: None,
            trashed: Vec::new(),
            rule: false,
        };
        if req.unsubscribe {
            match self.unsubscribe_sender(s, user_id, email).await {
                Ok((step, url)) => {
                    out.unsubscribe = step;
                    out.page_url = url;
                }
                Err(reason) => {
                    out.unsubscribe = CleanupStep::Failed;
                    out.reason = Some(reason);
                }
            }
        }
        if req.trash {
            match self.trash_sender(s, user_id, email).await {
                Ok(t) => out.trashed = t,
                Err(reason) => out.reason = Some(reason),
            }
        }
        if req.trash_future {
            match self.put_trash_rule(user_id, email).await {
                Ok(()) => out.rule = true,
                Err(reason) => out.reason = Some(reason),
            }
        }
        out
    }

    async fn unsubscribe_sender(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        email: &str,
    ) -> Result<(CleanupStep, Option<String>), Failure> {
        let (already, thread) = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            let already = unsubscribed_at(&mut conn, user_id, email)
                .await
                .map_err(db)?
                .is_some();
            let thread = mael_store::senders::threads_from_sender(&mut conn, user_id, email, 1)
                .await
                .map_err(db)?
                .pop();
            (already, thread)
        };
        if already {
            return Ok((CleanupStep::Already, None));
        }
        let thread = thread.ok_or_else(|| "no mail from this sender".to_owned())?;
        let (left, _) = self.leave_list(s, user_id, &ThreadId::new(thread)).await?;
        match left {
            Left::Page(url) => Ok((CleanupStep::Page, Some(url))),
            Left::Done => {
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                set_unsubscribed(&mut conn, user_id, email, now_ms())
                    .await
                    .map_err(db)?;
                Ok((CleanupStep::Done, None))
            }
        }
    }

    /// Moves a sender's conversations to Trash in chunks. Returns what moved, with the labels
    /// each had so an undo can restore them.
    async fn trash_sender(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        email: &str,
    ) -> Result<Vec<TrashedThread>, Failure> {
        let found = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            trashable_threads_from_sender(&mut conn, user_id, email, MAX_THREADS_PER_SENDER)
                .await
                .map_err(db)?
        };
        let mut moved = Vec::new();
        for chunk in found.chunks(CHUNK) {
            let ids: Vec<ThreadId> = chunk.iter().map(|(id, _)| ThreadId::new(id)).collect();
            self.move_threads(s, user_id, &ids, Kind::Trash).await?;
            for (id, labels) in chunk {
                let labels: Vec<String> = serde_json::from_str(labels).unwrap_or_default();
                moved.push(TrashedThread {
                    id: ThreadId::new(id),
                    labels: labels.iter().map(MailboxId::new).collect(),
                });
            }
        }
        Ok(moved)
    }

    /// Future mail from the sender goes to Trash: a rule, like any other, that can be edited or
    /// removed in Settings → Rules.
    async fn put_trash_rule(&self, user_id: &str, email: &str) -> Result<(), Failure> {
        let mut tx = self.store.begin().await.map_err(db)?;
        let existing = mael_store::rules::list_rules(&mut tx, user_id)
            .await
            .map_err(db)?;
        let id = trash_rule_id(email);
        if existing.iter().any(|r| r.id == id) {
            return Ok(());
        }
        if existing.len() >= mael_store::rules::MAX_RULES {
            return Err("there are too many rules to add another".into());
        }
        let position = existing.iter().map(|r| r.position).max().unwrap_or(-1) + 1;
        mael_store::rules::put_rule(
            &mut tx,
            user_id,
            &Rule {
                id,
                name: format!("Trash mail from {email}"),
                enabled: true,
                match_any: false,
                conditions: vec![Condition::From {
                    value: email.to_owned(),
                }],
                actions: vec![Action::Trash],
                position,
                origin: Some("cleanup".into()),
            },
        )
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
