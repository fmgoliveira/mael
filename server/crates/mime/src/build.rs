//! Building outgoing messages (RFC 5322 / MIME) and preparing them for SMTP submission.

use mael_proto::Address;
use mail_builder::headers::address::Address as MbAddress;
use mail_builder::headers::message_id::MessageId;
use mail_builder::MessageBuilder;

use crate::snippet::decode_entities;

/// A file attached to an outgoing message.
#[derive(Debug, Clone)]
pub struct OutAttachment {
    /// File name shown to the recipient.
    pub filename: String,
    /// MIME type, for example `application/pdf`.
    pub content_type: String,
    /// File content.
    pub data: Vec<u8>,
    /// When set the file is an inline image referenced from the HTML as `cid:<content_id>`.
    pub content_id: Option<String>,
}

/// Everything needed to build one outgoing message.
#[derive(Debug, Clone)]
pub struct OutgoingMessage<'a> {
    /// `Message-ID` without angle brackets, for example `3f2a…@example.com`. The caller builds it
    /// from a random id and the domain of the sending address.
    pub message_id: &'a str,
    /// Send time, unix seconds.
    pub date: i64,
    /// Sender.
    pub from: &'a Address,
    /// Primary recipients.
    pub to: &'a [Address],
    /// Carbon copies.
    pub cc: &'a [Address],
    /// Blind copies (kept in the built message for [`prepare_submission`], which removes them).
    pub bcc: &'a [Address],
    /// Subject.
    pub subject: &'a str,
    /// HTML body.
    pub body_html: &'a str,
    /// Plain-text body. When empty it is generated from the HTML.
    pub body_text: &'a str,
    /// `Message-ID` (no brackets) of the message being replied to.
    pub in_reply_to: Option<&'a str>,
    /// `References` chain (no brackets), oldest first. Should end with `in_reply_to`.
    pub references: &'a [String],
    /// Attachments and inline images.
    pub attachments: &'a [OutAttachment],
}

/// Building failed.
#[derive(Debug, thiserror::Error)]
pub enum BuildError {
    /// The message has no recipient at all.
    #[error("message has no recipients")]
    NoRecipients,
    /// An address is not usable.
    #[error("invalid address: {0}")]
    InvalidAddress(String),
    /// Serializing failed.
    #[error("could not serialize message: {0}")]
    Serialize(String),
}

fn check(a: &Address) -> Result<(), BuildError> {
    let e = a.email.trim();
    let ok = e.matches('@').count() == 1
        && !e.starts_with('@')
        && !e.ends_with('@')
        && !e.contains(|c: char| c.is_whitespace() || c == '<' || c == '>' || c == ',' || c == '"');
    if ok {
        Ok(())
    } else {
        Err(BuildError::InvalidAddress(a.email.clone()))
    }
}

fn mb(addrs: &[Address]) -> MbAddress<'static> {
    MbAddress::new_list(
        addrs
            .iter()
            .map(|a| {
                MbAddress::new_address(
                    a.name.clone().filter(|n| !n.trim().is_empty()),
                    a.email.trim().to_owned(),
                )
            })
            .collect(),
    )
}

/// Builds the message: `multipart/alternative` (text + HTML), with inline images in a
/// `multipart/related` around the HTML and other attachments in `multipart/mixed`.
pub fn build(m: &OutgoingMessage<'_>) -> Result<Vec<u8>, BuildError> {
    if m.to.is_empty() && m.cc.is_empty() && m.bcc.is_empty() {
        return Err(BuildError::NoRecipients);
    }
    build_any(m)
}

/// Like [`build`] for a draft that is stored, not sent: nobody has to be addressed yet.
pub fn build_draft(m: &OutgoingMessage<'_>) -> Result<Vec<u8>, BuildError> {
    build_any(m)
}

fn build_any(m: &OutgoingMessage<'_>) -> Result<Vec<u8>, BuildError> {
    for a in std::iter::once(m.from).chain(m.to).chain(m.cc).chain(m.bcc) {
        check(a)?;
    }
    let text = if m.body_text.trim().is_empty() {
        html_to_plain(m.body_html)
    } else {
        m.body_text.to_owned()
    };
    let mut b = MessageBuilder::new()
        .message_id(MessageId::new(m.message_id.to_owned()))
        .date(m.date.max(0) as u64)
        .from(mb(std::slice::from_ref(m.from)))
        .subject(m.subject.to_owned())
        .text_body(text)
        .html_body(m.body_html.to_owned());
    if !m.to.is_empty() {
        b = b.to(mb(m.to));
    }
    if !m.cc.is_empty() {
        b = b.cc(mb(m.cc));
    }
    if !m.bcc.is_empty() {
        b = b.bcc(mb(m.bcc));
    }
    if let Some(r) = m.in_reply_to {
        b = b.in_reply_to(MessageId::new(r.to_owned()));
    }
    if !m.references.is_empty() {
        b = b.references(MessageId::new_list(m.references.iter().cloned()));
    }
    for a in m.attachments {
        b = match &a.content_id {
            Some(cid) => b.inline(a.content_type.clone(), cid.clone(), a.data.clone()),
            None => b.attachment(a.content_type.clone(), a.filename.clone(), a.data.clone()),
        };
    }
    b.write_to_vec()
        .map_err(|e| BuildError::Serialize(e.to_string()))
}

/// A message ready for SMTP: who it goes to and the bytes to transmit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submission {
    /// Envelope sender (`From` address).
    pub sender: String,
    /// Envelope recipients: To, Cc and Bcc, de-duplicated.
    pub recipients: Vec<String>,
    /// The message without any `Bcc` header, so blind copies are not revealed.
    pub data: Vec<u8>,
}

/// Reads the envelope from a built message and removes its `Bcc` header.
pub fn prepare_submission(raw: &[u8]) -> Result<Submission, BuildError> {
    let msg = mail_parser::MessageParser::default()
        .parse(raw)
        .ok_or_else(|| BuildError::Serialize("message does not parse".into()))?;
    let sender = msg
        .from()
        .and_then(|a| a.first())
        .and_then(|a| a.address())
        .ok_or_else(|| BuildError::InvalidAddress("missing From".into()))?
        .to_owned();
    let mut recipients: Vec<String> = Vec::new();
    for list in [msg.to(), msg.cc(), msg.bcc()].into_iter().flatten() {
        for a in list.iter() {
            if let Some(addr) = a.address() {
                if !recipients.iter().any(|r| r.eq_ignore_ascii_case(addr)) {
                    recipients.push(addr.to_owned());
                }
            }
        }
    }
    if recipients.is_empty() {
        return Err(BuildError::NoRecipients);
    }
    Ok(Submission {
        sender,
        recipients,
        data: strip_header(raw, "bcc"),
    })
}

/// Removes every occurrence of the header `name` (with its folded continuation lines) from the
/// header block.
fn strip_header(raw: &[u8], name: &str) -> Vec<u8> {
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map_or(raw.len(), |i| i + 2);
    let (head, rest) = raw.split_at(end);
    let mut out = Vec::with_capacity(raw.len());
    let mut skipping = false;
    for line in head.split_inclusive(|b| *b == b'\n') {
        let continuation = line.first().is_some_and(|b| *b == b' ' || *b == b'\t');
        if continuation {
            if !skipping {
                out.extend_from_slice(line);
            }
            continue;
        }
        let is_target = line
            .iter()
            .position(|b| *b == b':')
            .is_some_and(|i| line[..i].eq_ignore_ascii_case(name.as_bytes()));
        skipping = is_target;
        if !is_target {
            out.extend_from_slice(line);
        }
    }
    out.extend_from_slice(rest);
    out
}

/// Converts email HTML to readable plain text: paragraphs and list items on their own lines,
/// links as `text (url)`, quoted blocks prefixed with `> `.
pub fn html_to_plain(html: &str) -> String {
    let mut out = String::new();
    let mut quote_depth = 0usize;
    let mut skip_until: Option<&str> = None;
    let mut link: Option<(String, usize)> = None; // (href, output length when the link opened)
    let mut chars = html.char_indices().peekable();
    let lower = html.to_ascii_lowercase();
    let push_break = |out: &mut String| {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
    };
    while let Some((i, c)) = chars.next() {
        if c != '<' {
            if skip_until.is_none() {
                let mut text = String::new();
                text.push(c);
                while let Some(&(_, n)) = chars.peek() {
                    if n == '<' {
                        break;
                    }
                    text.push(n);
                    chars.next();
                }
                let decoded = decode_entities(&text);
                let collapsed = collapse_ws(&decoded);
                if !collapsed.is_empty() {
                    if out.ends_with('\n') && quote_depth > 0 {
                        out.push_str(&"> ".repeat(quote_depth));
                    }
                    out.push_str(&collapsed);
                }
            }
            continue;
        }
        let Some(close) = html[i..].find('>') else {
            break;
        };
        let tag = &html[i + 1..i + close];
        let tag_lower = &lower[i + 1..i + close];
        // Advance past the tag.
        while chars.peek().is_some_and(|&(j, _)| j <= i + close) {
            chars.next();
        }
        let closing = tag_lower.starts_with('/');
        let name: String = tag_lower
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect();
        if let Some(until) = skip_until {
            if closing && name == until {
                skip_until = None;
            }
            continue;
        }
        match (name.as_str(), closing) {
            ("script", false) => skip_until = Some("script"),
            ("style", false) => skip_until = Some("style"),
            ("head", false) => skip_until = Some("head"),
            ("br", _) => out.push('\n'),
            (
                "p" | "div" | "tr" | "table" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "ul"
                | "ol",
                _,
            ) => {
                push_break(&mut out);
            }
            ("li", false) => {
                push_break(&mut out);
                out.push_str("- ");
            }
            ("li", true) => push_break(&mut out),
            ("hr", _) => {
                push_break(&mut out);
                out.push_str("----\n");
            }
            ("blockquote", false) => {
                push_break(&mut out);
                quote_depth += 1;
            }
            ("blockquote", true) => {
                push_break(&mut out);
                quote_depth = quote_depth.saturating_sub(1);
            }
            ("a", false) => {
                link = attr(tag, "href").map(|h| (h, out.len()));
            }
            ("a", true) => {
                if let Some((href, start)) = link.take() {
                    let label = out[start..].trim().to_owned();
                    let href = decode_entities(&href);
                    let linkable = href.starts_with("http://")
                        || href.starts_with("https://")
                        || href.starts_with("mailto:");
                    if linkable && label != href && label != href.trim_start_matches("mailto:") {
                        if label.is_empty() {
                            out.push_str(&href);
                        } else {
                            out.push_str(&format!(" ({href})"));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    let trimmed: Vec<&str> = out.lines().map(str::trim_end).collect();
    let mut result = String::new();
    let mut blank = 0;
    for l in trimmed {
        if l.is_empty() {
            blank += 1;
            if blank > 1 {
                continue;
            }
        } else {
            blank = 0;
        }
        result.push_str(l);
        result.push('\n');
    }
    result.trim().to_owned()
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.chars() {
        if c.is_whitespace() {
            space = true;
        } else {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            out.push(c);
        }
    }
    if space && !out.is_empty() {
        out.push(' ');
    }
    out
}

fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let idx = lower.find(&format!("{name}="))?;
    let rest = &tag[idx + name.len() + 1..];
    let (quote, body) = match rest.chars().next()? {
        q @ ('"' | '\'') => (Some(q), &rest[1..]),
        _ => (None, rest),
    };
    let end = match quote {
        Some(q) => body.find(q)?,
        None => body.find(char::is_whitespace).unwrap_or(body.len()),
    };
    Some(body[..end].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse;

    fn addr(name: Option<&str>, email: &str) -> Address {
        Address {
            name: name.map(str::to_owned),
            email: email.to_owned(),
        }
    }

    #[test]
    fn plain_text_from_html() {
        let html = "<p>Hello <b>Ana</b>,</p><p>See <a href=\"https://example.com/x?a=1&amp;b=2\">the page</a> \
                    or <a href=\"https://example.org\">https://example.org</a>.</p>\
                    <ul><li>one</li><li>two</li></ul>\
                    <blockquote>quoted<br>text</blockquote><script>evil()</script>";
        let t = html_to_plain(html);
        assert!(t.contains("Hello Ana,"), "{t}");
        assert!(
            t.contains("the page (https://example.com/x?a=1&b=2)"),
            "{t}"
        );
        assert!(
            t.contains("https://example.org.") && !t.contains("(https://example.org)"),
            "{t}"
        );
        assert!(t.contains("- one\n- two"), "{t}");
        assert!(t.contains("> quoted\n> text"), "{t}");
        assert!(!t.contains("evil"), "{t}");
    }

    #[test]
    fn builds_a_reply_with_both_parts_inline_image_and_attachment() {
        let from = addr(Some("Me"), "me@example.com");
        let to = [addr(Some("Ana Ribeiro"), "ana@example.org")];
        let bcc = [addr(None, "secret@example.net")];
        let refs = vec!["root@example.org".to_owned(), "prev@example.org".to_owned()];
        let attachments = [
            OutAttachment {
                filename: "logo.png".into(),
                content_type: "image/png".into(),
                data: vec![137, 80, 78, 71],
                content_id: Some("logo1".into()),
            },
            OutAttachment {
                filename: "plan.pdf".into(),
                content_type: "application/pdf".into(),
                data: b"%PDF-1.4".to_vec(),
                content_id: None,
            },
        ];
        let raw = build(&OutgoingMessage {
            message_id: "abc123@example.com",
            date: 1_700_000_000,
            from: &from,
            to: &to,
            cc: &[],
            bcc: &bcc,
            subject: "Re: Plan",
            body_html: "<p>Thanks!</p><img src=\"cid:logo1\">",
            body_text: "",
            in_reply_to: Some("prev@example.org"),
            references: &refs,
            attachments: &attachments,
        })
        .unwrap();

        let p = parse(&raw);
        assert_eq!(p.headers.subject, "Re: Plan");
        assert_eq!(p.headers.message_id.as_deref(), Some("abc123@example.com"));
        assert_eq!(p.headers.in_reply_to.as_deref(), Some("prev@example.org"));
        assert_eq!(p.headers.references, refs);
        assert!(p.text.as_deref().is_some_and(|t| t.contains("Thanks!")));
        assert!(p.html.as_deref().is_some_and(|h| h.contains("cid:logo1")));
        assert!(p
            .attachments
            .iter()
            .any(|a| a.filename.as_deref() == Some("plan.pdf")));
        assert!(p
            .attachments
            .iter()
            .any(|a| a.content_id.as_deref() == Some("logo1")));
        let text = String::from_utf8_lossy(&raw);
        assert!(text.contains("multipart/alternative"), "{text}");
        assert!(
            text.contains("multipart/related") || text.contains("multipart/mixed"),
            "{text}"
        );
    }

    #[test]
    fn submission_strips_bcc_and_collects_recipients() {
        let from = addr(None, "me@example.com");
        let to = [addr(None, "a@example.org")];
        let cc = [addr(None, "b@example.org"), addr(None, "A@example.org")];
        let bcc = [addr(None, "hidden@example.net")];
        let raw = build(&OutgoingMessage {
            message_id: "x@example.com",
            date: 1,
            from: &from,
            to: &to,
            cc: &cc,
            bcc: &bcc,
            subject: "s",
            body_html: "<p>hi</p>",
            body_text: "hi",
            in_reply_to: None,
            references: &[],
            attachments: &[],
        })
        .unwrap();
        assert!(String::from_utf8_lossy(&raw)
            .to_lowercase()
            .contains("bcc:"));
        let s = prepare_submission(&raw).unwrap();
        assert_eq!(s.sender, "me@example.com");
        assert_eq!(
            s.recipients,
            vec!["a@example.org", "b@example.org", "hidden@example.net"]
        );
        let sent = String::from_utf8_lossy(&s.data).to_lowercase();
        assert!(
            !sent.contains("bcc:") && !sent.contains("hidden@"),
            "{sent}"
        );
        assert!(sent.contains("to:") && sent.contains("subject:"));
    }

    #[test]
    fn rejects_bad_input() {
        let from = addr(None, "me@example.com");
        let none: [Address; 0] = [];
        let msg = |to: &'static [Address]| OutgoingMessage {
            message_id: "x@y",
            date: 0,
            from: Box::leak(Box::new(from.clone())),
            to,
            cc: &[],
            bcc: &[],
            subject: "",
            body_html: "",
            body_text: "",
            in_reply_to: None,
            references: &[],
            attachments: &[],
        };
        assert!(matches!(
            build(&msg(Box::leak(Box::new(none)))),
            Err(BuildError::NoRecipients)
        ));
        let bad: &'static [Address] = Box::leak(Box::new([addr(None, "not an address")]));
        assert!(matches!(
            build(&msg(bad)),
            Err(BuildError::InvalidAddress(_))
        ));
    }

    #[test]
    fn header_injection_in_subject_is_neutralised() {
        let from = addr(None, "me@example.com");
        let to = [addr(None, "a@example.org")];
        let raw = build(&OutgoingMessage {
            message_id: "x@example.com",
            date: 1,
            from: &from,
            to: &to,
            cc: &[],
            bcc: &[],
            subject: "hi\r\nBcc: evil@example.net",
            body_html: "<p>x</p>",
            body_text: "x",
            in_reply_to: None,
            references: &[],
            attachments: &[],
        })
        .unwrap();
        let s = prepare_submission(&raw).unwrap();
        assert!(
            !s.recipients.iter().any(|r| r.contains("evil")),
            "{:?}",
            s.recipients
        );
    }
}

/// Moves `data:` images out of an HTML body into inline attachments referenced as `cid:`.
///
/// Mail clients do not show `data:` URLs, and some strip them, so pasted images must travel as
/// MIME parts. Returns the rewritten HTML and the extracted images (already named and typed).
pub fn extract_data_images(html: &str) -> (String, Vec<OutAttachment>) {
    use base64::engine::general_purpose::STANDARD;
    use base64::Engine;
    let mut out = String::with_capacity(html.len());
    let mut files = Vec::new();
    let mut rest = html;
    while let Some(pos) = rest.find("src=\"data:image/") {
        let start = pos + "src=\"".len();
        out.push_str(&rest[..start]);
        let after = &rest[start..];
        let Some(end) = after.find('"') else {
            out.push_str(after);
            rest = "";
            break;
        };
        let uri = &after[..end];
        let parsed = uri
            .strip_prefix("data:")
            .and_then(|u| u.split_once(";base64,"))
            .and_then(|(mime, b64)| {
                STANDARD
                    .decode(b64.trim())
                    .ok()
                    .filter(|d| !d.is_empty())
                    .map(|d| (mime.to_owned(), d))
            });
        match parsed {
            Some((mime, data)) => {
                let ext = mime.rsplit('/').next().unwrap_or("png");
                let cid = format!("img{}-{}@mael", files.len() + 1, data.len());
                out.push_str("cid:");
                out.push_str(&cid);
                files.push(OutAttachment {
                    filename: format!("image{}.{ext}", files.len() + 1),
                    content_type: mime,
                    data,
                    content_id: Some(cid),
                });
            }
            None => out.push_str(uri),
        }
        rest = &after[end..];
    }
    out.push_str(rest);
    (out, files)
}

#[cfg(test)]
mod data_image_tests {
    use super::*;

    #[test]
    fn data_images_become_cid_parts() {
        let html = r#"<p>Hi</p><img src="data:image/png;base64,iVBORw0KGgo=" alt="x"><img src="https://e.com/a.png">"#;
        let (out, files) = extract_data_images(html);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].content_type, "image/png");
        let cid = files[0].content_id.clone().unwrap();
        assert!(out.contains(&format!("src=\"cid:{cid}\"")));
        assert!(out.contains("https://e.com/a.png"));
        assert!(!out.contains("base64"));
    }

    #[test]
    fn broken_data_urls_are_left_alone() {
        let html = r#"<img src="data:image/png;base64,@@@">"#;
        let (out, files) = extract_data_images(html);
        assert!(files.is_empty());
        assert_eq!(out, html);
    }
}
