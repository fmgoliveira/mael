//! Read endpoints: thread lists, threads, message bodies, attachments, drafts.

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderValue, StatusCode};
use axum::response::Response;
use axum::routing::get;
use axum::{Extension, Json, Router};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use mael_core::auth::AuthContext;
use mael_proto::{AttachmentInfo, DraftList, MessageBody, MessageId, ThreadDetail, ThreadPage};
use mael_store::attachments::{
    find_by_content_id, get_attachment, list_attachments, AttachmentRecord,
};
use mael_store::drafts::list_drafts;
use mael_store::messages::{get_body_refs, get_message, list_thread_messages, MessageRecord};
use mael_store::threads::{get_thread, list_page, PageCursor, View};
use mael_sync::ops::BodyError;
use serde::Deserialize;

use super::error::ApiError;
use super::img::sign_remote_images;
use crate::state::AppState;

/// Threads per page.
pub const PAGE_SIZE: u32 = 50;

/// Routes of the read API (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/threads", get(list))
        .route("/threads/{id}", get(thread))
        .route("/messages/{id}/body", get(body))
        .route("/messages/{id}/rsvp", axum::routing::post(rsvp))
        .route("/messages/{id}/attachments/{aid}", get(attachment))
        .route("/messages/{id}/inline/{cid}", get(inline))
        .route("/drafts", get(drafts))
}

#[derive(Deserialize)]
struct ListParams {
    view: Option<String>,
    cursor: Option<String>,
}

fn encode_cursor(c: &PageCursor) -> String {
    URL_SAFE_NO_PAD.encode(format!("{}:{}", c.0, c.1))
}

fn decode_cursor(s: &str) -> Option<PageCursor> {
    let raw = String::from_utf8(URL_SAFE_NO_PAD.decode(s).ok()?).ok()?;
    let (date, id) = raw.split_once(':')?;
    Some((date.parse().ok()?, id.to_owned()))
}

async fn list(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<ListParams>,
) -> Result<Json<ThreadPage>, ApiError> {
    let view = View::parse(p.view.as_deref().unwrap_or("all_inboxes"))
        .ok_or_else(|| ApiError::bad_request("unknown view"))?;
    let cursor = match p.cursor.as_deref() {
        None | Some("") => None,
        Some(c) => Some(decode_cursor(c).ok_or_else(|| ApiError::bad_request("invalid cursor"))?),
    };
    let mut conn = state.store.pool().acquire().await?;
    let mut rows = list_page(
        &mut conn,
        &ctx.user_id,
        &view,
        cursor.as_ref(),
        PAGE_SIZE + 1,
    )
    .await?;
    let next_cursor = if rows.len() > PAGE_SIZE as usize {
        rows.truncate(PAGE_SIZE as usize);
        rows.last()
            .map(|t| encode_cursor(&(t.sort_date(), t.id.clone())))
    } else {
        None
    };
    Ok(Json(ThreadPage {
        threads: rows.iter().map(|t| t.to_proto()).collect(),
        next_cursor,
    }))
}

async fn thread(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<Json<ThreadDetail>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    let t = get_thread(&mut conn, &id)
        .await?
        .filter(|t| t.user_id == ctx.user_id)
        .ok_or_else(|| ApiError::not_found("thread not found"))?;
    let messages = list_thread_messages(&mut conn, &id).await?;
    Ok(Json(ThreadDetail {
        thread: t.to_proto(),
        messages: messages.iter().map(MessageRecord::to_proto).collect(),
    }))
}

fn info(a: &AttachmentRecord) -> AttachmentInfo {
    AttachmentInfo {
        id: a.id.clone(),
        filename: a.filename.clone(),
        mime: a.mime.clone(),
        size: a.size,
        content_id: a.content_id.clone(),
        inline: a.inline,
    }
}

async fn owned_message(
    state: &AppState,
    ctx: &AuthContext,
    id: &str,
) -> Result<MessageRecord, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    get_message(&mut conn, id)
        .await?
        .filter(|m| m.user_id == ctx.user_id)
        .ok_or_else(|| ApiError::not_found("message not found"))
}

async fn rsvp(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(req): Json<mael_proto::RsvpRequest>,
) -> Result<StatusCode, ApiError> {
    owned_message(&state, &ctx, &id).await?;
    state
        .ops
        .respond_to_invite(&ctx.user_id, &id, req.response)
        .await
        .map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, "rsvp_failed", e))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn body(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<Json<MessageBody>, ApiError> {
    owned_message(&state, &ctx, &id).await?;
    state
        .ops
        .ensure_body(&ctx.user_id, &id)
        .await
        .map_err(|e| match e {
            BodyError::NotFound => ApiError::not_found("message not found"),
            BodyError::Unavailable(m) => {
                ApiError::new(StatusCode::BAD_GATEWAY, "provider_unavailable", m)
            }
            BodyError::Internal(m) => ApiError::internal(m),
        })?;
    let mut conn = state.store.pool().acquire().await?;
    let refs = get_body_refs(&mut conn, &id).await?;
    let attachments = list_attachments(&mut conn, &id).await?;
    drop(conn);
    let read = |hash: Option<String>| {
        let blobs = state.blobs.clone();
        async move {
            match hash {
                Some(h) => blobs
                    .get_bytes(&h)
                    .await
                    .map(|b| Some(String::from_utf8_lossy(&b).into_owned()))
                    .map_err(ApiError::internal),
                None => Ok(None),
            }
        }
    };
    let html = read(refs.html).await?;
    let text = read(refs.text).await?;
    Ok(Json(MessageBody {
        message_id: MessageId::new(&id),
        html: html.map(|h| sign_remote_images(&state.key, &h)),
        text,
        attachments: attachments.iter().map(info).collect(),
        unsubscribe: state.ops.unsubscribe_info(&id).await,
        invite: state.ops.invite_for(&ctx.user_id, &id).await,
    }))
}

/// Characters that never need escaping in an RFC 5987 value.
fn is_attr_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b"!#$&+-.^_`|~".contains(&b)
}

fn content_disposition(kind: &str, filename: &str) -> String {
    let clean: String = filename
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '/' | '\\'))
        .collect();
    let clean = if clean.trim().is_empty() {
        "attachment".to_owned()
    } else {
        clean
    };
    let ascii: String = clean
        .chars()
        .map(|c| if c.is_ascii() && c != '"' { c } else { '_' })
        .collect();
    let mut pct = String::new();
    for b in clean.bytes() {
        if is_attr_char(b) {
            pct.push(b as char);
        } else {
            pct.push_str(&format!("%{b:02X}"));
        }
    }
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{pct}")
}

/// Media types a browser may show inline. Everything else is forced to download, so an
/// attachment can never run script in the API's origin.
fn is_inline_safe(mime: &str) -> bool {
    matches!(
        mime,
        "image/png" | "image/jpeg" | "image/gif" | "image/webp" | "image/bmp" | "image/avif"
    )
}

async fn stream_blob(
    state: &AppState,
    rec: &AttachmentRecord,
    inline: bool,
) -> Result<Response, ApiError> {
    let hash = rec
        .blob_hash
        .as_deref()
        .ok_or_else(|| ApiError::not_found("attachment content is not available"))?;
    let file = state
        .blobs
        .get(hash)
        .await
        .map_err(|_| ApiError::not_found("attachment content is not available"))?;
    let size = state.blobs.size(hash).await.map_err(ApiError::internal)?;
    let safe = is_inline_safe(&rec.mime);
    let mime = if safe {
        rec.mime.as_str()
    } else {
        "application/octet-stream"
    };
    let disposition = if inline && safe {
        "inline"
    } else {
        "attachment"
    };
    let name = rec
        .filename
        .clone()
        .unwrap_or_else(|| "attachment".to_owned());
    let stream = futures_util::stream::unfold(file, |mut f| async move {
        use tokio::io::AsyncReadExt;
        let mut buf = vec![0u8; 64 * 1024];
        match f.read(&mut buf).await {
            Ok(0) => None,
            Ok(n) => {
                buf.truncate(n);
                Some((Ok::<_, std::io::Error>(axum::body::Bytes::from(buf)), f))
            }
            Err(e) => Some((Err(e), f)),
        }
    });
    let mut res = Response::new(Body::from_stream(stream));
    let h = res.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_str(mime).map_err(ApiError::internal)?,
    );
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    h.insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_str(&content_disposition(disposition, &name))
            .map_err(ApiError::internal)?,
    );
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static("default-src 'none'; sandbox"),
    );
    h.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    Ok(res)
}

async fn attachment(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path((id, aid)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    owned_message(&state, &ctx, &id).await?;
    let rec = {
        let mut conn = state.store.pool().acquire().await?;
        get_attachment(&mut conn, &aid).await?
    };
    let rec = rec
        .filter(|a| a.message_id == id)
        .ok_or_else(|| ApiError::not_found("attachment not found"))?;
    stream_blob(&state, &rec, false).await
}

async fn inline(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path((id, cid)): Path<(String, String)>,
) -> Result<Response, ApiError> {
    owned_message(&state, &ctx, &id).await?;
    let cid = cid.trim_matches(|c| c == '<' || c == '>');
    let rec = {
        let mut conn = state.store.pool().acquire().await?;
        find_by_content_id(&mut conn, &id, cid).await?
    };
    let rec = rec.ok_or_else(|| ApiError::not_found("inline part not found"))?;
    stream_blob(&state, &rec, true).await
}

async fn drafts(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<DraftList>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    let drafts = list_drafts(&mut conn, &ctx.user_id).await?;
    Ok(Json(DraftList {
        drafts: drafts.into_iter().map(|d| d.draft).collect(),
    }))
}
