//! Leaving mailing lists with the `List-Unsubscribe` header (RFC 2369, one-click RFC 8058).

use async_trait::async_trait;
use mael_proto::{Address, ThreadId, UnsubscribeInfo, UnsubscribeMethod};
use mael_store::accounts::{get_account, list_identities};
use mael_store::new_id;
use mael_store::senders::threads_from_sender;

use crate::adapter::IdentityInfo;
use crate::ops::{db, Failure, Kind, OpsEngine, Session};
use crate::reminders::own_addresses;

/// Makes the HTTPS request of a one-click unsubscribe. Implemented by the server, which knows
/// how to reach the internet safely (public addresses only, no redirects).
#[async_trait]
pub trait OneClickPoster: Send + Sync {
    /// POSTs `List-Unsubscribe=One-Click` to `url`. `Ok` means the list answered 2xx.
    async fn post(&self, url: &str) -> Result<(), String>;
}

/// How leaving a list went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Left {
    /// The list was told (one-click POST or a mail).
    Done,
    /// Only a web page: the person has to finish there.
    Page(String),
}

/// A way to leave a list found in the headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// POST to this https URL.
    OneClick(String),
    /// Send a mail to this address.
    Mailto {
        /// Recipient.
        to: String,
        /// Subject asked for by the list, if any.
        subject: Option<String>,
        /// Body asked for by the list, if any.
        body: Option<String>,
    },
    /// Only a web page.
    Page(String),
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_mailto(url: &str) -> Option<Target> {
    let rest = url
        .get(7..)
        .filter(|_| url[..7].eq_ignore_ascii_case("mailto:"))?;
    let (addr, query) = rest.split_once('?').unwrap_or((rest, ""));
    let to = percent_decode(addr).trim().to_owned();
    // One recipient, plausibly an address, nothing that could inject headers.
    if to.is_empty()
        || to.contains(',')
        || to.chars().any(|c| c.is_control() || c.is_whitespace())
        || !to.contains('@')
    {
        return None;
    }
    let (mut subject, mut body) = (None, None);
    for pair in query.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            let v = percent_decode(v);
            match k.to_ascii_lowercase().as_str() {
                "subject" => subject = Some(v.replace(['\r', '\n'], " ")),
                "body" => body = Some(v),
                _ => {}
            }
        }
    }
    Some(Target::Mailto { to, subject, body })
}

/// Picks the best way to unsubscribe from the raw `List-Unsubscribe` and
/// `List-Unsubscribe-Post` header values: one-click first, then a mail, then a web page.
pub fn pick_target(list_unsubscribe: &str, post: Option<&str>) -> Option<Target> {
    let mut https = None;
    let mut page = None;
    let mut mailto = None;
    let mut rest = list_unsubscribe;
    while let Some(start) = rest.find('<') {
        let Some(len) = rest[start + 1..].find('>') else {
            break;
        };
        let item = rest[start + 1..start + 1 + len].trim();
        rest = &rest[start + 2 + len..];
        let lower = item.to_ascii_lowercase();
        if lower.starts_with("https://") && https.is_none() {
            https = Some(item.to_owned());
        } else if lower.starts_with("http://") && page.is_none() {
            page = Some(item.to_owned());
        } else if lower.starts_with("mailto:") && mailto.is_none() {
            mailto = parse_mailto(item);
        }
    }
    let one_click = post.is_some_and(|p| {
        p.to_ascii_lowercase()
            .contains("list-unsubscribe=one-click")
    });
    match (https, mailto, page) {
        (Some(u), _, _) if one_click => Some(Target::OneClick(u)),
        (_, Some(m), _) => Some(m),
        (Some(u), None, _) => Some(Target::Page(u)),
        (None, None, Some(u)) => Some(Target::Page(u)),
        _ => None,
    }
}

/// What a client is told about a message's unsubscribe options.
pub fn info_for(target: &Target) -> UnsubscribeInfo {
    match target {
        Target::OneClick(_) => UnsubscribeInfo {
            method: UnsubscribeMethod::OneClick,
            url: None,
        },
        Target::Mailto { .. } => UnsubscribeInfo {
            method: UnsubscribeMethod::Mailto,
            url: None,
        },
        Target::Page(u) => UnsubscribeInfo {
            method: UnsubscribeMethod::Url,
            url: Some(u.clone()),
        },
    }
}

impl OpsEngine {
    async fn unsubscribe_target(&self, message_id: &str) -> Option<Target> {
        let mut conn = self.store.pool().acquire().await.ok()?;
        let refs = mael_store::messages::get_body_refs(&mut conn, message_id)
            .await
            .ok()?;
        drop(conn);
        let raw = self.blobs.get_bytes(&refs.raw?).await.ok()?;
        let parsed = mael_mime::parse(&raw);
        pick_target(
            &parsed.list_unsubscribe?,
            parsed.list_unsubscribe_post.as_deref(),
        )
    }

    /// What the message offers for leaving its list (shown with the message body).
    pub async fn unsubscribe_info(&self, message_id: &str) -> Option<UnsubscribeInfo> {
        self.unsubscribe_target(message_id)
            .await
            .map(|t| info_for(&t))
    }

    pub(crate) async fn unsubscribe(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_id: &ThreadId,
        mark_done: bool,
    ) -> Result<(), Failure> {
        let (outcome, sender) = self.leave_list(s, user_id, thread_id).await?;
        if let Left::Page(_) = outcome {
            return Err("this list only has a web page; open it to unsubscribe".into());
        }
        if mark_done {
            if let Some(sender) = sender {
                let ids = {
                    let mut conn = self.store.pool().acquire().await.map_err(db)?;
                    threads_from_sender(&mut conn, user_id, &sender, 200)
                        .await
                        .map_err(db)?
                };
                let ids: Vec<ThreadId> = ids.iter().map(ThreadId::new).collect();
                if !ids.is_empty() {
                    self.move_threads(s, user_id, &ids, Kind::Done).await?;
                }
            }
        }
        Ok(())
    }

    /// Leaves the list a conversation came from. Returns what was done and the sender's address.
    pub(crate) async fn leave_list(
        &self,
        s: &mut Session<'_>,
        user_id: &str,
        thread_id: &ThreadId,
    ) -> Result<(Left, Option<String>), Failure> {
        let threads = self
            .load_threads(user_id, std::slice::from_ref(thread_id))
            .await?;
        let (_, account_id, messages) = &threads[0];
        let own = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            own_addresses(&mut conn, account_id).await?
        };
        let from_list = |m: &&mael_store::messages::MessageRecord| {
            !m.headers
                .from
                .iter()
                .any(|a| own.contains(&a.email.to_ascii_lowercase()))
        };
        let mut found = None;
        for m in messages.iter().rev().filter(from_list) {
            // Older mail may not have its source yet.
            let _ = self.ensure_body(user_id, &m.id).await;
            if let Some(t) = self.unsubscribe_target(&m.id).await {
                found = Some((m, t));
                break;
            }
        }
        let Some((message, target)) = found else {
            return Err("this conversation has no unsubscribe option".into());
        };
        match target {
            Target::OneClick(url) => {
                let poster = self
                    .poster
                    .clone()
                    .ok_or_else(|| "one-click unsubscribe is not available".to_owned())?;
                poster
                    .post(&url)
                    .await
                    .map_err(|e| format!("the list did not accept the request ({e})"))?;
            }
            Target::Mailto { to, subject, body } => {
                self.unsubscribe_by_mail(s, account_id, &to, subject, body)
                    .await?;
            }
            Target::Page(url) => {
                let sender = message
                    .headers
                    .from
                    .first()
                    .map(|a| a.email.to_ascii_lowercase());
                return Ok((Left::Page(url), sender));
            }
        }
        let sender = message
            .headers
            .from
            .first()
            .map(|a| a.email.to_ascii_lowercase());
        Ok((Left::Done, sender))
    }

    async fn unsubscribe_by_mail(
        &self,
        s: &mut Session<'_>,
        account_id: &str,
        to: &str,
        subject: Option<String>,
        body: Option<String>,
    ) -> Result<(), Failure> {
        let (account, identity) = {
            let mut conn = self.store.pool().acquire().await.map_err(db)?;
            let account = get_account(&mut conn, account_id)
                .await
                .map_err(db)?
                .ok_or_else(|| "account not found".to_owned())?;
            let idents = list_identities(&mut conn, account_id).await.map_err(db)?;
            let identity = idents
                .iter()
                .find(|i| i.is_default)
                .or_else(|| idents.first())
                .cloned();
            (account, identity)
        };
        let (name, email) = match identity {
            Some(i) => (i.name, i.email),
            None => (account.name.clone(), account.email.clone()),
        };
        let domain = email.rsplit('@').next().unwrap_or("localhost");
        let message_id = format!("{}@{domain}", new_id());
        let from = Address {
            name: Some(name.clone()).filter(|n| !n.is_empty()),
            email: email.clone(),
        };
        let recipient = [Address {
            name: None,
            email: to.to_owned(),
        }];
        let subject = subject.unwrap_or_else(|| "unsubscribe".to_owned());
        let text = body.unwrap_or_else(|| "unsubscribe".to_owned());
        let raw = mael_mime::build(&mael_mime::OutgoingMessage {
            message_id: &message_id,
            date: self.scheduler.now_ms() / 1000,
            from: &from,
            to: &recipient,
            cc: &[],
            bcc: &[],
            subject: &subject,
            body_html: "",
            body_text: &text,
            in_reply_to: None,
            references: &[],
            attachments: &[],
        })
        .map_err(|e| format!("could not build the message ({e})"))?;
        let adapter = s.adapter_for(&account).await?;
        adapter
            .send(&raw, &IdentityInfo { email, name })
            .await
            .map_err(|e| format!("could not send the unsubscribe mail ({e})"))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mailto(to: &str, subject: Option<&str>) -> Target {
        Target::Mailto {
            to: to.into(),
            subject: subject.map(str::to_owned),
            body: None,
        }
    }

    #[test]
    fn one_click_needs_https_and_the_post_header() {
        let h = "<mailto:u@x.example>, <https://x.example/u?id=1>";
        let post = Some("List-Unsubscribe=One-Click");
        assert_eq!(
            pick_target(h, post),
            Some(Target::OneClick("https://x.example/u?id=1".into()))
        );
        // Without the post header the mail address is the best automatic way.
        assert_eq!(pick_target(h, None), Some(mailto("u@x.example", None)));
        // http is never posted to, even with the header.
        assert_eq!(
            pick_target("<http://x.example/u>", post),
            Some(Target::Page("http://x.example/u".into()))
        );
        // The header value is matched case-insensitively.
        assert!(matches!(
            pick_target("<https://x.example/u>", Some("list-unsubscribe=one-click")),
            Some(Target::OneClick(_))
        ));
    }

    #[test]
    fn mailto_is_decoded_and_checked() {
        assert_eq!(
            pick_target("<mailto:list@x.example?subject=Remove%20me&body=bye>", None),
            Some(Target::Mailto {
                to: "list@x.example".into(),
                subject: Some("Remove me".into()),
                body: Some("bye".into()),
            })
        );
        // Line breaks cannot sneak headers into the subject.
        assert_eq!(
            pick_target(
                "<mailto:a@x.example?subject=hi%0d%0aBcc:%20e@evil.example>",
                None
            ),
            Some(mailto("a@x.example", Some("hi  Bcc: e@evil.example")))
        );
        // Several recipients, no address and junk are refused.
        assert_eq!(pick_target("<mailto:a@x.example,b@x.example>", None), None);
        assert_eq!(pick_target("<mailto:nobody>", None), None);
        assert_eq!(pick_target("<mailto:>", None), None);
    }

    #[test]
    fn other_schemes_and_broken_headers_give_nothing() {
        assert_eq!(pick_target("<javascript:alert(1)>", None), None);
        assert_eq!(pick_target("<ftp://x.example/u>", None), None);
        assert_eq!(pick_target("no brackets https://x.example", None), None);
        assert_eq!(pick_target("<https://x.example/u", None), None);
        assert_eq!(pick_target("", None), None);
    }

    #[test]
    fn clients_only_see_the_method_and_pages() {
        let one = info_for(&Target::OneClick("https://secret.example/token".into()));
        assert_eq!(one.method, UnsubscribeMethod::OneClick);
        assert_eq!(one.url, None);
        let page = info_for(&Target::Page("https://x.example/p".into()));
        assert_eq!(page.url.as_deref(), Some("https://x.example/p"));
    }
}
