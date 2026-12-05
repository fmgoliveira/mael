//! `GET /api/v1/search`: full-text search over the server's copy of the mail.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::SearchResponse;
use mael_store::threads::get_thread;
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new().route("/search", get(search))
}

#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: String,
    cursor: Option<String>,
    limit: Option<usize>,
}

async fn search(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<SearchQuery>,
) -> Result<Json<SearchResponse>, ApiError> {
    if p.q.len() > 1000 {
        return Err(ApiError::bad_request("the query is too long"));
    }
    let skip: usize = match p.cursor.as_deref() {
        None | Some("") => 0,
        Some(c) => c
            .parse()
            .map_err(|_| ApiError::bad_request("invalid cursor"))?,
    };
    let want = p.limit.unwrap_or(30).clamp(1, 100);
    let q = mael_search::query::parse(&p.q);
    let index = s.search.clone();
    let user = ctx.user_id.clone();
    let page = tokio::task::spawn_blocking(move || index.search_threads(&user, &q, skip, want))
        .await
        .map_err(ApiError::internal)?
        .map_err(ApiError::internal)?;
    let mut conn = s.store.pool().acquire().await?;
    let mut threads = Vec::with_capacity(page.hits.len());
    for hit in &page.hits {
        // A thread deleted since it was indexed simply drops out.
        if let Some(t) = get_thread(&mut conn, &hit.thread_id).await? {
            if t.user_id == ctx.user_id {
                threads.push(t.to_proto());
            }
        }
    }
    Ok(Json(SearchResponse {
        threads,
        next_cursor: page.next.map(|n| n.to_string()),
    }))
}
