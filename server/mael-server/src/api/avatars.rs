//! `GET /api/v1/avatars?email=`: a sender's picture from the Google or Microsoft address book.

use axum::extract::{Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Router};
use mael_core::auth::AuthContext;
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token: the web fetches the bytes itself).
pub fn routes() -> Router<AppState> {
    Router::new().route("/avatars", get(avatar))
}

#[derive(Deserialize)]
struct Params {
    email: String,
}

async fn avatar(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<Params>,
) -> Result<Response, ApiError> {
    let email = p.email.trim();
    if email.len() > 254 || !email.contains('@') {
        return Err(ApiError::bad_request("not an email address"));
    }
    let photo = s
        .ops
        .avatar(&ctx.user_id, email)
        .await
        .map_err(ApiError::internal)?;
    let Some(photo) = photo else {
        let mut r = Response::new(axum::body::Body::empty());
        *r.status_mut() = StatusCode::NOT_FOUND;
        r.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("private, max-age=3600"),
        );
        return Ok(r);
    };
    let mut res = Response::new(photo.bytes.into());
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(photo.content_type),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    Ok(res)
}
