//! Read-only calendar: the agenda, conflicts on invitations and free slots.
//!
//! Mael only ever reads events. Provider ids, etags and series ids are stored so that a later
//! write path (a full agenda app) can build on the same records. Descriptions and attendee lists
//! are never stored.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::{AccountId, Timestamp};

/// Whether an account's calendar can be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum CalendarState {
    /// Events are synced.
    Enabled,
    /// The sign-in predates calendar access (or it was refused): reconnect the account.
    NeedsReconnect,
    /// The account type has no calendar (IMAP).
    Unsupported,
}

/// Calendar status of one account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AccountCalendarStatus {
    /// The account.
    pub account_id: AccountId,
    /// Whether its events are read.
    pub state: CalendarState,
    /// When events were last synced.
    pub synced_at: Option<Timestamp>,
    /// The last provider error, never event content.
    pub error: Option<String>,
}

/// `GET /api/v1/agenda/status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AgendaStatus {
    /// One entry per account.
    pub accounts: Vec<AccountCalendarStatus>,
    /// At least one account has its calendar enabled: the agenda and "Insert availability" make sense.
    pub any_enabled: bool,
}

/// How the person answered an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum EventResponse {
    /// The person organizes the event or nothing was asked of them.
    None,
    /// Accepted.
    Accepted,
    /// Tentatively accepted.
    Tentative,
    /// Declined (hidden from the agenda).
    Declined,
    /// Not answered yet.
    NeedsAction,
}

/// One calendar event (an occurrence, for recurring events).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct CalendarEvent {
    /// Mael's id.
    pub id: String,
    /// Account whose calendar holds the event.
    pub account_id: AccountId,
    /// Provider calendar id.
    pub calendar_id: String,
    /// Calendar name.
    pub calendar_name: String,
    /// Index 1..=12 into the `account-N` colour tokens (the account's colour).
    pub color: u8,
    /// Title; empty when the event has none.
    pub title: String,
    /// Start, unix ms (midnight in `tz` for all-day events).
    pub start_ms: Timestamp,
    /// End, unix ms, exclusive.
    pub end_ms: Timestamp,
    /// IANA zone the event was created in, when known.
    pub tz: Option<String>,
    /// A date without a time. `start_ms`/`end_ms` are the days' midnights in `tz` (UTC when unknown).
    pub all_day: bool,
    /// Where it happens.
    pub location: Option<String>,
    /// The person's answer.
    pub response: EventResponse,
    /// The event blocks time (false for "free" events).
    pub busy: bool,
    /// Link that opens the event in Google Calendar or Outlook.
    pub web_link: Option<String>,
    /// How many people are invited.
    pub attendee_count: u32,
}

/// `GET /api/v1/agenda?from=&to=`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Agenda {
    /// Events overlapping the range, earliest first. Cancelled and declined events are left out.
    pub events: Vec<CalendarEvent>,
    /// Status at the time of the request.
    pub status: AgendaStatus,
}

/// An event that overlaps an invitation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ConflictRef {
    /// Title of the other event.
    pub title: String,
    /// Start, unix ms.
    pub start_ms: Timestamp,
    /// End, unix ms.
    pub end_ms: Timestamp,
    /// The other event is all-day.
    pub all_day: bool,
}

/// A free stretch of time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FreeSlot {
    /// Start, unix ms.
    pub start_ms: Timestamp,
    /// End, unix ms.
    pub end_ms: Timestamp,
}

/// `GET /api/v1/agenda/free`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FreeSlots {
    /// Suggested slots, earliest first, spread across the days.
    pub slots: Vec<FreeSlot>,
    /// The zone the working hours were applied in.
    pub time_zone: String,
    /// When the events used were last synced (unix ms); `None` when never.
    pub synced_at: Option<Timestamp>,
}
