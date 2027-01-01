//! Magnetic storms, which bring the aurora far south: the alerts of the Space
//! Weather Prediction Center of the United States (NOAA).
//!
//! ```text
//! https://services.swpc.noaa.gov/products/alerts.json#kp=6
//! ```
//!
//! No key (looked at on 01.01.2027). The list has the messages of the last 30
//! days as they go to power grids and airlines: 80 of them, among them radio
//! noise and electrons. What is read: a storm that is possible on a day
//! (`WATCH`), one that is coming (`WARNING`) and one that has begun (`ALERT`).
//! Not that one goes on or is called off, and nothing below Kp 5, where a
//! storm begins. `#kp=6`: only from there on (in Poland an aurora needs about
//! that much, at Kp 7 the north and the middle of the country see it).

use std::sync::LazyLock;

use chrono::{DateTime, Datelike, NaiveDate, NaiveDateTime, Utc};
use regex::Regex;
use serde_json::Value;

use crate::alarms::Warning;
use crate::js::get;
use crate::words::pick;

/// A storm begins here (G1).
pub const STORM: u8 = 5;

/// A map of where the aurora is now.
const MAP: &str = "https://www.spaceweather.gov/products/aurora-30-minute-forecast";

pub fn is_alerts(url: &url::Url) -> bool {
    let host = url.host_str().unwrap_or("");
    matches!(host, "services.swpc.noaa.gov" | "services.spaceweather.gov")
        && url.path() == "/products/alerts.json"
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Watch,
    Warning,
    Alert,
}

/// The storms of the list, from `from` (Kp) on.
pub fn storms(list: &Value, from: u8) -> Vec<Warning> {
    let messages = list.as_array().into_iter().flatten();
    messages
        .filter_map(|message| storm(get(message, "message").as_str()?, from.max(STORM)))
        .collect()
}

fn storm(message: &str, from: u8) -> Option<Warning> {
    let field = |name: &str| {
        let mut lines = message.lines();
        let value = lines.find_map(|line| line.trim().strip_prefix(name))?;
        Some(value.trim().trim_start_matches(':').trim())
    };
    let code = field("Space Weather Message Code")?;
    let number = field("Serial Number")?;
    let index = |words: &str| {
        let rest = words.split_once("K-index of ")?.1;
        rest.get(..1)?.parse::<u8>().ok()
    };
    // (One that goes on is an `EXTENDED WARNING`, one called off a `CANCEL`.)
    let (kind, kp, days) = if let Some(words) = field("WATCH") {
        let scale = words.split_once("Category G")?.1.get(..1)?;
        let days = days(message, field("Issue Time").and_then(time)?);
        (Kind::Watch, scale.parse::<u8>().ok()? + 4, days)
    } else if let Some(words) = field("WARNING") {
        (Kind::Warning, index(words)?, Vec::new())
    } else {
        (Kind::Alert, index(field("ALERT")?)?, Vec::new())
    };
    if !(from..=9).contains(&kp) {
        return None;
    }
    let scale = (kp - 4).min(5);
    let at = |name: &str| field(name).and_then(time);
    let day = days.iter().find(|(_, predicted)| *predicted == scale);
    let day = day.map(|(day, _)| words(day));
    Some(Warning {
        key: format!("swpc:{code}:{number}"),
        title: title(kind, kp, scale, day),
        level: match kp {
            ..=5 => 1,
            6..=7 => 2,
            _ => 3,
        },
        body: body(kind, kp, scale, &days),
        link: format!("{MAP}#{}-{number}", code.to_lowercase()),
        author: "NOAA Space Weather Prediction Center".into(),
        issued: at("Issue Time"),
        from: at("Valid From").or_else(|| at("Threshold Reached")),
        until: at("Valid To"),
        regions: vec![format!("G{scale}"), format!("Kp {kp}")],
    })
}

/// "2026 Dec 24 1746 UTC".
fn time(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim_end_matches("UTC").trim();
    let at = NaiveDateTime::parse_from_str(text, "%Y %b %d %H%M").ok()?;
    Some(at.and_utc())
}

/// "Dec 31:  G1 (Minor)   Jan 01:  None (Below G1)": the days and their
/// storms, 0 for none.
fn days(message: &str, issued: DateTime<Utc>) -> Vec<(NaiveDate, u8)> {
    static DAY: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"([A-Z][a-z]{2} \d{2}):\s+(?:G([1-5])|None)").unwrap());
    let found = DAY.captures_iter(message).filter_map(|day| {
        let of =
            |year: i32| NaiveDate::parse_from_str(&format!("{year} {}", &day[1]), "%Y %b %d").ok();
        let date = of(issued.year())?;
        // January in a message of December.
        let date = match date < issued.date_naive() - chrono::Duration::days(60) {
            true => of(issued.year() + 1)?,
            false => date,
        };
        let scale = day.get(2).map_or(Ok(0), |scale| scale.as_str().parse());
        Some((date, scale.ok()?))
    });
    found.collect()
}

/// "2 January", "2 stycznia".
fn words(day: &NaiveDate) -> String {
    crate::words::date(day, |pattern| day.format(pattern).to_string(), "%-d %B")
}

fn title(kind: Kind, kp: u8, scale: u8, day: Option<String>) -> String {
    match kind {
        Kind::Watch => {
            let what = match pick("", "pl") {
                "" => format!("Geomagnetic storm G{scale} possible"),
                _ => format!("Możliwa burza magnetyczna G{scale}"),
            };
            let on = pick(" on ", " ");
            what + &day.map(|day| format!("{on}{day}")).unwrap_or_default()
        }
        Kind::Warning => match pick("", "pl") {
            "" => format!("A geomagnetic storm is coming: Kp {kp} (G{scale})"),
            _ => format!("Nadchodzi burza magnetyczna: Kp {kp} (G{scale})"),
        },
        Kind::Alert => match pick("", "pl") {
            "" => format!("Geomagnetic storm now: Kp {kp} (G{scale})"),
            _ => format!("Trwa burza magnetyczna: Kp {kp} (G{scale})"),
        },
    }
}

/// Where an aurora can be expected: what NOAA says of America, and the limit
/// it names, in cities of Europe of about that geomagnetic latitude.
fn aurora(kp: u8) -> String {
    let (limit, europe, america) = match kp {
        ..=5 => (60, "Oslo", "northern Michigan and Maine"),
        6 => (
            55,
            "Edinburgh, Copenhagen, Stockholm",
            "New York, Wisconsin and Washington state",
        ),
        7 => (
            50,
            "London, Berlin, Warsaw",
            "Pennsylvania, Iowa and Oregon",
        ),
        8 => (45, "Vienna, Milan", "Alabama and northern California"),
        _ => (40, "Rome, Madrid", "Florida and southern Texas"),
    };
    let poland = match kp {
        ..=5 => "w Polsce raczej nie",
        6 => "w Polsce jest szansa, lepsza na północy kraju",
        7 => "w Polsce na północy i w środku kraju, na południu raczej tylko na zdjęciach",
        _ => "w całej Polsce",
    };
    match pick("", "pl") {
        "" => format!(
            "<p>**Aurora:** as far south as {europe} (about {limit}° geomagnetic latitude); \
             in America as far as {america}.</p>\
             <p>It takes a dark place, a clear sky and a view to the north.</p>"
        ),
        _ => format!(
            "<p>**Zorza:** {poland}.</p>\
             <p>Potrzebne jest ciemne miejsce z dala od miasta, bezchmurne niebo i widok na północ.</p>"
        ),
    }
}

fn body(kind: Kind, kp: u8, scale: u8, days: &[(NaiveDate, u8)]) -> String {
    let scale_said = match pick("", "pl") {
        "" => format!("class G{scale} of five"),
        _ => format!("klasa G{scale} w skali do G5"),
    };
    let first = match (kind, pick("", "pl")) {
        (Kind::Watch, "") => format!("A storm of {scale_said} is predicted."),
        (Kind::Watch, _) => format!("Prognozowana burza: {scale_said}."),
        (_, "") => {
            format!("The magnetic field of the Earth is disturbed: Kp {kp} of 9, {scale_said}.")
        }
        (_, _) => format!("Pole magnetyczne Ziemi jest zaburzone: Kp {kp} na 9, {scale_said}."),
    };
    let days: Vec<String> = days
        .iter()
        .map(|(day, scale)| match scale {
            0 => format!("{}: {}", words(day), pick("none", "bez burzy")),
            scale => format!("{}: G{scale}", words(day)),
        })
        .collect();
    let days = match days.is_empty() {
        true => String::new(),
        false => format!("<p>{}</p>", days.join(" · ")),
    };
    format!("<p>{first}</p>{days}{}", aurora(kp))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parsers::Body;
    use crate::words::in_polish;
    use serde_json::json;

    const URL: &str = "https://services.swpc.noaa.gov/products/alerts.json";

    fn read(url: &str, messages: &[String]) -> Vec<Value> {
        let list: Vec<Value> = messages
            .iter()
            .map(|message| json!({ "product_id": "X", "issue_datetime": "", "message": message }))
            .collect();
        let body = Body::new(json!(list).to_string());
        assert!(crate::alarms::answered(url, &body));
        crate::alarms::parse(url, &body)
    }

    fn message(code: &str, number: u32, said: &str) -> String {
        format!(
            "Space Weather Message Code: {code}\r\nSerial Number: {number}\r\n\
             Issue Time: 2026 Dec 30 1952 UTC\r\n\r\n{said}\nComment: \r\n\r\n\
             Aurora - Aurora may be seen as low as New York to Wisconsin to Washington state."
        )
    }

    fn messages() -> Vec<String> {
        vec![
            message(
                "WATA30",
                7,
                "WATCH: Geomagnetic Storm Category G2 Predicted \nHighest Storm Level Predicted by Day:\nDec 31:  G1 (Minor)   Jan 01:  G2 (Moderate)   Jan 02:  None (Below G1)   \nTHIS SUPERSEDES ANY/ALL PRIOR WATCHES IN EFFECT",
            ),
            message(
                "WARK06",
                675,
                "WARNING: Geomagnetic K-index of 6 expected \nValid From: 2026 Dec 24 1746 UTC\nValid To: 2026 Dec 24 2359 UTC\nWarning Conditions: Onset\nNoaa Scale: G2 - Moderate",
            ),
            message(
                "ALTK07",
                31,
                "ALERT: Geomagnetic K-index of 7 \nThreshold Reached: 2026 Dec 24 2040 UTC\nSynoptic Period: 1800-2100\nActive Warning: YES",
            ),
            message(
                "ALTK09",
                2,
                "ALERT: Geomagnetic K-index of 9 \nThreshold Reached: 2026 Dec 24 2240 UTC",
            ),
            message(
                "WARK05",
                9,
                "WARNING: Geomagnetic K-index of 5 expected \nValid From: 2026 Dec 30 0121 UTC\nValid To: 2026 Dec 30 0600 UTC",
            ),
            // Nothing to post: it goes on, it is called off, no storm, other.
            message(
                "WARK06",
                676,
                "EXTENDED WARNING: Geomagnetic K-index of 6 expected\nExtension to Serial Number: 675\nNow Valid Until: 2026 Dec 25 1200 UTC",
            ),
            message(
                "WARK06",
                677,
                "CANCEL WARNING: Geomagnetic K-index of 6 expected\nCancel Serial Number: 676",
            ),
            message(
                "WARK04",
                5481,
                "WARNING: Geomagnetic K-index of 4 expected \nValid From: 2026 Dec 29 2147 UTC",
            ),
            message(
                "ALTEF3",
                3798,
                "CONTINUED ALERT: Electron 2MeV Integral Flux exceeded 1,000pfu",
            ),
            message(
                "ALTTP2",
                1540,
                "ALERT: Type II Radio Emission \nBegin Time: 2026 Dec 30 2102 UTC",
            ),
            "{}".into(),
        ]
    }

    #[test]
    fn storms_are_posts_that_say_where_to_look() {
        let titles = |url: &str| -> Vec<String> {
            let read = read(url, &messages());
            let titles = read
                .iter()
                .map(|entry| entry["title"].as_str().unwrap_or(""));
            titles.map(str::to_string).collect()
        };
        assert_eq!(
            titles(URL),
            [
                "🟠 Geomagnetic storm G2 possible on 1 January",
                "🟠 A geomagnetic storm is coming: Kp 6 (G2)",
                "🟠 Geomagnetic storm now: Kp 7 (G3)",
                "🔴 Geomagnetic storm now: Kp 9 (G5)",
                "🟡 A geomagnetic storm is coming: Kp 5 (G1)",
            ]
        );
        assert_eq!(titles(&format!("{URL}#kp=6")).len(), 4);
        assert_eq!(titles(&format!("{URL}#kp=7")).len(), 2);
        // A light as the other warnings have it.
        assert_eq!(titles(&format!("{URL}#level=3")).len(), 1);
        let warning = &read(URL, &messages())[1];
        assert_eq!(
            warning["contentText"],
            "The magnetic field of the Earth is disturbed: Kp 6 of 9, class G2 of five.\n\
             **Aurora:** as far south as Edinburgh, Copenhagen, Stockholm (about 55° geomagnetic \
             latitude); in America as far as New York, Wisconsin and Washington state.\n\
             It takes a dark place, a clear sky and a view to the north."
        );
        assert_eq!(
            warning["offer"],
            json!({ "status": "In force", "starts": "2026-12-24T17:46:00.000Z",
                    "until": "2026-12-24T23:59:00.000Z" })
        );
        assert_eq!(warning["identityKey"], "swpc:WARK06:675");
        assert_eq!(warning["isoDate"], "2026-12-30T19:52:00.000Z");
        assert_eq!(warning["categories"], json!(["Warning", "G2", "Kp 6"]));
    }

    #[test]
    fn storms_in_polish() {
        let read = in_polish(|| read(URL, &messages()));
        assert_eq!(
            read[0]["title"],
            "🟠 Możliwa burza magnetyczna G2 1 stycznia"
        );
        assert_eq!(
            read[0]["contentText"],
            "Prognozowana burza: klasa G2 w skali do G5.\n\
             31 grudnia: G1 · 1 stycznia: G2 · 2 stycznia: bez burzy\n\
             **Zorza:** w Polsce jest szansa, lepsza na północy kraju.\n\
             Potrzebne jest ciemne miejsce z dala od miasta, bezchmurne niebo i widok na północ."
        );
        assert_eq!(
            read[1]["title"],
            "🟠 Nadchodzi burza magnetyczna: Kp 6 (G2)"
        );
        assert_eq!(read[3]["title"], "🔴 Trwa burza magnetyczna: Kp 9 (G5)");
    }
}
