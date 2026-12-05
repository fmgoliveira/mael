//! `GET /api/v1/search`: full-text search over the server's copy of the mail.

use axum::extract::{Query, State};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::SearchResponse;
use mael_store::threads::get_thread;
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/search", get(search))
        .route("/search/remote", post(search_remote))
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

#[derive(Deserialize)]
struct RemoteBody {
    q: String,
}

/// Result of a provider search: the client then repeats its normal search.
#[derive(serde::Serialize)]
struct RemoteResult {
    imported: usize,
    failed: usize,
}

/// The positive conditions of a query, as the providers can take them. Negated terms and
/// anything a provider cannot express are left to the server's own search afterwards.
fn remote_query(q: &mael_search::query::Query) -> mael_sync::adapter::RemoteSearch {
    use mael_search::query::{Clause, Flag};
    let mut r = mael_sync::adapter::RemoteSearch::default();
    for t in q.terms.iter().filter(|t| !t.negated) {
        match &t.clause {
            Clause::Text(v) => r.text.push(v.clone()),
            Clause::From(v) => r.from.push(v.clone()),
            Clause::To(v) => r.to.push(v.clone()),
            Clause::Subject(v) => r.subject.push(v.clone()),
            Clause::Is(Flag::Unread) => r.unread = true,
            Clause::Is(Flag::Starred) => r.starred = true,
            Clause::Is(Flag::Attachment) => r.has_attachment = true,
            Clause::After(ms) => r.after_ms = Some(*ms),
            Clause::Before(ms) => r.before_ms = Some(*ms),
            _ => {}
        }
    }
    r
}

async fn search_remote(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(body): Json<RemoteBody>,
) -> Result<Json<RemoteResult>, ApiError> {
    if body.q.len() > 1000 {
        return Err(ApiError::bad_request("the query is too long"));
    }
    let query = remote_query(&mael_search::query::parse(&body.q));
    if query.is_empty() {
        return Err(ApiError::bad_request("add something to search for"));
    }
    let report = s
        .ops
        .search_remote(&ctx.user_id, &query, 100)
        .await
        .map_err(|e| ApiError::internal(std::io::Error::other(e)))?;
    // Make what was just stored searchable before the client asks again.
    s.indexer.catch_up().await.map_err(ApiError::internal)?;
    Ok(Json(RemoteResult {
        imported: report.imported,
        failed: report.failed,
    }))
}
