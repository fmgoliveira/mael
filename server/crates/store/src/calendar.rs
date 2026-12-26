//! Read-only calendar storage: which accounts have a readable calendar, their calendars and
//! the events in a sliding window. Server-local; clients fetch it through the agenda API.
//! Never holds event descriptions or attendee lists, and nothing here is logged.

use mael_proto::{AccountId, CalendarEvent, CalendarState, EventResponse, Timestamp};
use sqlx::{Row, SqliteConnection};

use crate::codec::{enum_from_str, enum_to_str};
use crate::Result;

/// A calendar as the provider lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewCalendar {
    /// Provider id.
    pub remote_id: String,
    /// Display name.
    pub name: String,
    /// The account's main calendar.
    pub is_primary: bool,
}

/// An event ready to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEvent {
    /// Provider id of this occurrence.
    pub provider_event_id: String,
    /// Provider id of the recurring series, if any.
    pub series_id: Option<String>,
    /// Provider change tag.
    pub etag: Option<String>,
    /// Title (may be empty).
    pub title: String,
    /// Start, unix ms.
    pub start_ms: i64,
    /// End, unix ms, exclusive.
    pub end_ms: i64,
    /// IANA zone, when known.
    pub tz: Option<String>,
    /// Date-only event.
    pub all_day: bool,
    /// Location.
    pub location: Option<String>,
    /// `confirmed`, `tentative` or `cancelled`.
    pub status: String,
    /// The person's answer.
    pub response: EventResponse,
    /// Blocks time.
    pub busy: bool,
    /// Link into the provider's web app.
    pub web_link: Option<String>,
    /// People invited.
    pub attendee_count: u32,
}

/// Stored calendar state of an account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CalendarAccountRow {
    /// Account.
    pub account_id: String,
    /// State; `None` when the account has no row (connected before calendar access existed).
    pub state: Option<CalendarState>,
    /// Last successful sync, unix ms.
    pub synced_at: Option<i64>,
    /// Last error text.
    pub error: Option<String>,
}

/// Records the calendar state of an account. `synced_at` is kept when `None`.
pub async fn set_state(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    state: CalendarState,
    synced_at: Option<i64>,
    error: Option<&str>,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO calendar_account (account_id, user_id, state, synced_at, error)
         VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT(account_id) DO UPDATE SET state = excluded.state, error = excluded.error,
             synced_at = COALESCE(excluded.synced_at, calendar_account.synced_at)",
    )
    .bind(account_id)
    .bind(user_id)
    .bind(enum_to_str(&state))
    .bind(synced_at)
    .bind(error)
    .execute(conn)
    .await?;
    Ok(())
}

/// Notes the last error of an account that already has a calendar row (nothing is created).
pub async fn note_error(conn: &mut SqliteConnection, account_id: &str, error: &str) -> Result<()> {
    sqlx::query("UPDATE calendar_account SET error = ?2 WHERE account_id = ?1")
        .bind(account_id)
        .bind(error)
        .execute(conn)
        .await?;
    Ok(())
}

/// Forgets what is known about an account's calendar access (after a reconnect, which may have
/// granted it): the next sync probes again.
pub async fn reset_state(conn: &mut SqliteConnection, account_id: &str) -> Result<()> {
    sqlx::query("DELETE FROM calendar_account WHERE account_id = ?1")
        .bind(account_id)
        .execute(conn)
        .await?;
    Ok(())
}

/// The stored state of one account.
pub async fn get_state(
    conn: &mut SqliteConnection,
    account_id: &str,
) -> Result<Option<CalendarAccountRow>> {
    let row = sqlx::query(
        "SELECT account_id, state, synced_at, error FROM calendar_account WHERE account_id = ?1",
    )
    .bind(account_id)
    .fetch_optional(conn)
    .await?;
    row.map(|r| row_to_state(&r)).transpose()
}

fn row_to_state(r: &sqlx::sqlite::SqliteRow) -> Result<CalendarAccountRow> {
    let s: String = r.get("state");
    Ok(CalendarAccountRow {
        account_id: r.get("account_id"),
        state: Some(enum_from_str(&s)?),
        synced_at: r.get("synced_at"),
        error: r.get("error"),
    })
}

/// Calendar state of every account of the user that has a row.
pub async fn list_states(
    conn: &mut SqliteConnection,
    user_id: &str,
) -> Result<Vec<CalendarAccountRow>> {
    let rows = sqlx::query(
        "SELECT account_id, state, synced_at, error FROM calendar_account WHERE user_id = ?1",
    )
    .bind(user_id)
    .fetch_all(conn)
    .await?;
    rows.iter().map(row_to_state).collect()
}

/// Replaces everything stored for an account with the given calendars and events (the provider
/// is asked for the whole window each time, so what is missing was deleted or moved out).
pub async fn replace_account_events(
    conn: &mut SqliteConnection,
    user_id: &str,
    account_id: &str,
    data: &[(NewCalendar, Vec<NewEvent>)],
) -> Result<()> {
    sqlx::query("DELETE FROM calendar_event WHERE account_id = ?1")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    sqlx::query("DELETE FROM calendar WHERE account_id = ?1")
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    for (cal, events) in data {
        let cal_id = format!("{account_id}:{}", cal.remote_id);
        sqlx::query(
            "INSERT INTO calendar (id, user_id, account_id, remote_id, name, is_primary)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        )
        .bind(&cal_id)
        .bind(user_id)
        .bind(account_id)
        .bind(&cal.remote_id)
        .bind(&cal.name)
        .bind(cal.is_primary)
        .execute(&mut *conn)
        .await?;
        for e in events {
            sqlx::query(
                "INSERT OR REPLACE INTO calendar_event
                 (id, user_id, account_id, calendar_id, provider_event_id, series_id, etag, title,
                  start_ms, end_ms, tz, all_day, location, status, response, busy, web_link,
                  attendee_count)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
            )
            .bind(format!("{cal_id}:{}", e.provider_event_id))
            .bind(user_id)
            .bind(account_id)
            .bind(&cal_id)
            .bind(&e.provider_event_id)
            .bind(&e.series_id)
            .bind(&e.etag)
            .bind(&e.title)
            .bind(e.start_ms)
            .bind(e.end_ms)
            .bind(&e.tz)
            .bind(e.all_day)
            .bind(&e.location)
            .bind(&e.status)
            .bind(enum_to_str(&e.response))
            .bind(e.busy)
            .bind(&e.web_link)
            .bind(i64::from(e.attendee_count))
            .execute(&mut *conn)
            .await?;
        }
    }
    Ok(())
}

/// Removes everything stored for an account (it was removed or lost calendar access).
pub async fn clear_account(conn: &mut SqliteConnection, account_id: &str) -> Result<()> {
    for t in ["calendar_event", "calendar"] {
        sqlx::query(sqlx::AssertSqlSafe(format!(
            "DELETE FROM {t} WHERE account_id = ?1"
        )))
        .bind(account_id)
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Events overlapping `[from, to)` across the user's accounts, earliest first. Cancelled and
/// declined events are left out.
pub async fn events_between(
    conn: &mut SqliteConnection,
    user_id: &str,
    from_ms: i64,
    to_ms: i64,
) -> Result<Vec<CalendarEvent>> {
    let rows = sqlx::query(
        "SELECT e.*, c.name AS calendar_name, a.color AS color
         FROM calendar_event e
         JOIN calendar c ON c.id = e.calendar_id
         JOIN account a ON a.id = e.account_id AND a.deleted = 0
         WHERE e.user_id = ?1 AND e.end_ms > ?2 AND e.start_ms < ?3
           AND e.status != 'cancelled' AND e.response != 'declined'
         ORDER BY e.all_day DESC, e.start_ms, e.end_ms, e.id",
    )
    .bind(user_id)
    .bind(from_ms)
    .bind(to_ms)
    .fetch_all(conn)
    .await?;
    rows.iter()
        .map(|r| {
            let response: String = r.get("response");
            Ok(CalendarEvent {
                id: r.get("id"),
                account_id: AccountId::new(r.get::<String, _>("account_id")),
                calendar_id: r.get("calendar_id"),
                calendar_name: r.get("calendar_name"),
                color: r.get::<i64, _>("color").clamp(1, 12) as u8,
                title: r.get("title"),
                start_ms: Timestamp(r.get("start_ms")),
                end_ms: Timestamp(r.get("end_ms")),
                tz: r.get("tz"),
                all_day: r.get("all_day"),
                location: r.get("location"),
                response: enum_from_str(&response)?,
                busy: r.get("busy"),
                web_link: r.get("web_link"),
                attendee_count: r.get::<i64, _>("attendee_count").max(0) as u32,
            })
        })
        .collect()
}
