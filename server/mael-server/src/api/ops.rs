//! `POST /api/v1/ops`: one batch endpoint for every change a client makes.

use axum::extract::State;
use axum::routing::post;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{OpsRequest, OpsResponse};

use super::error::ApiError;
use crate::state::AppState;

/// Most operations accepted in one request.
const MAX_BATCH: usize = 200;

/// Routes of the ops resource (needs a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new().route("/ops", post(submit))
}

async fn submit(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<OpsRequest>,
) -> Result<Json<OpsResponse>, ApiError> {
    if req.ops.is_empty() {
        return Err(ApiError::bad_request("no operations"));
    }
    if req.ops.len() > MAX_BATCH {
        return Err(ApiError::bad_request(format!(
            "at most {MAX_BATCH} operations per request"
        )));
    }
    if req
        .ops
        .iter()
        .any(|o| o.id.as_str().is_empty() || o.id.as_str().len() > 128)
    {
        return Err(ApiError::bad_request(
            "operation ids must be 1-128 characters",
        ));
    }
    let results = state.ops.execute(&ctx.user_id, req.ops).await;
    Ok(Json(OpsResponse { results }))
}
