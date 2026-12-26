//! Google Calendar, read-only: `calendarList.list` and `events.list` with `singleEvents=true`
//! (recurring events arrive as occurrences). Needs the `calendar.readonly`-class scopes; without
//! them Google answers 403, which the sync reports as "reconnect to enable calendar".

use async_trait::async_trait;
use mael_proto::EventResponse;
use mael_sync::adapter::*;
use mael_sync::calendar::{invite_time_ms, parse_rfc3339_ms, parse_zone, rfc3339_ms};
use serde::Deserialize;

use crate::adapter::GmailAdapter;
use crate::api::Cost;

/// Most pages read for one calendar (250 events each).
const MAX_PAGES: usize = 12;

#[derive(Deserialize)]
struct CalendarList {
    #[serde(default)]
    items: Vec<CalendarItem>,
}

#[derive(Deserialize)]
struct CalendarItem {
    id: String,
    summary: Option<String>,
    #[serde(rename = "summaryOverride")]
    summary_override: Option<String>,
    #[serde(default)]
    primary: bool,
    #[serde(default)]
    selected: bool,
    #[serde(rename = "timeZone")]
    time_zone: Option<String>,
}

#[derive(Deserialize)]
struct Events {
    #[serde(default)]
    items: Vec<Item>,
    #[serde(rename = "nextPageToken")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(rename = "recurringEventId")]
    recurring: Option<String>,
    etag: Option<String>,
    summary: Option<String>,
    location: Option<String>,
    status: Option<String>,
    transparency: Option<String>,
    #[serde(rename = "htmlLink")]
    html_link: Option<String>,
    start: Option<When>,
    end: Option<When>,
    #[serde(default)]
    attendees: Vec<Attendee>,
}

#[derive(Deserialize)]
struct When {
    date: Option<String>,
    #[serde(rename = "dateTime")]
    date_time: Option<String>,
    #[serde(rename = "timeZone")]
    time_zone: Option<String>,
}

#[derive(Deserialize)]
struct Attendee {
    #[serde(default, rename = "self")]
    me: bool,
    #[serde(rename = "responseStatus")]
    response: Option<String>,
}

/// Percent-encodes a path segment (calendar ids look like `name@group.calendar.google.com`).
fn enc(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn response_of(item: &Item) -> EventResponse {
    match item
        .attendees
        .iter()
        .find(|a| a.me)
        .and_then(|a| a.response.as_deref())
    {
        Some("accepted") => EventResponse::Accepted,
        Some("tentative") => EventResponse::Tentative,
        Some("declined") => EventResponse::Declined,
        Some("needsAction") => EventResponse::NeedsAction,
        _ => EventResponse::None,
    }
}

/// `(ms, all_day, zone)` of one end of an event.
fn when_ms(w: &When, cal_zone: Option<&str>) -> Option<(i64, bool, Option<String>)> {
    let utc = parse_zone("UTC")?;
    if let Some(dt) = &w.date_time {
        return Some((parse_rfc3339_ms(dt)?, false, w.time_zone.clone()));
    }
    let zone = w.time_zone.as_deref().or(cal_zone);
    let date = w.date.as_deref()?;
    Some((
        invite_time_ms(date, zone, utc)?,
        true,
        zone.map(str::to_owned),
    ))
}

fn to_remote(item: Item, cal_zone: Option<&str>) -> Option<RemoteEvent> {
    let (start_ms, all_day, tz) = when_ms(item.start.as_ref()?, cal_zone)?;
    let (end_ms, _, _) = when_ms(item.end.as_ref()?, cal_zone)?;
    let response = response_of(&item);
    Some(RemoteEvent {
        series_id: item.recurring.clone(),
        etag: item.etag.clone(),
        title: item.summary.clone().unwrap_or_default(),
        start_ms,
        end_ms: end_ms.max(start_ms),
        tz,
        all_day,
        location: item.location.clone().filter(|l| !l.trim().is_empty()),
        status: item.status.clone().unwrap_or_else(|| "confirmed".into()),
        response,
        busy: item.transparency.as_deref() != Some("transparent"),
        web_link: item.html_link.clone(),
        attendee_count: u32::try_from(item.attendees.len()).unwrap_or(u32::MAX),
        id: item.id,
    })
}

#[async_trait]
impl CalendarSource for GmailAdapter {
    async fn list_calendars(&mut self) -> ProviderResult<Vec<RemoteCalendar>> {
        let q = vec![
            ("minAccessRole", "reader".to_owned()),
            (
                "fields",
                "items(id,summary,summaryOverride,primary,selected,timeZone)".to_owned(),
            ),
        ];
        let list: CalendarList = self
            .client
            .get("calendar:/users/me/calendarList", &q, Cost::Light)
            .await?;
        Ok(list
            .items
            .into_iter()
            // Calendars the person hides in Google Calendar stay hidden here.
            .filter(|c| c.selected || c.primary)
            .map(|c| RemoteCalendar {
                name: c
                    .summary_override
                    .or(c.summary)
                    .unwrap_or_else(|| c.id.clone()),
                remote_id: c.id,
                is_primary: c.primary,
                time_zone: c.time_zone,
            })
            .collect())
    }

    async fn sync_events(
        &mut self,
        calendar: &RemoteCalendar,
        window: CalendarWindow,
    ) -> ProviderResult<Vec<RemoteEvent>> {
        let path = format!("calendar:/calendars/{}/events", enc(&calendar.remote_id));
        let mut out = Vec::new();
        let mut token: Option<String> = None;
        for _ in 0..MAX_PAGES {
            let mut q = vec![
                ("singleEvents", "true".to_owned()),
                ("timeMin", rfc3339_ms(window.from_ms)),
                ("timeMax", rfc3339_ms(window.to_ms)),
                ("maxResults", "250".to_owned()),
                (
                    "fields",
                    "nextPageToken,items(id,recurringEventId,etag,summary,location,status,\
                     transparency,htmlLink,start,end,attendees(self,responseStatus))"
                        .to_owned(),
                ),
            ];
            if let Some(t) = &token {
                q.push(("pageToken", t.clone()));
            }
            let page: Events = self.client.get(&path, &q, Cost::Light).await?;
            out.extend(
                page.items
                    .into_iter()
                    .filter_map(|i| to_remote(i, calendar.time_zone.as_deref())),
            );
            token = page.next;
            if token.is_none() {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(json: serde_json::Value) -> Item {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn maps_a_timed_event() {
        let e = to_remote(
            item(serde_json::json!({
                "id": "e1", "recurringEventId": "s1", "etag": "\"1\"", "summary": "Planning",
                "status": "confirmed", "htmlLink": "https://calendar.google.com/e1",
                "start": {"dateTime": "2027-01-12T10:00:00+01:00", "timeZone": "Europe/Paris"},
                "end": {"dateTime": "2027-01-12T11:00:00+01:00"},
                "attendees": [{"self": false}, {"self": true, "responseStatus": "tentative"}]
            })),
            None,
        )
        .unwrap();
        assert_eq!(
            e.start_ms,
            parse_rfc3339_ms("2027-01-12T09:00:00Z").unwrap()
        );
        assert_eq!(e.series_id.as_deref(), Some("s1"));
        assert_eq!(e.response, EventResponse::Tentative);
        assert_eq!(e.attendee_count, 2);
        assert!(e.busy && !e.all_day);
        assert_eq!(e.tz.as_deref(), Some("Europe/Paris"));
    }

    #[test]
    fn all_day_events_use_the_calendar_zone_and_free_ones_do_not_block() {
        let e = to_remote(
            item(serde_json::json!({
                "id": "e2", "transparency": "transparent",
                "start": {"date": "2027-01-12"}, "end": {"date": "2027-01-13"}
            })),
            Some("Asia/Tokyo"),
        )
        .unwrap();
        assert!(e.all_day && !e.busy);
        assert_eq!(
            e.start_ms,
            parse_rfc3339_ms("2027-01-11T15:00:00Z").unwrap()
        );
        assert_eq!(e.end_ms - e.start_ms, 86_400_000);
        assert_eq!(e.title, "");
    }

    #[test]
    fn ids_are_encoded() {
        assert_eq!(enc("a@b.calendar.google.com"), "a%40b.calendar.google.com");
        assert_eq!(enc("x#y"), "x%23y");
    }
}
