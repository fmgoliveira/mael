//! Account profile data that changes rarely: send-as addresses, their signatures and the
//! provider's address book. Refreshed at most every few hours, never allowed to fail a sync.

use mael_proto::{IdentityPatch, Signature};
use mael_store::accounts::{import_identity, list_identities, patch_identity};
use mael_store::contacts::{rebuild, replace_provider_contacts};
use mael_store::library::{list_signatures, put_signature};
use mael_store::{new_id, Store};

use crate::adapter::{ProviderAdapter, ProviderError, RemoteIdentity};

/// How long a profile refresh stays valid.
pub const PROFILE_TTL_SECS: i64 = 6 * 3600;
/// Minimum gap between two contact rebuilds of a user.
pub const CONTACTS_DEBOUNCE_SECS: i64 = 60;

pub(crate) fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub(crate) async fn counter(store: &Store, name: &str) -> i64 {
    sqlx_value(store, name).await.unwrap_or(0)
}

async fn sqlx_value(store: &Store, name: &str) -> Option<i64> {
    mael_store::sqlx::query_scalar("SELECT value FROM counter WHERE name = ?1")
        .bind(name)
        .fetch_optional(store.pool())
        .await
        .ok()
        .flatten()
}

pub(crate) async fn set_counter(store: &Store, name: &str, value: i64) {
    let _ = mael_store::sqlx::query(
        "INSERT INTO counter (name, value) VALUES (?1, ?2)
         ON CONFLICT(name) DO UPDATE SET value = excluded.value",
    )
    .bind(name)
    .bind(value)
    .execute(store.pool())
    .await;
}

/// Imports a provider-held signature once: when the identity has no default signature yet.
async fn import_signature(
    store: &Store,
    user_id: &str,
    account_id: &str,
    ri: &RemoteIdentity,
) -> Result<(), mael_store::StoreError> {
    let Some(html) = ri
        .signature_html
        .as_deref()
        .filter(|h| !h.trim().is_empty())
    else {
        return Ok(());
    };
    let mut tx = store.begin().await?;
    let ids = list_identities(&mut tx, account_id).await?;
    let Some(identity) = ids.iter().find(|i| i.email.eq_ignore_ascii_case(&ri.email)) else {
        return Ok(());
    };
    if identity.signature_new.is_some() || identity.signature_reply.is_some() {
        return Ok(());
    }
    let name = format!("{} ({})", ri.email, "imported");
    let exists = list_signatures(&mut tx, user_id)
        .await?
        .into_iter()
        .any(|s| s.name == name);
    if exists {
        return Ok(());
    }
    let sig = Signature {
        id: new_id(),
        name,
        html: html.to_owned(),
    };
    put_signature(&mut tx, user_id, &sig).await?;
    patch_identity(
        &mut tx,
        user_id,
        identity.id.as_str(),
        &IdentityPatch {
            signature_new: Some(sig.id.clone()),
            signature_reply: Some(sig.id),
            hidden: None,
            ..Default::default()
        },
    )
    .await?;
    tx.commit().await?;
    Ok(())
}

/// Refreshes send-as addresses and the address book when the last refresh is old.
pub async fn refresh_profile(
    adapter: &mut dyn ProviderAdapter,
    store: &Store,
    user_id: &str,
    account_id: &str,
) {
    let key = format!("profile:{account_id}");
    if now_secs() - counter(store, &key).await < PROFILE_TTL_SECS {
        return;
    }
    match adapter.identities().await {
        Ok(list) => {
            for ri in &list {
                if !ri.primary {
                    let res = async {
                        let mut tx = store.begin().await?;
                        import_identity(&mut tx, user_id, account_id, &ri.email, &ri.name).await?;
                        tx.commit().await?;
                        Ok::<(), mael_store::StoreError>(())
                    }
                    .await;
                    if let Err(e) = res {
                        tracing::warn!(error = %e, "could not store a send-as address");
                    }
                }
                if let Err(e) = import_signature(store, user_id, account_id, ri).await {
                    tracing::warn!(error = %e, "could not import a signature");
                }
            }
        }
        Err(ProviderError::Unsupported) => {}
        Err(e) => {
            tracing::debug!(error = %e, "send-as addresses unavailable");
            return;
        }
    }
    match adapter.contacts().await {
        Ok(list) => {
            let rows: Vec<(String, Option<String>)> =
                list.into_iter().map(|c| (c.email, c.name)).collect();
            let res = async {
                let mut tx = store.begin().await?;
                replace_provider_contacts(&mut tx, user_id, account_id, &rows).await?;
                tx.commit().await?;
                Ok::<(), mael_store::StoreError>(())
            }
            .await;
            if let Err(e) = res {
                tracing::warn!(error = %e, "could not store the address book");
            }
            // Rebuild now so the new names show up.
            refresh_contacts(store, user_id, true).await;
        }
        Err(e) => tracing::debug!(error = %e, "address book unavailable"),
    }
    set_counter(store, &key, now_secs()).await;
}

/// Recomputes the contact ranking after new mail, at most once per [`CONTACTS_DEBOUNCE_SECS`].
pub async fn refresh_contacts(store: &Store, user_id: &str, force: bool) {
    let key = format!("contacts:{user_id}");
    if !force && now_secs() - counter(store, &key).await < CONTACTS_DEBOUNCE_SECS {
        return;
    }
    let res = async {
        let mut tx = store.begin().await?;
        rebuild(&mut tx, user_id, now_secs() * 1000).await?;
        tx.commit().await?;
        Ok::<(), mael_store::StoreError>(())
    }
    .await;
    match res {
        Ok(()) => set_counter(store, &key, now_secs()).await,
        Err(e) => tracing::warn!(error = %e, "could not rebuild contacts"),
    }
}
