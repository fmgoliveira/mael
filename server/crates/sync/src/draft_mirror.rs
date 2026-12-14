//! Two-way draft sync: a Mael draft is mirrored into the provider's Drafts folder, so it shows
//! up in Gmail, Outlook or any IMAP client, and a draft discarded or changed there is not left
//! behind in Mael.
//!
//! * Each save schedules a `draft_mirror` job a few seconds later (jobs with the same key
//!   replace each other, so typing does not hit the provider once per keystroke).
//! * The job stores a fresh copy with a fixed `Message-ID` (`mael-draft-<id>@domain`) and then
//!   purges the previous copy. The copy is linked to the draft by its provider id.
//! * Ingest never stores a draft's own copy as a message (that would show the draft twice,
//!   see `mael_store::drafts::claim_mirror`). When the provider reports the copy gone, or
//!   replaced by something this server did not write (the draft was edited in another app),
//!   the Mael draft goes away; the edited version is then an ordinary provider draft in the
//!   thread and the Drafts view, which can be edited or discarded as before.
//! * Deleting or sending a draft purges its copy.

use std::time::Duration;

use async_trait::async_trait;
use mael_core::scheduler::{JobHandler, JobOutcome};
use mael_proto::MailboxRole;
use mael_store::accounts::{get_account, get_identity};
use mael_store::drafts::{
    finish_repair, get_draft, get_mirror, mirror_copies, pending_repairs, set_mirror,
    unmirrored_drafts, DraftMirror,
};
use mael_store::jobs::JobRecord;
use mael_store::mailboxes::{get_mailbox, list_mailboxes, set_mailbox_cursor};

use crate::adapter::{ProviderError, ProviderOp};
use crate::ingest::{clear_mailbox, drop_stored_copy};
use crate::ops::{db, Failure, OpsEngine, Session};

/// Job kind of draft mirroring.
pub const DRAFT_MIRROR_JOB: &str = "draft_mirror";

/// How long a draft must rest before it is copied to the provider.
const MIRROR_DELAY: Duration = Duration::from_secs(12);

/// Prefix of the `Message-ID` of a draft's copy.
pub const MIRROR_ID_PREFIX: &str = "mael-draft-";

/// The draft a `Message-ID` (no brackets) names as its copy, if it is one.
pub fn mirror_draft_id(message_id: &str) -> Option<&str> {
    let rest = message_id.strip_prefix(MIRROR_ID_PREFIX)?;
    let id = rest.split('@').next().filter(|s| !s.is_empty())?;
    Some(id)
}

fn retry(reason: &str, after: Option<Duration>) -> JobOutcome {
    JobOutcome::Retry {
        reason: reason.to_owned(),
        after,
    }
}

impl OpsEngine {
    /// Schedules the copy of a draft to be refreshed (or removed, when the draft is gone).
    pub async fn schedule_draft_mirror(&self, user_id: &str, draft_id: &str) {
        // Nothing to do for an account without a Drafts folder (and no copy to take back).
        let useless = async {
            let mut conn = self.store.pool().acquire().await.ok()?;
            let m = get_mirror(&mut conn, draft_id).await.ok()??;
            if m.remote_id.is_some() {
                return Some(false);
            }
            let boxes = list_mailboxes(&mut conn, &m.account_id).await.ok()?;
            Some(!boxes.iter().any(|b| b.role == MailboxRole::Drafts))
        }
        .await;
        if useless == Some(true) {
            return;
        }
        let at = self.scheduler.now_ms() + MIRROR_DELAY.as_millis() as i64;
        if let Err(e) = self
            .scheduler
            .schedule(
                user_id,
                DRAFT_MIRROR_JOB,
                draft_id,
                at,
                &serde_json::json!({}),
            )
            .await
        {
            tracing::warn!(error = %e, "could not schedule a draft copy");
        }
    }

    /// Queues the jobs that bring drafts saved before this feature (or while the server was
    /// down) in line with the provider. Cheap; call at start-up.
    pub async fn recover_draft_mirrors(&self) -> Result<usize, Failure> {
        let rows = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            unmirrored_drafts(&mut conn).await.map_err(db)?
        };
        let n = rows.len();
        for (id, user) in rows {
            self.schedule_draft_mirror(&user, &id).await;
        }
        Ok(n)
    }

    /// Drops draft copies that were stored as messages, and runs the one-off clean-up of
    /// Drafts folders (`resync_drafts`, see migration `0016_repair_task`): every Drafts folder
    /// is synced again from scratch, so copies of drafts sent or replaced earlier, which Gmail
    /// had given a Message-ID of its own, leave their conversations. Call at start-up.
    pub async fn repair_draft_copies(&self) -> Result<usize, Failure> {
        let copies = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            mirror_copies(&mut conn).await.map_err(db)?
        };
        let mut dropped = 0;
        for (user, mailbox, remote) in copies {
            if drop_stored_copy(&self.store, &user, &mailbox, &remote)
                .await
                .map_err(db)?
            {
                dropped += 1;
            }
        }
        let pending = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            pending_repairs(&mut conn).await.map_err(db)?
        };
        if pending.iter().any(|r| r == "resync_drafts") {
            let boxes: Vec<(String, String)> = {
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                mael_store::sqlx::query_as(
                    "SELECT id, user_id FROM mailbox WHERE role = 'drafts' AND deleted = 0",
                )
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?
            };
            for (mailbox, user) in boxes {
                clear_mailbox(&self.store, &user, &mailbox)
                    .await
                    .map_err(db)?;
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                set_mailbox_cursor(&mut conn, &mailbox, None)
                    .await
                    .map_err(db)?;
            }
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            finish_repair(&mut conn, "resync_drafts")
                .await
                .map_err(db)?;
        }
        Ok(dropped)
    }

    /// Brings the provider's copy of one draft up to date. Called by the scheduler.
    pub async fn run_draft_mirror_job(&self, draft_id: &str) -> JobOutcome {
        match self.mirror_draft(draft_id).await {
            Ok(outcome) => outcome,
            Err(MirrorError::Transient(r)) => retry(&r, None),
            Err(MirrorError::Final(r)) => {
                tracing::warn!(reason = %r, "a draft could not be copied to its provider");
                JobOutcome::Done
            }
        }
    }

    async fn mirror_draft(&self, draft_id: &str) -> Result<JobOutcome, MirrorError> {
        let (mirror, rec) = {
            let mut conn = self.store.pool().acquire().await.map_err(trans)?;
            let Some(mirror) = get_mirror(&mut conn, draft_id).await.map_err(trans)? else {
                return Ok(JobOutcome::Done);
            };
            let rec = if mirror.deleted {
                None
            } else {
                get_draft(&mut conn, draft_id).await.map_err(trans)?
            };
            (mirror, rec)
        };
        let account = {
            let mut conn = self.store.pool().acquire().await.map_err(trans)?;
            get_account(&mut conn, &mirror.account_id)
                .await
                .map_err(trans)?
        };
        let Some(account) = account else {
            return Ok(JobOutcome::Done);
        };
        let mut session = Session::new(self);

        // The old copy, wherever it is.
        let old = match (&mirror.mailbox_id, &mirror.remote_id) {
            (Some(m), Some(r)) => {
                let mut conn = self.store.pool().acquire().await.map_err(trans)?;
                get_mailbox(&mut conn, m)
                    .await
                    .map_err(trans)?
                    .map(|mb| (mb.remote_id, r.clone()))
            }
            _ => None,
        };

        let Some(rec) = rec else {
            // Deleted or sent: its copy goes.
            if let Some((mailbox, remote_id)) = old {
                let adapter = session.open(&account).await.map_err(open_err)?;
                purge(adapter, &mailbox, &remote_id).await?;
            }
            let mut tx = self.store.begin().await.map_err(trans)?;
            set_mirror(&mut tx, draft_id, "", None, None, None)
                .await
                .map_err(trans)?;
            tx.commit().await.map_err(trans)?;
            return Ok(JobOutcome::Done);
        };

        if mirror.state == "linked" && mirror.rev == rec.updated_at {
            return Ok(JobOutcome::Done);
        }
        if mirror.state == "unlinked" {
            // Stored earlier but the provider did not say where; the next sync finds it. Wait
            // for that instead of leaving a second copy behind.
            self.request_sync(&account.id);
            return Ok(retry(
                "waiting for the copy to be seen",
                Some(Duration::from_secs(30)),
            ));
        }
        let drafts_box = {
            let mut conn = self.store.pool().acquire().await.map_err(trans)?;
            list_mailboxes(&mut conn, &account.id)
                .await
                .map_err(trans)?
                .into_iter()
                .find(|m| m.role == MailboxRole::Drafts)
        };
        let Some(drafts_box) = drafts_box else {
            let mut tx = self.store.begin().await.map_err(trans)?;
            set_mirror(&mut tx, draft_id, "none", None, None, None)
                .await
                .map_err(trans)?;
            tx.commit().await.map_err(trans)?;
            return Ok(JobOutcome::Done);
        };

        let domain = {
            let mut conn = self.store.pool().acquire().await.map_err(trans)?;
            get_identity(&mut conn, rec.draft.identity_id.as_str())
                .await
                .map_err(trans)?
                .map(|i| i.email.rsplit('@').next().unwrap_or("localhost").to_owned())
                .unwrap_or_else(|| "localhost".to_owned())
        };
        let message_id = format!("{MIRROR_ID_PREFIX}{draft_id}@{domain}");
        let out = self
            .build_outgoing_as(&rec, &message_id, rec.updated_at, true)
            .await
            .map_err(MirrorError::Final)?;

        // From here the copy may appear in a sync before this job has written its id down.
        {
            let mut tx = self.store.begin().await.map_err(trans)?;
            set_mirror(
                &mut tx,
                draft_id,
                "appending",
                mirror.mailbox_id.as_deref(),
                mirror.remote_id.as_deref(),
                None,
            )
            .await
            .map_err(trans)?;
            tx.commit().await.map_err(trans)?;
        }
        let adapter = session.open(&account).await.map_err(open_err)?;
        let appended = adapter
            .apply(&ProviderOp::Append {
                mailbox: drafts_box.remote_id.clone(),
                raw: out.raw,
                seen: true,
                draft: true,
            })
            .await;
        let new_id = match appended {
            Ok(o) => o.new_remote_id,
            Err(e) => {
                let mut tx = self.store.begin().await.map_err(trans)?;
                let state = if mirror.state == "linked" {
                    "linked"
                } else {
                    ""
                };
                set_mirror(
                    &mut tx,
                    draft_id,
                    state,
                    mirror.mailbox_id.as_deref(),
                    mirror.remote_id.as_deref(),
                    None,
                )
                .await
                .map_err(trans)?;
                tx.commit().await.map_err(trans)?;
                return Err(provider_err(e));
            }
        };
        // Link the new copy (a sync may have done so already) and forget the old one.
        let linked = {
            let mut tx = self.store.begin().await.map_err(trans)?;
            let now = get_mirror(&mut tx, draft_id).await.map_err(trans)?;
            let linked_by_sync = now.as_ref().is_some_and(|m| {
                m.state == "linked" && m.remote_id.is_some() && m.remote_id != mirror.remote_id
            });
            match (&new_id, linked_by_sync) {
                (_, true) => {
                    let m = now.as_ref().expect("checked above");
                    set_mirror(
                        &mut tx,
                        draft_id,
                        "linked",
                        m.mailbox_id.as_deref(),
                        m.remote_id.as_deref(),
                        Some(rec.updated_at),
                    )
                    .await
                }
                (Some(id), false) => {
                    set_mirror(
                        &mut tx,
                        draft_id,
                        "linked",
                        Some(&drafts_box.id),
                        Some(id),
                        Some(rec.updated_at),
                    )
                    .await
                }
                (None, false) => {
                    set_mirror(
                        &mut tx,
                        draft_id,
                        "unlinked",
                        Some(&drafts_box.id),
                        None,
                        Some(rec.updated_at),
                    )
                    .await
                }
            }
            .map_err(trans)?;
            let linked = get_mirror(&mut tx, draft_id).await.map_err(trans)?;
            tx.commit().await.map_err(trans)?;
            linked
        };
        // A sync that ran before the link may have stored the copy as a message.
        if let Some(DraftMirror {
            mailbox_id: Some(mb),
            remote_id: Some(rid),
            ..
        }) = &linked
        {
            drop_stored_copy(&self.store, &mirror.user_id, mb, rid)
                .await
                .map_err(trans)?;
        }
        if new_id.is_none() {
            self.request_sync(&account.id);
        }
        if let Some((mailbox, remote_id)) = old {
            let adapter = session.open(&account).await.map_err(open_err)?;
            if let Err(e) = purge(adapter, &mailbox, &remote_id).await {
                tracing::warn!(error = %match e { MirrorError::Transient(r) | MirrorError::Final(r) => r }, "the previous copy of a draft could not be removed");
            }
        }
        // Edited while this ran: go again (a replaced job would be deleted when this one ends).
        let latest = {
            let mut conn = self.store.pool().acquire().await.map_err(trans)?;
            get_draft(&mut conn, draft_id).await.map_err(trans)?
        };
        if latest.is_some_and(|d| d.updated_at != rec.updated_at) {
            return Ok(retry("edited meanwhile", Some(MIRROR_DELAY)));
        }
        Ok(JobOutcome::Done)
    }
}

enum MirrorError {
    Transient(String),
    Final(String),
}

fn trans(e: impl std::fmt::Display) -> MirrorError {
    MirrorError::Transient(e.to_string())
}

fn open_err(e: crate::ops::OpenError) -> MirrorError {
    if e.transient {
        MirrorError::Transient(e.message)
    } else {
        MirrorError::Final(e.message)
    }
}

fn provider_err(e: ProviderError) -> MirrorError {
    if e.is_transient() {
        MirrorError::Transient(e.to_string())
    } else {
        MirrorError::Final(e.to_string())
    }
}

/// Removes a copy; one that is already gone is fine.
async fn purge(
    adapter: &mut dyn crate::adapter::ProviderAdapter,
    mailbox: &str,
    remote_id: &str,
) -> Result<(), MirrorError> {
    match adapter
        .apply(&ProviderOp::Purge {
            mailbox: mailbox.to_owned(),
            remote_id: remote_id.to_owned(),
        })
        .await
    {
        Ok(_) | Err(ProviderError::NotFound(_)) => Ok(()),
        Err(e) => Err(provider_err(e)),
    }
}

/// Runs draft copies for the scheduler.
pub struct DraftMirrorJobs(pub OpsEngine);

#[async_trait]
impl JobHandler for DraftMirrorJobs {
    async fn run(&self, job: &JobRecord) -> JobOutcome {
        self.0.run_draft_mirror_job(&job.key).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_draft_id_of_a_copy() {
        assert_eq!(
            mirror_draft_id("mael-draft-abc123@example.com"),
            Some("abc123")
        );
        assert_eq!(mirror_draft_id("other@example.com"), None);
        assert_eq!(mirror_draft_id("mael-draft-@example.com"), None);
    }
}
