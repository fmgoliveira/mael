//! The `create_label` operation: a new label (or folder, on providers without labels).

use mael_proto::MailboxRole;
use mael_store::mailboxes::{list_mailboxes, upsert_mailbox, MailboxRecord};

use crate::adapter::ProviderOp;
use crate::ops::{db, Failure, OpsEngine, Session};

/// Longest label name accepted.
const MAX_NAME: usize = 100;

/// Why a label name is refused, or `None` when it is fine. Providers disagree about nesting
/// separators, so `/` and `\` are not allowed; nesting is for the provider's own tools.
pub fn name_problem(name: &str) -> Option<&'static str> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Some("the label needs a name");
    }
    if trimmed != name {
        return Some("the name cannot start or end with a space");
    }
    if name.chars().count() > MAX_NAME {
        return Some("the name is longer than 100 characters");
    }
    if name
        .chars()
        .any(|c| c.is_control() || c == '/' || c == '\\')
    {
        return Some("the name cannot contain / or \\ or control characters");
    }
    None
}

impl OpsEngine {
    /// Creates the label at the provider, then the local mailbox row with the client's id.
    pub(crate) async fn create_label(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        id: &str,
        account_id: &str,
        name: &str,
    ) -> Result<(), Failure> {
        if let Some(problem) = name_problem(name) {
            return Err(problem.to_owned());
        }
        if id.is_empty() {
            return Err("the label needs an id".into());
        }
        let account = self.account(account_id).await?;
        if account.user_id != user_id {
            return Err("account not found".into());
        }
        {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            let existing = list_mailboxes(&mut conn, account_id).await.map_err(db)?;
            if existing.iter().any(|m| m.id == id) {
                // The same operation again (a retry): done.
                return Ok(());
            }
            let lower = name.to_lowercase();
            if existing.iter().any(|m| m.name.to_lowercase() == lower) {
                return Err(format!("a label or folder named {name} already exists"));
            }
        }
        let outcome = s
            .adapter_for(&account)
            .await?
            .apply(&ProviderOp::CreateMailbox {
                name: name.to_owned(),
            })
            .await
            .map_err(|e| format!("could not create the label: {e}"))?;
        let remote_id = outcome
            .new_remote_id
            .ok_or_else(|| "the provider did not say where the label is".to_owned())?;
        let mut tx = self.store.begin().await.map_err(db)?;
        // A sync that ran meanwhile may already know the new mailbox: keep its row.
        let known: Option<String> = mael_store::sqlx::query_scalar(
            "SELECT id FROM mailbox WHERE account_id = ?1 AND remote_id = ?2 AND deleted = 0",
        )
        .bind(account_id)
        .bind(&remote_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if known.is_none() {
            upsert_mailbox(
                &mut tx,
                &MailboxRecord {
                    id: id.to_owned(),
                    user_id: user_id.to_owned(),
                    account_id: account_id.to_owned(),
                    name: name.to_owned(),
                    role: MailboxRole::Custom,
                    parent_id: None,
                    remote_id,
                    cursor: None,
                    unread_count: 0,
                    total_count: 0,
                },
            )
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.store.announce().await;
        Ok(())
    }
}
