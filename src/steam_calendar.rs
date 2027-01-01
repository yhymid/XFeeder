//! The sales and fests of Steam, from the calendar that Valve keeps for those
//! who sell games there:
//!
//! ```text
//! https://partner.steamgames.com/doc/marketing/upcoming_events
//! ```
//!
//! It has the four sales in the whole store, the Next Fests with demos, and
//! some twenty fests a year for one kind of games each, months ahead. An
//! event is a post when it begins ("On sale now", until when), and the
//! large ones already when their days are known, change or are called off.
//! They begin and end at ten in the morning in Seattle.
//!
//! What such a page gives depends on the time, not only on what it says: it
//! is read again when it has not changed (`feed::skip_unchanged`).

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, NaiveDate, TimeDelta, Utc};
use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};

use crate::parsers::Body;
use crate::words::pick;

const PAGE: &str = "https://partner.steamgames.com/doc/marketing/upcoming_events";
const STORE: &str = "https://store.steampowered.com/";

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|url| {
        url.host_str() == Some("partner.steamgames.com")
            && url.path().trim_end_matches('/') == "/doc/marketing/upcoming_events"
    })
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// In the whole store, four times a year.
    Sale,
    /// Demos of games to come.
    Next,
    /// For one kind of games.
    Fest,
}

struct Event {
    kind: Kind,
    /// "Winter Sale 2026", "Next Fest", "Shop Keeper Fest"
    name: String,
    about: String,
    first: NaiveDate,
    last: NaiveDate,
    cancelled: bool,
}

/// Ten in the morning in Seattle, summer time or not.
fn at_ten(day: NaiveDate) -> DateTime<Utc> {
    let hour = if crate::dates::is_american_summer(day) {
        17
    } else {
        18
    };
    day.and_time(chrono::NaiveTime::MIN).and_utc() + TimeDelta::hours(hour)
}

/// "December 17, 2026 - January 4, 2027", "June 14 - 21, 2027", and in a table
/// under "2027 Fests" "Jan 25 - Feb 1".
fn days(text: &str, year: Option<i32>) -> Option<(NaiveDate, NaiveDate)> {
    static RANGE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^([A-Z][a-z]{2,8})\.?\ ([0-9]{1,2})(?:,\ (20[0-9][0-9]))?\ ?[-–—]\ ?
              (?:([A-Z][a-z]{2,8})\.?\ )?([0-9]{1,2})(?:,\ (20[0-9][0-9]))?$",
        )
        .expect("static regex")
    });
    let found = RANGE.captures(text)?;
    let said = |at: usize| found.get(at).map(|part| part.as_str());
    let ends = said(6).and_then(|year| year.parse().ok()).or(year)?;
    let day = |month: &str, day: &str, year: i32| {
        crate::text::parse_date_str(&format!("{month} {day}, {year}")).map(|at| at.date_naive())
    };
    let last = day(said(4).or(said(1))?, said(5)?, ends)?;
    let starts = said(3).and_then(|year| year.parse().ok()).unwrap_or(ends);
    let mut first = day(said(1)?, said(2)?, starts)?;
    if first > last && said(3).is_none() {
        first = day(said(1)?, said(2)?, starts - 1)?;
    }
    // (No event lasts longer than a season.)
    (first <= last && last - first < TimeDelta::days(60)).then_some((first, last))
}

fn text(element: ElementRef) -> String {
    let words = element.text().flat_map(str::split_whitespace);
    words.collect::<Vec<_>>().join(" ")
}

fn events(page: &str) -> Vec<Event> {
    static ROWS: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("h2, tr").expect("static selector"));
    static CELLS: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("td").expect("static selector"));
    let page = Html::parse_document(page);
    let mut found = Vec::new();
    let mut year = None;
    for row in page.select(&ROWS) {
        if row.value().name() == "h2" {
            let line = text(row);
            let mut parts = line.split('|').map(str::trim);
            let name = parts.next().unwrap_or("").to_string();
            // "2027 Fests", "2027"
            let of = name
                .get(..4)
                .filter(|_| name[4..].trim().is_empty() || name.ends_with("Fests"));
            year = of.and_then(|year| year.parse().ok()).or(year);
            let Some((first, last)) = parts.next().and_then(|part| days(part, None)) else {
                continue;
            };
            let kind = match name.ends_with("Next Fest") {
                true => Kind::Next,
                false => Kind::Sale,
            };
            let cancelled = parts.any(|part| {
                part.eq_ignore_ascii_case("cancelled") || part.eq_ignore_ascii_case("canceled")
            });
            found.push(Event {
                kind,
                name,
                about: String::new(),
                first,
                last,
                cancelled,
            });
            continue;
        }
        let cells: Vec<String> = row.select(&CELLS).map(text).collect();
        let [when, name, _, about, ..] = cells.as_slice() else {
            continue;
        };
        // "Jan 14 Jan 18", one under the other.
        let mut words = when.split_whitespace().collect::<Vec<_>>();
        if words.len() == 4 {
            words.insert(2, "-");
        }
        let Some((first, last)) = days(&words.join(" "), year) else {
            continue;
        };
        let about = about.trim_end_matches("More info.").trim();
        let about = about.trim_end_matches("More info .").trim().to_string();
        found.push(Event {
            kind: Kind::Fest,
            name: name.clone(),
            about,
            first,
            last,
            cancelled: false,
        });
    }
    found
}

/// The title of an event, as people call it.
fn title(event: &Event) -> String {
    let year = event.first.year();
    match event.kind {
        Kind::Next => {
            let month = crate::words::date(
                &event.first,
                |pattern| event.first.format(pattern).to_string(),
                "%B %Y",
            );
            format!("Steam Next Fest, {month}")
        }
        Kind::Fest => format!("Steam {} {year}", event.name),
        Kind::Sale => {
            let polish = ["Winter", "Spring", "Summer", "Autumn"]
                .iter()
                .position(|season| event.name.starts_with(season));
            let polish = polish.map(|at| ["Zimowa", "Wiosenna", "Letnia", "Jesienna"][at]);
            match polish.filter(|_| pick("en", "pl") == "pl") {
                Some(season) => format!("{season} wyprzedaż na Steamie {year}"),
                None => format!("Steam {}", event.name),
            }
        }
    }
}

fn entries(page: &str, now: DateTime<Utc>) -> Vec<Value> {
    let entry = |event: &Event, begun: bool| {
        let (starts, until) = (at_ten(event.first), at_ten(event.last));
        let (starts, until) = (crate::text::iso(starts), crate::text::iso(until));
        let name = title(event);
        let (title, sign, state) = match (begun, event.cancelled) {
            (_, true) => (
                format!("{}: {name}", pick("Cancelled", "Odwołane")),
                "🚫",
                "Cancelled",
            ),
            (true, _) => (name, "🏷️", "Started"),
            (false, _) => (
                format!("{}: {name}", pick("Coming", "Zapowiedź")),
                "🗓️",
                "Announced",
            ),
        };
        let about = match event.kind {
            Kind::Sale => pick("Discounts in the whole store.", "Przeceny w całym sklepie."),
            Kind::Next => pick(
                "Demos of games that are not out yet.",
                "Dema gier, które dopiero wyjdą.",
            ),
            Kind::Fest => &event.about,
        };
        let kind = match event.kind {
            Kind::Sale => "Sale",
            Kind::Next => "Next Fest",
            Kind::Fest => "Fest",
        };
        // (One that has begun is that one whatever becomes of its end.)
        let days = format!("{}/{}", event.first, event.last);
        let key = match begun {
            true => format!("{PAGE}#{} {}", event.name, event.first),
            false => format!("{PAGE}#{} {days} {state}", event.name),
        };
        json!({
            "title": title,
            "link": if begun { STORE } else { PAGE },
            "guid": key,
            "identityKey": key,
            "contentSnippet": about,
            "contentText": about,
            "isoDate": begun.then_some(&starts),
            "author": "Steam",
            "categories": ["Steam", kind, state],
            "sign": sign,
            "offer": match begun && event.kind != Kind::Next {
                true => json!({ "status": "On sale now", "until": until }),
                false => json!({ "status": "When", "starts": starts, "until": until }),
            },
        })
    };
    let mut events = events(page);
    events.sort_by_key(|event| event.first);
    let running = events
        .iter()
        .rev()
        .filter(|event| !event.cancelled && at_ten(event.first) <= now && now < at_ten(event.last));
    let coming = events
        .iter()
        .filter(|event| at_ten(event.first) > now && event.kind != Kind::Fest);
    let mut out: Vec<Value> = running.map(|event| entry(event, true)).collect();
    out.extend(coming.map(|event| entry(event, false)));
    out
}

/// The calendar, maybe with nothing in it now.
pub fn answered(body: &Body) -> bool {
    body.text.contains("Upcoming Steam Events") && !events(&body.text).is_empty()
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) {
        return Vec::new();
    }
    let now = Utc::now();
    // (A fest is an entry only when it has begun.)
    if let Some(next) = next(&body.text, now) {
        crate::on_time::expect(url, next.timestamp_millis());
    }
    entries(&body.text, now)
}

/// When the next one begins.
fn next(page: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    let events = events(page).into_iter().filter(|event| !event.cancelled);
    let begins = events.map(|event| at_ten(event.first));
    begins.filter(|at| *at > now).min()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CALENDAR: &str = r#"<html><body><h1>Upcoming Steam Events</h1>
        <h2 class="bb_section"><a name="1"></a>Seasonal Sales</h2>Four times a year<br>
        <h2 class="bb_subsection"><a name="1"></a><strong>Winter Sale 2026</strong> | December 17, 2026 - January 4, 2027</h2>
        <h2 class="bb_subsection"><a name="1"></a><strong>Spring Sale 2027</strong> | March 18, 2027 - March 25, 2027</h2>
        <h2 class="bb_subsection"><a name="1"></a><strong>Autumn Sale 2027</strong> | TBD</h2>
        <h2 class="bb_section">Black Friday 2026</h2>From November 26th 10AM PT through November 30th
        <h2 class="bb_subsection"><strong>2027 Fests</strong></h2>
        <table><tbody><tr><th>Event Dates</th><th>Theme</th><th>Registration</th><th>Eligibility &amp; Notes</th></tr>
        <tr><td>Jan 14<br />Jan 18</td><td>Desktop Companion Fest</td><td><a href="/optin">Registration details</a></td>
            <td>Games that keep you company. <a href="/doc">More info</a>.</td></tr>
        <tr><td>
                Jan 25<br />
                Feb 1
            </td><td>Shop Keeper Fest</td><td></td><td>Games about managing a store.
                <a href="/doc">More info</a
                >.</td></tr>
        </tbody></table>
        <h2 class="bb_section">Next Fest</h2><h2 class="bb_subsection"><u>2027</u></h2>
        <h2 class="bb_subsection">Next Fest | February 22 - March 1, 2027 | CANCELLED</h2>
        <h2 class="bb_subsection">Next Fest | June 14 - 21, 2027</h2></body></html>"#;

    fn at(time: &str) -> Vec<Value> {
        entries(CALENDAR, crate::text::parse_date_str(time).unwrap())
    }

    fn titles(entries: &[Value]) -> Vec<&str> {
        let titles = entries.iter().map(|entry| entry["title"].as_str().unwrap());
        titles.collect()
    }

    #[test]
    fn days_of_events() {
        let read =
            |text: &str, year| days(text, year).map(|(first, last)| format!("{first} {last}"));
        for (text, year, said) in [
            (
                "December 17, 2026 - January 4, 2027",
                None,
                Some("2026-12-17 2027-01-04"),
            ),
            ("June 14 - 21, 2027", None, Some("2027-06-14 2027-06-21")),
            (
                "February 22 - March 1, 2027",
                None,
                Some("2027-02-22 2027-03-01"),
            ),
            (
                "December 28 - January 4, 2027",
                None,
                Some("2026-12-28 2027-01-04"),
            ),
            ("Jan 25 - Feb 1", Some(2027), Some("2027-01-25 2027-02-01")),
            ("Jan 25 - Feb 1", None, None),
            ("TBD", Some(2027), None),
            ("March 25 - 18, 2027", None, None),
        ] {
            assert_eq!(read(text, year).as_deref(), said, "{text}");
        }
        // Ten in the morning, before and after the clocks change there.
        for (day, hour) in [
            ("2026-12-17", 18),
            ("2027-03-13", 18),
            ("2027-03-14", 17),
            ("2027-06-24", 17),
            ("2026-11-01", 18),
            ("2026-10-31", 17),
        ] {
            let day = NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
            assert_eq!(
                at_ten(day),
                day.and_hms_opt(hour, 0, 0).unwrap().and_utc(),
                "{day}"
            );
        }
    }

    /// The worker looks at the page when the next one begins, fests too; not
    /// for one that is called off.
    #[test]
    fn when_the_next_one_begins() {
        for (now, begins) in [
            ("2026-12-17T17:59:59Z", Some("2026-12-17T18:00:00Z")),
            ("2026-12-17T18:00:00Z", Some("2027-01-14T18:00:00Z")),
            ("2027-02-20T00:00:00Z", Some("2027-03-18T17:00:00Z")),
            ("2027-06-14T17:00:00Z", None),
        ] {
            let at = |time: &str| crate::text::parse_date_str(time).unwrap();
            assert_eq!(next(CALENDAR, at(now)), begins.map(at), "{now}");
        }
    }

    #[test]
    fn what_runs_and_what_comes() {
        // A minute before the winter sale: it is one of those to come.
        let before = at("2026-12-17T17:59:00Z");
        let coming = [
            "Coming: Steam Winter Sale 2026",
            "Cancelled: Steam Next Fest, February 2027",
            "Coming: Steam Spring Sale 2027",
            "Coming: Steam Next Fest, June 2027",
        ];
        assert_eq!(titles(&before), coming);
        assert_eq!(before[0]["isoDate"], Value::Null);
        assert_eq!(
            before[0]["offer"],
            json!({ "status": "When", "starts": "2026-12-17T18:00:00.000Z", "until": "2027-01-04T18:00:00.000Z" })
        );
        let runs = at("2026-12-17T18:00:00Z");
        assert_eq!(
            titles(&runs)[..2],
            [
                "Steam Winter Sale 2026",
                "Cancelled: Steam Next Fest, February 2027"
            ]
        );
        assert_eq!(
            runs[0]["offer"],
            json!({ "status": "On sale now", "until": "2027-01-04T18:00:00.000Z" })
        );
        assert_eq!(runs[0]["isoDate"], "2026-12-17T18:00:00.000Z");
        assert_ne!(runs[0]["identityKey"], before[0]["identityKey"]);
        assert_eq!(runs[1]["identityKey"], before[1]["identityKey"]);
        // The small ones come when they begin.
        let fest = at("2027-01-26T12:00:00Z");
        assert_eq!(titles(&fest)[0], "Steam Shop Keeper Fest 2027");
        assert_eq!(fest[0]["contentText"], "Games about managing a store.");
        assert_eq!(fest[0]["categories"], json!(["Steam", "Fest", "Started"]));
        assert_eq!(
            titles(&at("2027-01-18T18:00:00Z"))[0],
            "Cancelled: Steam Next Fest, February 2027"
        );
        assert_eq!(at("2027-06-15T00:00:00Z")[0]["offer"]["status"], "When");
        assert_eq!(at("2028-01-01T00:00:00Z"), [] as [Value; 0]);
    }

    #[test]
    fn the_calendar_in_polish() {
        crate::words::in_polish(|| {
            let read = at("2027-03-19T00:00:00Z");
            assert_eq!(
                titles(&read),
                [
                    "Wiosenna wyprzedaż na Steamie 2027",
                    "Zapowiedź: Steam Next Fest, czerwiec 2027"
                ]
            );
        });
        let body = Body::new(CALENDAR.to_string());
        assert!(answered(&body) && !answered(&Body::new("<h1>Upcoming Steam Events</h1>".into())));
        assert!(
            is_page(PAGE)
                && is_page(
                    "https://partner.steamgames.com/doc/marketing/upcoming_events/?l=polish"
                )
        );
        assert!(!is_page(
            "https://partner.steamgames.com/doc/marketing/upcoming_events/nextfest"
        ));
        assert!(parse("https://a.example/", &body).is_empty());
    }
}
