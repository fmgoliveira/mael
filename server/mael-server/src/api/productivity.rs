//! Scheduled mail, rules and the Gatekeeper queue.
//!
//! Like the library, all of it also arrives on `GET /api/v1/changes`; the list endpoints serve
//! first load and tooling.

use axum::extract::State;
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::ScheduledSend;
use mael_store::outbox::{list_outbox, scheduled_send};

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new().route("/scheduled", get(scheduled))
}

/// Mail waiting to be sent: scheduled for later, in the undo window, or failed.
async fn scheduled(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<ScheduledSend>>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    let mut out = Vec::new();
    for o in list_outbox(&mut conn, &ctx.user_id).await? {
        if let Some(s) = scheduled_send(&mut conn, &o).await? {
            out.push(s);
        }
    }
    Ok(Json(out))
}
