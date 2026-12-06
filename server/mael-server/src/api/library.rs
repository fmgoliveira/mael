//! Signatures, templates, saved views, identities and contacts.
//!
//! Everything here also arrives on `GET /api/v1/changes`, so clients normally read it from their
//! local copy; the list endpoints exist for first load and for tooling.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, patch, post, put};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{
    ContactSuggestion, ContactSuggestions, Identity, IdentityCreate, IdentityId, IdentityPatch,
    ReplyIdentity, SenderSummary, Signature, Template, View,
};
use mael_store::accounts::{
    add_manual_identity, delete_identity, get_account, list_user_identities, patch_identity,
};
use mael_store::contacts::{suggest, summary};
use mael_store::library::{
    delete_signature, delete_template, delete_view, list_signatures, list_templates, list_views,
    put_signature, put_template, put_view, MAX_HTML,
};
use mael_store::messages::get_message;
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/signatures", get(signatures))
        .route("/signatures/{id}", put(put_sig).delete(del_sig))
        .route("/templates", get(templates))
        .route("/templates/{id}", put(put_tpl).delete(del_tpl))
        .route("/views", get(views))
        .route("/views/{id}", put(put_vw).delete(del_vw))
        .route("/identities", get(identities))
        .route("/accounts/{id}/identities", post(create_identity))
        .route(
            "/identities/{id}",
            patch(patch_ident).delete(remove_identity),
        )
        .route("/messages/{id}/reply-identity", get(reply_identity))
        .route("/contacts/suggest", get(suggest_contacts))
        .route("/contacts/summary", get(contact_summary))
}

fn valid_id(id: &str) -> Result<(), ApiError> {
    if !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        Ok(())
    } else {
        Err(ApiError::bad_request(
            "id must be 1-64 letters, digits, - or _",
        ))
    }
}

fn name_ok(name: &str) -> Result<String, ApiError> {
    let n = name.trim();
    if n.is_empty() || n.chars().count() > 120 {
        return Err(ApiError::bad_request("name must be 1-120 characters"));
    }
    Ok(n.to_owned())
}

fn body_ok(html: &str) -> Result<(), ApiError> {
    if html.len() > MAX_HTML {
        return Err(ApiError::bad_request("the body is too large"));
    }
    Ok(())
}

fn conflict() -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        "id_taken",
        "that id belongs to someone else",
    )
}

async fn signatures(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Signature>>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    Ok(Json(list_signatures(&mut conn, &ctx.user_id).await?))
}

async fn put_sig(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(mut sig): Json<Signature>,
) -> Result<Json<Signature>, ApiError> {
    valid_id(&id)?;
    body_ok(&sig.html)?;
    sig.id = id;
    sig.name = name_ok(&sig.name)?;
    let mut tx = s.store.begin().await?;
    put_signature(&mut tx, &ctx.user_id, &sig)
        .await?
        .ok_or_else(conflict)?;
    tx.commit().await?;
    s.store.announce().await;
    Ok(Json(sig))
}

async fn del_sig(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = s.store.begin().await?;
    let gone = delete_signature(&mut tx, &ctx.user_id, &id).await?;
    tx.commit().await?;
    s.store.announce().await;
    if gone {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("no such signature"))
    }
}

async fn templates(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Template>>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    Ok(Json(list_templates(&mut conn, &ctx.user_id).await?))
}

async fn put_tpl(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(mut t): Json<Template>,
) -> Result<Json<Template>, ApiError> {
    valid_id(&id)?;
    body_ok(&t.html)?;
    t.id = id;
    t.name = name_ok(&t.name)?;
    t.subject = t
        .subject
        .map(|x| x.trim().to_owned())
        .filter(|x| !x.is_empty());
    let mut tx = s.store.begin().await?;
    put_template(&mut tx, &ctx.user_id, &t)
        .await?
        .ok_or_else(conflict)?;
    tx.commit().await?;
    s.store.announce().await;
    Ok(Json(t))
}

async fn del_tpl(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = s.store.begin().await?;
    let gone = delete_template(&mut tx, &ctx.user_id, &id).await?;
    tx.commit().await?;
    s.store.announce().await;
    if gone {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("no such template"))
    }
}

async fn views(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<View>>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    Ok(Json(list_views(&mut conn, &ctx.user_id).await?))
}

async fn put_vw(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(mut v): Json<View>,
) -> Result<Json<View>, ApiError> {
    valid_id(&id)?;
    v.id = id;
    v.name = name_ok(&v.name)?;
    if v.filter.len() > 1000 {
        return Err(ApiError::bad_request("the filter is too long"));
    }
    let mut tx = s.store.begin().await?;
    put_view(&mut tx, &ctx.user_id, &v)
        .await?
        .ok_or_else(conflict)?;
    tx.commit().await?;
    s.store.announce().await;
    Ok(Json(v))
}

async fn del_vw(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = s.store.begin().await?;
    let gone = delete_view(&mut tx, &ctx.user_id, &id).await?;
    tx.commit().await?;
    s.store.announce().await;
    if gone {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(ApiError::not_found("no such view"))
    }
}

async fn identities(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Identity>>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    Ok(Json(list_user_identities(&mut conn, &ctx.user_id).await?))
}

fn valid_email(e: &str) -> bool {
    let Some((local, domain)) = e.split_once('@') else {
        return false;
    };
    !local.is_empty()
        && domain.contains('.')
        && e.len() <= 254
        && !e
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\",;".contains(c))
}

async fn create_identity(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(account_id): Path<String>,
    Json(b): Json<IdentityCreate>,
) -> Result<(StatusCode, Json<Identity>), ApiError> {
    let email = b.email.trim().to_owned();
    if !valid_email(&email) {
        return Err(ApiError::bad_request("that is not an email address"));
    }
    let name = b.name.trim().to_owned();
    if name.chars().count() > 120 || name.chars().any(char::is_control) {
        return Err(ApiError::bad_request("the name is invalid"));
    }
    let mut tx = s.store.begin().await?;
    match get_account(&mut tx, &account_id).await? {
        Some(a) if a.user_id == ctx.user_id => {}
        _ => return Err(ApiError::not_found("no such account")),
    }
    let created = add_manual_identity(&mut tx, &ctx.user_id, &account_id, &name, &email)
        .await?
        .ok_or_else(|| {
            ApiError::new(
                StatusCode::CONFLICT,
                "identity_exists",
                "this account already has that address",
            )
        })?;
    tx.commit().await?;
    s.store.announce().await;
    Ok((StatusCode::CREATED, Json(created)))
}

async fn patch_ident(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(p): Json<IdentityPatch>,
) -> Result<Json<Identity>, ApiError> {
    if let Some(n) = &p.name {
        if n.trim().is_empty() || n.chars().count() > 120 {
            return Err(ApiError::bad_request("the name is invalid"));
        }
    }
    let mut tx = s.store.begin().await?;
    for sig in [&p.signature_new, &p.signature_reply].into_iter().flatten() {
        if !sig.is_empty()
            && !list_signatures(&mut tx, &ctx.user_id)
                .await?
                .iter()
                .any(|x| x.id == *sig)
        {
            return Err(ApiError::bad_request("unknown signature"));
        }
    }
    let p = IdentityPatch {
        name: p.name.map(|n| n.trim().to_owned()),
        ..p
    };
    let updated = patch_identity(&mut tx, &ctx.user_id, &id, &p)
        .await?
        .ok_or_else(|| ApiError::not_found("no such identity"))?;
    tx.commit().await?;
    s.store.announce().await;
    Ok(Json(updated))
}

async fn remove_identity(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = s.store.begin().await?;
    if !list_user_identities(&mut tx, &ctx.user_id)
        .await?
        .iter()
        .any(|i| i.id.as_str() == id)
    {
        return Err(ApiError::not_found("no such identity"));
    }
    if !delete_identity(&mut tx, &ctx.user_id, &id).await? {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            "primary_identity",
            "the account's own address cannot be removed",
        ));
    }
    tx.commit().await?;
    s.store.announce().await;
    Ok(StatusCode::NO_CONTENT)
}

async fn reply_identity(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<Json<ReplyIdentity>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    let msg = get_message(&mut conn, &id)
        .await?
        .filter(|m| m.user_id == ctx.user_id)
        .ok_or_else(|| ApiError::not_found("no such message"))?;
    let all = list_user_identities(&mut conn, &ctx.user_id).await?;
    let emails = |l: &[mael_proto::Address]| l.iter().map(|a| a.email.clone()).collect::<Vec<_>>();
    let chosen = mael_sync::identity::choose_reply_identity(
        &all,
        &msg.account_id,
        &emails(&msg.headers.from),
        &emails(&msg.headers.to),
        &emails(&msg.headers.cc),
    )
    .ok_or_else(|| ApiError::not_found("no identity to reply as"))?;
    Ok(Json(ReplyIdentity {
        identity_id: IdentityId::new(chosen.id.as_str()),
    }))
}

#[derive(Deserialize)]
struct SuggestQuery {
    #[serde(default)]
    q: String,
    limit: Option<i64>,
}

async fn suggest_contacts(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(q): Query<SuggestQuery>,
) -> Result<Json<ContactSuggestions>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    let rows = suggest(&mut conn, &ctx.user_id, &q.q, q.limit.unwrap_or(8)).await?;
    Ok(Json(ContactSuggestions {
        suggestions: rows
            .into_iter()
            .map(|(email, name)| ContactSuggestion { name, email })
            .collect(),
    }))
}

#[derive(Deserialize)]
struct SummaryQuery {
    email: String,
}

async fn contact_summary(
    State(s): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(q): Query<SummaryQuery>,
) -> Result<Json<SenderSummary>, ApiError> {
    let mut conn = s.store.pool().acquire().await?;
    summary(&mut conn, &ctx.user_id, &q.email, 10)
        .await?
        .map(Json)
        .ok_or_else(|| ApiError::bad_request("that is not a plain email address"))
}
