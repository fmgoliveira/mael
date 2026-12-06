//! Push registration: the app hands over its FCM token after login.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, put};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{PushStatus, PushTokenRequest};
use mael_store::push::{clear_push_token, has_push_token, set_push_token};

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/push/token", put(register).delete(unregister))
        .route("/push/status", get(status))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

async fn register(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<PushTokenRequest>,
) -> Result<StatusCode, ApiError> {
    let token = req.token.trim();
    if token.is_empty() || token.len() > 4096 {
        return Err(ApiError::bad_request("token must be 1 to 4096 characters"));
    }
    let mut conn = s.store.pool().acquire().await?;
    set_push_token(&mut conn, &ctx.user_id, &ctx.device_id, token, now_ms()).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn unregister(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<StatusCode, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    clear_push_token(&mut conn, &ctx.device_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn status(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<PushStatus>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    Ok(Json(PushStatus {
        enabled: s.push.is_some(),
        registered: has_push_token(&mut conn, &ctx.device_id).await?,
    }))
}
