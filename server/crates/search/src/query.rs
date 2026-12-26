//! The search grammar, shared by the search box and saved views.
//!
//! ```text
//! from:ann  to:bob@x.test  subject:"q1 plan"  has:attachment
//! is:unread is:read is:starred is:pinned is:draft
//! note:"call back"  in:inbox  label:clients  account:me@gmail.com  category:newsletters
//! before:2025-01-31  after:2024-12-01
//! budget "exact phrase" -draft  -from:noreply
//! ```
//!
//! Everything else is free text matched against subject, people, body, attachment names and your
//! private notes. A
//! leading `-` negates a term. Unknown operators and malformed dates degrade to free text instead
//! of failing: a search box should always answer.

use serde::{Deserialize, Serialize};

/// A yes/no property of a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// Not read yet.
    Unread,
    /// Read.
    Read,
    /// Starred / flagged.
    Starred,
    /// Its thread is pinned.
    Pinned,
    /// A draft.
    Draft,
    /// Has a real (non-inline) attachment.
    Attachment,
}

impl Flag {
    /// The value stored in the index and used in queries.
    pub fn token(self) -> &'static str {
        match self {
            Flag::Unread => "unread",
            Flag::Read => "read",
            Flag::Starred => "starred",
            Flag::Pinned => "pinned",
            Flag::Draft => "draft",
            Flag::Attachment => "attachment",
        }
    }
}

/// One condition of a query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", content = "value", rename_all = "snake_case")]
pub enum Clause {
    /// Free text (one word or a quoted phrase).
    Text(String),
    /// Sender name or address.
    From(String),
    /// Recipient (To or Cc) name or address.
    To(String),
    /// Subject words.
    Subject(String),
    /// Words of the private note on the conversation.
    Note(String),
    /// A message property.
    Is(Flag),
    /// Mailbox role (`inbox`, `sent`, `trash`, ...) or name.
    In(String),
    /// Label or folder name.
    Label(String),
    /// Account id or address.
    Account(String),
    /// Smart Inbox category.
    Category(String),
    /// Sent before this day (unix ms, start of day UTC).
    Before(i64),
    /// Sent on or after this day (unix ms, start of day UTC).
    After(i64),
}

/// A clause and whether it must NOT match.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Term {
    /// Negated (`-from:bob`).
    pub negated: bool,
    /// The condition.
    pub clause: Clause,
}

/// A parsed query: every term must hold.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Query {
    /// The terms, in the order typed.
    pub terms: Vec<Term>,
}

impl Query {
    /// Whether nothing was asked.
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Whether the query names a mailbox (`in:`), which switches off the default exclusion of
    /// trash and spam.
    pub fn names_mailbox(&self) -> bool {
        self.terms
            .iter()
            .any(|t| !t.negated && matches!(t.clause, Clause::In(_)))
    }
}

/// Days since 1970-01-01 of a proleptic Gregorian date.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `2025-01-31` or `2025/01/31` as unix ms at 00:00 UTC.
pub fn parse_day(s: &str) -> Option<i64> {
    let mut it = s.split(['-', '/']);
    let (y, m, d): (i64, i64, i64) = (
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
        it.next()?.parse().ok()?,
    );
    if it.next().is_some()
        || !(1..=12).contains(&m)
        || !(1..=31).contains(&d)
        || !(1970..=2200).contains(&y)
    {
        return None;
    }
    Some(days_from_civil(y, m, d) * 86_400_000)
}

/// Splits on spaces, keeping `"quoted runs"` together (quotes may follow `op:`).
fn split_words(input: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    for c in input.chars() {
        match c {
            '"' => {
                in_quote = !in_quote;
                cur.push('"');
            }
            c if c.is_whitespace() && !in_quote => {
                if !cur.is_empty() {
                    words.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        words.push(cur);
    }
    words
}

fn unquote(s: &str) -> String {
    s.trim_matches('"').trim().to_owned()
}

fn clause_for(op: &str, value: &str) -> Option<Clause> {
    let v = unquote(value);
    if v.is_empty() {
        return None;
    }
    let lower = v.to_lowercase();
    Some(match op {
        "from" => Clause::From(v),
        "to" | "cc" => Clause::To(v),
        "subject" => Clause::Subject(v),
        "note" | "notes" => Clause::Note(v),
        "has" if lower == "attachment" || lower == "attachments" => Clause::Is(Flag::Attachment),
        "is" => Clause::Is(match lower.as_str() {
            "unread" => Flag::Unread,
            "read" => Flag::Read,
            "starred" | "flagged" => Flag::Starred,
            "pinned" => Flag::Pinned,
            "draft" => Flag::Draft,
            _ => return None,
        }),
        "in" => Clause::In(lower),
        "label" | "folder" => Clause::Label(lower),
        "account" => Clause::Account(lower),
        "category" => Clause::Category(lower),
        "before" => Clause::Before(parse_day(&v)?),
        "after" | "since" => Clause::After(parse_day(&v)?),
        _ => return None,
    })
}

/// Parses a query. Never fails.
pub fn parse(input: &str) -> Query {
    let mut terms = Vec::new();
    for word in split_words(input) {
        let (negated, rest) = match word.strip_prefix('-') {
            Some(r) if !r.is_empty() => (true, r),
            _ => (false, word.as_str()),
        };
        let clause = rest
            .split_once(':')
            .filter(|(op, _)| !op.is_empty() && op.chars().all(|c| c.is_ascii_alphabetic()))
            .and_then(|(op, v)| clause_for(&op.to_ascii_lowercase(), v))
            .or_else(|| {
                let t = unquote(rest);
                (!t.is_empty()).then_some(Clause::Text(t))
            });
        if let Some(clause) = clause {
            terms.push(Term { negated, clause });
        }
    }
    Query { terms }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clauses(q: &str) -> Vec<Clause> {
        parse(q).terms.into_iter().map(|t| t.clause).collect()
    }

    #[test]
    fn operators_and_free_text() {
        assert_eq!(
            clauses("from:ann is:unread budget has:attachment"),
            vec![
                Clause::From("ann".into()),
                Clause::Is(Flag::Unread),
                Clause::Text("budget".into()),
                Clause::Is(Flag::Attachment),
            ]
        );
    }

    #[test]
    fn quotes_group_words_and_may_follow_an_operator() {
        assert_eq!(
            clauses(r#"subject:"q1 plan" "exact phrase" to:"Ann Lee""#),
            vec![
                Clause::Subject("q1 plan".into()),
                Clause::Text("exact phrase".into()),
                Clause::To("Ann Lee".into()),
            ]
        );
    }

    #[test]
    fn note_is_an_operator() {
        assert_eq!(
            clauses("note:invoice note:\"call back\""),
            vec![
                Clause::Note("invoice".into()),
                Clause::Note("call back".into())
            ]
        );
    }

    #[test]
    fn minus_negates_words_and_operators() {
        let q = parse("-draft -from:noreply report");
        assert!(q.terms[0].negated && q.terms[0].clause == Clause::Text("draft".into()));
        assert!(q.terms[1].negated && q.terms[1].clause == Clause::From("noreply".into()));
        assert!(!q.terms[2].negated);
        // A lone dash is just a dash.
        assert_eq!(clauses("-"), vec![Clause::Text("-".into())]);
    }

    #[test]
    fn dates_are_start_of_day_utc() {
        assert_eq!(
            clauses("after:2024-12-03 before:2025/01/01"),
            vec![
                Clause::After(1_733_184_000_000),
                Clause::Before(1_735_689_600_000)
            ]
        );
    }

    #[test]
    fn bad_input_degrades_to_free_text() {
        assert_eq!(
            clauses("before:soon foo:bar is:weird in:"),
            vec![
                Clause::Text("before:soon".into()),
                Clause::Text("foo:bar".into()),
                Clause::Text("is:weird".into()),
                Clause::Text("in:".into()),
            ]
        );
        assert!(parse("   ").is_empty());
        assert!(parse("\"\"").is_empty());
    }

    #[test]
    fn operators_are_case_insensitive_and_values_lowercased_where_they_name_things() {
        assert_eq!(
            clauses("FROM:Ann IN:Inbox Label:Clients"),
            vec![
                Clause::From("Ann".into()),
                Clause::In("inbox".into()),
                Clause::Label("clients".into())
            ]
        );
    }

    #[test]
    fn naming_a_mailbox_lifts_the_trash_and_spam_exclusion() {
        assert!(parse("in:trash x").names_mailbox());
        assert!(!parse("-in:trash x").names_mailbox());
        assert!(!parse("x").names_mailbox());
    }

    #[test]
    fn invalid_calendar_days_are_rejected() {
        assert_eq!(parse_day("2025-13-01"), None);
        assert_eq!(parse_day("2025-02"), None);
        assert_eq!(parse_day("1970-01-01"), Some(0));
    }
}
