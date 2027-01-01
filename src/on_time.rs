//! Sources that say when something begins: Epic names the next free game days
//! ahead, Steam its sales for half a year. The worker looks at them in that
//! second, not at the next check, so the post comes when the game can be
//! claimed and not some minutes later.
//!
//! An entry that is announced (`Upcoming`) has the time in its offer; a list
//! that keeps more to itself says so with [`expect`]. Something that should
//! have begun and is still announced is asked for every minute, for half an
//! hour: on the days before Christmas Epic says only then what the game is.
//! A game on somebody's wishlist, or of a studio, comes out when its makers
//! press a button, mostly at the time they gave: every five minutes.
//!
//! `Settings.OnTime: false` leaves it to the checks. Calendars have their own
//! times (`calendar::due`) and always did.

use std::collections::{BTreeSet, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};

static ON: AtomicBool = AtomicBool::new(true);
/// When to look at a source again (ms).
static TIMES: LazyLock<Mutex<HashMap<String, BTreeSet<u64>>>> = LazyLock::new(Mutex::default);

/// Behind the time: the clocks of two computers are never quite the same.
const AFTER: u64 = 1_000;
const MINUTE: u64 = 60_000;
/// For so long what has not begun on time is asked for.
const LATE: u64 = 30 * MINUTE;

pub fn set(root: &Value) {
    let settings = crate::js::get(root, "Settings");
    ON.store(
        crate::js::get(settings, "OnTime") != &json!(false),
        Ordering::Relaxed,
    );
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Something begins at this source at `at` (ms).
pub fn expect(url: &str, at: i64) {
    let Ok(at) = u64::try_from(at) else { return };
    let mut times = TIMES.lock().expect("lock");
    times.entry(url.to_string()).or_default().insert(at + AFTER);
}

/// The times of the entries that are announced.
pub fn note(url: &str, entries: &[Value], now: u64) {
    // (Of all games of the store some come out every few minutes.)
    let of_somebody = crate::steam_wishlist::is_url(url) || crate::steam_new::is_studio(url);
    for entry in entries {
        let offer = &entry["offer"];
        let again = match offer["status"].as_str() {
            Some("Upcoming") => MINUTE,
            Some("Coming soon") if of_somebody => 5 * MINUTE,
            _ => continue,
        };
        let begins = offer["starts"].as_str();
        let begins = begins.and_then(crate::text::parse_date_str);
        let Some(begins) = begins.and_then(|at| u64::try_from(at.timestamp_millis()).ok()) else {
            continue;
        };
        if begins + AFTER > now {
            expect(url, begins as i64);
        } else if now < begins + LATE {
            expect(url, (now + again - AFTER) as i64);
        }
    }
}

/// When to look at this source next, if that is before its next check.
pub fn due(url: &str, now: u64) -> Option<u64> {
    if !on() {
        return None;
    }
    let mut times = TIMES.lock().expect("lock");
    let of = times.get_mut(url)?;
    of.retain(|at| *at > now);
    let next = of.first().copied();
    if next.is_none() {
        times.remove(url);
    }
    next
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(text: &str) -> u64 {
        crate::text::parse_date_str(text)
            .unwrap()
            .timestamp_millis() as u64
    }

    #[test]
    fn what_is_announced_is_looked_at_when_it_begins() {
        let url = "https://on-time.example/free";
        let game =
            |status: &str, starts: &str| json!({ "offer": { "status": status, "starts": starts } });
        let entries = [
            game("Upcoming", "2027-01-07T16:00:00.000Z"),
            game("Upcoming", "2027-01-14T16:00:00.000Z"),
            // Neither one that is free already, nor a concert.
            game("Free now", "2027-01-03T16:00:00.000Z"),
            game("When", "2027-01-02T19:00:00.000Z"),
            json!({ "title": "no offer" }),
        ];
        note(url, &entries, at("2027-01-01T12:00:00Z"));
        let next = |now: &str| due(url, at(now));
        assert_eq!(
            next("2027-01-01T12:00:00Z"),
            Some(at("2027-01-07T16:00:01Z"))
        );
        assert_eq!(
            next("2027-01-07T16:00:00Z"),
            Some(at("2027-01-07T16:00:01Z"))
        );
        assert_eq!(
            next("2027-01-07T16:00:01Z"),
            Some(at("2027-01-14T16:00:01Z"))
        );
        // Nothing is known any more.
        assert_eq!(next("2027-01-14T16:00:01Z"), None);
        assert_eq!(due("https://on-time.example/other", 0), None);

        // Still announced though it should have begun: every minute, but not
        // for ever.
        let hidden = [game("Upcoming", "2027-01-07T16:00:00.000Z")];
        for (now, then) in [
            ("2027-01-07T16:00:05Z", Some("2027-01-07T16:01:05Z")),
            ("2027-01-07T16:29:00Z", Some("2027-01-07T16:30:00Z")),
            ("2027-01-07T16:30:00Z", None),
        ] {
            note(url, &hidden, at(now));
            assert_eq!(next(now), then.map(at), "{now}");
        }
        // A game on a wishlist: not that often. Of the whole store: not at all.
        let game = [game("Coming soon", "2027-01-20T18:00:00.000Z")];
        let wishlist = "https://store.steampowered.com/wishlist/profiles/76561197960287930/";
        for (now, then) in [
            ("2027-01-20T12:00:00Z", Some("2027-01-20T18:00:01Z")),
            ("2027-01-20T18:00:02Z", Some("2027-01-20T18:05:02Z")),
            ("2027-01-20T18:30:00Z", None),
        ] {
            note(wishlist, &game, at(now));
            assert_eq!(due(wishlist, at(now)), then.map(at), "{now}");
        }
        note(url, &game, at("2027-01-20T12:00:00Z"));
        assert_eq!(next("2027-01-20T12:00:00Z"), None);
        // A list may know of more than its entries say.
        expect(url, at("2027-02-01T18:00:00Z") as i64);
        assert_eq!(
            next("2027-01-08T00:00:00Z"),
            Some(at("2027-02-01T18:00:01Z"))
        );
    }
}
