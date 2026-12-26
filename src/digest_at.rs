//! `DigestAt`: a channel that posts at set times only, one message with all
//! that came in since the last one.
//!
//! ```json
//! "DigestAt": "18:00"
//! "DigestAt": ["08:00", "18:00"]
//! "DigestAt": "Fri 18:00"
//! "DigestAt": { "At": "18:00", "UtcOffset": "+01:00" }
//! ```
//!
//! Its feeds are checked as always, and what they have waits (`held.rs`). A
//! digest whose time came while XFeeder was off goes out when it starts.
use chrono::{DateTime, Datelike, Days, Duration, FixedOffset, Local, NaiveTime, TimeZone, Utc};
use chrono::{NaiveDateTime, Weekday};
use serde_json::Value;

use crate::js::{self, get};

/// When the digests of a channel go out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Times {
    at: Vec<(Option<Weekday>, NaiveTime)>,
    offset: Option<FixedOffset>,
}

/// `18:00`, `7:30`, `Fri 18:00`.
fn time(text: &str) -> Option<(Option<Weekday>, NaiveTime)> {
    let text = text.trim();
    let (day, time) = match text.rsplit_once(' ') {
        Some((day, time)) => (Some(day.trim().parse().ok()?), time),
        None => (None, text),
    };
    Some((day, NaiveTime::parse_from_str(time, "%H:%M").ok()?))
}

impl Times {
    /// `None` when unset, `false`, or not valid ([`Self::problem`]).
    pub fn from_channel(raw: &Value) -> Option<Self> {
        let set = get(raw, "DigestAt");
        let offset = match js::trimmed_str(get(set, "UtcOffset")) {
            None => None,
            Some(text) => Some(crate::quiet::parse_offset(text)?),
        };
        let at = match set {
            Value::Object(fields) => fields.get("At")?,
            other => other,
        };
        let at = match at {
            Value::Array(times) => times.as_slice(),
            one => std::slice::from_ref(one),
        };
        let at: Option<Vec<_>> = at.iter().map(|text| time(text.as_str()?)).collect();
        let at = at.filter(|at| !at.is_empty())?;
        Some(Self { at, offset })
    }

    /// A config problem to report: set but not usable.
    pub fn problem(raw: &Value) -> Option<String> {
        let set = get(raw, "DigestAt");
        if set.is_null() || set == &Value::Bool(false) {
            return None;
        }
        if Self::from_channel(raw).is_none() {
            return Some(
                "DigestAt needs a time (\"18:00\", \"Fri 18:00\"), a list of them, or { \"At\": …, \"UtcOffset\": \"+01:00\" }; ignored."
                    .into(),
            );
        }
        crate::quiet::QuietHours::from_channel(raw)
            .filter(crate::quiet::QuietHours::holds)
            .map(|_| "DigestAt says when the channel posts; QuietHours ignored.".into())
    }

    /// The last of the times that has come (ms), and the next one.
    pub fn around(&self, now: DateTime<Utc>) -> (u64, u64) {
        match self.offset {
            Some(offset) => self.around_in(&offset, now),
            None => self.around_in(&Local, now),
        }
    }

    fn around_in<Tz: TimeZone>(&self, zone: &Tz, now: DateTime<Utc>) -> (u64, u64) {
        let today = now.with_timezone(zone).date_naive();
        // A clock change can skip a time: the first one after it.
        let at = |time: NaiveDateTime| {
            let found = zone.from_local_datetime(&time).earliest();
            found.or_else(|| {
                zone.from_local_datetime(&(time + Duration::hours(1)))
                    .earliest()
            })
        };
        let week = (0..=16).filter_map(|n| {
            today
                .checked_sub_days(Days::new(8))?
                .checked_add_days(Days::new(n))
        });
        let (mut last, mut next) = (0, u64::MAX);
        for day in week {
            for (weekday, time) in &self.at {
                if weekday.is_some_and(|weekday| weekday != day.weekday()) {
                    continue;
                }
                let Some(at) = at(day.and_time(*time)) else {
                    continue;
                };
                let ms = u64::try_from(at.timestamp_millis()).unwrap_or(0);
                if at.with_timezone(&Utc) <= now {
                    last = last.max(ms);
                } else {
                    next = next.min(ms);
                }
            }
        }
        (last, next)
    }
}

/// Under which name the store of feeds keeps when a channel's last digest was.
pub fn place(channel: &str) -> String {
    format!("digest:{channel}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn times(value: Value) -> Option<Times> {
        Times::from_channel(&json!({ "DigestAt": value }))
    }

    fn ms(text: &str) -> u64 {
        let at = DateTime::parse_from_rfc3339(text).unwrap();
        u64::try_from(at.timestamp_millis()).unwrap()
    }

    #[test]
    fn the_last_time_and_the_next_one() {
        let now = DateTime::parse_from_rfc3339("2026-12-26T12:00:00Z").unwrap();
        let around = |set: Value| times(set).unwrap().around(now.with_timezone(&Utc));
        let at = |times: Value| json!({ "At": times, "UtcOffset": "+01:00" });
        assert_eq!(
            around(at(json!("18:00"))),
            (ms("2026-12-25T17:00:00Z"), ms("2026-12-26T17:00:00Z"))
        );
        assert_eq!(
            around(at(json!(["7:30", "13:00", "18:00"]))),
            (ms("2026-12-26T12:00:00Z"), ms("2026-12-26T17:00:00Z"))
        );
        // Saturday the 26th: the Friday before and the one after.
        assert_eq!(
            around(at(json!("Fri 18:00"))),
            (ms("2026-12-25T17:00:00Z"), ms("2027-01-01T17:00:00Z"))
        );
        assert_eq!(
            around(at(json!(["sat 13:00", "Sunday 0:05"]))),
            (ms("2026-12-26T12:00:00Z"), ms("2026-12-26T23:05:00Z"))
        );
        let (last, next) = around(json!("18:00"));
        assert!(last <= ms("2026-12-26T12:00:00Z") && next - last <= 25 * 3_600_000);
    }

    #[test]
    fn what_is_no_time() {
        for wrong in [
            json!("6 pm"),
            json!("25:00"),
            json!("Fry 18:00"),
            json!(18),
            json!([]),
            json!(["18:00", "later"]),
            json!(true),
            json!({ "UtcOffset": "+01:00" }),
            json!({ "At": "18:00", "UtcOffset": "Warsaw" }),
        ] {
            assert_eq!(times(wrong.clone()), None, "{wrong}");
            let raw = json!({ "DigestAt": wrong });
            assert!(Times::problem(&raw).unwrap().contains("needs a time"));
        }
        for fine in [json!(null), json!(false), json!("18:00")] {
            assert_eq!(Times::problem(&json!({ "DigestAt": fine })), None);
        }
        let hours = |more: &str| {
            let mut quiet = json!({ "From": "23:00", "To": "07:00" });
            quiet[more] = json!(true);
            json!({ "DigestAt": "18:00", "QuietHours": quiet })
        };
        assert!(
            Times::problem(&hours("Digest"))
                .unwrap()
                .contains("QuietHours ignored")
        );
        assert_eq!(Times::problem(&hours("Silent")), None);
    }
}
