//! Rules: if a new message looks like this, do that to its conversation.
//!
//! Matching is a pure function ([`matches`]) so it can be tested with tables. The engine runs
//! from the sync hooks, right after a pass stored the new mail and before anything could notify
//! about it, so a rule that files or mutes a message is in effect when the message is first seen.

use mael_proto::{Action, Category, Condition, Rule, ThreadId};
use mael_store::messages::MessageRecord;
use mael_store::rules::{list_rules, MAX_RULES};
use mael_store::threads::{set_muted, ThreadRecord};

use crate::ingest::Arrival;
use crate::ops::{db, Failure, Kind, OpsEngine, Session};

/// Longest text a condition may hold.
pub const MAX_VALUE: usize = 200;
/// Most conditions or actions in one rule.
pub const MAX_PARTS: usize = 10;

fn contains(haystack: &str, needle: &str) -> bool {
    haystack
        .to_lowercase()
        .contains(&needle.trim().to_lowercase())
}

/// Whether one condition holds for a message (`category` is its conversation's category).
fn holds(c: &Condition, m: &MessageRecord, category: Category) -> bool {
    match c {
        Condition::From { value } => m.headers.from.iter().any(|a| {
            contains(&a.email, value) || a.name.as_deref().is_some_and(|n| contains(n, value))
        }),
        Condition::To { value } => m.headers.to.iter().chain(m.headers.cc.iter()).any(|a| {
            contains(&a.email, value) || a.name.as_deref().is_some_and(|n| contains(n, value))
        }),
        Condition::SubjectContains { value } => contains(&m.headers.subject, value),
        Condition::HasAttachment { value } => m.has_attachments == *value,
        Condition::Account { account_id } => m.account_id == account_id.as_str(),
        Condition::Category { category: wanted } => *wanted == category,
    }
}

/// Whether a rule matches a message. A disabled rule or one without conditions never does.
pub fn matches(rule: &Rule, m: &MessageRecord, category: Category) -> bool {
    if !rule.enabled || rule.conditions.is_empty() {
        return false;
    }
    let mut it = rule.conditions.iter().map(|c| holds(c, m, category));
    if rule.match_any {
        it.any(|b| b)
    } else {
        it.all(|b| b)
    }
}

/// Checks the shape of a rule a client sends.
pub fn validate(rule: &Rule) -> Result<(), String> {
    let name = rule.name.trim();
    if name.is_empty() || name.chars().count() > 120 {
        return Err("the name must be 1-120 characters".into());
    }
    if rule.conditions.is_empty() || rule.conditions.len() > MAX_PARTS {
        return Err("a rule needs 1-10 conditions".into());
    }
    if rule.actions.is_empty() || rule.actions.len() > MAX_PARTS {
        return Err("a rule needs 1-10 actions".into());
    }
    for c in &rule.conditions {
        let text = match c {
            Condition::From { value }
            | Condition::To { value }
            | Condition::SubjectContains { value } => Some(value),
            _ => None,
        };
        if let Some(t) = text {
            if t.trim().is_empty() || t.chars().count() > MAX_VALUE {
                return Err("conditions need some text (200 characters at most)".into());
            }
        }
    }
    let mut moves = 0;
    for a in &rule.actions {
        if matches!(a, Action::Move { .. } | Action::Done | Action::Trash) {
            moves += 1;
        }
    }
    if moves > 1 {
        return Err("a rule can file a message in one place only".into());
    }
    Ok(())
}

/// The id of the rule that remembers a category correction for a sender.
pub fn category_rule_id(email: &str) -> String {
    format!(
        "cat_{}",
        &mael_core::crypto::sha256_hex(email.to_ascii_lowercase().as_bytes())[..16]
    )
}

impl OpsEngine {
    /// Creates (or updates) the rule that mirrors a category correction.
    pub(crate) async fn put_category_rule(
        &self,
        tx: &mut mael_store::Tx,
        user_id: &str,
        email: &str,
        category: Category,
    ) -> Result<(), Failure> {
        let existing = list_rules(tx, user_id).await.map_err(db)?;
        let id = category_rule_id(email);
        let position = existing.iter().find(|r| r.id == id).map_or_else(
            || existing.iter().map(|r| r.position).max().unwrap_or(-1) + 1,
            |r| r.position,
        );
        if existing.len() >= MAX_RULES && !existing.iter().any(|r| r.id == id) {
            // Too many rules to add another; the sender override still works.
            return Ok(());
        }
        let label = serde_json::to_value(category)
            .ok()
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        mael_store::rules::put_rule(
            tx,
            user_id,
            &Rule {
                id,
                name: format!("{email} is {label}"),
                enabled: true,
                match_any: false,
                conditions: vec![Condition::From {
                    value: email.to_owned(),
                }],
                actions: vec![Action::SetCategory { category }],
                position,
                origin: Some("category".into()),
            },
        )
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Makes sure every remembered category correction has its rule (older versions kept the
    /// correction only on the sender). Safe to run at every start.
    pub async fn backfill_category_rules(&self) -> Result<(), Failure> {
        let rows: Vec<(String, String, String)> = mael_store::sqlx::query_as(
            "SELECT user_id, email, category FROM sender_policy WHERE category IS NOT NULL AND deleted = 0",
        )
        .fetch_all(self.store.pool())
        .await
        .map_err(db)?;
        if rows.is_empty() {
            return Ok(());
        }
        let mut tx = self.store.begin().await.map_err(db)?;
        for (user, email, category) in rows {
            let Ok(category) =
                serde_json::from_value::<Category>(serde_json::Value::String(category))
            else {
                continue;
            };
            let id = category_rule_id(&email);
            let have: Option<i64> =
                mael_store::sqlx::query_scalar("SELECT 1 FROM rule WHERE id = ?1")
                    .bind(&id)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            if have.is_none() {
                self.put_category_rule(&mut tx, &user, &email, category)
                    .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }

    /// Applies the rules to mail that just arrived in an account's inbox.
    pub(crate) async fn apply_rules(
        &self,
        user_id: &str,
        arrivals: &[Arrival],
    ) -> Result<(), Failure> {
        let rules = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            list_rules(&mut conn, user_id).await.map_err(db)?
        };
        if rules.iter().all(|r| !r.enabled) {
            return Ok(());
        }
        let mut session = Session::new(self);
        for a in arrivals {
            let (msg, thread) = {
                let mut conn = self.store.pool().acquire().await.map_err(db)?;
                let m = mael_store::messages::get_message(&mut conn, &a.message_id)
                    .await
                    .map_err(db)?;
                let t = mael_store::threads::get_thread(&mut conn, &a.thread_id)
                    .await
                    .map_err(db)?;
                (m, t)
            };
            let (Some(msg), Some(thread)) = (msg, thread) else {
                continue;
            };
            // Mail held back by the Gatekeeper is not filed until it is accepted.
            if thread.screened || msg.flags.draft {
                continue;
            }
            for rule in rules.iter().filter(|r| matches(r, &msg, thread.category)) {
                for action in &rule.actions {
                    if let Err(reason) = self
                        .run_action(&mut session, user_id, &thread, action)
                        .await
                    {
                        tracing::warn!(rule = %rule.id, %reason, "a rule action failed");
                    }
                }
            }
        }
        Ok(())
    }

    async fn run_action(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread: &ThreadRecord,
        action: &Action,
    ) -> Result<(), Failure> {
        let ids = [ThreadId::new(&thread.id)];
        match action {
            Action::Done => self.move_threads(s, user_id, &ids, Kind::Done).await,
            Action::Trash => self.move_threads(s, user_id, &ids, Kind::Trash).await,
            Action::MarkRead => self.set_flags(s, user_id, &ids, |f| f.seen = true).await,
            Action::Move { mailbox_id } => {
                self.move_threads(s, user_id, &ids, Kind::To(mailbox_id.as_str().to_owned()))
                    .await
            }
            Action::Label { mailbox_id } => {
                self.label(s, user_id, &ids, std::slice::from_ref(mailbox_id), &[])
                    .await
            }
            Action::SetCategory { category } => {
                self.set_category(user_id, &ids, *category, false).await
            }
            Action::Mute => {
                let mut tx = self.store.begin().await.map_err(db)?;
                set_muted(&mut tx, user_id, &thread.id, true)
                    .await
                    .map_err(db)?;
                tx.commit().await.map_err(db)?;
                self.store.announce().await;
                Ok(())
            }
        }
    }

    /// How many of the 200 newest inbox conversations a rule would match (the rule's own
    /// enabled flag is ignored, so a draft rule can be tried).
    pub async fn count_rule_matches(&self, user_id: &str, rule: &Rule) -> Result<u32, Failure> {
        let mut probe = rule.clone();
        probe.enabled = true;
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        let threads = mael_store::threads::list_page(
            &mut conn,
            user_id,
            &mael_store::threads::View::AllInboxes,
            None,
            200,
        )
        .await
        .map_err(db)?;
        let mut n = 0;
        for t in threads {
            let msgs = mael_store::messages::list_thread_messages(&mut conn, &t.id)
                .await
                .map_err(db)?;
            if let Some(m) = msgs.iter().rev().find(|m| !m.flags.draft) {
                if matches(&probe, m, t.category) {
                    n += 1;
                }
            }
        }
        Ok(n)
    }
}
