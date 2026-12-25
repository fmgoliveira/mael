//! `/api/v1/uploads`: files for drafts (attachments and pasted images).
//!
//! The body is the raw file; the name and media type come from the query and `Content-Type`.
//! Uploads are referenced from a draft's `attachments` and read when the draft is sent.

use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::DraftAttachment;
use mael_store::new_id;
use mael_store::uploads::{get_upload, insert_upload, UploadRecord};
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Largest single file (Gmail's own limit is 25 MB; leave room for encoding overhead).
pub const MAX_UPLOAD: usize = 30 * 1024 * 1024;

/// Routes of the uploads resource (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/uploads",
            post(create).layer(DefaultBodyLimit::max(MAX_UPLOAD)),
        )
        .route(
            "/uploads/large",
            post(create_large).layer(DefaultBodyLimit::disable()),
        )
        .route("/uploads/{id}", get(show))
}

#[derive(Deserialize)]
struct UploadQuery {
    filename: String,
    /// Set for inline images: becomes the `Content-ID` the body refers to.
    cid: Option<String>,
}

/// Keeps a file name usable in headers and on disk: no path parts, no control characters.
fn clean_filename(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '"' | '<' | '>' | '|' | ':' | '*' | '?'))
        .collect();
    let cleaned = cleaned.trim().trim_matches('.').to_owned();
    if cleaned.is_empty() {
        "file".to_owned()
    } else {
        cleaned.chars().take(180).collect()
    }
}

fn clean_cid(cid: &str) -> Option<String> {
    let c = cid.trim_matches(|c| c == '<' || c == '>');
    (!c.is_empty()
        && c.len() <= 120
        && c.chars()
            .all(|c| c.is_ascii_alphanumeric() || "@._-+".contains(c)))
    .then(|| c.to_owned())
}

fn is_inline_image(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp"
    )
}

async fn create(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(q): Query<UploadQuery>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(StatusCode, Json<DraftAttachment>), ApiError> {
    if body.is_empty() {
        return Err(ApiError::bad_request("the file is empty"));
    }
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_ascii_lowercase())
        .filter(|v| v.contains('/') && v.len() <= 100)
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let cid = match q.cid.as_deref() {
        Some(c) => Some(clean_cid(c).ok_or_else(|| ApiError::bad_request("invalid content id"))?),
        None => None,
    };
    if cid.is_some() && !is_inline_image(&mime) {
        return Err(ApiError::bad_request(
            "only png, jpeg, gif and webp images can be inline",
        ));
    }
    let hash = state
        .blobs
        .put_bytes(&body)
        .await
        .map_err(ApiError::internal)?;
    let rec = UploadRecord {
        id: new_id(),
        user_id: ctx.user_id.clone(),
        filename: clean_filename(&q.filename),
        mime,
        size: body.len() as u64,
        blob_hash: hash,
        created_at: now_ms(),
    };
    let mut conn = state.store.pool().acquire().await?;
    insert_upload(&mut conn, &rec).await?;
    Ok((
        StatusCode::CREATED,
        Json(DraftAttachment {
            id: rec.id,
            filename: rec.filename,
            mime: rec.mime,
            size: rec.size,
            content_id: cid,
        }),
    ))
}

/// The body is streamed to disk, never held in memory, up to `MAEL_SHARE_MAX_FILE`. Files this big
/// can only travel as a download link, so the answer is meant for `POST /shares`.
async fn create_large(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(q): Query<UploadQuery>,
    headers: HeaderMap,
    body: axum::body::Body,
) -> Result<(StatusCode, Json<DraftAttachment>), ApiError> {
    use futures_util::StreamExt;
    use mael_store::blobs::PutError;
    let too_large = |m: String| ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large", m);
    let max = state.shares.max_file;
    let limit_text = format!("files over {} MB cannot be shared", max / 1_048_576);
    let declared = headers
        .get(header::CONTENT_LENGTH)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok());
    if declared.is_some_and(|n| n > max) {
        return Err(too_large(limit_text));
    }
    // Refuse early when the storage cap could not take the file; `POST /shares` checks again.
    if let Some(n) = declared {
        let mut conn = state.store.pool().acquire().await?;
        let used = mael_store::shares::used_bytes(&mut conn, &ctx.user_id, now_ms()).await?;
        if used.saturating_add(n) > state.shares.max_total {
            return Err(too_large(
                "the server has no room left for shared files; revoke some links first".to_owned(),
            ));
        }
    }
    let mime = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.split(';').next().unwrap_or(v).trim().to_ascii_lowercase())
        .filter(|v| v.contains('/') && v.len() <= 100)
        .unwrap_or_else(|| "application/octet-stream".to_owned());
    let mut pending = state.blobs.begin(max).await.map_err(ApiError::internal)?;
    let mut stream = body.into_data_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = match chunk {
            Ok(c) => c,
            Err(_) => {
                pending.abort().await;
                return Err(ApiError::bad_request("the upload was interrupted"));
            }
        };
        match pending.write(&chunk).await {
            Ok(()) => {}
            Err(PutError::TooLarge) => return Err(too_large(limit_text)),
            Err(PutError::Io(e)) => return Err(ApiError::internal(e)),
        }
    }
    if pending.is_empty() {
        pending.abort().await;
        return Err(ApiError::bad_request("the file is empty"));
    }
    let size = pending.len();
    let hash = pending.finish().await.map_err(ApiError::internal)?;
    let rec = UploadRecord {
        id: new_id(),
        user_id: ctx.user_id.clone(),
        filename: clean_filename(&q.filename),
        mime,
        size,
        blob_hash: hash,
        created_at: now_ms(),
    };
    let mut conn = state.store.pool().acquire().await?;
    insert_upload(&mut conn, &rec).await?;
    Ok((
        StatusCode::CREATED,
        Json(DraftAttachment {
            id: rec.id,
            filename: rec.filename,
            mime: rec.mime,
            size: rec.size,
            content_id: None,
        }),
    ))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// Returns an upload (to show an inline image of a synced draft on another device).
async fn show(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<Response, ApiError> {
    let rec = {
        let mut conn = state.store.pool().acquire().await?;
        get_upload(&mut conn, &id).await?
    }
    .filter(|u| u.user_id == ctx.user_id)
    .ok_or_else(|| ApiError::not_found("upload not found"))?;
    let data = state
        .blobs
        .get_bytes(&rec.blob_hash)
        .await
        .map_err(|_| ApiError::not_found("upload not found"))?;
    let inline = is_inline_image(&rec.mime);
    let mut res = data.into_response();
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(if inline {
            &rec.mime
        } else {
            "application/octet-stream"
        })
        .unwrap_or(HeaderValue::from_static("application/octet-stream")),
    );
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static(if inline { "inline" } else { "attachment" }),
    );
    h.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    Ok(res)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_lose_paths_and_junk() {
        assert_eq!(clean_filename("../../etc/passwd"), "passwd");
        assert_eq!(clean_filename("C:\\Users\\me\\a.pdf"), "a.pdf");
        assert_eq!(clean_filename("  "), "file");
        assert_eq!(clean_filename("re\"port<1>.pdf"), "report1.pdf");
    }

    #[test]
    fn content_ids_are_restricted() {
        assert_eq!(clean_cid("<abc@mael>").as_deref(), Some("abc@mael"));
        assert_eq!(clean_cid("a b"), None);
        assert_eq!(clean_cid(""), None);
    }
}
