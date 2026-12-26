//! Quiet hours (channel `QuietHours`, also in `ChannelDefaults`): the
//! channel is not checked automatically between `From` and `To`, so nothing
//! is posted then. The first check after the window sends what came in
//! meanwhile, as any check does (`RequestSend` per feed and check still
//! limits it). "Check now" in the dashboard checks anyway. With `Digest`
//! that first check sends one message listing the new entries instead
//! (Discord and Telegram; see `App::send_digest`). With `Collect` the feeds
//! are checked in the window, too, and what they had waits for its end
//! (`held.rs`). With `Silent` nothing
//! waits: the channel goes on as usual, and its posts in the window arrive
//! without a notification ([`silent`]).
//!
//! ```json
//! "QuietHours": { "From": "23:00", "To": "07:00" }
//! "QuietHours": { "From": "23:00", "To": "07:00", "UtcOffset": "+01:00", "Digest": true }
//! "QuietHours": { "From": "23:00", "To": "07:00", "Collect": true }
//! "QuietHours": { "From": "23:00", "To": "07:00", "Silent": true }
//! ```
//!
//! The times are the machine's local time (the `TZ` variable, or
//! `/etc/localtime`), or in `UtcOffset` when it is set. A window may cross
//! midnight; `From` equal to `To` is no window.
use chrono::{DateTime, Duration, FixedOffset, Local, NaiveTime, TimeZone, Utc};
use serde_json::Value;

use crate::js::{self, get};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct QuietHours {
    from: NaiveTime,
    to: NaiveTime,
    offset: Option<FixedOffset>,
    digest: bool,
    collect: bool,
    silent: bool,
}

/// Whether a post of the channel makes no sound now: always with `Silent`,
/// in the window with `QuietHours.Silent` (Discord's `SUPPRESS_NOTIFICATIONS`
/// flag, Telegram's `disable_notification`).
pub fn silent(raw: &Value, now: DateTime<Utc>) -> bool {
    get(raw, "Silent") == &Value::Bool(true)
        || QuietHours::from_channel(raw).is_some_and(|q| q.silent && q.ends(now).is_some())
}

/// `+01:00`, `-05:30`, `+0100`, `Z` or `UTC`.
pub fn parse_offset(text: &str) -> Option<FixedOffset> {
    if matches!(text, "Z" | "UTC" | "utc") {
        return FixedOffset::east_opt(0);
    }
    // Cut by position below: "+1é2" would be cut inside the letter.
    if !text.is_ascii() {
        return None;
    }
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, &text[1..]),
        b'-' => (-1, &text[1..]),
        _ => return None,
    };
    let (hours, minutes) = match rest.split_once(':') {
        Some(parts) => parts,
        None if rest.len() == 4 => rest.split_at(2),
        None => (rest, "0"),
    };
    let (hours, minutes): (i32, i32) = (hours.parse().ok()?, minutes.parse().ok()?);
    if !(0..=14).contains(&hours) || !(0..=59).contains(&minutes) {
        return None;
    }
    FixedOffset::east_opt(sign * (hours * 3600 + minutes * 60))
}

impl QuietHours {
    /// The channel's quiet hours; `None` when unset, `false` or not valid
    /// ([`Self::problem`] says why).
    pub fn from_channel(raw: &Value) -> Option<Self> {
        let quiet = get(raw, "QuietHours");
        let time = |key: &str| {
            js::trimmed_str(get(quiet, key))
                .and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok())
        };
        let (from, to) = (time("From")?, time("To")?);
        if from == to {
            return None;
        }
        let offset = match js::trimmed_str(get(quiet, "UtcOffset")) {
            None => None,
            Some(text) => Some(parse_offset(text)?),
        };
        let on = |key: &str| get(quiet, key) == &Value::Bool(true);
        let silent = on("Silent");
        Some(Self {
            from,
            to,
            offset,
            digest: on("Digest") && !silent,
            collect: on("Collect") && !silent,
            silent,
        })
    }

    /// `Digest`: the first check after the window sends one message listing
    /// the new entries instead of a post for each.
    pub fn digest(&self) -> bool {
        self.digest
    }

    /// Whether nothing is posted in the window (not with `Silent`).
    pub fn holds(&self) -> bool {
        !self.silent
    }

    /// `Collect`: the feeds are checked in the window all the same.
    pub fn collects(&self) -> bool {
        self.collect
    }

    /// A config problem to report: set but not usable.
    pub fn problem(raw: &Value) -> Option<String> {
        let quiet = get(raw, "QuietHours");
        let on = |key: &str| get(quiet, key) == &Value::Bool(true);
        if on("Silent") && on("Digest") {
            return Some(
                "QuietHours.Silent posts during the window, so there is no digest after it; QuietHours.Digest ignored.".into(),
            );
        }
        if on("Silent") && on("Collect") {
            return Some(
                "QuietHours.Silent posts during the window, so nothing waits for its end; QuietHours.Collect ignored.".into(),
            );
        }
        if quiet.is_null() || quiet == &Value::Bool(false) || Self::from_channel(raw).is_some() {
            return None;
        }
        Some(
            "QuietHours needs \"From\" and \"To\" as HH:MM (different times) and, if set, \"UtcOffset\" like \"+01:00\"; ignored."
                .into(),
        )
    }

    /// When the window that `now` is in ends; `None` outside the window.
    pub fn ends(&self, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        match self.offset {
            Some(offset) => self.ends_in(&offset, now),
            None => self.ends_in(&Local, now),
        }
    }

    fn ends_in<Tz: TimeZone>(&self, zone: &Tz, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let local = now.with_timezone(zone);
        let time = local.time();
        let inside = if self.from < self.to {
            time >= self.from && time < self.to
        } else {
            time >= self.from || time < self.to
        };
        if !inside {
            return None;
        }
        let mut day = local.date_naive();
        if time >= self.to {
            day = day.succ_opt()?;
        }
        let end = day.and_time(self.to);
        // A clock change can skip the end time: take the first time after it.
        let end = zone.from_local_datetime(&end).earliest().or_else(|| {
            zone.from_local_datetime(&(end + Duration::hours(1)))
                .earliest()
        })?;
        Some(end.with_timezone(&Utc))
    }

    /// `HH:MM` of the window's end, for logs.
    pub fn end_text(&self) -> String {
        self.to.format("%H:%M").to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(text: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(text)
            .unwrap()
            .with_timezone(&Utc)
    }

    fn quiet(value: Value) -> Option<QuietHours> {
        QuietHours::from_channel(&json!({ "QuietHours": value }))
    }

    #[test]
    fn a_window_across_midnight() {
        let night =
            quiet(json!({ "From": "23:00", "To": "07:00", "UtcOffset": "+01:00" })).unwrap();
        // 22:30 UTC = 23:30 local: ends at 07:00 local tomorrow = 06:00 UTC.
        assert_eq!(
            night.ends(at("2026-12-18T22:30:00Z")),
            Some(at("2026-12-19T06:00:00Z"))
        );
        // 02:00 local: ends today.
        assert_eq!(
            night.ends(at("2026-12-19T01:00:00Z")),
            Some(at("2026-12-19T06:00:00Z"))
        );
        // 07:00 local and later is outside; so is 21:59 UTC = 22:59 local.
        assert_eq!(night.ends(at("2026-12-19T06:00:00Z")), None);
        assert_eq!(night.ends(at("2026-12-18T21:59:00Z")), None);
    }

    #[test]
    fn a_window_within_a_day() {
        let lunch = quiet(json!({ "From": "12:00", "To": "13:30", "UtcOffset": "Z" })).unwrap();
        assert_eq!(
            lunch.ends(at("2026-12-19T12:00:00Z")),
            Some(at("2026-12-19T13:30:00Z"))
        );
        assert_eq!(lunch.ends(at("2026-12-19T11:59:59Z")), None);
        assert_eq!(lunch.ends(at("2026-12-19T13:30:00Z")), None);
        let west = quiet(json!({ "From": "00:00", "To": "06:00", "UtcOffset": "-0530" })).unwrap();
        assert_eq!(
            west.ends(at("2026-12-19T06:00:00Z")),
            Some(at("2026-12-19T11:30:00Z"))
        );
    }

    #[test]
    fn silent_posts_in_the_window_or_always() {
        let night = json!({ "From": "23:00", "To": "07:00", "UtcOffset": "Z", "Silent": true });
        let raw = json!({ "QuietHours": night });
        assert!(silent(&raw, at("2026-12-18T23:30:00Z")));
        assert!(!silent(&raw, at("2026-12-18T22:30:00Z")));
        assert!(!quiet(night.clone()).unwrap().holds());
        let held = json!({ "From": "23:00", "To": "07:00", "UtcOffset": "Z" });
        assert!(quiet(held.clone()).unwrap().holds());
        assert!(!silent(
            &json!({ "QuietHours": held }),
            at("2026-12-18T23:30:00Z")
        ));
        assert!(silent(
            &json!({ "Silent": true }),
            at("2026-12-18T12:00:00Z")
        ));
        assert!(!silent(
            &json!({ "Silent": "yes" }),
            at("2026-12-18T12:00:00Z")
        ));
        // Nothing is held back, so there is nothing for a digest.
        let mut both = night;
        both["Digest"] = json!(true);
        assert!(!quiet(both.clone()).unwrap().digest());
        assert!(QuietHours::problem(&json!({ "QuietHours": both })).is_some());
        assert!(QuietHours::problem(&raw).is_none());
    }

    #[test]
    fn settings_that_are_not_a_window() {
        assert!(quiet(json!({ "From": "07:00", "To": "07:00" })).is_none());
        assert!(quiet(json!({ "From": "7", "To": "08:00" })).is_none());
        assert!(quiet(json!({ "From": "23:00" })).is_none());
        assert!(quiet(json!({ "From": "23:00", "To": "07:00", "UtcOffset": "CET" })).is_none());
        assert!(QuietHours::problem(&json!({ "QuietHours": { "From": "23:00" } })).is_some());
        assert!(QuietHours::problem(&json!({ "QuietHours": false })).is_none());
        assert!(QuietHours::problem(&json!({})).is_none());
        assert!(
            QuietHours::problem(&json!({ "QuietHours": { "From": "23:00", "To": "07:00" } }))
                .is_none()
        );
        assert_eq!(
            parse_offset("+05:45"),
            FixedOffset::east_opt(5 * 3600 + 45 * 60)
        );
        assert_eq!(parse_offset("+15:00"), None);
        assert_eq!(parse_offset("+1é2"), None);
        assert_eq!(parse_offset("−01:00"), None);
    }
}
