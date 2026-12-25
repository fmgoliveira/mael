//! Raw message to normalized model.

use mael_proto::{Address, MessageHeaders, Timestamp};
use mail_parser::{HeaderValue, MessageParser, MimeHeaders, PartType};

use crate::phishing::{parse_auth, AuthResults};
use crate::snippet::make_snippet;

/// One attachment or inline part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedAttachment {
    /// Position of the part in the MIME tree (stable for one raw message).
    pub part_id: String,
    /// File name from `Content-Disposition` / `Content-Type`, if any.
    pub filename: Option<String>,
    /// Media type, lower-case (`image/png`).
    pub mime: String,
    /// Decoded size in bytes.
    pub size: u64,
    /// `Content-ID` without angle brackets, used by `cid:` references.
    pub content_id: Option<String>,
    /// Displayed inline in the body (an image referenced by `cid:`), not offered as a download.
    pub inline: bool,
    /// Decoded content.
    pub data: Vec<u8>,
}

/// A parsed message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedMessage {
    /// Normalized headers. Message ids are stored without angle brackets. `date` is 0 when the
    /// header is missing or unparsable; callers substitute the provider's received date.
    pub headers: MessageHeaders,
    /// Raw `List-Unsubscribe` value (`<mailto:...>, <https://...>`).
    pub list_unsubscribe: Option<String>,
    /// Raw `List-Unsubscribe-Post` value (`List-Unsubscribe=One-Click` for RFC 8058).
    pub list_unsubscribe_post: Option<String>,
    /// Raw `List-Id` value.
    pub list_id: Option<String>,
    /// `Auto-Submitted` value (`auto-generated`, `auto-replied`, `no`).
    pub auto_submitted: Option<String>,
    /// `Precedence` value (`bulk`, `list`, `junk`).
    pub precedence: Option<String>,
    /// SPF, DKIM and DMARC results from the topmost `Authentication-Results` header (the one
    /// added by the provider that delivered the message); all `Unknown` when it is missing.
    pub auth: AuthResults,
    /// Plain-text body.
    pub text: Option<String>,
    /// HTML body, unsanitized. Run it through [`crate::sanitize_html`] before storing or serving.
    pub html: Option<String>,
    /// Attachments and inline parts.
    pub attachments: Vec<ParsedAttachment>,
    /// Content of a `text/calendar` part (an invitation), if present.
    pub calendar: Option<String>,
    /// Top-level media type (`multipart/mixed`, `text/plain`); lets header-only syncs guess
    /// whether a message carries attachments.
    pub content_type: Option<String>,
    /// Short preview of the visible text without quoted replies.
    pub snippet: String,
}

impl ParsedMessage {
    /// Whether the message has a real (non-inline) attachment, i.e. deserves a paperclip.
    pub fn has_attachments(&self) -> bool {
        self.attachments.iter().any(|a| !a.inline)
    }
}

fn clean_id(s: &str) -> String {
    s.trim()
        .trim_start_matches('<')
        .trim_end_matches('>')
        .trim()
        .to_owned()
}

fn id_list(v: &HeaderValue<'_>) -> Vec<String> {
    let raw: Vec<String> = match v {
        HeaderValue::Text(t) => t.split_whitespace().map(clean_id).collect(),
        HeaderValue::TextList(l) => l.iter().map(|s| clean_id(s)).collect(),
        _ => vec![],
    };
    raw.into_iter().filter(|s| !s.is_empty()).collect()
}

fn addresses(a: Option<&mail_parser::Address<'_>>) -> Vec<Address> {
    let Some(a) = a else { return vec![] };
    a.iter()
        .filter_map(|addr| {
            let email = addr.address()?.trim();
            if email.is_empty() {
                return None;
            }
            Some(Address {
                name: addr
                    .name()
                    .map(str::trim)
                    .filter(|n| !n.is_empty())
                    .map(str::to_owned),
                email: email.to_owned(),
            })
        })
        .collect()
}

fn raw_header(msg: &mail_parser::Message<'_>, name: &str) -> Option<String> {
    msg.header_raw(name.to_owned())
        .map(|v| v.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|v| !v.is_empty())
}

/// Parses a raw RFC 5322 message. Never panics; unparsable input yields an empty message.
pub fn parse(raw: &[u8]) -> ParsedMessage {
    let Some(msg) = MessageParser::default().parse(raw) else {
        return ParsedMessage {
            headers: MessageHeaders {
                message_id: None,
                subject: String::new(),
                from: vec![],
                to: vec![],
                cc: vec![],
                bcc: vec![],
                reply_to: vec![],
                date: Timestamp(0),
                in_reply_to: None,
                references: vec![],
            },
            list_unsubscribe: None,
            list_unsubscribe_post: None,
            list_id: None,
            auto_submitted: None,
            precedence: None,
            auth: AuthResults::default(),
            text: None,
            html: None,
            attachments: vec![],
            calendar: None,
            content_type: None,
            snippet: String::new(),
        };
    };

    let headers = MessageHeaders {
        message_id: msg.message_id().map(clean_id).filter(|s| !s.is_empty()),
        subject: msg
            .subject()
            .map(|s| s.trim().to_owned())
            .unwrap_or_default(),
        from: addresses(msg.from()),
        to: addresses(msg.to()),
        cc: addresses(msg.cc()),
        bcc: addresses(msg.bcc()),
        reply_to: addresses(msg.reply_to()),
        date: Timestamp(
            msg.date()
                .map_or(0, |d| d.to_timestamp().saturating_mul(1000)),
        ),
        in_reply_to: id_list(msg.in_reply_to()).into_iter().next(),
        references: id_list(msg.references()),
    };

    let mut text_parts: Vec<String> = Vec::new();
    for part in msg.text_bodies() {
        if let PartType::Text(t) = &part.body {
            let is_cal = part.content_type().is_some_and(|c| {
                c.ctype().eq_ignore_ascii_case("text")
                    && c.subtype()
                        .is_some_and(|s| s.eq_ignore_ascii_case("calendar"))
            });
            if !is_cal {
                text_parts.push(t.to_string());
            }
        }
    }
    let mut html_parts: Vec<String> = Vec::new();
    for part in msg.html_bodies() {
        if let PartType::Html(h) = &part.body {
            html_parts.push(h.to_string());
        }
    }
    let text = (!text_parts.is_empty()).then(|| text_parts.join("\n\n"));
    let html = (!html_parts.is_empty()).then(|| html_parts.join("\n"));

    let mut calendar = None;
    let mut attachments = Vec::new();
    for (idx, part) in msg.parts.iter().enumerate() {
        let ctype = part
            .content_type()
            .map(|c| match c.subtype() {
                Some(s) => format!("{}/{}", c.ctype(), s).to_ascii_lowercase(),
                None => c.ctype().to_ascii_lowercase(),
            })
            .unwrap_or_else(|| "application/octet-stream".into());
        let filename = part.attachment_name().map(str::to_owned);
        let is_calendar = ctype == "text/calendar"
            || filename
                .as_deref()
                .is_some_and(|f| f.to_ascii_lowercase().ends_with(".ics"));
        if is_calendar && calendar.is_none() {
            let content = match &part.body {
                PartType::Text(t) | PartType::Html(t) => Some(t.to_string()),
                PartType::Binary(b) | PartType::InlineBinary(b) => {
                    Some(String::from_utf8_lossy(b).into_owned())
                }
                _ => None,
            };
            calendar = content.filter(|c| c.contains("BEGIN:VCALENDAR"));
        }
        let is_attachment_part = msg.attachments.contains(&(idx as u32));
        if !is_attachment_part {
            continue;
        }
        let data: Vec<u8> = match &part.body {
            PartType::Text(t) | PartType::Html(t) => t.as_bytes().to_vec(),
            PartType::Binary(b) | PartType::InlineBinary(b) => b.to_vec(),
            PartType::Message(m) => m.raw_message().to_vec(),
            PartType::Multipart(_) => continue,
        };
        let content_id = part.content_id().map(clean_id).filter(|s| !s.is_empty());
        let inline_disp = part
            .content_disposition()
            .is_some_and(|d| d.ctype().eq_ignore_ascii_case("inline"));
        let inline = content_id.is_some()
            && (inline_disp || filename.is_none() || ctype.starts_with("image/"));
        attachments.push(ParsedAttachment {
            part_id: idx.to_string(),
            filename,
            mime: ctype,
            size: data.len() as u64,
            content_id,
            inline,
            data,
        });
    }

    let snippet = make_snippet(text.as_deref(), html.as_deref());
    ParsedMessage {
        headers,
        list_unsubscribe: raw_header(&msg, "List-Unsubscribe"),
        list_unsubscribe_post: raw_header(&msg, "List-Unsubscribe-Post"),
        list_id: raw_header(&msg, "List-Id"),
        auto_submitted: raw_header(&msg, "Auto-Submitted"),
        precedence: raw_header(&msg, "Precedence"),
        auth: parse_auth(raw_header(&msg, "Authentication-Results").as_deref()),
        text,
        html,
        attachments,
        calendar,
        content_type: msg.root_part().content_type().map(|c| match c.subtype() {
            Some(s) => format!("{}/{}", c.ctype(), s).to_ascii_lowercase(),
            None => c.ctype().to_ascii_lowercase(),
        }),
        snippet,
    }
}
