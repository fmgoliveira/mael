//! `/api/v1/auth/*` and the bearer-token middleware.

use axum::extract::{Path, Request, State};
use axum::http::{header, StatusCode};
use axum::middleware::Next;
use axum::response::Response;
use axum::routing::{delete, get, post};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{Device, LoginRequest, RefreshRequest, TokenPair};

use super::error::ApiError;
use crate::proxy::ClientInfo;
use crate::state::AppState;

/// Routes that need no token.
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/login", post(login))
        .route("/auth/refresh", post(refresh))
}

/// Routes that need a valid bearer token.
pub fn protected_routes() -> Router<AppState> {
    Router::new()
        .route("/auth/logout", post(logout))
        .route("/auth/devices", get(devices))
        .route("/auth/devices/prune", post(prune_devices))
        .route("/auth/devices/{id}", delete(revoke))
}

/// Middleware: requires `Authorization: Bearer <access token>` and attaches the [`AuthContext`].
pub async fn require_auth(
    State(state): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .ok_or_else(ApiError::unauthorized)?;
    let ctx = state.auth.authenticate(token).await?;
    req.extensions_mut().insert(ctx);
    Ok(next.run(req).await)
}

async fn login(
    State(state): State<AppState>,
    Extension(client): Extension<ClientInfo>,
    Json(req): Json<LoginRequest>,
) -> Result<Json<TokenPair>, ApiError> {
    Ok(Json(state.auth.login(&req, client.ip).await?))
}

async fn refresh(
    State(state): State<AppState>,
    Extension(client): Extension<ClientInfo>,
    Json(req): Json<RefreshRequest>,
) -> Result<Json<TokenPair>, ApiError> {
    Ok(Json(
        state
            .auth
            .refresh(&req.refresh_token, Some(client.ip))
            .await?,
    ))
}

async fn logout(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<StatusCode, ApiError> {
    state.auth.logout(&ctx).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn devices(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Device>>, ApiError> {
    Ok(Json(state.auth.list_devices(&ctx).await?))
}

/// Signs out older duplicates of the same app device and returns the remaining devices.
async fn prune_devices(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Device>>, ApiError> {
    Ok(Json(state.auth.prune_devices(&ctx).await?))
}

async fn revoke(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    state.auth.revoke_device(&ctx, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
