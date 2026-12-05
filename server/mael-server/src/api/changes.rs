//! `GET /api/v1/changes`: everything that changed after a state, in pages.

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::ChangesResponse;
use mael_store::changes::{changes_since, Resync};
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

const DEFAULT_LIMIT: u32 = 500;

/// Routes of the changes resource (needs a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new().route("/changes", get(changes))
}

#[derive(Deserialize)]
struct Params {
    /// State the client holds; omitted or 0 starts from the beginning.
    since: Option<u64>,
    limit: Option<u32>,
}

async fn changes(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<Params>,
) -> Result<Json<ChangesResponse>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    match changes_since(
        &mut conn,
        &ctx.user_id,
        p.since.unwrap_or(0),
        p.limit.unwrap_or(DEFAULT_LIMIT),
    )
    .await?
    {
        Ok(page) => Ok(Json(page)),
        Err(Resync::TooOld) => Err(ApiError::new(
            StatusCode::GONE,
            "resync_required",
            "state is too old; fetch everything again",
        )),
    }
}
