//! `/api/v1/agenda`: the read-only calendar. Events come from the server's own copy (synced
//! from Google and Microsoft every ten minutes), so every client sees the same agenda and
//! offline clients can keep the last answer. Nothing here logs event content.

use axum::extract::{Query, State};
use axum::routing::get;
use axum::{Extension, Json, Router};
use mael_core::auth::AuthContext;
use mael_proto::{
    AccountCalendarStatus, Agenda, AgendaStatus, CalendarState, FreeSlots, Provider, Timestamp,
};
use mael_store::accounts::list_accounts;
use mael_store::calendar as db;
use mael_store::settings::get_value;
use mael_sync::calendar::{free_slots, parse_zone, FreeQuery, CALENDAR_TTL_SECS};
use serde::Deserialize;

use super::error::ApiError;
use crate::state::AppState;

const DAY_MS: i64 = 86_400_000;
/// Longest range one request may ask for.
const MAX_RANGE_DAYS: i64 = 62;

/// Routes (need a bearer token).
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/agenda", get(agenda))
        .route("/agenda/status", get(status))
        .route("/agenda/free", get(free))
}

fn now_ms() -> i64 {
    super::accounts::now_ms()
}

/// Calendar state of every account of the user.
pub async fn build_status(state: &AppState, user_id: &str) -> Result<AgendaStatus, ApiError> {
    let mut conn = state.store.pool().acquire().await?;
    let accounts = list_accounts(&mut conn, user_id).await?;
    let rows = db::list_states(&mut conn, user_id).await?;
    let accounts: Vec<AccountCalendarStatus> = accounts
        .iter()
        .map(|a| {
            let row = rows.iter().find(|r| r.account_id == a.id);
            let (state, synced_at, error) = match (a.provider, row) {
                (Provider::Imap, _) => (CalendarState::Unsupported, None, None),
                // Connected before calendar access existed, or access was refused.
                (_, None) => (CalendarState::NeedsReconnect, None, None),
                (_, Some(r)) => (
                    r.state.unwrap_or(CalendarState::NeedsReconnect),
                    r.synced_at,
                    r.error.clone(),
                ),
            };
            AccountCalendarStatus {
                account_id: mael_proto::AccountId::new(&a.id),
                state,
                synced_at: synced_at.map(Timestamp),
                error,
            }
        })
        .collect();
    let any_enabled = accounts.iter().any(|a| a.state == CalendarState::Enabled);
    Ok(AgendaStatus {
        accounts,
        any_enabled,
    })
}

/// Asks the sync of every enabled account whose events are older than the freshness limit to
/// read again now. Does not wait for it.
fn refresh_if_stale(state: &AppState, status: &AgendaStatus, max_age_secs: i64) {
    let cutoff = now_ms() - max_age_secs * 1000;
    for a in &status.accounts {
        if a.state == CalendarState::Enabled && a.synced_at.is_none_or(|t| t.0 < cutoff) {
            let (store, sup, id) = (
                state.store.clone(),
                state.supervisor.clone(),
                a.account_id.as_str().to_owned(),
            );
            tokio::spawn(async move {
                let _ = mael_store::sqlx::query("DELETE FROM counter WHERE name = ?1")
                    .bind(mael_sync::calendar::counter_key(&id))
                    .execute(store.pool())
                    .await;
                sup.sync_now(&id);
            });
        }
    }
}

async fn status(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
) -> Result<Json<AgendaStatus>, ApiError> {
    Ok(Json(build_status(&state, &ctx.user_id).await?))
}

#[derive(Deserialize)]
struct RangeParams {
    /// Start of the range, unix ms.
    from: i64,
    /// End of the range, unix ms.
    to: i64,
}

async fn agenda(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<RangeParams>,
) -> Result<Json<Agenda>, ApiError> {
    if p.to <= p.from || p.to - p.from > MAX_RANGE_DAYS * DAY_MS {
        return Err(ApiError::bad_request(
            "`from` must be before `to`, at most 62 days apart",
        ));
    }
    let status = build_status(&state, &ctx.user_id).await?;
    refresh_if_stale(&state, &status, CALENDAR_TTL_SECS);
    let mut conn = state.store.pool().acquire().await?;
    let events = db::events_between(&mut conn, &ctx.user_id, p.from, p.to).await?;
    Ok(Json(Agenda { events, status }))
}

#[derive(Deserialize)]
struct FreeParams {
    /// Start of the search, unix ms. Default: now.
    from: Option<i64>,
    /// Working days to look at (1-14). Default 5.
    days: Option<u32>,
    /// Slot length in minutes (5-480). Default 30.
    duration: Option<u32>,
    /// Gap around busy events in minutes. Default: the saved setting.
    buffer: Option<u32>,
    /// Most slots to return (1-20). Default 8.
    limit: Option<usize>,
    /// IANA zone of the working hours. Default: the saved setting, else UTC.
    tz: Option<String>,
}

/// `HH:MM` as minutes after midnight.
fn minutes(v: Option<serde_json::Value>, default: u32) -> u32 {
    v.as_ref()
        .and_then(|v| v.as_str())
        .and_then(|s| {
            let (h, m) = s.split_once(':')?;
            let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
            (h < 24 && m < 60).then_some(h * 60 + m)
        })
        .unwrap_or(default)
}

async fn free(
    State(state): State<AppState>,
    Extension(ctx): Extension<AuthContext>,
    Query(p): Query<FreeParams>,
) -> Result<Json<FreeSlots>, ApiError> {
    let status = build_status(&state, &ctx.user_id).await?;
    // The answer must not be older than 15 minutes: ask for a read when it is.
    refresh_if_stale(&state, &status, 15 * 60);
    let mut conn = state.store.pool().acquire().await?;
    let u = ctx.user_id.as_str();
    let work_days = get_value(&mut conn, u, "calendar.work_days").await?;
    let start = get_value(&mut conn, u, "calendar.work_start").await?;
    let end = get_value(&mut conn, u, "calendar.work_end").await?;
    let buffer = get_value(&mut conn, u, "calendar.buffer_min").await?;
    let saved_tz = get_value(&mut conn, u, "calendar.time_zone").await?;
    let tz_name =
        p.tz.or_else(|| saved_tz.and_then(|v| v.as_str().map(str::to_owned)))
            .unwrap_or_else(|| "UTC".into());
    let tz = parse_zone(&tz_name).ok_or_else(|| ApiError::bad_request("unknown time zone"))?;
    let mut days = [true, true, true, true, true, false, false];
    if let Some(list) = work_days.as_ref().and_then(|v| v.as_array()) {
        days = [false; 7];
        for d in list
            .iter()
            .filter_map(|d| d.as_u64())
            .filter(|d| (1..=7).contains(d))
        {
            days[d as usize - 1] = true;
        }
    }
    let q = FreeQuery {
        now_ms: p.from.unwrap_or_else(now_ms).max(now_ms()),
        tz,
        work_days: days,
        work_start_min: minutes(start, 9 * 60),
        work_end_min: minutes(end, 18 * 60),
        duration_min: p.duration.unwrap_or(30).clamp(5, 480),
        buffer_min: p
            .buffer
            .or_else(|| buffer.and_then(|v| v.as_u64()).map(|v| v as u32))
            .unwrap_or(0)
            .min(240),
        days: p.days.unwrap_or(5).clamp(1, 14),
        limit: p.limit.unwrap_or(8).clamp(1, 20),
    };
    if q.work_days.iter().all(|d| !d) {
        return Err(ApiError::bad_request("no working days are set"));
    }
    let events =
        db::events_between(&mut conn, &ctx.user_id, q.now_ms, q.now_ms + 60 * DAY_MS).await?;
    let synced_at = status
        .accounts
        .iter()
        .filter(|a| a.state == CalendarState::Enabled)
        .filter_map(|a| a.synced_at)
        .min();
    Ok(Json(FreeSlots {
        slots: free_slots(&events, &q),
        time_zone: tz_name,
        synced_at,
    }))
}
