//! `/api/v1/accounts`: connect, list, rename and remove mail accounts.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_core::secrets::put_secret;
use mael_proto::{
    Account, AccountId, AccountPatch, AccountStatus, ConnectionSecurity, CreateAccountRequest,
    Identity, IdentityId, ImapSettings, MailboxRole, Provider, ReorderAccountsRequest,
    TestAccountResponse,
};
use mael_store::accounts::{
    delete_account, get_account, list_accounts, set_account_order, upsert_account, upsert_identity,
    AccountRecord,
};
use mael_store::mailboxes::list_mailboxes;
use mael_store::new_id;

use super::error::ApiError;
use crate::state::AppState;

/// Secret kind holding the IMAP/SMTP password.
pub const PASSWORD_SECRET: &str = "password";

/// Routes of the accounts resource (all need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accounts", get(list).post(create))
        .route("/accounts/test", post(test))
        .route("/accounts/order", put(reorder))
        .route("/accounts/{id}", get(show).patch(patch).delete(remove))
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host == "::1" || host.starts_with("127.")
}

fn validate_color(c: u8) -> Result<(), ApiError> {
    if (1..=12).contains(&c) {
        Ok(())
    } else {
        Err(ApiError::bad_request("color must be between 1 and 12"))
    }
}

fn validate_imap(s: &ImapSettings) -> Result<(), ApiError> {
    for (label, host, port, sec) in [
        ("imap", &s.imap_host, s.imap_port, s.imap_security),
        ("smtp", &s.smtp_host, s.smtp_port, s.smtp_security),
    ] {
        if host.trim().is_empty() || host.contains(char::is_whitespace) {
            return Err(ApiError::bad_request(format!("{label} host is invalid")));
        }
        if port == 0 {
            return Err(ApiError::bad_request(format!("{label} port is invalid")));
        }
        if sec == ConnectionSecurity::Plain && !is_loopback(host) {
            return Err(ApiError::bad_request(format!(
                "{label}: unencrypted connections are only allowed to localhost"
            )));
        }
    }
    if s.username.trim().is_empty() || s.password.is_empty() {
        return Err(ApiError::bad_request("username and password are required"));
    }
    Ok(())
}

/// The first colour no account uses yet, else cycle.
pub(super) fn next_color(existing: &[AccountRecord]) -> u8 {
    (1..=12u8)
        .find(|c| existing.iter().all(|a| a.color != *c))
        .unwrap_or((existing.len() % 12) as u8 + 1)
}

fn to_proto(a: &AccountRecord) -> Account {
    a.to_proto()
}

async fn owned(state: &AppState, ctx: &AuthContext, id: &str) -> Result<AccountRecord, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    match get_account(&mut conn, id).await? {
        Some(a) if a.user_id == ctx.user_id => Ok(a),
        _ => Err(ApiError::not_found("account not found")),
    }
}

async fn list(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Account>>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    let accounts = list_accounts(&mut conn, &ctx.user_id).await?;
    Ok(Json(accounts.iter().map(to_proto).collect()))
}

async fn show(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<Json<Account>, ApiError> {
    Ok(Json(to_proto(&owned(&state, &ctx, &id).await?)))
}

async fn create(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<CreateAccountRequest>,
) -> Result<(StatusCode, Json<Account>), ApiError> {
    if req.provider != Provider::Imap {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "unsupported_provider",
            "only imap accounts can be created right now",
        ));
    }
    let name = req.name.trim().to_owned();
    // What recipients see; the label above is only for the person who owns the account.
    let sender_name = req
        .sender_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&name)
        .to_owned();
    let email = req.email.trim().to_owned();
    if name.is_empty() {
        return Err(ApiError::bad_request("name is required"));
    }
    if !email.contains('@') || email.contains(char::is_whitespace) {
        return Err(ApiError::bad_request("email is invalid"));
    }
    let imap = req
        .imap
        .ok_or_else(|| ApiError::bad_request("imap settings are required"))?;
    validate_imap(&imap)?;
    if let Some(c) = req.color {
        validate_color(c)?;
    }

    let mut tx = state.store.begin().await?;
    let existing = list_accounts(&mut tx, &ctx.user_id).await?;
    if existing
        .iter()
        .any(|a| a.email.eq_ignore_ascii_case(&email) && a.provider == Provider::Imap)
    {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "conflict",
            "this account is already connected",
        ));
    }
    let color = req.color.unwrap_or_else(|| next_color(&existing));
    let mut config = serde_json::to_value(&imap).map_err(ApiError::internal)?;
    if let Some(o) = config.as_object_mut() {
        o.remove("password");
    }
    let id = new_id();
    let rec = AccountRecord {
        id: id.clone(),
        user_id: ctx.user_id.clone(),
        name: name.clone(),
        email: email.clone(),
        provider: Provider::Imap,
        color,
        config,
        status: AccountStatus::Syncing,
        status_detail: None,
        created_at: now_ms(),
        position: 0,
    };
    upsert_account(&mut tx, &rec).await?;
    put_secret(
        &mut tx,
        &state.key,
        &ctx.user_id,
        &id,
        PASSWORD_SECRET,
        imap.password.as_bytes(),
    )
    .await
    .map_err(ApiError::internal)?;
    upsert_identity(
        &mut tx,
        &ctx.user_id,
        &Identity {
            id: IdentityId::new(new_id()),
            account_id: AccountId::new(id.clone()),
            name: sender_name,
            email,
            is_default: true,
            kind: Default::default(),
            signature_new: None,
            signature_reply: None,
            hidden: false,
        },
    )
    .await?;
    tx.commit().await?;
    state.store.announce().await;
    state.supervisor.start(&id);
    Ok((StatusCode::CREATED, Json(to_proto(&rec))))
}

/// Tries an IMAP/SMTP login without saving anything.
async fn test(
    Extension(_ctx): Extension<AuthContext>,
    Json(req): Json<CreateAccountRequest>,
) -> Result<Json<TestAccountResponse>, ApiError> {
    let imap = match (req.provider, req.imap) {
        (Provider::Imap, Some(i)) => i,
        (Provider::Imap, None) => return Err(ApiError::bad_request("imap settings are required")),
        _ => {
            return Err(ApiError::bad_request(
                "only imap accounts can be tested; Gmail and Outlook sign in through OAuth",
            ))
        }
    };
    validate_imap(&imap)?;
    let cfg = mael_imap::ImapConfig::from_settings(&imap);
    // A hung server must not hold the request forever.
    let result = tokio::time::timeout(
        std::time::Duration::from_secs(45),
        mael_imap::test_connection(cfg),
    )
    .await;
    Ok(Json(match result {
        Ok(Ok(detail)) => TestAccountResponse {
            ok: true,
            detail: Some(detail),
        },
        Ok(Err(e)) => TestAccountResponse {
            ok: false,
            detail: Some(e.to_string()),
        },
        Err(_) => TestAccountResponse {
            ok: false,
            detail: Some("the server did not answer in time".into()),
        },
    }))
}

async fn reorder(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(p): Json<ReorderAccountsRequest>,
) -> Result<Json<Vec<Account>>, ApiError> {
    let ids: Vec<String> = p.ids.iter().map(|i| i.as_str().to_owned()).collect();
    let mut tx = state.store.begin().await?;
    set_account_order(&mut tx, &ctx.user_id, &ids).await?;
    tx.commit().await?;
    let mut conn = state.store.pool().acquire().await?;
    let list = list_accounts(&mut conn, &ctx.user_id).await?;
    Ok(Json(list.iter().map(|a| a.to_proto()).collect()))
}

async fn patch(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(p): Json<AccountPatch>,
) -> Result<Json<Account>, ApiError> {
    let mut rec = owned(&state, &ctx, &id).await?;
    if let Some(name) = p.name {
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err(ApiError::bad_request("name must not be empty"));
        }
        rec.name = name;
    }
    if let Some(c) = p.color {
        validate_color(c)?;
        rec.color = c;
    }
    let mut conn = state.store.pool().acquire().await?;
    if let Some(overrides) = p.role_overrides {
        let boxes = list_mailboxes(&mut conn, &rec.id).await?;
        let mut map = mael_sync::engine::role_overrides(&rec.config);
        for o in &overrides {
            let mb = boxes
                .iter()
                .find(|m| m.id == o.mailbox_id.as_str())
                .ok_or_else(|| ApiError::bad_request("mailbox not found in this account"))?;
            match o.role {
                Some(MailboxRole::Snoozed) => {
                    return Err(ApiError::bad_request("the Snoozed role is managed by Mael"))
                }
                Some(r) => {
                    map.insert(mb.remote_id.clone(), r);
                }
                None => {
                    map.remove(&mb.remote_id);
                }
            }
        }
        let value = serde_json::to_value(&map).map_err(ApiError::internal)?;
        if let Some(o) = rec.config.as_object_mut() {
            o.insert("role_overrides".into(), value);
        }
        // Show the new role at once; the next sync keeps it because reconcile reads the overrides.
        let mut tx_boxes = boxes;
        for o in &overrides {
            if let Some(mb) = tx_boxes.iter_mut().find(|m| m.id == o.mailbox_id.as_str()) {
                if let Some(r) = o.role {
                    mb.role = r;
                    mael_store::mailboxes::upsert_mailbox(&mut conn, mb).await?;
                }
            }
        }
    }
    let changed = upsert_account(&mut conn, &rec).await?.changed();
    drop(conn);
    if changed {
        state.store.announce().await;
        state.supervisor.sync_now(&rec.id);
    }
    Ok(Json(to_proto(&rec)))
}

async fn remove(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    owned(&state, &ctx, &id).await?;
    // Stop syncing first so the task cannot write into data being removed.
    state.supervisor.stop(&id);
    let mut tx = state.store.begin().await?;
    delete_account(&mut tx, &ctx.user_id, &id).await?;
    tx.commit().await?;
    state.store.announce().await;
    Ok(StatusCode::NO_CONTENT)
}
