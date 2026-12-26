//! Download links for large attachments (#120).
//!
//! `POST /shares` turns an upload into a link, `GET /shares` lists them, `DELETE /shares/{id}`
//! revokes one. The public side, `GET /s/{token}`, is in [`super::share_public`].

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{delete, get};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_core::crypto::random_token;
use mael_proto::{Share, ShareCreate, ShareCreated, ShareList};
use mael_store::shares::{self, SharedFile};
use mael_store::uploads::get_upload;

use super::error::ApiError;
use crate::state::AppState;

/// The expiry choices offered to the person.
pub const EXPIRY_DAYS: [u32; 4] = [1, 7, 14, 30];
const DAY_MS: i64 = 86_400_000;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/shares", get(list).post(create))
        .route("/shares/{id}", delete(revoke))
}

pub(super) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn too_large(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", message)
}

async fn create(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(req): Json<ShareCreate>,
) -> Result<(StatusCode, Json<ShareCreated>), ApiError> {
    if !EXPIRY_DAYS.contains(&req.expires_in_days) {
        return Err(ApiError::bad_request(
            "expires_in_days must be 1, 7, 14 or 30",
        ));
    }
    let Some(base) = s.public_url.as_deref() else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "no_public_url",
            "set MAEL_PUBLIC_URL on the server to make download links",
        ));
    };
    let now = now_ms();
    let mut conn = s.store.pool().acquire().await?;
    let up = get_upload(&mut conn, &req.upload_id)
        .await?
        .filter(|u| u.user_id == ctx.user_id)
        .ok_or_else(|| ApiError::not_found("upload not found"))?;
    if up.size > s.shares.max_file {
        return Err(too_large(format!(
            "this file is over the {} MB limit for links",
            s.shares.max_file / 1_048_576
        )));
    }
    let used = shares::used_bytes(&mut conn, &ctx.user_id, now).await?;
    if used.saturating_add(up.size) > s.shares.max_total {
        return Err(too_large(format!(
            "the server already hosts {} MB of shared files, and the limit is {} MB; revoke some links first",
            used / 1_048_576,
            s.shares.max_total / 1_048_576
        )));
    }
    if !s.blobs.exists(&up.blob_hash).await {
        return Err(ApiError::not_found("upload not found"));
    }
    // 256 random bits; only their hash is stored.
    let token = random_token(32);
    let file = SharedFile {
        id: shares::new_share_id(),
        user_id: ctx.user_id.clone(),
        blob_hash: up.blob_hash.clone(),
        filename: up.filename.clone(),
        mime: up.mime.clone(),
        size: up.size,
        created_at: now,
        expires_at: now + i64::from(req.expires_in_days) * DAY_MS,
        revoked_at: None,
        downloads: 0,
        draft_id: req
            .draft_id
            .clone()
            .filter(|d| !d.is_empty() && d.len() <= 64),
    };
    shares::insert(&mut conn, &file, &shares::token_hash(&token)).await?;
    // The upload row has done its job; keeping it would pin the blob after the link is gone,
    // unless a draft still lists the file as an attachment.
    mael_store::sqlx::query(
        "DELETE FROM upload WHERE id = ?1 AND NOT EXISTS
           (SELECT 1 FROM draft d WHERE d.deleted = 0 AND instr(d.data, ?1) > 0)",
    )
    .bind(&up.id)
    .execute(&mut *conn)
    .await?;
    Ok((
        StatusCode::CREATED,
        Json(ShareCreated {
            id: file.id,
            url: format!("{base}/s/{token}"),
            filename: file.filename,
            size: file.size,
            expires_at: file.expires_at,
        }),
    ))
}

async fn list(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<ShareList>, ApiError> {
    let now = now_ms();
    let mut conn = s.store.pool().acquire().await?;
    let used = shares::used_bytes(&mut conn, &ctx.user_id, now).await?;
    let all = shares::list(&mut conn, &ctx.user_id).await?;
    Ok(Json(ShareList {
        shares: all
            .into_iter()
            .map(|f| Share {
                id: f.id,
                filename: f.filename,
                size: f.size,
                created_at: f.created_at,
                expires_at: f.expires_at,
                revoked: f.revoked_at.is_some(),
                downloads: f.downloads,
            })
            .collect(),
        used,
        cap: s.shares.max_total,
        max_file: s.shares.max_file,
        available: s.public_url.is_some(),
    }))
}

async fn revoke(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    if shares::get(&mut conn, &ctx.user_id, &id).await?.is_none() {
        return Err(ApiError::not_found("no such link"));
    }
    shares::revoke(&mut conn, &ctx.user_id, &id, now_ms()).await?;
    Ok(StatusCode::NO_CONTENT)
}
