//! `/api/v1/oauth`: connect Gmail and Outlook accounts through the owner's own OAuth apps.
//!
//! The browser cannot send a bearer header on a redirect, so starting is a `POST` that returns
//! the consent URL (the web app then navigates to it). The provider redirects back to the public
//! `callback`, which is authenticated by the one-time `state` created at the start.

use axum::extract::{Path, Query, State};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_core::oauth::{pkce, random_state, OAuthError, OAuthProvider};
use mael_core::secrets::put_secret;
use mael_proto::{
    AccountId, AccountStatus, Identity, IdentityId, OAuthProviders, OAuthStartRequest,
    OAuthStartResponse,
};
use mael_store::accounts::{
    get_account, list_accounts, upsert_account, upsert_identity, AccountRecord,
};
use mael_store::new_id;
use mael_store::oauth_state::{insert_pending, take_pending, PendingOAuth};
use serde::Deserialize;

use super::accounts::{next_color, now_ms};
use super::error::ApiError;
use crate::state::AppState;

/// Secret kind holding the refresh token (also read by the provider adapters).
pub use mael_core::oauth::REFRESH_SECRET;

/// Routes that need a bearer token.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/oauth/providers", get(providers))
        .route("/oauth/{provider}/start", post(start))
}

/// The redirect target of the identity providers. Authenticated by `state`, not by a header.
pub fn public_routes() -> Router<AppState> {
    Router::new().route("/oauth/{provider}/callback", get(callback))
}

async fn providers(State(state): State<AppState>) -> Json<OAuthProviders> {
    Json(OAuthProviders {
        google: state.oauth.is_configured(OAuthProvider::Google),
        microsoft: state.oauth.is_configured(OAuthProvider::Microsoft),
    })
}

fn parse_provider(slug: &str) -> Result<OAuthProvider, ApiError> {
    OAuthProvider::from_slug(slug).ok_or_else(|| ApiError::not_found("unknown provider"))
}

fn redirect_uri(state: &AppState, p: OAuthProvider) -> Result<String, ApiError> {
    let base = state.public_url.as_deref().ok_or_else(|| {
        ApiError::bad_request(
            "MAEL_PUBLIC_URL is not set: the provider needs a public address to send you back to",
        )
    })?;
    Ok(format!("{base}/api/v1/oauth/{}/callback", p.slug()))
}

async fn start(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(provider): Path<String>,
    body: axum::body::Bytes,
) -> Result<Json<OAuthStartResponse>, ApiError> {
    let p = parse_provider(&provider)?;
    if !state.oauth.is_configured(p) {
        return Err(ApiError::new(
            axum::http::StatusCode::BAD_REQUEST,
            "oauth_not_configured",
            format!(
                "{} sign-in is not set up on this server (see docs/setup-{}.md)",
                p.slug(),
                match p {
                    OAuthProvider::Google => "google",
                    OAuthProvider::Microsoft => "microsoft",
                }
            ),
        ));
    }
    let redirect = redirect_uri(&state, p)?;
    // The body is optional: an empty one means "add a new account".
    let account_id = if body.iter().all(u8::is_ascii_whitespace) {
        None
    } else {
        serde_json::from_slice::<OAuthStartRequest>(&body)
            .map_err(|_| ApiError::bad_request("invalid request body"))?
            .account_id
    };
    let mut login_hint = None;
    let mut conn = state.store.pool().acquire().await?;
    if let Some(id) = &account_id {
        let acc = get_account(&mut conn, id.as_str())
            .await?
            .filter(|a| a.user_id == ctx.user_id && a.provider == p.account_provider())
            .ok_or_else(|| ApiError::not_found("account not found"))?;
        login_hint = Some(acc.email);
    }
    let (verifier, challenge) = pkce();
    let st = random_state();
    insert_pending(
        &mut conn,
        &st,
        &PendingOAuth {
            user_id: ctx.user_id.clone(),
            provider: p.slug().to_owned(),
            verifier,
            account_id: account_id.map(|a| a.as_str().to_owned()),
        },
        now_ms(),
    )
    .await?;
    let url = state
        .oauth
        .authorize_url(p, &redirect, &st, &challenge, login_hint.as_deref())
        .map_err(ApiError::internal)?;
    Ok(Json(OAuthStartResponse { url }))
}

#[derive(Deserialize)]
struct CallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

/// Sends the browser back to the accounts screen with a short, secret-free result code.
fn back(state: &AppState, result: &str, value: &str) -> Response {
    back_with(state, result, value, "")
}

/// Like [`back`], with a short human-readable reason from the provider (shown, never trusted).
fn back_with(state: &AppState, result: &str, value: &str, detail: &str) -> Response {
    let base = state.public_url.clone().unwrap_or_default();
    let mut url = format!("{base}/settings/accounts?{result}={value}");
    let detail: String = detail
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    if !detail.is_empty() {
        url.push_str("&detail=");
        url.extend(form_urlencoded_str(&detail));
    }
    Redirect::to(&url).into_response()
}

/// Percent-encodes everything but unreserved characters.
fn form_urlencoded_str(v: &str) -> impl Iterator<Item = String> + '_ {
    v.bytes().map(|b| {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            (b as char).to_string()
        } else {
            format!("%{b:02X}")
        }
    })
}

async fn callback(
    State(state): State<AppState>,
    Path(provider): Path<String>,
    Query(q): Query<CallbackQuery>,
) -> Response {
    let Some(p) = OAuthProvider::from_slug(&provider) else {
        return back(&state, "oauth_error", "failed");
    };
    let Some(st) = q.state.as_deref() else {
        return back(&state, "oauth_error", "failed");
    };
    let pending = {
        let Ok(mut conn) = state.store.pool().acquire().await else {
            return back(&state, "oauth_error", "failed");
        };
        match take_pending(&mut conn, st, now_ms()).await {
            Ok(Some(pe)) if pe.provider == p.slug() => pe,
            _ => {
                tracing::warn!(
                    provider = p.slug(),
                    "oauth callback with an unknown or expired state (a restart or a second tab can cause this)"
                );
                return back(&state, "oauth_error", "expired");
            }
        }
    };
    if let Some(e) = &q.error {
        tracing::warn!(provider = p.slug(), error = %e, "the provider returned an error to the callback");
        return back(&state, "oauth_error", "denied");
    }
    let Some(code) = q.code.as_deref() else {
        return back(&state, "oauth_error", "failed");
    };
    match finish(&state, p, code, &pending).await {
        Ok(id) => back(&state, "connected", &id),
        Err((code, detail)) => {
            // The reason goes to the log and to the screen; it comes from the provider's own
            // error text and never contains a secret.
            tracing::warn!(
                provider = p.slug(),
                result = code,
                detail = %detail,
                redirect_uri = redirect_uri(&state, p).unwrap_or_default(),
                "oauth sign-in did not complete"
            );
            back_with(&state, "oauth_error", code, &detail)
        }
    }
}

/// Exchanges the code and stores the account. Errors are short codes for the redirect.
async fn finish(
    state: &AppState,
    p: OAuthProvider,
    code: &str,
    pending: &PendingOAuth,
) -> Result<String, (&'static str, String)> {
    // `"failed"` with a reason for the log: the database and similar internal errors.
    fn internal(e: impl std::fmt::Display) -> (&'static str, String) {
        ("failed", e.to_string())
    }
    let redirect =
        redirect_uri(state, p).map_err(|_| ("failed", "MAEL_PUBLIC_URL is not set".to_owned()))?;
    let tokens = state
        .oauth
        .exchange_code(p, code, &pending.verifier, &redirect)
        .await
        .map_err(|e| match e {
            OAuthError::Unreachable(m) => ("unreachable", m),
            OAuthError::Rejected(m) | OAuthError::Revoked(m) => ("exchange", m),
        })?;
    let Some(refresh) = tokens.refresh_token.clone() else {
        // Without a refresh token the account would stop working within the hour.
        return Err(("no_refresh_token", String::new()));
    };
    let profile = state
        .oauth
        .profile(p, &tokens.access_token)
        .await
        .map_err(|e| match e {
            OAuthError::Unreachable(m) | OAuthError::Rejected(m) | OAuthError::Revoked(m) => {
                ("profile", m)
            }
        })?;
    let email = profile.email.trim().to_owned();

    let mut tx = state.store.begin().await.map_err(internal)?;
    let existing = list_accounts(&mut tx, &pending.user_id)
        .await
        .map_err(internal)?;
    let target = match &pending.account_id {
        Some(id) => {
            let acc = existing
                .iter()
                .find(|a| &a.id == id)
                .ok_or((
                    "failed",
                    "the account to reconnect no longer exists".to_owned(),
                ))?
                .clone();
            if !acc.email.eq_ignore_ascii_case(&email) {
                // Signed in with a different Google/Microsoft account than the one to repair.
                return Err(("wrong_account", String::new()));
            }
            Some(acc)
        }
        None => existing
            .iter()
            .find(|a| a.provider == p.account_provider() && a.email.eq_ignore_ascii_case(&email))
            .cloned(),
    };
    let id = match target {
        Some(mut acc) => {
            acc.status = AccountStatus::Syncing;
            acc.status_detail = None;
            upsert_account(&mut tx, &acc).await.map_err(internal)?;
            acc.id
        }
        None => {
            let id = new_id();
            let name = profile.name.clone().unwrap_or_else(|| email.clone());
            let rec = AccountRecord {
                id: id.clone(),
                user_id: pending.user_id.clone(),
                name: name.clone(),
                email: email.clone(),
                provider: p.account_provider(),
                color: next_color(&existing),
                config: serde_json::json!({}),
                status: AccountStatus::Syncing,
                status_detail: None,
                created_at: now_ms(),
                position: 0,
            };
            upsert_account(&mut tx, &rec).await.map_err(internal)?;
            upsert_identity(
                &mut tx,
                &pending.user_id,
                &Identity {
                    id: IdentityId::new(new_id()),
                    account_id: AccountId::new(id.clone()),
                    name,
                    email,
                    is_default: true,
                    kind: Default::default(),
                    signature_new: None,
                    signature_reply: None,
                    hidden: false,
                },
            )
            .await
            .map_err(internal)?;
            id
        }
    };
    put_secret(
        &mut tx,
        &state.key,
        &pending.user_id,
        &id,
        REFRESH_SECRET,
        refresh.as_bytes(),
    )
    .await
    .map_err(internal)?;
    // Calendar access is per sign-in: a reconnect may have granted (or still lack) it. When the
    // provider does not say, the next sync probes.
    match tokens.grants_calendar() {
        Some(true) => mael_store::calendar::set_state(
            &mut tx,
            &pending.user_id,
            &id,
            mael_proto::CalendarState::Enabled,
            None,
            None,
        )
        .await
        .map_err(internal)?,
        Some(false) => mael_store::calendar::set_state(
            &mut tx,
            &pending.user_id,
            &id,
            mael_proto::CalendarState::NeedsReconnect,
            None,
            Some("calendar access was not granted"),
        )
        .await
        .map_err(internal)?,
        None => mael_store::calendar::reset_state(&mut tx, &id)
            .await
            .map_err(internal)?,
    }
    tx.commit().await.map_err(internal)?;
    // Read the calendar on the next sync instead of waiting out the freshness window.
    let _ = mael_store::sqlx::query("DELETE FROM counter WHERE name = ?1")
        .bind(mael_sync::calendar::counter_key(&id))
        .execute(state.store.pool())
        .await;
    state.store.announce().await;
    // (Re)starting wakes a task that was waiting after an authentication failure.
    state.supervisor.start(&id);
    Ok(id)
}
