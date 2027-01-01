//! What an `.ics` file says (RFC 5545), as programs write it: lines that are
//! folded, texts with signs in front of signs, times of a zone that the file
//! explains itself, or nobody does.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use chrono::{DateTime, Datelike, Days, NaiveDate, NaiveDateTime, NaiveTime, TimeDelta, Utc};

use super::rule::Rule;
use crate::zones::{Change, Summer, Zone};

/// So many events of a file are read.
const EVENTS: usize = 20_000;

/// The bytes of a calendar with its lines in one piece. Some programs fold
/// them in the middle of a letter, which is two letters that do not exist
/// until they are together again.
pub fn unfolded(bytes: &[u8]) -> Option<Vec<u8>> {
    let begins = bytes.get(..15)?;
    if !begins.eq_ignore_ascii_case(b"BEGIN:VCALENDAR") {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut rest = bytes;
    while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
        let line = &rest[..end];
        if matches!(rest.get(end + 1), Some(b' ' | b'\t')) {
            out.extend_from_slice(line.strip_suffix(b"\r").unwrap_or(line));
            rest = &rest[end + 2..];
        } else {
            out.extend_from_slice(&rest[..=end]);
            rest = &rest[end + 1..];
        }
    }
    out.extend_from_slice(rest);
    Some(out)
}

/// A line of the file: its name, what is said about its value, the value.
pub(super) struct Line<'a> {
    pub(super) name: &'a str,
    pub(super) about: Vec<(&'a str, &'a str)>,
    pub(super) value: &'a str,
}

impl<'a> Line<'a> {
    fn of(line: &'a str) -> Option<Self> {
        // (A name in quotes may have a colon or a semicolon.)
        let mut quoted = false;
        let mut parts = Vec::new();
        let mut from = 0;
        for (at, byte) in line.bytes().enumerate() {
            match byte {
                b'"' => quoted = !quoted,
                b';' if !quoted => {
                    parts.push(&line[from..at]);
                    from = at + 1;
                }
                b':' if !quoted => {
                    parts.push(&line[from..at]);
                    let mut parts = parts.into_iter();
                    return Some(Self {
                        name: parts.next()?.trim(),
                        about: parts.filter_map(|part| part.split_once('=')).collect(),
                        value: line[at + 1..].trim_end(),
                    });
                }
                _ => {}
            }
        }
        None
    }

    fn is(&self, name: &str) -> bool {
        self.name.eq_ignore_ascii_case(name)
    }

    fn about(&self, name: &str) -> Option<&'a str> {
        let mut about = self.about.iter();
        let found = about.find(|(known, _)| known.eq_ignore_ascii_case(name));
        found.map(|(_, value)| value.trim_matches('"'))
    }
}

/// The lines of the file: one that begins with a space goes on with the one
/// before it.
fn lines(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for line in text.split('\n') {
        let line = line.strip_suffix('\r').unwrap_or(line);
        match (line.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(line.to_string()),
        }
    }
    lines
}

/// A text as it is meant: `\n`, `\,`, `\;`, `\\`.
pub(super) fn plain(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(c @ (',' | ';' | '\\' | ':' | '"')) => out.push(c),
                Some(c) => out.extend(['\\', c]),
                None => {}
            },
            c => out.push(c),
        }
    }
    out.trim().to_string()
}

/// A list of texts with commas between them.
pub(super) fn several(value: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut escaped = false;
    for c in value.chars() {
        if c == ',' && !escaped {
            parts.push(String::new());
            continue;
        }
        escaped = c == '\\' && !escaped;
        parts.last_mut().expect("one").push(c);
    }
    let parts = parts.iter().map(|part| plain(part));
    parts.filter(|part| !part.is_empty()).collect()
}

/// A time as the calendar gives it.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Moment {
    pub(super) clock: NaiveDateTime,
    pub(super) of: Clock,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Clock {
    /// A day and no hour.
    Day,
    Utc,
    Zone(Arc<Zone>),
    /// Of the calendar's place, or of this computer's.
    Here,
}

/// "20270212", "20270212T203000", "20270212T193000Z".
fn clock(value: &str) -> Option<(NaiveDateTime, bool, bool)> {
    let value = value.trim();
    // (Some programs write the other form, "2027-02-12T20:30:00".)
    let plain: String = value.chars().filter(|c| !matches!(c, '-' | ':')).collect();
    let (plain, utc) = match plain.strip_suffix(['Z', 'z']) {
        Some(plain) => (plain, true),
        None => (plain.as_str(), false),
    };
    let (day, time) = plain.split_once(['T', 't', ' ']).unwrap_or((plain, ""));
    if day.len() != 8 || !day.is_ascii() {
        return None;
    }
    let day = NaiveDate::parse_from_str(day, "%Y%m%d").ok()?;
    // (Nobody's event, and the arithmetic has room on both sides.)
    if !(1900..=2200).contains(&day.year()) {
        return None;
    }
    if time.is_empty() {
        return Some((day.and_time(NaiveTime::MIN), true, false));
    }
    let time = time.get(..6).or_else(|| time.get(..4))?;
    let time = match time.len() {
        6 => NaiveTime::parse_from_str(time, "%H%M%S"),
        _ => NaiveTime::parse_from_str(time, "%H%M"),
    };
    Some((day.and_time(time.ok()?), false, utc))
}

/// "P1DT2H30M", "-PT15M", "P2W".
fn duration(value: &str) -> Option<TimeDelta> {
    let (sign, rest) = match value.trim().strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.trim().trim_start_matches('+')),
    };
    let mut total = 0i64;
    let mut number = String::new();
    for c in rest.strip_prefix('P')?.chars() {
        let unit = match c {
            '0'..='9' => {
                number.push(c);
                continue;
            }
            'T' => continue,
            'W' => 7 * 86_400,
            'D' => 86_400,
            'H' => 3_600,
            'M' => 60,
            'S' => 1,
            _ => return None,
        };
        let count: i64 = number.parse().ok().filter(|n| *n < 1_000_000)?;
        total += count * unit;
        number.clear();
    }
    Some(TimeDelta::seconds(sign * total))
}

/// The zones of the file, by the names it gives them.
pub(super) type Zones = HashMap<String, Option<Arc<Zone>>>;

impl Moment {
    pub(super) fn of(line: &Line, value: &str, zones: &Zones) -> Option<Self> {
        let (clock, day, utc) = clock(value)?;
        let of = match line.about("TZID") {
            _ if day => Clock::Day,
            _ if utc => Clock::Utc,
            Some(name) => {
                let zone = Zone::named(name).or_else(|| zones.get(name).cloned().flatten());
                zone.map_or(Clock::Here, Clock::Zone)
            }
            None => Clock::Here,
        };
        Some(Self { clock, of })
    }

    fn list(line: &Line, zones: &Zones) -> Vec<Self> {
        // ("…/PT1H": a time and how long it takes.)
        let values = line.value.split(',').map(|value| value.split('/').next());
        let found = values.map(|value| Self::of(line, value?, zones));
        found.take(2_000).flatten().collect()
    }

    pub(super) fn with(&self, day: NaiveDate) -> Self {
        Self {
            clock: day.and_time(self.clock.time()),
            of: self.of.clone(),
        }
    }
}

/// What a calendar calls its zone by its own rules (`VTIMEZONE`): the last
/// winter and the last summer in it.
#[derive(Default)]
struct Rules {
    name: String,
    /// Winter or summer, when it came first, the offset, the rule.
    times: Vec<(bool, NaiveDateTime, i32, String)>,
}

impl Rules {
    fn zone(&self, now: NaiveDateTime) -> Option<Zone> {
        let last = |summer: bool| {
            let times = self.times.iter().filter(|(of, ..)| *of == summer);
            times.max_by_key(|(_, from, ..)| *from)
        };
        let Some((_, _, standard, _)) = last(false) else {
            let (_, _, offset, _) = last(true)?;
            return Some(Zone {
                standard: *offset,
                summer: None,
            });
        };
        let winter = last(false).and_then(|time| Self::change(time, now));
        let summer = last(true).and_then(|time| Some((time.2, Self::change(time, now)?)));
        Some(Zone {
            standard: *standard,
            summer: summer
                .zip(winter)
                .map(|((offset, from), to)| Summer { offset, from, to }),
        })
    }

    /// When such a time begins every year. `None`: it does not any more.
    fn change(time: &(bool, NaiveDateTime, i32, String), now: NaiveDateTime) -> Option<Change> {
        let (_, from, _, rule) = time;
        let rule = Rule::of(rule, &Zones::new());
        if let Some(rule) = &rule
            && let Some(until) = &rule.until
            && until.clock < now
        {
            return None;
        }
        let day = from.date();
        let week = match day.checked_add_days(Days::new(7)) {
            Some(next) if next.month() != day.month() => 5,
            _ => (day.day() - 1) / 7 + 1,
        };
        let told = rule.as_ref().and_then(|rule| rule.by_day.first());
        let (week, weekday) = match told {
            Some((-1, weekday)) => (5, *weekday),
            Some((week @ 1..=4, weekday)) => (week.unsigned_abs(), *weekday),
            _ => (week, day.weekday()),
        };
        let month = rule.and_then(|rule| rule.months.first().copied());
        Some(Change {
            month: month.unwrap_or(day.month()),
            week,
            weekday,
            time: i32::try_from((from.time() - NaiveTime::MIN).num_seconds()).ok()?,
        })
    }
}

/// "+0100", "-053000".
fn offset(value: &str) -> Option<i32> {
    let value = value.trim();
    let sign = if value.starts_with('-') { -1 } else { 1 };
    let digits = value.trim_start_matches(['+', '-']);
    if !matches!(digits.len(), 4 | 6) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let part = |at: usize| -> i32 {
        digits
            .get(at..at + 2)
            .map_or(0, |two| two.parse().unwrap_or(0))
    };
    Some(sign * (part(0) * 3600 + part(2) * 60 + part(4)))
}

#[derive(Default)]
pub(super) struct Event {
    pub(super) uid: String,
    pub(super) summary: String,
    pub(super) about: String,
    pub(super) place: String,
    pub(super) link: String,
    pub(super) who: String,
    pub(super) picture: String,
    pub(super) categories: Vec<String>,
    pub(super) start: Option<Moment>,
    pub(super) end: Option<Moment>,
    pub(super) lasts: Option<TimeDelta>,
    pub(super) rule: Option<Rule>,
    /// More times (`RDATE`), and those that are called off (`EXDATE`).
    pub(super) also: Vec<Moment>,
    pub(super) not: Vec<Moment>,
    /// It is one of a series, moved or changed (`RECURRENCE-ID`).
    pub(super) instead_of: Option<Moment>,
    pub(super) cancelled: bool,
    /// From midnight to midnight, and no hours are meant (Outlook).
    pub(super) whole_days: bool,
}

pub(super) struct Calendar {
    pub(super) name: String,
    /// Where its people are, for times without a zone.
    pub(super) here: Option<Arc<Zone>>,
    pub(super) events: Vec<Event>,
}

pub(super) fn read(text: &str, now: DateTime<Utc>) -> Calendar {
    let lines = lines(text);
    let mut calendar = Calendar {
        name: String::new(),
        here: None,
        events: Vec::new(),
    };
    // The zones may stand below the events.
    let mut zones = Zones::new();
    let mut rules: Option<Rules> = None;
    let mut time: Option<(bool, NaiveDateTime, i32, String)> = None;
    for line in lines.iter().filter_map(|line| Line::of(line)) {
        let what = line.value.trim();
        if line.is("BEGIN") && what.eq_ignore_ascii_case("VTIMEZONE") {
            rules = Some(Rules::default());
        } else if let Some(known) = &mut rules {
            if line.is("END") && what.eq_ignore_ascii_case("VTIMEZONE") {
                let zone = known.zone(now.naive_utc()).map(Arc::new);
                zones.insert(std::mem::take(&mut known.name), zone);
                rules = None;
            } else if line.is("TZID") {
                known.name = what.trim_matches('"').to_string();
            } else if line.is("BEGIN") {
                let summer = what.eq_ignore_ascii_case("DAYLIGHT");
                time = Some((summer, NaiveDateTime::MIN, 0, String::new()));
            } else if line.is("END") {
                known.times.extend(time.take());
            } else if let Some(time) = &mut time {
                if line.is("DTSTART") {
                    time.1 = clock(what).map_or(NaiveDateTime::MIN, |(clock, ..)| clock);
                } else if line.is("TZOFFSETTO") {
                    time.2 = offset(what).unwrap_or(0);
                } else if line.is("RRULE") {
                    time.3 = what.to_string();
                }
            }
        }
    }
    let mut event: Option<Event> = None;
    // What stands in an event or beside it: its alarms, a journal, tasks.
    let mut inside: Vec<&str> = Vec::new();
    for line in &lines {
        let Some(line) = Line::of(line) else {
            continue;
        };
        if line.is("BEGIN") {
            let what = line.value.trim();
            if inside.is_empty() && event.is_none() && what.eq_ignore_ascii_case("VEVENT") {
                event = Some(Event::default());
            } else if !what.eq_ignore_ascii_case("VCALENDAR") {
                inside.push(what);
            }
            continue;
        }
        if line.is("END") {
            if inside.pop().is_none()
                && let Some(mut event) = event.take()
                && event.start.is_some()
            {
                if crate::text::tidy() {
                    event.about = without_address(&event.about).to_string();
                }
                if event.whole_days {
                    let times = [&mut event.start, &mut event.end, &mut event.instead_of];
                    times
                        .into_iter()
                        .flatten()
                        .for_each(|moment| moment.of = Clock::Day);
                }
                calendar.events.push(event);
                if calendar.events.len() >= EVENTS {
                    break;
                }
            }
            continue;
        }
        if !inside.is_empty() {
            continue;
        }
        let Some(event) = &mut event else {
            if (line.is("X-WR-CALNAME") || line.is("NAME")) && calendar.name.is_empty() {
                calendar.name = plain(line.value);
            } else if line.is("X-WR-TIMEZONE") {
                calendar.here = Zone::named(line.value);
            }
            continue;
        };
        event.add(&line, &zones);
    }
    without_refrain(&mut calendar.events);
    calendar
}

/// Where the organiser lives and his telephone are no news: the ski federation
/// ends each event with ten lines of them.
fn without_address(about: &str) -> &str {
    const HEADINGS: [&str; 5] = [
        "Organisation",
        "Organization",
        "Organiser",
        "Organizer",
        "Contact",
    ];
    let mut at = 0;
    for line in about.split_inclusive('\n') {
        let heading = line.trim().strip_suffix(':').unwrap_or("").trim();
        let rest = &about[at + line.len()..];
        if HEADINGS
            .iter()
            .any(|known| known.eq_ignore_ascii_case(heading))
            && ["Phone:", "Tel:", "Tel.", "E-mail:", "Email:"]
                .iter()
                .any(|word| rest.contains(word))
        {
            return about[..at].trim_end();
        }
        at += line.len();
    }
    about
}

/// A line that nearly all events have is about the calendar ("Calendar not up
/// to date? Check …" in each of 2,236 matches), or it says where they meet.
fn without_refrain(events: &mut [Event]) {
    const PLACES: [&str; 11] = [
        "zoom.us",
        "meet.google",
        "teams.microsoft",
        "teams.live",
        "webex",
        "whereby",
        "jitsi",
        "discord",
        "twitch.tv",
        "youtube.com",
        "youtu.be",
    ];
    let texts = || events.iter().filter(|event| !event.about.is_empty());
    let all = texts().count();
    if all < 10 || !crate::text::tidy() {
        return;
    }
    let mut times: HashMap<&str, usize> = HashMap::new();
    for event in texts() {
        let lines: HashSet<&str> = event.about.lines().map(str::trim).collect();
        for line in lines.into_iter().filter(|line| !line.is_empty()) {
            *times.entry(line).or_default() += 1;
        }
    }
    let common = times.into_iter().filter(|(line, times)| {
        times * 5 >= all * 4 && !PLACES.iter().any(|place| line.contains(place))
    });
    let common: HashSet<String> = common.map(|(line, _)| line.to_string()).collect();
    if common.is_empty() {
        return;
    }
    for event in events {
        let lines = event.about.lines();
        let own: Vec<&str> = lines.filter(|line| !common.contains(line.trim())).collect();
        event.about = own.join("\n").trim().to_string();
    }
}

impl Event {
    fn add(&mut self, line: &Line, zones: &Zones) {
        let moment = || Moment::of(line, line.value, zones);
        let image = |line: &Line| {
            let kind = line.about("FMTTYPE").unwrap_or("");
            kind.starts_with("image/") || line.is("IMAGE") && kind.is_empty()
        };
        match line.name.to_ascii_uppercase().as_str() {
            "UID" => self.uid = line.value.trim().to_string(),
            "SUMMARY" => self.summary = plain(line.value),
            "DESCRIPTION" if self.about.is_empty() => self.about = plain(line.value),
            // (The same as HTML, of Outlook and others.)
            "X-ALT-DESC" if line.about("FMTTYPE") == Some("text/html") => {
                self.about = plain(line.value);
            }
            "LOCATION" => self.place = plain(line.value),
            "URL" => self.link = line.value.trim().to_string(),
            "ORGANIZER" => {
                let name = line.about("CN").map(str::trim).unwrap_or("");
                if !name.contains('@') {
                    self.who = plain(name);
                }
            }
            "ATTACH" | "IMAGE" if image(line) && line.value.starts_with("http") => {
                self.picture = line.value.trim().to_string();
            }
            "CATEGORIES" => self.categories.extend(several(line.value)),
            "DTSTART" => self.start = moment(),
            "DTEND" => self.end = moment(),
            "DURATION" => self.lasts = duration(line.value),
            "RRULE" => self.rule = Rule::of(line.value, zones),
            "RDATE" => self.also.extend(Moment::list(line, zones)),
            "EXDATE" => self.not.extend(Moment::list(line, zones)),
            "RECURRENCE-ID" => self.instead_of = moment(),
            "STATUS" => self.cancelled = line.value.trim().eq_ignore_ascii_case("CANCELLED"),
            "X-MICROSOFT-CDO-ALLDAYEVENT" => {
                self.whole_days = line.value.trim().eq_ignore_ascii_case("TRUE");
            }
            _ => {}
        }
    }
}
