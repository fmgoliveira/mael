//! Pre-send checks (#119): `POST /api/v1/compose/check` and `POST /api/v1/compose/trust`.

use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::post;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{ComposeCheckRequest, ComposeCheckResponse, TrustRecipient};
use mael_store::compose_check;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/compose/check", post(check))
        .route("/compose/trust", post(trust))
}

/// Most addresses one check looks at; a longer list is a mistake or abuse, not a real message.
const MAX_ADDRESSES: usize = 500;

async fn check(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<ComposeCheckRequest>,
) -> Result<Json<ComposeCheckResponse>, ApiError> {
    if req.to.len() + req.cc.len() + req.bcc.len() > MAX_ADDRESSES {
        return Err(ApiError::bad_request("too many recipients"));
    }
    let mut conn = s.store.pool().acquire().await?;
    let warnings = compose_check::check(&mut conn, &ctx.user_id, &req).await?;
    Ok(Json(ComposeCheckResponse { warnings }))
}

async fn trust(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<TrustRecipient>,
) -> Result<StatusCode, ApiError> {
    let email = req.email.trim();
    if email.len() > 254 || !email.contains('@') {
        return Err(ApiError::bad_request("that is not an address"));
    }
    let mut conn = s.store.pool().acquire().await?;
    compose_check::trust(&mut conn, &ctx.user_id, email).await?;
    Ok(StatusCode::NO_CONTENT)
}
