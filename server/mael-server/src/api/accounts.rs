//! `/api/v1/accounts`: connect, list, rename and remove mail accounts.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_core::secrets::put_secret;
use mael_proto::{
    Account, AccountId, AccountPatch, AccountStatus, ConnectionSecurity, CreateAccountRequest,
    Identity, IdentityId, ImapSettings, Provider,
};
use mael_store::accounts::{
    delete_account, get_account, list_accounts, upsert_account, upsert_identity, AccountRecord,
};
use mael_store::new_id;

use super::error::ApiError;
use crate::state::AppState;

/// Secret kind holding the IMAP/SMTP password.
pub const PASSWORD_SECRET: &str = "password";

/// Routes of the accounts resource (all need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/accounts", get(list).post(create))
        .route("/accounts/{id}", get(show).patch(patch).delete(remove))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn is_loopback(host: &str) -> bool {
    host == "localhost" || host == "::1" || host.starts_with("127.")
}

fn validate_color(c: u8) -> Result<(), ApiError> {
    if (1..=6).contains(&c) {
        Ok(())
    } else {
        Err(ApiError::bad_request("color must be between 1 and 6"))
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
    // The first colour no account uses yet, else cycle.
    let color = req.color.unwrap_or_else(|| {
        (1..=6u8)
            .find(|c| existing.iter().all(|a| a.color != *c))
            .unwrap_or((existing.len() % 6) as u8 + 1)
    });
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
            name,
            email,
            is_default: true,
        },
    )
    .await?;
    tx.commit().await?;
    state.store.announce().await;
    state.supervisor.start(&id);
    Ok((StatusCode::CREATED, Json(to_proto(&rec))))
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
    if upsert_account(&mut conn, &rec).await?.changed() {
        drop(conn);
        state.store.announce().await;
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
