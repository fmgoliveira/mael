//! Which new mail may raise a toast, and what the toast says. A port of the page's
//! `web/src/lib/notify/policy.ts` and `platform/notify.ts`, used while the window is gone and the
//! page cannot decide. Keep the two in step (the server's `mael-push::policy` is the third copy).

use std::collections::HashSet;

use serde_json::Value;

use crate::notify::Toast;

pub const KEY_CATEGORIES: &str = "notify.categories";
pub const KEY_MUTED: &str = "notify.muted_accounts";
pub const KEY_VIPS: &str = "notify.vips";
pub const KEY_QUIET: &str = "notify.quiet";

/// The four synced settings the policy reads.
pub const KEYS: [&str; 4] = [KEY_CATEGORIES, KEY_MUTED, KEY_VIPS, KEY_QUIET];

const DEFAULT_CATEGORIES: [&str; 2] = ["people", "invitations"];
const MAX_TOASTS: usize = 3;

/// A weekly do-not-disturb window in the person's local time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Quiet {
    pub start_min: i64,
    pub end_min: i64,
    /// 0 = Monday … 6 = Sunday. Empty means every day.
    pub days: Vec<i64>,
    /// Local time minus UTC, in minutes.
    pub utc_offset_min: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    pub categories: Vec<String>,
    pub muted_accounts: Vec<String>,
    pub vips: Vec<String>,
    pub quiet: Option<Quiet>,
}

fn strings(v: Option<&Value>) -> Option<Vec<String>> {
    v?.as_array()?
        .iter()
        .map(|x| x.as_str().map(str::to_owned))
        .collect()
}

impl Policy {
    /// Reads the policy from the raw settings (`key -> value`); malformed values fall back to the
    /// defaults, like the page does.
    pub fn from_settings(get: impl Fn(&str) -> Option<Value>) -> Self {
        let quiet = get(KEY_QUIET).and_then(|q| {
            let q = q.as_object()?.clone();
            if q.get("enabled")?.as_bool() != Some(true) {
                return None;
            }
            Some(Quiet {
                start_min: q
                    .get("start_min")
                    .and_then(Value::as_i64)
                    .unwrap_or(22 * 60),
                end_min: q.get("end_min").and_then(Value::as_i64).unwrap_or(7 * 60),
                days: q
                    .get("days")
                    .and_then(Value::as_array)
                    .map(|d| d.iter().filter_map(Value::as_i64).collect())
                    .unwrap_or_default(),
                utc_offset_min: q.get("utc_offset_min").and_then(Value::as_i64).unwrap_or(0),
            })
        });
        Self {
            categories: strings(get(KEY_CATEGORIES).as_ref())
                .unwrap_or_else(|| DEFAULT_CATEGORIES.map(String::from).to_vec()),
            muted_accounts: strings(get(KEY_MUTED).as_ref()).unwrap_or_default(),
            vips: strings(get(KEY_VIPS).as_ref())
                .unwrap_or_default()
                .iter()
                .map(|e| e.trim().to_lowercase())
                .collect(),
            quiet,
        }
    }

    /// Whether `now_ms` falls inside the quiet window.
    pub fn is_quiet(&self, now_ms: i64) -> bool {
        let Some(q) = &self.quiet else { return false };
        if q.start_min == q.end_min {
            return false;
        }
        let local = now_ms.div_euclid(1000) + q.utc_offset_min * 60;
        let day = local.div_euclid(86_400);
        let minute = local.rem_euclid(86_400) / 60;
        // 1970-01-01 was a Thursday (3 when Monday is 0).
        let on = |d: i64| {
            let weekday = (d + 3).rem_euclid(7);
            q.days.is_empty() || q.days.contains(&weekday)
        };
        if q.start_min < q.end_min {
            on(day) && minute >= q.start_min && minute < q.end_min
        } else if minute >= q.start_min {
            on(day)
        } else if minute < q.end_min {
            on(day - 1)
        } else {
            false
        }
    }

    /// Whether the conversation may notify. `senders` are the addresses of the latest message's senders.
    pub fn allows(&self, account: &str, category: &str, senders: &[String], now_ms: i64) -> bool {
        if senders
            .iter()
            .any(|s| self.vips.contains(&s.trim().to_lowercase()))
        {
            return true;
        }
        !self.muted_accounts.iter().any(|a| a == account)
            && self.categories.iter().any(|c| c == category)
            && !self.is_quiet(now_ms)
    }
}

/// True when `next` is a conversation that just got new unread mail worth a toast: not muted, held
/// by the Gatekeeper or snoozed, not a snooze or reminder waking up, and newer than what we held.
pub fn is_new_mail(prev: Option<&Value>, next: &Value) -> bool {
    let flag = |k: &str| next[k].as_bool().unwrap_or(false);
    if !flag("unread") || flag("muted") || flag("screened") {
        return false;
    }
    if !next["snoozed_until"].is_null() || !next["wake_reason"].is_null() {
        return false;
    }
    match prev {
        Some(p) => next["last_date"].as_i64().unwrap_or(0) > p["last_date"].as_i64().unwrap_or(0),
        None => true,
    }
}

/// The addresses of a conversation's participants that are not the person's own.
fn others(t: &Value, own: &HashSet<String>) -> Vec<String> {
    t["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|p| p["email"].as_str())
        .filter(|e| !own.contains(&e.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

/// Whether the policy lets this conversation notify.
pub fn allowed(policy: &Policy, t: &Value, own: &HashSet<String>, now_ms: i64) -> bool {
    policy.allows(
        t["account_id"].as_str().unwrap_or_default(),
        t["category"].as_str().unwrap_or_default(),
        &others(t, own),
        now_ms,
    )
}

fn who(t: &Value, own: &HashSet<String>) -> String {
    let last = t["participants"]
        .as_array()
        .into_iter()
        .flatten()
        .rev()
        .find(|p| !own.contains(&p["email"].as_str().unwrap_or_default().to_lowercase()));
    last.and_then(|p| {
        let name = p["name"].as_str().map(str::trim).filter(|n| !n.is_empty());
        name.or_else(|| p["email"].as_str().filter(|e| !e.is_empty()))
            .map(str::to_owned)
    })
    .unwrap_or_else(|| "New message".to_string())
}

/// Toasts for the conversations that got new mail: at most three, the rest summarised. `code` is
/// the one-time code of a conversation's newest message, shown in front of the subject.
pub fn toasts_for(
    threads: &[Value],
    own: &HashSet<String>,
    code: impl Fn(&str) -> Option<String>,
) -> Vec<Toast> {
    let mut shown: Vec<Toast> = threads
        .iter()
        .take(MAX_TOASTS)
        .map(|t| {
            let id = t["id"].as_str().unwrap_or_default().to_string();
            let subject = t["subject"].as_str().filter(|s| !s.is_empty());
            let subject = subject.unwrap_or("(no subject)");
            Toast {
                body: match code(&id) {
                    Some(c) => format!("Code {c} · {subject}"),
                    None => subject.to_string(),
                },
                title: who(t, own),
                detail: t["snippet"].as_str().unwrap_or_default().to_string(),
                thread_id: id,
            }
        })
        .collect();
    let more = threads.len().saturating_sub(shown.len());
    if more > 0 {
        if let Some(last) = shown.last_mut() {
            last.detail = format!("and {more} more new conversations");
        }
    }
    shown
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn settings(pairs: Vec<(&'static str, Value)>) -> Policy {
        Policy::from_settings(|k| pairs.iter().find(|(n, _)| *n == k).map(|(_, v)| v.clone()))
    }

    fn own() -> HashSet<String> {
        ["me@x.com".to_string()].into()
    }

    #[test]
    fn defaults_allow_people_and_invitations_only() {
        let p = settings(vec![]);
        assert!(p.allows("a", "people", &[], 0));
        assert!(p.allows("a", "invitations", &[], 0));
        assert!(!p.allows("a", "newsletters", &[], 0));
    }

    #[test]
    fn muted_accounts_are_silent_but_vips_always_ring() {
        let p = settings(vec![
            (KEY_MUTED, json!(["a"])),
            (KEY_VIPS, json!([" Boss@X.com "])),
        ]);
        assert!(!p.allows("a", "people", &["other@x.com".into()], 0));
        assert!(p.allows("a", "newsletters", &["boss@x.com".into()], 0));
    }

    #[test]
    fn quiet_hours_cross_midnight_and_follow_the_offset() {
        // 22:00 to 07:00 every day, UTC+1: 23:30 UTC is 00:30 local, inside.
        let p = settings(vec![(
            KEY_QUIET,
            json!({"enabled": true, "start_min": 1320, "end_min": 420, "days": [], "utc_offset_min": 60}),
        )]);
        let at = |h: i64, m: i64| (h * 3600 + m * 60) * 1000;
        assert!(p.is_quiet(at(23, 30)));
        assert!(!p.is_quiet(at(12, 0)));
        // 1970-01-01 is a Thursday: a window that starts on Mondays only is off then.
        let mon = settings(vec![(
            KEY_QUIET,
            json!({"enabled": true, "start_min": 0, "end_min": 600, "days": [0], "utc_offset_min": 0}),
        )]);
        assert!(!mon.is_quiet(at(5, 0)));
        assert!(mon.is_quiet(at(5, 0) + 4 * 86_400_000));
        assert!(!settings(vec![(KEY_QUIET, json!({"enabled": false}))]).is_quiet(0));
    }

    #[test]
    fn new_mail_needs_unread_visible_and_newer() {
        let t = |d: i64| json!({"unread": true, "muted": false, "screened": false, "snoozed_until": null, "wake_reason": null, "last_date": d});
        assert!(is_new_mail(None, &t(5)));
        assert!(is_new_mail(Some(&t(4)), &t(5)));
        assert!(!is_new_mail(Some(&t(5)), &t(5)));
        let mut muted = t(9);
        muted["muted"] = json!(true);
        assert!(!is_new_mail(None, &muted));
        let mut waking = t(9);
        waking["wake_reason"] = json!("snooze");
        assert!(!is_new_mail(None, &waking));
    }

    #[test]
    fn toasts_name_the_other_party_show_codes_and_summarise_extras() {
        let thread = |id: &str| {
            json!({"id": id, "subject": "Hello", "snippet": "snip", "participants": [
                {"name": "Ana", "email": "ana@x.com"}, {"name": "Me", "email": "me@x.com"}]})
        };
        let all: Vec<Value> = ["1", "2", "3", "4", "5"]
            .iter()
            .map(|i| thread(i))
            .collect();
        let toasts = toasts_for(&all, &own(), |id| (id == "1").then(|| "123456".to_string()));
        assert_eq!(toasts.len(), 3);
        assert_eq!(toasts[0].title, "Ana");
        assert_eq!(toasts[0].body, "Code 123456 · Hello");
        assert_eq!(toasts[1].body, "Hello");
        assert_eq!(toasts[2].detail, "and 2 more new conversations");
        let none = toasts_for(&[json!({"id": "x", "participants": []})], &own(), |_| None);
        assert_eq!(
            (none[0].title.as_str(), none[0].body.as_str()),
            ("New message", "(no subject)")
        );
    }
}
