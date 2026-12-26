//! Newsletter cleanup: `GET /api/v1/senders/newsletters` and `POST /api/v1/senders/cleanup`.

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{CleanupRequest, CleanupResponse, NewsletterPage, NewsletterSort};
use mael_sync::cleanup::ListRequest;
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/senders/newsletters", get(newsletters))
        .route("/senders/cleanup", post(cleanup))
}

#[derive(Debug, Deserialize)]
struct NewsletterParams {
    /// `30`, `90`, `365` or `all` (default `90`).
    window: Option<String>,
    account: Option<String>,
    sort: Option<NewsletterSort>,
    /// Keep people the user has written to.
    include_people: Option<bool>,
    cursor: Option<String>,
}

async fn newsletters(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<NewsletterParams>,
) -> Result<Json<NewsletterPage>, ApiError> {
    let window_days = match p.window.as_deref().unwrap_or("90") {
        "all" => None,
        "30" => Some(30),
        "90" => Some(90),
        "365" => Some(365),
        _ => return Err(ApiError::bad_request("window is 30, 90, 365 or all")),
    };
    let offset = match p.cursor.as_deref() {
        None | Some("") => 0,
        Some(c) => c
            .parse::<usize>()
            .map_err(|_| ApiError::bad_request("bad cursor"))?,
    };
    let req = ListRequest {
        window_days,
        account_id: p.account.filter(|a| !a.is_empty()),
        sort: p.sort.unwrap_or_default(),
        include_people: p.include_people.unwrap_or(false),
        offset,
    };
    let page = state
        .ops
        .newsletter_page(&ctx.user_id, &req)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(page))
}

async fn cleanup(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<CleanupRequest>,
) -> Result<Json<CleanupResponse>, ApiError> {
    state
        .ops
        .cleanup_senders(&ctx.user_id, &req)
        .await
        .map(Json)
        .map_err(ApiError::bad_request)
}
