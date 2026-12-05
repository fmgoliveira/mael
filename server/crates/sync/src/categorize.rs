//! Smart Inbox categorizer (PLAN §4.4).
//!
//! Every new conversation gets one category, decided from its first message. The rules run in
//! this order and the first match wins:
//!
//! 1. A sender override the user created (moving a conversation to another category).
//! 2. Mail from the user's own addresses stays `people`.
//! 3. A calendar part (`text/calendar`) or an invitation from a calendar service: `invitations`.
//! 4. Anyone the user has written to stays `people`.
//! 5. `List-Unsubscribe` or `List-Id` without an automated or transactional sender: `newsletters`.
//! 6. `Auto-Submitted`, `Precedence: bulk`, no-reply and transactional senders, known notifier
//!    domains: `notifications`.
//! 7. Everything else: `people`.
//!
//! The function is pure; callers look up the override and the "written to" fact in the store.

use mael_mime::ParsedMessage;
use mael_proto::Category;

/// What the rules look at in a message.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Signals {
    /// Lower-case address of the first `From`, empty when missing.
    pub from: String,
    /// Subject line.
    pub subject: String,
    /// A `List-Unsubscribe` header is present.
    pub list_unsubscribe: bool,
    /// A `List-Id` header is present.
    pub list_id: bool,
    /// Value of `Auto-Submitted`.
    pub auto_submitted: Option<String>,
    /// Value of `Precedence`.
    pub precedence: Option<String>,
    /// The message carries a calendar invitation.
    pub calendar: bool,
}

impl Signals {
    /// Extracts the signals from a parsed message (headers are enough; bodies are optional).
    pub fn of(parsed: &ParsedMessage) -> Self {
        let content_type = parsed.content_type.as_deref().unwrap_or("");
        Self {
            from: parsed
                .headers
                .from
                .first()
                .map(|a| a.email.to_ascii_lowercase())
                .unwrap_or_default(),
            subject: parsed.headers.subject.clone(),
            list_unsubscribe: parsed.list_unsubscribe.is_some(),
            list_id: parsed.list_id.is_some(),
            auto_submitted: parsed.auto_submitted.clone(),
            precedence: parsed.precedence.clone(),
            calendar: parsed.calendar.is_some()
                || content_type.contains("text/calendar")
                || content_type.contains("application/ics"),
        }
    }
}

/// Facts from the user's own data.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Context {
    /// The category the user chose for this sender.
    pub override_: Option<Category>,
    /// The message was sent from one of the user's own addresses.
    pub from_self: bool,
    /// The user has sent mail to the sender before.
    pub written_to: bool,
}

/// Local parts that mean "a machine wrote this about your account": never a newsletter.
const TRANSACTIONAL: &[&str] = &[
    "notification",
    "notifications",
    "notify",
    "alert",
    "alerts",
    "security",
    "billing",
    "receipt",
    "receipts",
    "invoice",
    "invoices",
    "mailer-daemon",
    "postmaster",
    "bounce",
    "bounces",
    "verify",
    "verification",
    "password",
    "orders",
    "shipping",
    "tracking",
];

/// Local parts of senders that do not read replies.
const NO_REPLY: &[&str] = &[
    "noreply",
    "no-reply",
    "no_reply",
    "donotreply",
    "do-not-reply",
    "do_not_reply",
];

/// Domains that only ever send notifications.
const NOTIFIER_DOMAINS: &[&str] = &[
    "github.com",
    "gitlab.com",
    "bitbucket.org",
    "facebookmail.com",
    "twitter.com",
    "x.com",
    "slack.com",
    "atlassian.net",
    "atlassian.com",
    "docs.google.com",
    "accounts.google.com",
    "amazonses.com",
    "paypal.com",
    "stripe.com",
    "sentry.io",
    "circleci.com",
    "vercel.com",
    "netlify.com",
];

/// Calendar services whose mail is an invitation even without an attached `.ics`.
const CALENDAR_SENDERS: &[&str] = &["calendar", "calendly", "invite", "invitations"];

const INVITE_SUBJECTS: &[&str] = &[
    "invitation:",
    "updated invitation",
    "invitation from",
    "canceled event",
    "cancelled event",
    "accepted:",
    "declined:",
    "tentatively accepted:",
];

fn split(email: &str) -> (&str, &str) {
    let (local, domain) = email.rsplit_once('@').unwrap_or((email, ""));
    // `bounce+tag@x` and `news.tag@x` belong to the same sender as `bounce@x`.
    let local = local.split('+').next().unwrap_or(local);
    (local, domain)
}

fn domain_matches(domain: &str, list: &[&str]) -> bool {
    list.iter()
        .any(|d| domain == *d || domain.ends_with(&format!(".{d}")))
}

fn is_invitation(s: &Signals) -> bool {
    if s.calendar {
        return true;
    }
    let subject = s.subject.trim().to_ascii_lowercase();
    let (local, domain) = split(&s.from);
    INVITE_SUBJECTS.iter().any(|p| subject.starts_with(p))
        && CALENDAR_SENDERS
            .iter()
            .any(|c| local.contains(c) || domain.contains(c))
}

/// Decides the category of a new conversation from its first message.
pub fn categorize(s: &Signals, c: &Context) -> Category {
    if let Some(chosen) = c.override_ {
        return chosen;
    }
    if c.from_self {
        return Category::People;
    }
    if is_invitation(s) {
        return Category::Invitations;
    }
    if c.written_to {
        return Category::People;
    }
    let (local, domain) = split(&s.from);
    let auto = s
        .auto_submitted
        .as_deref()
        .is_some_and(|v| !v.trim().eq_ignore_ascii_case("no"));
    let bulk = s.precedence.as_deref().is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "bulk" | "list" | "junk"
        )
    });
    let has_list = s.list_unsubscribe || s.list_id;
    let strong = TRANSACTIONAL.contains(&local) || domain_matches(domain, NOTIFIER_DOMAINS);
    let no_reply = NO_REPLY.contains(&local);

    if has_list && !auto && !strong {
        return Category::Newsletters;
    }
    if auto || bulk || strong || no_reply {
        return Category::Notifications;
    }
    Category::People
}
