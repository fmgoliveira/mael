//! Scheduled mail, rules and the Gatekeeper queue.
//!
//! Like the library, all of it also arrives on `GET /api/v1/changes`; the list endpoints serve
//! first load and tooling.

use axum::extract::Path;
use axum::extract::State;
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{Action, Rule, RuleOrder, RuleTest, ScheduledSend};
use mael_store::mailboxes::get_mailbox;
use mael_store::outbox::{list_outbox, scheduled_send};
use mael_store::rules::{delete_rule, list_rules, put_rule, MAX_RULES};
use mael_sync::rules::{category_rule_id, validate};

use super::error::ApiError;
use crate::state::AppState;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/scheduled", get(scheduled))
        .route("/rules", get(rules_list))
        .route("/rules/order", post(rules_order))
        .route("/rules/test", post(rules_test))
        .route("/rules/{id}", put(rules_put).delete(rules_delete))
}

/// Checks a rule a client sent, including that its mailboxes are the user's own.
async fn check_rule(state: &AppState, user_id: &str, rule: &Rule) -> Result<(), ApiError> {
    validate(rule).map_err(ApiError::bad_request)?;
    let mut conn = state.store.pool().acquire().await?;
    for a in &rule.actions {
        if let Action::Label { mailbox_id } | Action::Move { mailbox_id } = a {
            let ok = get_mailbox(&mut conn, mailbox_id.as_str())
                .await?
                .is_some_and(|m| m.user_id == user_id);
            if !ok {
                return Err(ApiError::bad_request("that folder or label does not exist"));
            }
        }
    }
    Ok(())
}

async fn rules_list(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<Vec<Rule>>, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    Ok(Json(list_rules(&mut conn, &ctx.user_id).await?))
}

async fn rules_put(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
    Json(mut rule): Json<Rule>,
) -> Result<Json<Rule>, ApiError> {
    if rule.id != id {
        return Err(ApiError::bad_request("the id in the path and body differ"));
    }
    rule.name = rule.name.trim().to_owned();
    check_rule(&state, &ctx.user_id, &rule).await?;
    let mut tx = state.store.begin().await?;
    let existing = list_rules(&mut tx, &ctx.user_id).await?;
    let current = existing.iter().find(|r| r.id == id);
    if current.is_none() && existing.len() >= MAX_RULES {
        return Err(ApiError::bad_request("too many rules"));
    }
    // The origin is Mael's own bookkeeping; clients cannot set or clear it.
    rule.origin = current.and_then(|r| r.origin.clone());
    if current.is_none() {
        rule.position = existing
            .iter()
            .map(|r| r.position)
            .max()
            .map_or(0, |p| p + 1);
    } else if let Some(c) = current {
        rule.position = c.position;
    }
    if put_rule(&mut tx, &ctx.user_id, &rule).await?.is_none() {
        return Err(ApiError::not_found("no such rule"));
    }
    tx.commit().await?;
    state.store.announce().await;
    Ok(Json(rule))
}

async fn rules_delete(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Path(id): Path<String>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.store.begin().await?;
    let rules = list_rules(&mut tx, &ctx.user_id).await?;
    if !delete_rule(&mut tx, &ctx.user_id, &id).await? {
        return Err(ApiError::not_found("no such rule"));
    }
    // A remembered category correction is also a sender override: forget both.
    if let Some(r) = rules
        .iter()
        .find(|r| r.id == id && r.origin.as_deref() == Some("category"))
    {
        for c in &r.conditions {
            if let mael_proto::Condition::From { value } = c {
                if category_rule_id(value) == id {
                    mael_store::senders::clear_category_override(&mut tx, &ctx.user_id, value)
                        .await?;
                }
            }
        }
    }
    tx.commit().await?;
    state.store.announce().await;
    Ok(StatusCode::NO_CONTENT)
}

async fn rules_order(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(body): Json<RuleOrder>,
) -> Result<StatusCode, ApiError> {
    let mut tx = state.store.begin().await?;
    let mut rules = list_rules(&mut tx, &ctx.user_id).await?;
    let mut pos = 0;
    // Listed ids first in the given order, anything not listed after them.
    let mut ordered = Vec::new();
    for id in &body.ids {
        if let Some(i) = rules.iter().position(|r| &r.id == id) {
            ordered.push(rules.remove(i));
        }
    }
    ordered.extend(rules);
    for mut r in ordered {
        if r.position != pos {
            r.position = pos;
            put_rule(&mut tx, &ctx.user_id, &r).await?;
        }
        pos += 1;
    }
    tx.commit().await?;
    state.store.announce().await;
    Ok(StatusCode::NO_CONTENT)
}

async fn rules_test(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Json(rule): Json<Rule>,
) -> Result<Json<RuleTest>, ApiError> {
    check_rule(&state, &ctx.user_id, &rule).await?;
    let matches = state
        .ops
        .count_rule_matches(&ctx.user_id, &rule)
        .await
        .map_err(ApiError::internal)?;
    Ok(Json(RuleTest { matches }))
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
    out.extend(mael_store::provider_scheduled::list(&mut conn, &ctx.user_id).await?);
    out.sort_by_key(|s| s.send_at.0);
    Ok(Json(out))
}
