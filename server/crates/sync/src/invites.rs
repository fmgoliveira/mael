//! Calendar invitations: show the event of a message and answer it.
//!
//! The answer is an iTIP `METHOD:REPLY` (RFC 5546) mailed to the organizer from the address the
//! invitation was sent to. That is what Google Calendar and Exchange read to update the organizer's
//! calendar, so it works for every provider without calendar APIs.

use mael_mime::ical::{self, Event, Method, Partstat};
use mael_proto::{Address, Invite, InviteAttendee, InviteMethod, InviteTime, RsvpResponse};
use mael_store::accounts::{get_account, list_identities};
use mael_store::attachments::list_attachments;
use mael_store::messages::get_message;
use mael_store::new_id;
use mael_store::settings::{get_value, set_setting};

use crate::adapter::IdentityInfo;
use crate::ops::{db, Failure, OpsEngine, Session};
use crate::reminders::own_addresses;

const RSVP_KEY: &str = "rsvp.";

fn response_of(p: Partstat) -> Option<RsvpResponse> {
    match p {
        Partstat::Accepted => Some(RsvpResponse::Accepted),
        Partstat::Tentative => Some(RsvpResponse::Tentative),
        Partstat::Declined => Some(RsvpResponse::Declined),
        Partstat::NeedsAction => None,
    }
}

fn partstat_of(r: RsvpResponse) -> Partstat {
    match r {
        RsvpResponse::Accepted => Partstat::Accepted,
        RsvpResponse::Tentative => Partstat::Tentative,
        RsvpResponse::Declined => Partstat::Declined,
    }
}

fn time(w: &ical::When) -> InviteTime {
    InviteTime {
        iso: w.iso.clone(),
        time_zone: w.tzid.clone(),
        all_day: w.all_day,
    }
}

/// The attendee entry that is one of the user's own addresses.
fn me<'a>(e: &'a Event, own: &std::collections::HashSet<String>) -> Option<&'a ical::Person> {
    e.attendees
        .iter()
        .find(|p| own.contains(&p.address.email.to_ascii_lowercase()))
}

impl OpsEngine {
    /// Reads the event of a message from its stored calendar part. `None` when there is none.
    async fn event_of(&self, message_id: &str) -> Option<Event> {
        let mut conn = self.store.pool().acquire().await.ok()?;
        let atts = list_attachments(&mut conn, message_id).await.ok()?;
        drop(conn);
        let a = atts.iter().find(|a| {
            let m = a.mime.to_ascii_lowercase();
            m == "text/calendar"
                || m == "application/ics"
                || a.filename
                    .as_deref()
                    .is_some_and(|f| f.to_ascii_lowercase().ends_with(".ics"))
        })?;
        let bytes = self.blobs.get_bytes(a.blob_hash.as_deref()?).await.ok()?;
        ical::parse(&String::from_utf8_lossy(&bytes))
    }

    /// Events in the person's calendars that overlap the invitation. Empty when no account has
    /// calendar access. The invitation's own copy (same title and times, which Google and
    /// Outlook add to the calendar as "not answered") is not a conflict.
    async fn conflicts_of(&self, user_id: &str, event: &Event) -> Vec<mael_proto::ConflictRef> {
        use crate::calendar::{conflicts, invite_time_ms, parse_zone};
        let Ok(mut conn) = self.store.pool().acquire().await else {
            return Vec::new();
        };
        let tz_name = get_value(&mut conn, user_id, "calendar.time_zone")
            .await
            .ok()
            .flatten()
            .and_then(|v| v.as_str().map(str::to_owned));
        let fallback = tz_name
            .as_deref()
            .and_then(parse_zone)
            .or_else(|| parse_zone("UTC"));
        let (Some(fallback), Some(start)) = (fallback, event.start.as_ref()) else {
            return Vec::new();
        };
        let Some(start_ms) = invite_time_ms(&start.iso, start.tzid.as_deref(), fallback) else {
            return Vec::new();
        };
        let end_ms = event
            .end
            .as_ref()
            .and_then(|e| invite_time_ms(&e.iso, e.tzid.as_deref(), fallback))
            .filter(|e| *e > start_ms)
            .unwrap_or(start_ms + if start.all_day { 86_400_000 } else { 3_600_000 });
        let Ok(events) =
            mael_store::calendar::events_between(&mut conn, user_id, start_ms, end_ms).await
        else {
            return Vec::new();
        };
        let others: Vec<_> = events
            .into_iter()
            .filter(|e| {
                !(e.title == event.title && e.start_ms.0 == start_ms && e.end_ms.0 == end_ms)
            })
            .collect();
        conflicts(start_ms, end_ms, &others)
    }

    /// The invitation shown above a message, if it carries one.
    pub async fn invite_for(&self, user_id: &str, message_id: &str) -> Option<Invite> {
        let event = self.event_of(message_id).await?;
        let mut conn = self.store.pool().acquire().await.ok()?;
        let msg = get_message(&mut conn, message_id)
            .await
            .ok()??
            .filter_owner(user_id)?;
        let own = own_addresses(&mut conn, &msg.account_id).await.ok()?;
        let saved = get_value(&mut conn, user_id, &format!("{RSVP_KEY}{message_id}"))
            .await
            .ok()
            .flatten()
            .and_then(|v| serde_json::from_value::<RsvpResponse>(v).ok());
        let conflicts = self.conflicts_of(user_id, &event).await;
        let mine = me(&event, &own);
        let from_me = msg
            .headers
            .from
            .iter()
            .any(|f| own.contains(&f.email.to_ascii_lowercase()));
        Some(Invite {
            method: match event.method {
                Method::Request => InviteMethod::Request,
                Method::Cancel => InviteMethod::Cancel,
                Method::Reply => InviteMethod::Reply,
                Method::Other => InviteMethod::Other,
            },
            title: event.title.clone(),
            start: event.start.as_ref().map(time),
            end: event.end.as_ref().map(time),
            location: event.location.clone(),
            description: event.description.clone(),
            organizer: event.organizer.clone(),
            attendees: event
                .attendees
                .iter()
                .map(|p| InviteAttendee {
                    address: p.address.clone(),
                    status: response_of(p.status),
                })
                .collect(),
            recurring: event.recurring,
            my_status: saved.or_else(|| mine.and_then(|p| response_of(p.status))),
            conflicts,
            can_respond: event.method == Method::Request
                && mine.is_some()
                && event.organizer.is_some()
                && !from_me,
        })
    }

    /// Answers the invitation of a message: mails an iTIP reply to the organizer and remembers the
    /// answer so every device shows it.
    pub async fn respond_to_invite(
        &self,
        user_id: &str,
        message_id: &str,
        response: RsvpResponse,
    ) -> Result<(), Failure> {
        let event = self
            .event_of(message_id)
            .await
            .ok_or_else(|| "this message has no invitation".to_owned())?;
        let (account, own_identity, organizer) = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            let msg = get_message(&mut conn, message_id)
                .await
                .map_err(db)?
                .filter(|m| m.user_id == user_id)
                .ok_or_else(|| "message not found".to_owned())?;
            let account = get_account(&mut conn, &msg.account_id)
                .await
                .map_err(db)?
                .ok_or_else(|| "account not found".to_owned())?;
            let own = own_addresses(&mut conn, &msg.account_id).await?;
            let mine = me(&event, &own)
                .ok_or_else(|| "this invitation is not addressed to you".to_owned())?
                .address
                .clone();
            if event.method != Method::Request {
                return Err("only an invitation can be answered".into());
            }
            let organizer = event
                .organizer
                .clone()
                .ok_or_else(|| "the invitation has no organizer".to_owned())?;
            let idents = list_identities(&mut conn, &msg.account_id)
                .await
                .map_err(db)?;
            let identity = idents
                .iter()
                .find(|i| i.email.eq_ignore_ascii_case(&mine.email))
                .map(|i| (i.name.clone(), i.email.clone()))
                .unwrap_or_else(|| (account.name.clone(), account.email.clone()));
            (account, identity, organizer)
        };
        let (name, email) = own_identity;
        let now_ms = self.scheduler.now_ms();
        let attendee = Address {
            name: Some(name.clone()).filter(|n| !n.is_empty()),
            email: email.clone(),
        };
        let ics = ical::reply(&event, &attendee, partstat_of(response), now_ms / 1000);
        let verb = match response {
            RsvpResponse::Accepted => "Accepted",
            RsvpResponse::Tentative => "Tentatively accepted",
            RsvpResponse::Declined => "Declined",
        };
        let subject = format!("{verb}: {}", event.title.replace(['\r', '\n'], " "));
        let domain = email.rsplit('@').next().unwrap_or("localhost");
        let msgid = format!("{}@{domain}", new_id());
        let from = Address {
            name: attendee.name.clone(),
            email: email.clone(),
        };
        let to = [organizer];
        let body = format!("{name} has responded: {}.", verb.to_lowercase());
        let raw = mael_mime::build(&mael_mime::OutgoingMessage {
            message_id: &msgid,
            date: now_ms / 1000,
            from: &from,
            to: &to,
            cc: &[],
            bcc: &[],
            subject: &subject,
            body_html: "",
            body_text: &body,
            in_reply_to: None,
            references: &[],
            attachments: &[mael_mime::OutAttachment {
                filename: "reply.ics".into(),
                content_type: "text/calendar; method=REPLY; charset=UTF-8".into(),
                data: ics.into_bytes(),
                content_id: None,
            }],
        })
        .map_err(|e| format!("could not build the answer ({e})"))?;
        let mut session = Session::new(self);
        let adapter = session.adapter_for(&account).await?;
        adapter
            .send(&raw, &IdentityInfo { email, name })
            .await
            .map_err(|e| format!("could not send the answer ({e})"))?;
        let mut conn = self.store.pool().acquire().await.map_err(db)?;
        set_setting(
            &mut conn,
            user_id,
            &format!("{RSVP_KEY}{message_id}"),
            &serde_json::to_value(response).map_err(|e| e.to_string())?,
            now_ms,
        )
        .await
        .map_err(db)?;
        drop(conn);
        self.store.announce().await;
        self.request_sync(&account.id);
        Ok(())
    }
}

/// Lets `invite_for` drop a message that belongs to somebody else.
trait FilterOwner: Sized {
    fn filter_owner(self, user_id: &str) -> Option<Self>;
}

impl FilterOwner for mael_store::messages::MessageRecord {
    fn filter_owner(self, user_id: &str) -> Option<Self> {
        (self.user_id == user_id).then_some(self)
    }
}
