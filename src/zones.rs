//! Time zones by their names, for the hours that a calendar gives ("10:00 in
//! Europe/Warsaw").
//!
//! What a zone does now and later is one line at the end of its file in
//! `/usr/share/zoneinfo`: "CET-1CEST,M3.5.0,M10.5.0/3", an hour east of UTC
//! and two from the last Sunday in March until the last one in October. The
//! file comes first, as somebody keeps it up to date (three provinces of
//! Canada stopped changing their clocks in 2026). The zones that most
//! calendars name are here as well, for a system without the files.

use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex};

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, TimeDelta, Utc, Weekday};

/// How far a place is from UTC, in seconds to the east.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub standard: i32,
    pub summer: Option<Summer>,
}

/// The other time of the year, with the hours at which it comes and goes.
#[derive(Clone, Debug, PartialEq)]
pub struct Summer {
    pub offset: i32,
    pub from: Change,
    pub to: Change,
}

/// "The last Sunday in March at two", by the clock as it stands before.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    pub month: u32,
    /// 1 to 4, or 5: the last one.
    pub week: u32,
    pub weekday: Weekday,
    /// Seconds after midnight, also below zero.
    pub time: i32,
}

impl Change {
    fn of(self, year: i32) -> Option<NaiveDateTime> {
        let first = NaiveDate::from_ymd_opt(year, self.month, 1)?;
        let to =
            (7 + self.weekday.num_days_from_monday() - first.weekday().num_days_from_monday()) % 7;
        let mut day = first.checked_add_days(Days::new((to + 7 * (self.week - 1)).into()))?;
        while day.month() != self.month {
            day = day.checked_sub_days(Days::new(7))?;
        }
        let midnight = day.and_hms_opt(0, 0, 0)?;
        midnight.checked_add_signed(TimeDelta::seconds(self.time.into()))
    }
}

impl Zone {
    /// What the clock of the place says, as a time of the world. An hour that
    /// a change skips counts as if there had been none, and one that comes
    /// twice is the first of the two (RFC 5545, 3.3.5).
    pub fn utc(&self, clock: NaiveDateTime) -> DateTime<Utc> {
        let offset = self.offset(clock);
        (clock - TimeDelta::seconds(offset.into())).and_utc()
    }

    fn offset(&self, clock: NaiveDateTime) -> i32 {
        let Some(summer) = &self.summer else {
            return self.standard;
        };
        let year = clock.year();
        let (Some(from), Some(to)) = (summer.from.of(year), summer.to.of(year)) else {
            return self.standard;
        };
        let skipped = TimeDelta::seconds((summer.offset - self.standard).max(0).into());
        if clock >= from && clock < from + skipped {
            return self.standard;
        }
        let is_summer = match from < to {
            true => clock >= from && clock < to,
            // South of the equator.
            false => clock >= from || clock < to,
        };
        match is_summer {
            true => summer.offset,
            false => self.standard,
        }
    }

    /// "CET-1CEST,M3.5.0,M10.5.0/3" (POSIX). A change on a day of the year
    /// ("J79/24", nobody has one now) is none that is known.
    pub fn posix(text: &str) -> Option<Self> {
        let text = text.trim();
        let (names, rules) = text.split_once(',').unwrap_or((text, ""));
        let names = after_name(names)?;
        let end = names.find(|c: char| c == '<' || c.is_ascii_alphabetic());
        let (standard, rest) = names.split_at(end.unwrap_or(names.len()));
        let standard = -seconds(standard)?;
        if rest.is_empty() {
            return Some(Self {
                standard,
                summer: None,
            });
        }
        let offset = match after_name(rest)? {
            "" => standard + 3600,
            offset => -seconds(offset)?,
        };
        let (from, to) = rules.split_once(',')?;
        let summer = Summer {
            offset,
            from: change(from)?,
            to: change(to)?,
        };
        // (Ireland: its winter is the exception.)
        Some(match offset < standard {
            true => Self {
                standard: offset,
                summer: Some(Summer {
                    offset: standard,
                    from: summer.to,
                    to: summer.from,
                }),
            },
            false => Self {
                standard,
                summer: Some(summer),
            },
        })
    }

    /// "Europe/Warsaw", "W. Europe Standard Time" (Windows),
    /// "/mozilla.org/20070129_1/Europe/Berlin".
    pub fn named(name: &str) -> Option<Arc<Self>> {
        static KNOWN: LazyLock<Mutex<HashMap<String, Option<Arc<Zone>>>>> =
            LazyLock::new(Mutex::default);
        let name = name.trim().trim_matches('"');
        if name.is_empty() || name.len() > 100 {
            return None;
        }
        let mut known = KNOWN.lock().expect("lock");
        if let Some(zone) = known.get(name) {
            return zone.clone();
        }
        let zone = look_up(name).map(Arc::new);
        // (Names come from the network.)
        if known.len() < 1_000 {
            known.insert(name.to_string(), zone.clone());
        }
        zone
    }
}

/// What follows the letters of a zone's short name, "CET" or "<+03>".
fn after_name(text: &str) -> Option<&str> {
    match text.strip_prefix('<') {
        Some(rest) => Some(rest.split_once('>')?.1),
        None => {
            let end = text.find(|c: char| !c.is_ascii_alphabetic());
            let end = end.unwrap_or(text.len());
            (end >= 3).then_some(&text[end..])
        }
    }
}

/// "-1", "3:30", "+05:45:00".
fn seconds(text: &str) -> Option<i32> {
    let (sign, text) = match text.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, text.trim_start_matches('+')),
    };
    let mut total = 0;
    for (part, unit) in text.splitn(3, ':').zip([3600, 60, 1]) {
        let part: i32 = part.parse().ok().filter(|part| (0..=167).contains(part))?;
        total += part * unit;
    }
    Some(sign * total)
}

/// "M3.5.0/3": the month, which one in it, the day of the week (0: Sunday) and
/// the hour, two when it is not said.
fn change(text: &str) -> Option<Change> {
    let (day, time) = text.split_once('/').unwrap_or((text, "2"));
    let mut parts = day.strip_prefix('M')?.split('.');
    let mut part = |most: u32| -> Option<u32> {
        let part = parts.next()?.parse().ok()?;
        (part <= most).then_some(part)
    };
    let (month, week, weekday) = (part(12)?, part(5)?, part(6)?);
    (month > 0 && week > 0).then_some(Change {
        month,
        week,
        weekday: Weekday::Sun.succ_by(weekday),
        time: seconds(time)?,
    })
}

trait SuccBy {
    fn succ_by(self, days: u32) -> Self;
}

impl SuccBy for Weekday {
    fn succ_by(self, days: u32) -> Self {
        (0..days).fold(self, |day, _| day.succ())
    }
}

fn look_up(name: &str) -> Option<Zone> {
    // (What programs put in front of a name.)
    let parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty()).collect();
    let mut names = (0..parts.len()).map(|from| parts[from..].join("/"));
    names.find_map(|name| of_the_system(&name).or_else(|| of_the_list(&name)))
}

/// The last line of the zone's file.
fn of_the_system(name: &str) -> Option<Zone> {
    const FILES: &str = "/usr/share/zoneinfo";
    // No dots: nothing but a file below that folder.
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '/' | '_' | '-' | '+');
    if !name.chars().all(plain) || name.split('/').count() > 3 {
        return None;
    }
    let path = std::path::Path::new(FILES).join(name);
    let size = std::fs::metadata(&path)
        .ok()
        .filter(|file| file.is_file())?;
    if size.len() > 64 * 1024 {
        return None;
    }
    let file = std::fs::read(path).ok()?;
    if !file.starts_with(b"TZif") {
        return None;
    }
    let text = file.strip_suffix(b"\n")?;
    let line = &text[text.iter().rposition(|byte| *byte == b'\n')? + 1..];
    Zone::posix(std::str::from_utf8(line).ok()?)
}

fn of_the_list(name: &str) -> Option<Zone> {
    let same = |known: &&str| known.eq_ignore_ascii_case(name);
    let of_windows = WINDOWS.iter().find(|(windows, _)| same(windows));
    let name = of_windows.map_or(name, |(_, name)| name);
    let same = |known: &&str| known.eq_ignore_ascii_case(name);
    let (rule, _) = ZONES
        .iter()
        .find(|(_, names)| names.split(' ').any(|known| same(&known)))?;
    Zone::posix(rule)
}

/// As of 2026 (tzdata 2026f).
const ZONES: [(&str, &str); 33] = [
    (
        "UTC0",
        "UTC GMT Z Zulu Universal Etc/UTC Etc/GMT Etc/UCT Etc/Zulu Atlantic/Reykjavik Africa/Abidjan \
         Africa/Accra Africa/Dakar",
    ),
    (
        "GMT0BST,M3.5.0/1,M10.5.0",
        "Europe/London Europe/Dublin Europe/Belfast Europe/Jersey Europe/Guernsey Europe/Isle_of_Man GB",
    ),
    (
        "WET0WEST,M3.5.0/1,M10.5.0",
        "Europe/Lisbon Atlantic/Canary Atlantic/Madeira Atlantic/Faroe WET Portugal",
    ),
    (
        "CET-1CEST,M3.5.0,M10.5.0/3",
        "Europe/Warsaw Europe/Berlin Europe/Paris Europe/Madrid Europe/Rome Europe/Amsterdam \
         Europe/Brussels Europe/Vienna Europe/Prague Europe/Budapest Europe/Stockholm Europe/Oslo \
         Europe/Copenhagen Europe/Zurich Europe/Belgrade Europe/Zagreb Europe/Ljubljana \
         Europe/Bratislava Europe/Luxembourg Europe/Monaco Europe/Malta Europe/Andorra Europe/Vaduz \
         Europe/San_Marino Europe/Vatican Europe/Sarajevo Europe/Skopje Europe/Podgorica \
         Europe/Tirane Europe/Gibraltar Europe/Busingen Arctic/Longyearbyen Africa/Ceuta CET MET \
         Poland",
    ),
    (
        "EET-2EEST,M3.5.0/3,M10.5.0/4",
        "Europe/Helsinki Europe/Kyiv Europe/Kiev Europe/Vilnius Europe/Riga Europe/Tallinn \
         Europe/Bucharest Europe/Sofia Europe/Athens Europe/Chisinau Europe/Mariehamn Asia/Nicosia \
         EET",
    ),
    (
        "MSK-3",
        "Europe/Moscow Europe/Minsk Europe/Istanbul Asia/Istanbul Turkey Asia/Riyadh Asia/Baghdad \
         Asia/Kuwait Asia/Qatar Africa/Nairobi Africa/Addis_Ababa",
    ),
    (
        "EST5EDT,M3.2.0,M11.1.0",
        "America/New_York America/Toronto America/Detroit America/Montreal US/Eastern Canada/Eastern \
         America/Indiana/Indianapolis America/Indianapolis America/Nassau EST5EDT",
    ),
    (
        "CST6CDT,M3.2.0,M11.1.0",
        "America/Chicago US/Central CST6CDT",
    ),
    (
        "MST7MDT,M3.2.0,M11.1.0",
        "America/Denver America/Boise US/Mountain MST7MDT",
    ),
    (
        "PST8PDT,M3.2.0,M11.1.0",
        "America/Los_Angeles America/Tijuana US/Pacific PST8PDT",
    ),
    (
        "MST7",
        "America/Phoenix America/Vancouver America/Hermosillo US/Arizona Canada/Pacific MST",
    ),
    ("AKST9AKDT,M3.2.0,M11.1.0", "America/Anchorage US/Alaska"),
    ("HST10", "Pacific/Honolulu US/Hawaii HST"),
    (
        "AST4ADT,M3.2.0,M11.1.0",
        "America/Halifax Canada/Atlantic Atlantic/Bermuda",
    ),
    (
        "NST3:30NDT,M3.2.0,M11.1.0",
        "America/St_Johns Canada/Newfoundland",
    ),
    ("AST4", "America/Puerto_Rico America/Caracas America/La_Paz"),
    (
        "CST6",
        "America/Mexico_City America/Costa_Rica America/Regina America/Edmonton Canada/Mountain",
    ),
    (
        "EST5",
        "America/Bogota America/Lima America/Panama America/Winnipeg Canada/Central EST",
    ),
    (
        "<-03>3",
        "America/Sao_Paulo America/Argentina/Buenos_Aires America/Buenos_Aires America/Montevideo",
    ),
    ("JST-9", "Asia/Tokyo Asia/Seoul Asia/Pyongyang Japan"),
    (
        "CST-8",
        "Asia/Shanghai Asia/Hong_Kong Asia/Taipei Asia/Singapore Asia/Manila Asia/Kuala_Lumpur \
         Asia/Macau Australia/Perth PRC Singapore Hongkong",
    ),
    (
        "<+07>-7",
        "Asia/Bangkok Asia/Jakarta Asia/Ho_Chi_Minh Asia/Saigon Asia/Novosibirsk",
    ),
    ("<+06>-6", "Asia/Dhaka Asia/Bishkek"),
    ("<+0545>-5:45", "Asia/Kathmandu"),
    ("IST-5:30", "Asia/Kolkata Asia/Calcutta Asia/Colombo"),
    (
        "<+05>-5",
        "Asia/Karachi Asia/Tashkent Asia/Almaty Asia/Yekaterinburg",
    ),
    (
        "<+04>-4",
        "Asia/Dubai Asia/Baku Asia/Tbilisi Asia/Yerevan Europe/Samara",
    ),
    ("<+0330>-3:30", "Asia/Tehran Iran"),
    (
        "IST-2IDT,M3.4.4/26,M10.5.0",
        "Asia/Jerusalem Asia/Tel_Aviv Israel",
    ),
    (
        "SAST-2",
        "Africa/Johannesburg Africa/Maputo Africa/Khartoum Europe/Kaliningrad",
    ),
    ("WAT-1", "Africa/Lagos Africa/Algiers Africa/Tunis"),
    (
        "AEST-10AEDT,M10.1.0,M4.1.0/3",
        "Australia/Sydney Australia/Melbourne Australia/Hobart Australia/Canberra Australia/ACT",
    ),
    (
        "NZST-12NZDT,M9.5.0,M4.1.0/3",
        "Pacific/Auckland Antarctica/McMurdo NZ",
    ),
];

/// As Outlook and Exchange call them (CLDR, `windowsZones`).
const WINDOWS: [(&str, &str); 36] = [
    ("Central European Standard Time", "Europe/Warsaw"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Romance Standard Time", "Europe/Paris"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("FLE Standard Time", "Europe/Kyiv"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("Kaliningrad Standard Time", "Europe/Kaliningrad"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("Belarus Standard Time", "Europe/Minsk"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Eastern Standard Time", "America/New_York"),
    ("US Eastern Standard Time", "America/New_York"),
    ("Central Standard Time", "America/Chicago"),
    ("Mountain Standard Time", "America/Denver"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("Argentina Standard Time", "America/Argentina/Buenos_Aires"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("India Standard Time", "Asia/Kolkata"),
    ("China Standard Time", "Asia/Shanghai"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn at(zone: &Zone, clock: &str) -> String {
        let clock = NaiveDateTime::parse_from_str(clock, "%Y-%m-%d %H:%M").unwrap();
        zone.utc(clock).format("%Y-%m-%d %H:%M").to_string()
    }

    #[test]
    fn a_line_of_a_zone() {
        let warsaw = Zone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for (clock, utc) in [
            ("2027-01-15 18:00", "2027-01-15 17:00"),
            ("2027-07-15 18:00", "2027-07-15 16:00"),
            // The last Sunday of March: 2:30 is not there, and counts from before.
            ("2027-03-28 01:59", "2027-03-28 00:59"),
            ("2027-03-28 02:30", "2027-03-28 01:30"),
            ("2027-03-28 03:00", "2027-03-28 01:00"),
            // The last one of October: 2:30 comes twice, and the first is meant.
            ("2027-10-31 02:30", "2027-10-31 00:30"),
            ("2027-10-31 03:00", "2027-10-31 02:00"),
        ] {
            assert_eq!(at(&warsaw, clock), utc, "{clock}");
        }
        let sydney = Zone::posix("AEST-10AEDT,M10.1.0,M4.1.0/3").unwrap();
        assert_eq!(at(&sydney, "2027-01-01 10:00"), "2026-12-31 23:00");
        assert_eq!(at(&sydney, "2027-07-01 10:00"), "2027-07-01 00:00");
        let new_york = Zone::posix("EST5EDT,M3.2.0,M11.1.0").unwrap();
        assert_eq!(at(&new_york, "2027-03-13 12:00"), "2027-03-13 17:00");
        assert_eq!(at(&new_york, "2027-03-14 12:00"), "2027-03-14 16:00");
        for (line, offset) in [
            ("UTC0", 0),
            ("<+0545>-5:45", 20_700),
            ("<-03>3", -10_800),
            ("NST3:30NDT,M3.2.0,M11.1.0", -12_600),
            // In Dublin the winter is the exception.
            ("IST-1GMT0,M10.5.0,M3.5.0/1", 0),
        ] {
            assert_eq!(Zone::posix(line).unwrap().standard, offset, "{line}");
        }
        let dublin = Zone::posix("IST-1GMT0,M10.5.0,M3.5.0/1").unwrap();
        assert_eq!(dublin, Zone::posix("GMT0BST,M3.5.0/1,M10.5.0").unwrap());
        for wrong in [
            "",
            "X",
            "CET",
            "CET-1CEST",
            "CET-1CEST,J79/24,J263/24",
            "CET-1CEST,M13.1.0,M1.1.0",
            "CET-999",
        ] {
            assert_eq!(Zone::posix(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn zones_by_name() {
        let warsaw = Zone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap();
        for name in [
            "Europe/Warsaw",
            "\"Europe/Warsaw\"",
            "/mozilla.org/20070129_1/Europe/Warsaw",
            "/softwarestudio.org/Tzfile/Europe/Warsaw",
            "W. Europe Standard Time",
            "Central European Standard Time",
        ] {
            assert_eq!(Zone::named(name).as_deref(), Some(&warsaw), "{name}");
        }
        for name in [
            "",
            "Nowhere/City",
            "../../etc/passwd",
            "Europe",
            "Europe/..",
        ] {
            assert_eq!(Zone::named(name), None, "{name}");
        }
    }

    #[test]
    fn the_list_is_whole() {
        for (rule, names) in ZONES {
            let own = Zone::posix(rule).unwrap();
            for name in names.split(' ') {
                assert_eq!(of_the_list(name), Some(own.clone()), "{name}");
            }
        }
        for (windows, name) in WINDOWS {
            assert!(of_the_list(windows).is_some(), "{windows}");
            assert_eq!(of_the_list(windows), of_the_list(name));
        }
    }

    /// Countries change their clocks. To be asked with a new tzdata.
    #[test]
    #[ignore = "compares with the files of this system"]
    fn the_list_is_what_the_system_says() {
        let mut other = Vec::new();
        for (_, names) in ZONES {
            for name in names.split(' ') {
                let system = of_the_system(name);
                if system.is_some() && system != of_the_list(name) {
                    other.push((name, system));
                }
            }
        }
        assert!(other.is_empty(), "{other:#?}");
    }
}
