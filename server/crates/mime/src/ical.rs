//! Calendar invitations (iCalendar, RFC 5545) and the iTIP reply (RFC 5546).
//!
//! Only what an inbox needs: read the first event of a `text/calendar` part (method, title, time
//! with its time zone, place, organizer, attendees) and write the `METHOD:REPLY` that tells the
//! organizer whether the user comes. There is no calendar view, so recurrence is reported but not
//! expanded. Input is untrusted: nothing here panics and every length is capped.

use mael_proto::Address;

/// What the organizer sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// An invitation or an update to one.
    Request,
    /// The event was cancelled.
    Cancel,
    /// Someone answered an invitation.
    Reply,
    /// Anything else (PUBLISH, COUNTER, a missing method).
    Other,
}

/// How a person answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Partstat {
    /// Going.
    Accepted,
    /// Maybe.
    Tentative,
    /// Not going.
    Declined,
    /// No answer yet (or any status this code does not know).
    NeedsAction,
}

impl Partstat {
    fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "ACCEPTED" => Self::Accepted,
            "TENTATIVE" => Self::Tentative,
            "DECLINED" => Self::Declined,
            _ => Self::NeedsAction,
        }
    }

    /// The iCalendar `PARTSTAT` value.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "ACCEPTED",
            Self::Tentative => "TENTATIVE",
            Self::Declined => "DECLINED",
            Self::NeedsAction => "NEEDS-ACTION",
        }
    }
}

/// A date-time as written in the invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct When {
    /// `YYYY-MM-DD` for an all-day value, `YYYY-MM-DDTHH:MM:SS` otherwise, plus `Z` when the value
    /// is in UTC. Without `Z` it is wall-clock time in `tzid` (or floating time when that is empty).
    pub iso: String,
    /// IANA or Windows zone name given with `TZID=`.
    pub tzid: Option<String>,
    /// A date without a time.
    pub all_day: bool,
    /// The property exactly as received (`DTSTART;TZID=…:2024…`), reused in the reply.
    raw: String,
}

/// A person on the invitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Name and address.
    pub address: Address,
    /// Their answer so far.
    pub status: Partstat,
}

/// The first event of a calendar part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    /// `METHOD`.
    pub method: Method,
    /// `UID`.
    pub uid: String,
    /// `SEQUENCE` (0 when missing).
    pub sequence: u32,
    /// `SUMMARY`.
    pub title: String,
    /// `DTSTART`.
    pub start: Option<When>,
    /// `DTEND`.
    pub end: Option<When>,
    /// `LOCATION`.
    pub location: Option<String>,
    /// `DESCRIPTION`, shortened.
    pub description: Option<String>,
    /// `ORGANIZER`.
    pub organizer: Option<Address>,
    /// `ATTENDEE`s.
    pub attendees: Vec<Person>,
    /// The event repeats (`RRULE`).
    pub recurring: bool,
    /// `RECURRENCE-ID` as received, when this is one occurrence of a series.
    recurrence_id: Option<String>,
}

const MAX_ATTENDEES: usize = 200;
const MAX_TEXT: usize = 2000;

/// Splits one content line into (name, parameters, value). Quoted parameter values may contain
/// `:` and `;`.
/// `NAME;KEY=value:…` parameters.
type Params = Vec<(String, String)>;

fn split_line(line: &str) -> Option<(String, Params, String)> {
    let mut in_quote = false;
    let mut colon = None;
    for (i, c) in line.char_indices() {
        match c {
            '"' => in_quote = !in_quote,
            ':' if !in_quote => {
                colon = Some(i);
                break;
            }
            _ => {}
        }
    }
    let colon = colon?;
    let (head, value) = (&line[..colon], &line[colon + 1..]);
    let mut parts: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in head.chars() {
        match c {
            '"' => {
                q = !q;
                cur.push(c);
            }
            ';' if !q => parts.push(std::mem::take(&mut cur)),
            _ => cur.push(c),
        }
    }
    parts.push(cur);
    let name = parts.remove(0).to_ascii_uppercase();
    let params = parts
        .into_iter()
        .filter_map(|p| {
            let (k, v) = p.split_once('=')?;
            Some((k.to_ascii_uppercase(), v.trim_matches('"').to_owned()))
        })
        .collect();
    Some((name, params, value.to_owned()))
}

fn unescape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    let mut it = v.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out.chars().take(MAX_TEXT).collect()
}

fn escape(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            ';' => out.push_str("\\;"),
            ',' => out.push_str("\\,"),
            '\n' => out.push_str("\\n"),
            '\r' => {}
            c => out.push(c),
        }
    }
    out
}

fn parse_when(
    name: &str,
    params: &[(String, String)],
    value: &str,
    raw_line: &str,
) -> Option<When> {
    let v = value.trim();
    let digits: Vec<char> = v.chars().collect();
    let date_ok = digits.len() >= 8 && digits[..8].iter().all(char::is_ascii_digit);
    if !date_ok {
        return None;
    }
    let date = format!("{}-{}-{}", &v[0..4], &v[4..6], &v[6..8]);
    let all_day = params
        .iter()
        .any(|(k, val)| k == "VALUE" && val.eq_ignore_ascii_case("DATE"))
        || v.len() == 8;
    let tzid = params
        .iter()
        .find(|(k, _)| k == "TZID")
        .map(|(_, v)| v.clone());
    let iso = if all_day {
        date
    } else if v.len() >= 15 && v.as_bytes()[8] == b'T' {
        let t = &v[9..15];
        if !t.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let z = if v.ends_with('Z') { "Z" } else { "" };
        format!("{date}T{}:{}:{}{z}", &t[0..2], &t[2..4], &t[4..6])
    } else {
        return None;
    };
    let _ = name;
    let utc = iso_is_utc(&iso);
    Some(When {
        iso,
        tzid: if utc { None } else { tzid },
        all_day,
        raw: raw_line.to_owned(),
    })
}

fn iso_is_utc(iso: &str) -> bool {
    iso.ends_with('Z')
}

fn person(params: &[(String, String)], value: &str) -> Option<(Address, Partstat)> {
    let email = value
        .trim()
        .strip_prefix("mailto:")
        .or_else(|| value.trim().strip_prefix("MAILTO:"))?
        .trim()
        .to_owned();
    if !email.contains('@') || email.contains(char::is_whitespace) {
        return None;
    }
    let name = params
        .iter()
        .find(|(k, _)| k == "CN")
        .map(|(_, v)| v.clone())
        .filter(|n| !n.trim().is_empty());
    let status = params
        .iter()
        .find(|(k, _)| k == "PARTSTAT")
        .map_or(Partstat::NeedsAction, |(_, v)| Partstat::parse(v));
    Some((Address { name, email }, status))
}

/// Unfolds continuation lines (a line starting with a space or tab continues the previous one).
fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for l in text.lines() {
        if (l.starts_with(' ') || l.starts_with('\t')) && !lines.is_empty() {
            lines.last_mut().expect("checked").push_str(&l[1..]);
        } else {
            lines.push(l.to_owned());
        }
    }
    lines
}

/// Reads the first event of a calendar. `None` when there is no usable event.
#[must_use]
pub fn parse(text: &str) -> Option<Event> {
    let mut method = Method::Other;
    let mut in_event = false;
    let mut depth = 0u32; // nested components (VALARM) inside the event
    let mut best: Option<Event> = None;
    let mut cur: Option<Event> = None;
    for line in unfold(text) {
        let Some((name, params, value)) = split_line(&line) else {
            continue;
        };
        match (name.as_str(), value.to_ascii_uppercase().as_str()) {
            ("BEGIN", "VEVENT") if !in_event => {
                in_event = true;
                depth = 0;
                cur = Some(Event {
                    method,
                    uid: String::new(),
                    sequence: 0,
                    title: String::new(),
                    start: None,
                    end: None,
                    location: None,
                    description: None,
                    organizer: None,
                    attendees: Vec::new(),
                    recurring: false,
                    recurrence_id: None,
                });
                continue;
            }
            ("BEGIN", _) if in_event => {
                depth += 1;
                continue;
            }
            ("END", "VEVENT") if in_event && depth == 0 => {
                in_event = false;
                if let Some(mut e) = cur.take() {
                    e.method = method;
                    // Prefer the master event over a single overridden occurrence.
                    let better = match &best {
                        None => true,
                        Some(b) => b.recurrence_id.is_some() && e.recurrence_id.is_none(),
                    };
                    if better {
                        best = Some(e);
                    }
                }
                continue;
            }
            ("END", _) if in_event && depth > 0 => {
                depth -= 1;
                continue;
            }
            _ => {}
        }
        if !in_event {
            if name == "METHOD" {
                method = match value.trim().to_ascii_uppercase().as_str() {
                    "REQUEST" => Method::Request,
                    "CANCEL" => Method::Cancel,
                    "REPLY" => Method::Reply,
                    _ => Method::Other,
                };
            }
            continue;
        }
        if depth > 0 {
            continue;
        }
        let Some(e) = cur.as_mut() else { continue };
        match name.as_str() {
            "UID" => e.uid = value.trim().to_owned(),
            "SEQUENCE" => e.sequence = value.trim().parse().unwrap_or(0),
            "SUMMARY" => e.title = unescape(&value),
            "LOCATION" => e.location = Some(unescape(&value)).filter(|s| !s.trim().is_empty()),
            "DESCRIPTION" => {
                e.description = Some(unescape(&value)).filter(|s| !s.trim().is_empty());
            }
            "DTSTART" => e.start = parse_when(&name, &params, &value, &line),
            "DTEND" => e.end = parse_when(&name, &params, &value, &line),
            "RRULE" => e.recurring = true,
            "RECURRENCE-ID" => e.recurrence_id = Some(line.clone()),
            "ORGANIZER" => e.organizer = person(&params, &value).map(|(a, _)| a),
            "ATTENDEE" if e.attendees.len() < MAX_ATTENDEES => {
                if let Some((address, status)) = person(&params, &value) {
                    e.attendees.push(Person { address, status });
                }
            }
            _ => {}
        }
    }
    best.filter(|e| !e.uid.is_empty())
}

/// Days since 1970-01-01 to (year, month, day), proleptic Gregorian.
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let m = u32::try_from(if mp < 10 { mp + 3 } else { mp - 9 }).unwrap_or(1);
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// `YYYYMMDDTHHMMSSZ` for a unix time.
#[must_use]
pub fn utc_stamp(unix: i64) -> String {
    let (y, mo, d) = civil(unix.div_euclid(86_400));
    let s = unix.rem_euclid(86_400);
    format!(
        "{y:04}{mo:02}{d:02}T{:02}{:02}{:02}Z",
        s / 3600,
        (s % 3600) / 60,
        s % 60
    )
}

/// The calendar part that answers `event` for `attendee` (RFC 5546 `METHOD:REPLY`).
///
/// Only the properties the organizer needs to match the answer are included. Lines end in CRLF.
#[must_use]
pub fn reply(event: &Event, attendee: &Address, status: Partstat, now_unix: i64) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push_str("\r\n");
    };
    line("BEGIN:VCALENDAR".into());
    line("PRODID:-//Mael//Mail//EN".into());
    line("VERSION:2.0".into());
    line("CALSCALE:GREGORIAN".into());
    line("METHOD:REPLY".into());
    line("BEGIN:VEVENT".into());
    line(format!("UID:{}", event.uid.replace(['\r', '\n'], "")));
    line(format!("SEQUENCE:{}", event.sequence));
    line(format!("DTSTAMP:{}", utc_stamp(now_unix)));
    if let Some(s) = &event.start {
        line(s.raw.replace(['\r', '\n'], ""));
    }
    if let Some(e) = &event.end {
        line(e.raw.replace(['\r', '\n'], ""));
    }
    if let Some(r) = &event.recurrence_id {
        line(r.replace(['\r', '\n'], ""));
    }
    if let Some(o) = &event.organizer {
        line(format!("ORGANIZER:mailto:{}", o.email));
    }
    let cn = attendee
        .name
        .as_deref()
        .filter(|n| !n.is_empty())
        .map(|n| format!(";CN=\"{}\"", n.replace('"', "'")))
        .unwrap_or_default();
    line(format!(
        "ATTENDEE;PARTSTAT={}{cn}:mailto:{}",
        status.as_str(),
        attendee.email
    ));
    if !event.title.is_empty() {
        line(format!("SUMMARY:{}", escape(&event.title)));
    }
    line("END:VEVENT".into());
    line("END:VCALENDAR".into());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOGLE: &str = "BEGIN:VCALENDAR\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nVERSION:2.0\r\nMETHOD:REQUEST\r\nBEGIN:VEVENT\r\nDTSTART:20241205T150000Z\r\nDTEND:20241205T160000Z\r\nDTSTAMP:20241201T100000Z\r\nORGANIZER;CN=Ana Silva:mailto:ana@example.com\r\nUID:abc123@google.com\r\nATTENDEE;CUTYPE=INDIVIDUAL;ROLE=REQ-PARTICIPANT;PARTSTAT=NEEDS-ACTION;RSVP=TRUE;CN=Me;X-NUM-GUESTS=0:mailto:me@example.com\r\nATTENDEE;CN=Ana Silva;PARTSTAT=ACCEPTED:mailto:ana@example.com\r\nSEQUENCE:2\r\nSUMMARY:Sync\\, weekly\r\nLOCATION:Room 4\\; 2nd floor\r\nDESCRIPTION:Line one\\nLine two with a very long text that is folded over\r\n  two lines\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nSUMMARY:not this one\r\nEND:VALARM\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";

    #[test]
    fn google_request() {
        let e = parse(GOOGLE).expect("event");
        assert_eq!(e.method, Method::Request);
        assert_eq!(e.uid, "abc123@google.com");
        assert_eq!(e.sequence, 2);
        assert_eq!(e.title, "Sync, weekly");
        assert_eq!(e.location.as_deref(), Some("Room 4; 2nd floor"));
        assert_eq!(e.start.as_ref().unwrap().iso, "2024-12-05T15:00:00Z");
        assert_eq!(e.end.as_ref().unwrap().iso, "2024-12-05T16:00:00Z");
        assert_eq!(e.organizer.as_ref().unwrap().email, "ana@example.com");
        assert_eq!(e.attendees.len(), 2);
        assert_eq!(e.attendees[0].status, Partstat::NeedsAction);
        assert_eq!(e.attendees[1].status, Partstat::Accepted);
        assert!(e
            .description
            .as_deref()
            .unwrap()
            .starts_with("Line one\nLine two with a very long text that is folded over two lines"));
        assert!(!e.recurring);
    }

    #[test]
    fn time_zones_all_day_and_recurrence() {
        let ics = "BEGIN:VCALENDAR\nMETHOD:REQUEST\nBEGIN:VEVENT\nUID:u1\nDTSTART;TZID=Europe/Lisbon:20250310T093000\nDTEND;TZID=Europe/Lisbon:20250310T100000\nRRULE:FREQ=WEEKLY\nSUMMARY:Standup\nEND:VEVENT\nEND:VCALENDAR";
        let e = parse(ics).unwrap();
        let s = e.start.unwrap();
        assert_eq!(s.iso, "2025-03-10T09:30:00");
        assert_eq!(s.tzid.as_deref(), Some("Europe/Lisbon"));
        assert!(e.recurring);
        let day = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:u2\nDTSTART;VALUE=DATE:20250101\nSUMMARY:Holiday\nEND:VEVENT\nEND:VCALENDAR";
        let s = parse(day).unwrap().start.unwrap();
        assert!(s.all_day);
        assert_eq!(s.iso, "2025-01-01");
    }

    #[test]
    fn cancel_and_reply_methods() {
        let c = GOOGLE.replace("METHOD:REQUEST", "METHOD:CANCEL");
        assert_eq!(parse(&c).unwrap().method, Method::Cancel);
        let r = GOOGLE.replace("METHOD:REQUEST", "METHOD:REPLY");
        assert_eq!(parse(&r).unwrap().method, Method::Reply);
    }

    #[test]
    fn master_event_wins_over_an_override() {
        let ics = "BEGIN:VCALENDAR\nMETHOD:REQUEST\nBEGIN:VEVENT\nUID:s\nRECURRENCE-ID:20250317T093000Z\nDTSTART:20250317T100000Z\nSUMMARY:moved\nEND:VEVENT\nBEGIN:VEVENT\nUID:s\nDTSTART:20250310T093000Z\nRRULE:FREQ=WEEKLY\nSUMMARY:series\nEND:VEVENT\nEND:VCALENDAR";
        assert_eq!(parse(ics).unwrap().title, "series");
    }

    #[test]
    fn garbage_is_not_an_event() {
        assert!(parse("").is_none());
        assert!(parse("BEGIN:VCALENDAR\nEND:VCALENDAR").is_none());
        assert!(parse("BEGIN:VCALENDAR\nBEGIN:VEVENT\nSUMMARY:no uid\nEND:VEVENT").is_none());
        assert!(parse("\u{0}\u{1}:::;;;BEGIN:VEVENT").is_none());
    }

    #[test]
    fn utc_stamp_is_correct() {
        assert_eq!(utc_stamp(0), "19700101T000000Z");
        assert_eq!(utc_stamp(1_733_302_800), "20241204T090000Z");
        assert_eq!(utc_stamp(951_782_400), "20000229T000000Z");
    }

    #[test]
    fn reply_names_the_attendee_and_keeps_the_times() {
        let e = parse(GOOGLE).unwrap();
        let me = Address {
            name: Some("Me".into()),
            email: "me@example.com".into(),
        };
        let r = reply(&e, &me, Partstat::Accepted, 1_733_302_800);
        assert!(r.contains("METHOD:REPLY\r\n"));
        assert!(r.contains("UID:abc123@google.com\r\n"));
        assert!(r.contains("DTSTART:20241205T150000Z\r\n"));
        assert!(r.contains("ORGANIZER:mailto:ana@example.com\r\n"));
        assert!(r.contains("ATTENDEE;PARTSTAT=ACCEPTED;CN=\"Me\":mailto:me@example.com\r\n"));
        assert!(r.contains("DTSTAMP:20241204T090000Z\r\n"));
        assert!(r.contains("SUMMARY:Sync\\, weekly\r\n"));
        // The reply parses back with the answer in place.
        let back = parse(&r).unwrap();
        assert_eq!(back.method, Method::Reply);
        assert_eq!(back.attendees[0].status, Partstat::Accepted);
    }
}
