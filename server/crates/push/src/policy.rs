//! Which new mail may notify: the user's notification settings applied to one conversation.
//!
//! Pure functions, so the rules are unit tested without a database. The sync engine loads the
//! settings (`notify.*`, see [`Policy::from_settings`]) and asks [`Policy::decide`] for each
//! candidate before anything is sent to FCM or a desktop toast.
//!
//! Order of the rules: a VIP sender always notifies, even in a category that is off or during
//! quiet hours; otherwise the account must be on, the category must be on and it must not be
//! quiet time.

use serde::{Deserialize, Serialize};

/// Setting: categories that notify, a JSON array of category names.
pub const NOTIFY_CATEGORIES: &str = "notify.categories";
/// Setting: ids of accounts that never notify, a JSON array.
pub const NOTIFY_MUTED_ACCOUNTS: &str = "notify.muted_accounts";
/// Setting: sender addresses that always notify, a JSON array of lower-case emails.
pub const NOTIFY_VIPS: &str = "notify.vips";
/// Setting: quiet hours, a [`QuietHours`] object.
pub const NOTIFY_QUIET: &str = "notify.quiet";

/// Categories that notify when the user has not chosen.
pub const DEFAULT_CATEGORIES: [&str; 2] = ["people", "invitations"];

/// A weekly do-not-disturb window in the user's local time.
///
/// `start_min` and `end_min` are minutes after local midnight. A window that ends before it starts
/// (22:00 to 07:00) runs past midnight and belongs to the day it *starts* on. `utc_offset_min` is
/// the user's offset from UTC, refreshed by the clients (the server has no time zone database).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuietHours {
    /// Whether quiet hours are on.
    #[serde(default)]
    pub enabled: bool,
    /// Start, minutes after local midnight (0..1440).
    #[serde(default)]
    pub start_min: u32,
    /// End, minutes after local midnight (0..1440).
    #[serde(default)]
    pub end_min: u32,
    /// Days the window starts on, 0 = Monday … 6 = Sunday. Empty means every day.
    #[serde(default)]
    pub days: Vec<u8>,
    /// Local time minus UTC, in minutes (for example 60 for UTC+1).
    #[serde(default)]
    pub utc_offset_min: i32,
}

impl QuietHours {
    /// Whether `now_unix` (seconds) falls inside the window.
    #[must_use]
    pub fn is_quiet(&self, now_unix: i64) -> bool {
        if !self.enabled || self.start_min == self.end_min {
            return false;
        }
        let local = now_unix + i64::from(self.utc_offset_min) * 60;
        let day_index = local.div_euclid(86_400); // days since 1970-01-01 (a Thursday)
        let minute = u32::try_from(local.rem_euclid(86_400) / 60).unwrap_or(0);
        let on = |day: i64| {
            let weekday = u8::try_from((day + 3).rem_euclid(7)).unwrap_or(0); // 1970-01-01 was a Thursday = 3
            self.days.is_empty() || self.days.contains(&weekday)
        };
        if self.start_min < self.end_min {
            on(day_index) && minute >= self.start_min && minute < self.end_min
        } else if minute >= self.start_min {
            on(day_index)
        } else if minute < self.end_min {
            on(day_index - 1)
        } else {
            false
        }
    }
}

/// The user's notification settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Policy {
    /// Category names that notify.
    pub categories: Vec<String>,
    /// Accounts that never notify.
    pub muted_accounts: Vec<String>,
    /// Sender addresses (lower case) that always notify.
    pub vips: Vec<String>,
    /// Quiet hours, if configured.
    pub quiet: Option<QuietHours>,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            categories: DEFAULT_CATEGORIES.iter().map(|c| (*c).to_owned()).collect(),
            muted_accounts: Vec::new(),
            vips: Vec::new(),
            quiet: None,
        }
    }
}

/// What the policy says about one conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Send the notification.
    Notify,
    /// Do not send; the reason is for the log.
    Skip(&'static str),
}

impl Policy {
    /// Builds the policy from the raw setting values (`None` when a setting was never saved).
    /// Malformed values fall back to the defaults rather than silencing everything.
    #[must_use]
    pub fn from_settings(
        categories: Option<&serde_json::Value>,
        muted_accounts: Option<&serde_json::Value>,
        vips: Option<&serde_json::Value>,
        quiet: Option<&serde_json::Value>,
    ) -> Self {
        let strings = |v: Option<&serde_json::Value>| -> Option<Vec<String>> {
            serde_json::from_value::<Vec<String>>(v?.clone()).ok()
        };
        let mut policy = Self::default();
        if let Some(c) = strings(categories) {
            policy.categories = c;
        }
        policy.muted_accounts = strings(muted_accounts).unwrap_or_default();
        policy.vips = strings(vips)
            .unwrap_or_default()
            .into_iter()
            .map(|e| e.trim().to_ascii_lowercase())
            .collect();
        policy.quiet = quiet.and_then(|v| serde_json::from_value(v.clone()).ok());
        policy
    }

    /// Decides whether a conversation in `category` from `sender_emails` on `account_id` notifies
    /// at `now_unix`.
    #[must_use]
    pub fn decide(
        &self,
        account_id: &str,
        category: &str,
        sender_emails: &[&str],
        now_unix: i64,
    ) -> Verdict {
        let vip = sender_emails
            .iter()
            .any(|s| self.vips.iter().any(|v| v.eq_ignore_ascii_case(s)));
        if vip {
            return Verdict::Notify;
        }
        if self.muted_accounts.iter().any(|a| a == account_id) {
            return Verdict::Skip("notifications off for this account");
        }
        if !self.categories.iter().any(|c| c == category) {
            return Verdict::Skip("category turned off");
        }
        if self.quiet.as_ref().is_some_and(|q| q.is_quiet(now_unix)) {
            return Verdict::Skip("quiet hours");
        }
        Verdict::Notify
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // 2024-12-04 (Wednesday) 23:30 UTC.
    const WED_2330: i64 = 1_733_355_000;
    const HOUR: i64 = 3600;

    fn night() -> QuietHours {
        QuietHours {
            enabled: true,
            start_min: 22 * 60,
            end_min: 7 * 60,
            days: vec![],
            utc_offset_min: 0,
        }
    }

    #[test]
    fn night_window_spans_midnight_and_resumes() {
        let q = night();
        assert!(q.is_quiet(WED_2330));
        assert!(q.is_quiet(WED_2330 + 6 * HOUR)); // Thu 05:30
        assert!(!q.is_quiet(WED_2330 + 8 * HOUR)); // Thu 07:30: resumed
        assert!(!q.is_quiet(WED_2330 - 3 * HOUR)); // Wed 20:30
    }

    #[test]
    fn days_pick_the_day_the_window_starts() {
        let mut q = night();
        q.days = vec![2]; // Wednesday nights only
        assert!(q.is_quiet(WED_2330));
        assert!(q.is_quiet(WED_2330 + 6 * HOUR)); // Thursday 05:30 still belongs to Wednesday's window
        assert!(!q.is_quiet(WED_2330 + 24 * HOUR)); // Thursday night is not selected
    }

    #[test]
    fn offset_shifts_the_window() {
        let mut q = night();
        q.utc_offset_min = 120; // 23:30 UTC is 01:30 local, still quiet; 06:00 UTC is 08:00 local
        assert!(q.is_quiet(WED_2330));
        assert!(!q.is_quiet(WED_2330 + 6 * HOUR + HOUR / 2));
    }

    #[test]
    fn same_day_window_and_off_switch() {
        let mut q = QuietHours {
            enabled: true,
            start_min: 9 * 60,
            end_min: 17 * 60,
            days: vec![],
            utc_offset_min: 0,
        };
        assert!(q.is_quiet(WED_2330 - 13 * HOUR)); // 10:30
        assert!(!q.is_quiet(WED_2330));
        q.enabled = false;
        assert!(!q.is_quiet(WED_2330 - 13 * HOUR));
    }

    #[test]
    fn defaults_notify_people_and_invitations_only() {
        let p = Policy::default();
        assert_eq!(p.decide("a", "people", &["x@y.z"], 0), Verdict::Notify);
        assert_eq!(p.decide("a", "invitations", &[], 0), Verdict::Notify);
        assert_eq!(
            p.decide("a", "newsletters", &[], 0),
            Verdict::Skip("category turned off")
        );
    }

    #[test]
    fn muted_account_skips_but_vip_wins() {
        let p = Policy {
            muted_accounts: vec!["acc1".into()],
            vips: vec!["boss@work.test".into()],
            ..Policy::default()
        };
        assert_eq!(
            p.decide("acc1", "people", &["a@b.c"], 0),
            Verdict::Skip("notifications off for this account")
        );
        assert_eq!(
            p.decide("acc1", "notifications", &["Boss@Work.test"], 0),
            Verdict::Notify
        );
    }

    #[test]
    fn quiet_hours_suppress_then_resume() {
        let mut p = Policy {
            quiet: Some(night()),
            ..Policy::default()
        };
        assert_eq!(
            p.decide("a", "people", &[], WED_2330),
            Verdict::Skip("quiet hours")
        );
        assert_eq!(
            p.decide("a", "people", &[], WED_2330 + 8 * HOUR),
            Verdict::Notify
        );
        p.vips.push("v@v.v".into());
        assert_eq!(
            p.decide("a", "people", &["v@v.v"], WED_2330),
            Verdict::Notify
        );
    }

    #[test]
    fn malformed_settings_fall_back_to_defaults() {
        let bad = serde_json::json!({"nope": 1});
        let p = Policy::from_settings(Some(&bad), Some(&bad), Some(&bad), Some(&bad));
        // An unrecognised quiet-hours object parses as "off", so it never silences anything.
        assert!(p.quiet.is_none_or(|q| !q.enabled));
        assert_eq!(
            (p.categories.clone(), p.vips.is_empty()),
            (Policy::default().categories, true)
        );
        let cats = serde_json::json!(["notifications"]);
        let vips = serde_json::json!([" Boss@Work.test "]);
        let p = Policy::from_settings(Some(&cats), None, Some(&vips), None);
        assert_eq!(p.categories, vec!["notifications"]);
        assert_eq!(p.vips, vec!["boss@work.test"]);
    }
}
