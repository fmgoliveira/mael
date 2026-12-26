//! Microsoft 365 / Outlook calendar, read-only: `calendars` and `calendarView` (recurring events
//! arrive as occurrences). Needs `Calendars.Read`; without it Graph answers 403, which the sync
//! reports as "reconnect to enable calendar".

use async_trait::async_trait;
use mael_proto::EventResponse;
use mael_sync::adapter::*;
use mael_sync::calendar::{invite_time_ms, parse_zone, rfc3339_ms};
use serde::Deserialize;

use crate::adapter::GraphAdapter;
use crate::api::enc;

/// Most pages read for one calendar (100 events each).
const MAX_PAGES: usize = 25;

#[derive(Deserialize)]
struct Calendars {
    #[serde(default)]
    value: Vec<Cal>,
}

#[derive(Deserialize)]
struct Cal {
    id: String,
    name: Option<String>,
    #[serde(default, rename = "isDefaultCalendar")]
    default: bool,
}

#[derive(Deserialize)]
struct Events {
    #[serde(default)]
    value: Vec<Item>,
    #[serde(rename = "@odata.nextLink")]
    next: Option<String>,
}

#[derive(Deserialize)]
struct Item {
    id: String,
    #[serde(rename = "seriesMasterId")]
    series: Option<String>,
    #[serde(rename = "@odata.etag")]
    etag: Option<String>,
    subject: Option<String>,
    start: Option<When>,
    end: Option<When>,
    #[serde(default, rename = "isAllDay")]
    all_day: bool,
    #[serde(default, rename = "isCancelled")]
    cancelled: bool,
    location: Option<Place>,
    #[serde(rename = "showAs")]
    show_as: Option<String>,
    #[serde(rename = "responseStatus")]
    response: Option<Resp>,
    #[serde(rename = "webLink")]
    web_link: Option<String>,
    #[serde(default)]
    attendees: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct When {
    #[serde(rename = "dateTime")]
    date_time: String,
}

#[derive(Deserialize)]
struct Place {
    #[serde(rename = "displayName")]
    name: Option<String>,
}

#[derive(Deserialize)]
struct Resp {
    response: Option<String>,
}

fn response_of(r: Option<&Resp>) -> EventResponse {
    match r.and_then(|r| r.response.as_deref()) {
        Some("accepted") => EventResponse::Accepted,
        Some("tentativelyAccepted") => EventResponse::Tentative,
        Some("declined") => EventResponse::Declined,
        Some("notResponded") => EventResponse::NeedsAction,
        _ => EventResponse::None,
    }
}

/// Graph is asked for UTC (`Prefer: outlook.timezone="UTC"`), so every time is UTC. All-day
/// events become midnight UTC of their date.
fn when_ms(w: &When, all_day: bool) -> Option<i64> {
    let utc = parse_zone("UTC")?;
    if all_day {
        return invite_time_ms(w.date_time.get(..10)?, None, utc);
    }
    invite_time_ms(
        &format!("{}Z", w.date_time.trim_end_matches('Z')),
        None,
        utc,
    )
}

fn to_remote(i: Item) -> Option<RemoteEvent> {
    let start_ms = when_ms(i.start.as_ref()?, i.all_day)?;
    let end_ms = when_ms(i.end.as_ref()?, i.all_day)?;
    let show = i.show_as.as_deref().unwrap_or("busy");
    Some(RemoteEvent {
        response: response_of(i.response.as_ref()),
        series_id: i.series,
        etag: i.etag,
        title: i.subject.unwrap_or_default(),
        start_ms,
        end_ms: end_ms.max(start_ms),
        tz: Some("UTC".into()),
        all_day: i.all_day,
        location: i
            .location
            .and_then(|l| l.name)
            .filter(|l| !l.trim().is_empty()),
        status: if i.cancelled {
            "cancelled"
        } else if show == "tentative" {
            "tentative"
        } else {
            "confirmed"
        }
        .into(),
        busy: !matches!(show, "free" | "workingElsewhere"),
        web_link: i.web_link,
        attendee_count: u32::try_from(i.attendees.len()).unwrap_or(u32::MAX),
        id: i.id,
    })
}

#[async_trait]
impl CalendarSource for GraphAdapter {
    async fn list_calendars(&mut self) -> ProviderResult<Vec<RemoteCalendar>> {
        let q = vec![("$select", "id,name,isDefaultCalendar".to_owned())];
        let list: Calendars = self.client.get("/calendars", &q, &[]).await?;
        Ok(list
            .value
            .into_iter()
            .map(|c| RemoteCalendar {
                name: c.name.unwrap_or_else(|| c.id.clone()),
                remote_id: c.id,
                is_primary: c.default,
                time_zone: None,
            })
            .collect())
    }

    async fn sync_events(
        &mut self,
        calendar: &RemoteCalendar,
        window: CalendarWindow,
    ) -> ProviderResult<Vec<RemoteEvent>> {
        let path = format!("/calendars/{}/calendarView", enc(&calendar.remote_id));
        let q = vec![
            ("startDateTime", rfc3339_ms(window.from_ms)),
            ("endDateTime", rfc3339_ms(window.to_ms)),
            ("$top", "100".to_owned()),
            (
                "$select",
                "id,seriesMasterId,subject,start,end,isAllDay,isCancelled,location,showAs,\
                 responseStatus,webLink,attendees"
                    .to_owned(),
            ),
        ];
        let headers = [("Prefer", "outlook.timezone=\"UTC\"")];
        let mut out = Vec::new();
        let mut page: Events = self.client.get(&path, &q, &headers).await?;
        for _ in 0..MAX_PAGES {
            out.extend(page.value.drain(..).filter_map(to_remote));
            let Some(next) = page.next.take() else { break };
            page = self.client.get(&next, &[], &headers).await?;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mael_sync::calendar::parse_rfc3339_ms;

    fn item(json: serde_json::Value) -> Item {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn maps_a_timed_event() {
        let e = to_remote(item(serde_json::json!({
            "id": "e1", "subject": "Planning", "showAs": "busy",
            "start": {"dateTime": "2027-01-12T09:00:00.0000000", "timeZone": "UTC"},
            "end": {"dateTime": "2027-01-12T10:00:00.0000000", "timeZone": "UTC"},
            "responseStatus": {"response": "tentativelyAccepted"},
            "attendees": [{}, {}]
        })))
        .unwrap();
        assert_eq!(
            e.start_ms,
            parse_rfc3339_ms("2027-01-12T09:00:00Z").unwrap()
        );
        assert_eq!(e.response, EventResponse::Tentative);
        assert_eq!(e.attendee_count, 2);
        assert!(e.busy && !e.all_day);
    }

    #[test]
    fn free_cancelled_and_all_day() {
        let e = to_remote(item(serde_json::json!({
            "id": "e2", "isAllDay": true, "showAs": "free", "isCancelled": true,
            "start": {"dateTime": "2027-01-12T00:00:00.0000000"},
            "end": {"dateTime": "2027-01-13T00:00:00.0000000"}
        })))
        .unwrap();
        assert!(e.all_day && !e.busy);
        assert_eq!(e.status, "cancelled");
        assert_eq!(e.end_ms - e.start_ms, 86_400_000);
    }
}
