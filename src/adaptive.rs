//! Per-feed check interval (`AdaptivePolling`).
//!
//! Off unless configured. With it, each feed of a channel gets its own
//! interval, computed from the dates of the feed's own entries, so it works
//! from the first check without collecting history:
//!
//! - **after a fresh entry** (newer than `BurstHours`): `MinMinutes`, because
//!   updates come in series (patch, then hotfix);
//! - **otherwise**: the average gap between the newest entries divided by
//!   `Divisor` (a site posting every 2 h is checked every 15 min);
//! - always between `MinMinutes` and the channel's `TimeChecker`: a feed is
//!   **never checked less often than without this option** (a game updated
//!   once in six months stays at `TimeChecker`).
//!
//! ```json
//! "Settings": { "AdaptivePolling": { "Enabled": true, "MinMinutes": 5, "BurstHours": 6, "Divisor": 8 } }
//! ```
//!
//! A channel (or `ChannelDefaults`) can override it with its own object or
//! `"AdaptivePolling": false`. `false` everywhere = the previous scheduler.
//!
//! With and without it, checks are planned for the moment right after the
//! round times at which many sites publish ([`due`], `Settings.RoundTimes`).

use serde_json::Value;

use crate::js;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adaptive {
    pub min_ms: u64,
    pub burst_ms: u64,
    pub divisor: u64,
}

impl Default for Adaptive {
    fn default() -> Self {
        Self {
            min_ms: 5 * 60_000,
            burst_ms: 6 * 3_600_000,
            divisor: 8,
        }
    }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().filter(|n| n.is_finite() && *n > 0.0)
}

/// The channel's setting, else `Settings.AdaptivePolling`.
pub fn from_config(channel_raw: &Value, root: &Value) -> Option<Adaptive> {
    let own = js::get(channel_raw, "AdaptivePolling");
    let value = if own.is_null() {
        js::get(js::get(root, "Settings"), "AdaptivePolling")
    } else {
        own
    };
    match value {
        Value::Bool(true) => Some(Adaptive::default()),
        Value::Object(map) => {
            if map.get("Enabled") == Some(&Value::Bool(false)) {
                return None;
            }
            let base = Adaptive::default();
            Some(Adaptive {
                min_ms: map
                    .get("MinMinutes")
                    .and_then(number)
                    .map_or(base.min_ms, |m| (m.max(1.0) * 60_000.0) as u64),
                burst_ms: map
                    .get("BurstHours")
                    .and_then(|v| v.as_f64().filter(|n| n.is_finite() && *n >= 0.0))
                    .map_or(base.burst_ms, |h| (h * 3_600_000.0) as u64),
                divisor: map
                    .get("Divisor")
                    .and_then(number)
                    .map_or(base.divisor, |d| d.max(1.0) as u64),
            })
        }
        _ => None,
    }
}

/// How long until this feed should be checked again, and why.
///
/// `fetched_at_ms` is when the entries were read: parsers give entries
/// without a date the current time, and those are ignored here.
pub fn interval_ms(
    items: &[Value],
    fetched_at_ms: i64,
    max_ms: u64,
    adaptive: &Adaptive,
) -> (u64, &'static str) {
    interval_from(&dates(items), fetched_at_ms, max_ms, adaptive)
}

/// The dates of the entries, for `interval_from`.
pub fn dates(items: &[Value]) -> Vec<i64> {
    items
        .iter()
        .filter_map(|item| {
            let text = js::get(item, "isoDate").as_str()?;
            Some(crate::text::parse_date_str(text)?.timestamp_millis())
        })
        .collect()
}

/// `interval_ms`, from the dates alone.
pub fn interval_from(
    dates: &[i64],
    fetched_at_ms: i64,
    max_ms: u64,
    adaptive: &Adaptive,
) -> (u64, &'static str) {
    let min_ms = adaptive.min_ms.min(max_ms);
    // Filled in by the parser (no date in the feed), or in the future.
    let filled = |ms: i64| (fetched_at_ms - ms).abs() < 5_000;
    let mut dates: Vec<i64> = dates
        .iter()
        .copied()
        .filter(|&ms| !filled(ms) && ms <= fetched_at_ms + 3_600_000)
        .collect();
    dates.sort_unstable_by(|a, b| b.cmp(a));
    dates.dedup();
    let Some(&newest) = dates.first() else {
        return (max_ms, "no dated entries");
    };
    if fetched_at_ms - newest < adaptive.burst_ms as i64 {
        return (min_ms, "fresh entry");
    }
    let window = &dates[..dates.len().min(10)];
    if window.len() < 2 {
        return (max_ms, "single entry");
    }
    let span = window[0] - window[window.len() - 1];
    let gap = (span / (window.len() as i64 - 1)).max(0) as u64;
    let interval = (gap / adaptive.divisor).clamp(min_ms, max_ms);
    let reason = if interval == max_ms {
        "rarely updated"
    } else if interval == min_ms {
        "very active"
    } else {
        "average gap"
    };
    (interval, reason)
}

const MINUTE: u64 = 60_000;
const DAY: i64 = 86_400_000;
/// So long after a round time: of 23 entries of a full or half hour that a
/// check looked for 40 to 60 seconds later 18 were there. (Up to twenty
/// seconds more, a different time for each channel: its feeds are due
/// together, and one check reads them.)
const AFTER: u64 = 45_000;

fn after(whose: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    whose.hash(&mut hasher);
    AFTER + hasher.finish() % 20_000
}

/// The round times at which a feed publishes: sites plan their articles for
/// 6:00 or 14:30. Of 7,695 entries of 438 feeds (a month before 26 December
/// 2026) 24% had such a time, 28% one of five minutes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Round {
    /// 14:05, 14:10, …
    FiveMinutes,
    /// 14:00, 14:30, …
    HalfHour,
}

/// `Settings.RoundTimes`, on unless `false` (the check when it is due, as
/// before).
pub fn follows_round_times(root: &Value) -> bool {
    js::get(js::get(root, "Settings"), "RoundTimes") != &Value::Bool(false)
}

/// The round times of a feed: those of half of its newest entries, when it has
/// some. (Midnight says a day and no time.)
pub fn round(dates: &[i64], fetched_at_ms: i64) -> Option<Round> {
    let mut newest: Vec<i64> = dates
        .iter()
        .copied()
        .filter(|ms| *ms <= fetched_at_ms && ms % DAY != 0)
        .collect();
    newest.sort_unstable_by(|a, b| b.cmp(a));
    newest.truncate(20);
    let of = |minutes: i64| {
        let of = newest.iter().filter(|ms| *ms % (minutes * 60_000) == 0);
        newest.len() >= 5 && of.count() * 2 >= newest.len()
    };
    if of(30) {
        return Some(Round::HalfHour);
    }
    of(5).then_some(Round::FiveMinutes)
}

/// When to check again: after `interval_ms`, or somewhat sooner when a round
/// time lies in it, right after the last one. So the checks keep their number
/// and fall behind those times: every 30 minutes at 14:00:50, 14:30:50, not at
/// 14:20, 14:50. A half hour goes before five minutes, as most of the round
/// times are one. `whose`: the channel.
pub fn due(now_ms: u64, interval_ms: u64, round: Option<Round>, whose: &str) -> u64 {
    let plain = now_ms + interval_ms;
    let Some(round) = round.filter(|_| interval_ms >= 3 * MINUTE) else {
        return plain;
    };
    let after = after(whose);
    let last = |minutes: u64| {
        let step = minutes * MINUTE;
        let at = plain.saturating_sub(after) / step * step + after;
        (at > now_ms + 20_000).then_some(at)
    };
    last(30)
        .or_else(|| last(5).filter(|_| round == Round::FiveMinutes))
        .unwrap_or(plain)
}

/// Whether [`due`] put a check of this channel behind a round time.
pub fn is_round(due_ms: u64, whose: &str) -> bool {
    let at = due_ms.checked_sub(after(whose));
    at.is_some_and(|at| at % (5 * MINUTE) == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const H: i64 = 3_600_000;
    const MAX: u64 = 30 * 60_000;

    fn items(now: i64, ages_h: &[f64]) -> Vec<Value> {
        ages_h
            .iter()
            .map(|h| {
                let ms = now - (h * H as f64) as i64;
                json!({ "isoDate": crate::text::iso(chrono::DateTime::from_timestamp_millis(ms).unwrap()) })
            })
            .collect()
    }

    #[test]
    fn rare_feed_never_slower_than_time_checker() {
        let now = 1_800_000_000_000;
        let a = Adaptive::default();
        // L4D2: last update half a year ago, previous one a month before.
        let l4d2 = items(now, &[24.0 * 180.0, 24.0 * 210.0, 24.0 * 400.0]);
        assert_eq!(interval_ms(&l4d2, now, MAX, &a), (MAX, "rarely updated"));
        // The update arrives: checked every 5 min for the next hours.
        let updated = items(now, &[0.5, 24.0 * 180.0, 24.0 * 210.0]);
        assert_eq!(
            interval_ms(&updated, now, MAX, &a),
            (5 * 60_000, "fresh entry")
        );
        // 7 hours later the burst is over: back to TimeChecker.
        let later = items(now, &[7.0, 24.0 * 180.0, 24.0 * 210.0]);
        assert_eq!(interval_ms(&later, now, MAX, &a).0, MAX);
    }

    #[test]
    fn sites_that_publish_at_round_times() {
        // 2027-01-15T08:00:00Z
        let now = 1_800_000_000_000;
        let minutes = |ago: &[i64]| -> Vec<i64> { ago.iter().map(|m| now - m * 60_000).collect() };
        let half = minutes(&[30, 90, 121, 210, 600, 777]);
        assert_eq!(round(&half, now), Some(Round::HalfHour));
        let five = minutes(&[5, 35, 61, 125, 30, 777]);
        assert_eq!(round(&five, now), Some(Round::FiveMinutes));
        assert_eq!(round(&minutes(&[7, 33, 61, 122, 30, 777]), now), None);
        assert_eq!(round(&minutes(&[30, 60, 90, 120]), now), None, "too few");
        // Days without a time say nothing.
        let days: Vec<i64> = (1..9).map(|n| now / DAY * DAY - n * DAY).collect();
        assert_eq!(round(&days, now), None);
        let on = |settings: Value| follows_round_times(&json!({ "Settings": settings }));
        assert!(on(json!({})) && !on(json!({ "RoundTimes": false })));
    }

    #[test]
    fn a_check_comes_right_after_a_round_time() {
        let eight = 1_800_000_000_000_u64;
        let at = |minute: u64, second: u64| eight + (minute * 60 + second) * 1_000;
        let feed = "channels:a";
        let half = Some(Round::HalfHour);
        let offset = due(at(0, 0), 30 * MINUTE, half, feed) - at(0, 0);
        assert!((45_000..65_000).contains(&offset), "{offset}");
        let round = |minute: u64| at(minute, 0) + offset;
        for (now, interval, then) in [
            // The first time sooner, then half an hour each.
            (at(20, 0), 30, round(30)),
            (round(30) + 2_000, 30, round(60)),
            (at(28, 0), 5, round(30)),
            // None in the interval.
            (at(20, 0), 5, at(25, 0)),
            (at(40, 0), 60, round(90)),
            // Just checked, or often enough.
            (round(30) - 10_000, 5, round(30) - 10_000 + 5 * MINUTE),
            (at(29, 30), 2, at(31, 30)),
        ] {
            assert_eq!(due(now, interval * MINUTE, half, feed), then);
        }
        let five = Some(Round::FiveMinutes);
        assert_eq!(due(at(12, 0), 5 * MINUTE, five, feed), round(15));
        assert_eq!(due(at(27, 0), 5 * MINUTE, five, feed), round(30));
        assert_eq!(due(at(12, 0), 5 * MINUTE, None, feed), at(17, 0));
        assert!(is_round(round(15), feed) && is_round(round(60), feed));
        assert!(!is_round(at(17, 0), feed) && !is_round(0, feed));
        // Not all at the same moment.
        let other = due(at(0, 0), 30 * MINUTE, half, "channels:b");
        assert_ne!(other, at(0, 0) + offset);
    }

    #[test]
    fn active_feed_is_checked_more_often() {
        let now = 1_800_000_000_000;
        let a = Adaptive::default();
        // News site: an article every ~1.5 h, newest 7 h old (night).
        let news: Vec<f64> = (0..10).map(|i| 7.0 + 1.5 * i as f64).collect();
        let (ms, why) = interval_ms(&items(now, &news), now, MAX, &a);
        assert_eq!(why, "average gap");
        assert_eq!(ms, (1.5 * H as f64) as u64 / 8); // 11.25 min
        // Undated entries (filled with "now") do not trigger the burst.
        let undated = vec![
            json!({ "isoDate": crate::text::iso(chrono::DateTime::from_timestamp_millis(now).unwrap()) }),
        ];
        assert_eq!(
            interval_ms(&undated, now, MAX, &a),
            (MAX, "no dated entries")
        );
        // MinMinutes above TimeChecker: TimeChecker wins.
        let slow = Adaptive {
            min_ms: 60 * 60_000,
            ..a
        };
        assert_eq!(interval_ms(&items(now, &[0.1]), now, MAX, &slow).0, MAX);
    }

    #[test]
    fn configuration() {
        let root =
            json!({ "Settings": { "AdaptivePolling": { "MinMinutes": 2, "BurstHours": 1 } } });
        let a = from_config(&json!({}), &root).unwrap();
        assert_eq!((a.min_ms, a.burst_ms, a.divisor), (120_000, 3_600_000, 8));
        assert_eq!(
            from_config(&json!({ "AdaptivePolling": false }), &root),
            None
        );
        assert_eq!(from_config(&json!({}), &json!({})), None);
        assert_eq!(
            from_config(&json!({ "AdaptivePolling": true }), &json!({})),
            Some(Adaptive::default())
        );
        assert_eq!(
            from_config(
                &json!({}),
                &json!({ "Settings": { "AdaptivePolling": { "Enabled": false } } })
            ),
            None
        );
    }
}
