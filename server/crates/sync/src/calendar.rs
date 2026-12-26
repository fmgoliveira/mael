//! Calendar logic that does not touch a provider or the database: reading times, finding
//! conflicts and finding free slots. Time zones come from the IANA database (`chrono-tz`), so
//! DST changes are handled; nothing here logs event content.

use crate::adapter::{CalendarWindow, ProviderAdapter, ProviderError, RemoteCalendar, RemoteEvent};
use chrono::{
    DateTime, Datelike, Duration, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Timelike,
};
use chrono_tz::Tz;
use mael_proto::{CalendarEvent, CalendarState, ConflictRef, EventResponse, FreeSlot, Timestamp};

const MIN_MS: i64 = 60_000;
const DAY_MS: i64 = 86_400_000;
/// Free slots start on a quarter of an hour.
const GRID_MS: i64 = 15 * MIN_MS;

/// An IANA zone by name; `None` for unknown names (including Windows zone names).
pub fn parse_zone(name: &str) -> Option<Tz> {
    name.trim().parse().ok()
}

/// Reads an RFC 3339 time (`2024-12-03T10:00:00+01:00`, `…Z`) as unix ms.
pub fn parse_rfc3339_ms(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|d| d.timestamp_millis())
}

/// Unix ms as an RFC 3339 UTC time (`2027-01-12T10:00:00Z`).
pub fn rfc3339_ms(ms: i64) -> String {
    DateTime::from_timestamp_millis(ms)
        .map(|d| d.format("%Y-%m-%dT%H:%M:%SZ").to_string())
        .unwrap_or_default()
}

fn naive(iso: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(iso, "%Y-%m-%dT%H:%M:%S%.f").ok()
}

/// The instant of a wall-clock time in `tz`. A time skipped by a DST jump moves forward by the
/// gap; a repeated time takes its first occurrence.
pub fn local_to_ms(n: NaiveDateTime, tz: Tz) -> i64 {
    match tz.from_local_datetime(&n) {
        LocalResult::Single(d) => d.timestamp_millis(),
        LocalResult::Ambiguous(first, _) => first.timestamp_millis(),
        LocalResult::None => {
            // Inside the gap: the same wall time one hour later exists on every real zone.
            let shifted = n + Duration::hours(1);
            tz.from_local_datetime(&shifted)
                .earliest()
                .map_or_else(|| n.and_utc().timestamp_millis(), |d| d.timestamp_millis())
        }
    }
}

/// Reads an iCalendar-style time: `YYYY-MM-DD` (all day), `YYYY-MM-DDTHH:MM:SS` in `zone`, or the
/// same with a trailing `Z` (UTC). Unknown or missing zones count as `fallback`.
pub fn invite_time_ms(iso: &str, zone: Option<&str>, fallback: Tz) -> Option<i64> {
    if let Some(utc) = iso.strip_suffix('Z') {
        return Some(naive(utc)?.and_utc().timestamp_millis());
    }
    let tz = zone.and_then(parse_zone).unwrap_or(fallback);
    if iso.len() == 10 {
        let d = NaiveDate::parse_from_str(iso, "%Y-%m-%d").ok()?;
        return Some(local_to_ms(d.and_hms_opt(0, 0, 0)?, tz));
    }
    Some(local_to_ms(naive(iso)?, tz))
}

fn overlaps(a_start: i64, a_end: i64, b_start: i64, b_end: i64) -> bool {
    // Adjacent events (one ends when the other starts) do not conflict. A zero-length event
    // counts as a point.
    a_start < b_end.max(b_start + 1) && b_start < a_end.max(a_start + 1)
}

/// Events that overlap `[start, end)` and block time. Declined and cancelled events are not in
/// the agenda to begin with; all-day events count only when marked busy.
pub fn conflicts(start: i64, end: i64, events: &[CalendarEvent]) -> Vec<ConflictRef> {
    events
        .iter()
        .filter(|e| e.busy && e.response != EventResponse::Declined)
        .filter(|e| overlaps(start, end, e.start_ms.0, e.end_ms.0))
        .map(|e| ConflictRef {
            title: e.title.clone(),
            start_ms: e.start_ms,
            end_ms: e.end_ms,
            all_day: e.all_day,
        })
        .collect()
}

/// What to look for.
#[derive(Debug, Clone)]
pub struct FreeQuery {
    /// Now, unix ms. Nothing earlier is offered.
    pub now_ms: i64,
    /// Zone of the working hours.
    pub tz: Tz,
    /// Working days, Monday first.
    pub work_days: [bool; 7],
    /// Start of the working day, minutes after midnight.
    pub work_start_min: u32,
    /// End of the working day, minutes after midnight.
    pub work_end_min: u32,
    /// Length of a slot in minutes.
    pub duration_min: u32,
    /// Gap kept before and after every busy event, minutes.
    pub buffer_min: u32,
    /// How many working days to look at, starting today.
    pub days: u32,
    /// Most slots to return.
    pub limit: usize,
}

fn day_bounds(d: NaiveDate, q: &FreeQuery) -> Option<(i64, i64)> {
    let at = |m: u32| {
        let t = d.and_hms_opt(m / 60, m % 60, 0)?;
        Some(local_to_ms(t, q.tz))
    };
    let (s, e) = (at(q.work_start_min)?, at(q.work_end_min.min(24 * 60 - 1))?);
    (e > s).then_some((s, e))
}

/// Free slots inside working hours, earliest first, taken evenly from the days. Busy time is
/// widened by the buffer on both sides, so no slot touches a busy event or its buffer.
pub fn free_slots(busy: &[CalendarEvent], q: &FreeQuery) -> Vec<FreeSlot> {
    let dur = i64::from(q.duration_min.max(1)) * MIN_MS;
    let buf = i64::from(q.buffer_min) * MIN_MS;
    let mut blocks: Vec<(i64, i64)> = busy
        .iter()
        .filter(|e| e.busy && e.response != EventResponse::Declined)
        .map(|e| (e.start_ms.0 - buf, e.end_ms.0.max(e.start_ms.0 + 1) + buf))
        .collect();
    blocks.sort_unstable();

    let today =
        q.tz.timestamp_millis_opt(q.now_ms)
            .single()
            .map(|d| d.date_naive());
    let Some(mut day) = today else {
        return Vec::new();
    };
    // Quarter-hour grid at or after now.
    let earliest = (q.now_ms + GRID_MS - 1).div_euclid(GRID_MS) * GRID_MS;
    let mut per_day: Vec<Vec<FreeSlot>> = Vec::new();
    let mut working_days = 0;
    for _ in 0..90 {
        if working_days >= q.days {
            break;
        }
        let wd = day.weekday().num_days_from_monday() as usize;
        if q.work_days[wd] {
            working_days += 1;
            if let Some((s, e)) = day_bounds(day, q) {
                per_day.push(slots_in(s.max(earliest), e, dur, &blocks));
            }
        }
        day = day.succ_opt().unwrap_or(day);
    }
    // Round robin: the first slot of each day, then the second, and so on.
    let mut out = Vec::new();
    let mut round = 0;
    while out.len() < q.limit {
        let mut any = false;
        for d in &per_day {
            if let Some(s) = d.get(round) {
                any = true;
                if out.len() < q.limit {
                    out.push(*s);
                }
            }
        }
        if !any {
            break;
        }
        round += 1;
    }
    out.sort_by_key(|s| s.start_ms);
    out
}

/// Back-to-back slots of `dur` inside `[from, to)` that avoid every block. Starts stay on the
/// quarter-hour grid.
fn slots_in(from: i64, to: i64, dur: i64, blocks: &[(i64, i64)]) -> Vec<FreeSlot> {
    let mut out = Vec::new();
    let mut t = from.div_euclid(GRID_MS) * GRID_MS;
    if t < from {
        t += GRID_MS;
    }
    while t + dur <= to {
        match blocks.iter().find(|(bs, be)| t < *be && *bs < t + dur) {
            Some((_, be)) => {
                // Jump past the block, back onto the grid.
                t = (*be + GRID_MS - 1).div_euclid(GRID_MS) * GRID_MS;
            }
            None => {
                out.push(FreeSlot {
                    start_ms: Timestamp(t),
                    end_ms: Timestamp(t + dur),
                });
                t += (dur + GRID_MS - 1).div_euclid(GRID_MS) * GRID_MS;
            }
        }
    }
    out
}

/// How long events stay fresh before a sync pass reads them again.
pub const CALENDAR_TTL_SECS: i64 = 600;
/// Days before today kept in the window.
const WINDOW_BEHIND_DAYS: i64 = 1;
/// Days after today kept in the window.
const WINDOW_AHEAD_DAYS: i64 = 60;
/// Most calendars read per account.
const MAX_CALENDARS: usize = 15;

/// The counter that tells when an account's calendar was last read.
pub fn counter_key(account_id: &str) -> String {
    format!("calendar:{account_id}")
}

fn to_new(e: RemoteEvent) -> mael_store::calendar::NewEvent {
    mael_store::calendar::NewEvent {
        provider_event_id: e.id,
        series_id: e.series_id,
        etag: e.etag,
        title: e.title,
        start_ms: e.start_ms,
        end_ms: e.end_ms,
        tz: e.tz,
        all_day: e.all_day,
        location: e.location,
        status: e.status,
        response: e.response,
        busy: e.busy,
        web_link: e.web_link,
        attendee_count: e.attendee_count,
    }
}

async fn read_all(
    adapter: &mut dyn ProviderAdapter,
    window: CalendarWindow,
) -> Option<Result<Vec<(RemoteCalendar, Vec<RemoteEvent>)>, ProviderError>> {
    let source = adapter.calendar()?;
    Some(
        async {
            let mut out = Vec::new();
            for cal in source
                .list_calendars()
                .await?
                .into_iter()
                .take(MAX_CALENDARS)
            {
                let events = source.sync_events(&cal, window).await?;
                out.push((cal, events));
            }
            Ok(out)
        }
        .await,
    )
}

/// Reads the account's calendars into the store when the last read is older than
/// [`CALENDAR_TTL_SECS`]. Never fails a mail sync: errors are noted and the old events stay.
/// An account whose provider refuses calendar access is marked `needs_reconnect` and left
/// alone until the person reconnects it.
pub async fn refresh_calendar(
    adapter: &mut dyn ProviderAdapter,
    store: &mael_store::Store,
    user_id: &str,
    account_id: &str,
) {
    use mael_store::calendar as db;
    let key = counter_key(account_id);
    let now = crate::profile::now_secs();
    if now - crate::profile::counter(store, &key).await < CALENDAR_TTL_SECS {
        return;
    }
    let Ok(mut conn) = store.pool().acquire().await else {
        return;
    };
    let known = db::get_state(&mut conn, account_id).await.ok().flatten();
    drop(conn);
    if matches!(
        known.and_then(|k| k.state),
        Some(CalendarState::NeedsReconnect)
    ) {
        return;
    }
    let now_ms = now * 1000;
    let window = CalendarWindow {
        from_ms: now_ms - WINDOW_BEHIND_DAYS * DAY_MS,
        to_ms: now_ms + WINDOW_AHEAD_DAYS * DAY_MS,
    };
    let Some(result) = read_all(adapter, window).await else {
        return;
    };
    crate::profile::set_counter(store, &key, now).await;
    let stored = async {
        let mut tx = store.begin().await?;
        match &result {
            Ok(data) => {
                let rows: Vec<_> = data
                    .iter()
                    .map(|(c, ev)| {
                        (
                            db::NewCalendar {
                                remote_id: c.remote_id.clone(),
                                name: c.name.clone(),
                                is_primary: c.is_primary,
                            },
                            ev.iter().cloned().map(to_new).collect::<Vec<_>>(),
                        )
                    })
                    .collect();
                db::replace_account_events(&mut tx, user_id, account_id, &rows).await?;
                db::set_state(
                    &mut tx,
                    user_id,
                    account_id,
                    CalendarState::Enabled,
                    Some(now_ms),
                    None,
                )
                .await?;
            }
            // 401/403: the sign-in has no calendar scope (or it was withdrawn).
            Err(ProviderError::Auth(_) | ProviderError::Rejected(_)) => {
                db::clear_account(&mut tx, account_id).await?;
                db::set_state(
                    &mut tx,
                    user_id,
                    account_id,
                    CalendarState::NeedsReconnect,
                    None,
                    Some("calendar access was not granted"),
                )
                .await?;
            }
            Err(e) => {
                // Offline or throttled: keep what is stored and say why it is old.
                let text: String = e.to_string().chars().take(200).collect();
                db::note_error(&mut tx, account_id, &text).await?;
            }
        }
        tx.commit().await?;
        Ok::<(), mael_store::StoreError>(())
    }
    .await;
    if let Err(e) = stored {
        tracing::warn!(error = %e, "could not store the calendar");
    }
    if let Err(e) = &result {
        tracing::info!(account = %account_id, error = %e, "calendar not synced");
        crate::engine::record_if_rate_limited(store, account_id, e).await;
    }
}

/// Day length helper used in tests and by callers that need a rough window.
pub const fn day_ms() -> i64 {
    DAY_MS
}

/// Local hour of an instant (for tests).
pub fn local_hour(ms: i64, tz: Tz) -> Option<u32> {
    tz.timestamp_millis_opt(ms).single().map(|d| d.hour())
}

#[cfg(test)]
mod tests {
    use super::*;
    use mael_proto::AccountId;

    fn ev(start: i64, end: i64, busy: bool) -> CalendarEvent {
        CalendarEvent {
            id: "e".into(),
            account_id: AccountId::new("a"),
            calendar_id: "c".into(),
            calendar_name: "Calendar".into(),
            color: 1,
            title: "T".into(),
            start_ms: Timestamp(start),
            end_ms: Timestamp(end),
            tz: None,
            all_day: false,
            location: None,
            response: EventResponse::Accepted,
            busy,
            web_link: None,
            attendee_count: 0,
        }
    }

    fn at(tz: Tz, d: &str, h: u32, m: u32) -> i64 {
        let n = NaiveDate::parse_from_str(d, "%Y-%m-%d")
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap();
        local_to_ms(n, tz)
    }

    fn query(tz: Tz, now: i64) -> FreeQuery {
        FreeQuery {
            now_ms: now,
            tz,
            work_days: [true, true, true, true, true, false, false],
            work_start_min: 9 * 60,
            work_end_min: 18 * 60,
            duration_min: 30,
            buffer_min: 0,
            days: 1,
            limit: 100,
        }
    }

    #[test]
    fn conflicts_table() {
        let t = |h: i64| h * 3_600_000;
        type Case = (&'static str, (i64, i64), (i64, i64), bool, bool);
        let cases: [Case; 5] = [
            ("overlap", (t(10), t(11)), (t(10) + 1, t(12)), true, true),
            (
                "adjacent after",
                (t(10), t(11)),
                (t(11), t(12)),
                true,
                false,
            ),
            (
                "adjacent before",
                (t(10), t(11)),
                (t(9), t(10)),
                true,
                false,
            ),
            ("free event", (t(10), t(11)), (t(10), t(11)), false, false),
            ("contained", (t(9), t(17)), (t(12), t(13)), true, true),
        ];
        for (name, (s, e), (es, ee), busy, expect) in cases {
            let got = conflicts(s, e, &[ev(es, ee, busy)]);
            assert_eq!(!got.is_empty(), expect, "{name}");
        }
        let mut declined = ev(t(10), t(11), true);
        declined.response = EventResponse::Declined;
        assert!(conflicts(t(10), t(11), &[declined]).is_empty());
    }

    #[test]
    fn all_day_conflicts_only_when_busy() {
        let lisbon: Tz = "Europe/Lisbon".parse().unwrap();
        let day = at(lisbon, "2027-01-12", 0, 0);
        let mut all_day = ev(day, day + DAY_MS, false);
        all_day.all_day = true;
        let meeting = (day + 10 * 3_600_000, day + 11 * 3_600_000);
        assert!(conflicts(meeting.0, meeting.1, &[all_day.clone()]).is_empty());
        all_day.busy = true;
        assert_eq!(conflicts(meeting.0, meeting.1, &[all_day]).len(), 1);
    }

    #[test]
    fn invite_times_use_their_zone() {
        let fallback: Tz = "UTC".parse().unwrap();
        // Lisbon is UTC+0 in winter and UTC+1 in summer.
        let w = invite_time_ms("2027-01-12T10:00:00", Some("Europe/Lisbon"), fallback).unwrap();
        let s = invite_time_ms("2027-07-12T10:00:00", Some("Europe/Lisbon"), fallback).unwrap();
        assert_eq!(w, parse_rfc3339_ms("2027-01-12T10:00:00Z").unwrap());
        assert_eq!(s, parse_rfc3339_ms("2027-07-12T09:00:00Z").unwrap());
        assert_eq!(
            invite_time_ms("2027-01-12T10:00:00Z", Some("Asia/Tokyo"), fallback),
            Some(w)
        );
        // Unknown (Windows) names fall back to the user's zone.
        assert_eq!(
            invite_time_ms(
                "2027-01-12T10:00:00",
                Some("W. Europe Standard Time"),
                fallback
            ),
            Some(w)
        );
    }

    #[test]
    fn free_slots_respect_hours_events_and_buffer() {
        let tz: Tz = "Europe/Lisbon".parse().unwrap();
        let now = at(tz, "2027-01-12", 7, 0); // a Tuesday
        let mut q = query(tz, now);
        let busy = vec![ev(
            at(tz, "2027-01-12", 10, 0),
            at(tz, "2027-01-12", 11, 0),
            true,
        )];
        let slots = free_slots(&busy, &q);
        assert_eq!(
            slots.first().unwrap().start_ms.0,
            at(tz, "2027-01-12", 9, 0)
        );
        assert!(slots
            .iter()
            .all(|s| s.end_ms.0 <= at(tz, "2027-01-12", 18, 0)));
        for s in &slots {
            assert!(!overlaps(
                s.start_ms.0,
                s.end_ms.0,
                busy[0].start_ms.0,
                busy[0].end_ms.0
            ));
        }
        // 09:00-09:30, 09:30-10:00, then 11:00 on.
        assert_eq!(slots[2].start_ms.0, at(tz, "2027-01-12", 11, 0));
        q.buffer_min = 15;
        let slots = free_slots(&busy, &q);
        assert_eq!(slots[0].start_ms.0, at(tz, "2027-01-12", 9, 0));
        assert_eq!(slots[1].start_ms.0, at(tz, "2027-01-12", 11, 15));
        assert!(slots.iter().all(|s| {
            !overlaps(
                s.start_ms.0,
                s.end_ms.0,
                busy[0].start_ms.0 - 15 * MIN_MS,
                busy[0].end_ms.0 + 15 * MIN_MS,
            )
        }));
    }

    #[test]
    fn past_time_weekends_and_all_day_are_handled() {
        let tz: Tz = "Europe/Lisbon".parse().unwrap();
        // Saturday morning asks for one working day: Monday.
        let now = at(tz, "2027-01-16", 8, 0);
        let slots = free_slots(&[], &query(tz, now));
        assert_eq!(slots[0].start_ms.0, at(tz, "2027-01-18", 9, 0));
        // Tuesday 14:10: nothing before 14:15.
        let now = at(tz, "2027-01-12", 14, 10);
        let slots = free_slots(&[], &query(tz, now));
        assert_eq!(slots[0].start_ms.0, at(tz, "2027-01-12", 14, 15));
        // A busy all-day event takes the whole day.
        let day = at(tz, "2027-01-12", 0, 0);
        let mut all_day = ev(day, day + DAY_MS, true);
        all_day.all_day = true;
        assert!(free_slots(&[all_day], &query(tz, at(tz, "2027-01-12", 7, 0))).is_empty());
    }

    #[test]
    fn dst_day_keeps_wall_clock_hours() {
        // Europe/Lisbon moves to summer time on 2027-03-28 (a Sunday); use Monday 29th.
        let tz: Tz = "Europe/Lisbon".parse().unwrap();
        let now = at(tz, "2027-03-26", 20, 0);
        let mut q = query(tz, now);
        q.days = 3;
        q.limit = 100;
        let slots = free_slots(&[], &q);
        let monday = at(tz, "2027-03-29", 9, 0);
        assert!(slots.iter().any(|s| s.start_ms.0 == monday));
        // 09:00 local is 08:00 UTC after the change.
        assert_eq!(monday, parse_rfc3339_ms("2027-03-29T08:00:00Z").unwrap());
        for s in &slots {
            let h = local_hour(s.start_ms.0, tz).unwrap();
            assert!((9..18).contains(&h));
        }
    }

    #[test]
    fn slots_are_spread_over_the_days() {
        let tz: Tz = "Europe/Lisbon".parse().unwrap();
        let now = at(tz, "2027-01-11", 7, 0);
        let mut q = query(tz, now);
        q.days = 3;
        q.limit = 3;
        let slots = free_slots(&[], &q);
        let days: std::collections::HashSet<_> = slots
            .iter()
            .map(|s| tz.timestamp_millis_opt(s.start_ms.0).unwrap().day())
            .collect();
        assert_eq!(days.len(), 3);
    }
}
