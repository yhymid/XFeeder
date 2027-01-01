//! Calendars (`.ics`, RFC 5545): matches and races, concerts, meetings, days
//! off, the end of support of a program.
//!
//! ```text
//! https://ics.example/legia.ics              a post when an event begins
//! https://ics.example/legia.ics#before=1h    an hour before it (30m, 1d; 1d,0: both)
//! https://ics.example/legia.ics#at=07:30     whole days at half past seven (08:00)
//! https://ics.example/legia.ics#new          when an event comes into the calendar
//! ```
//!
//! What a calendar gives depends on the time, not only on what it says: an
//! event is an entry from the moment of its post until it is over. So the
//! answer is read again when it has not changed, and the worker looks at it
//! when the next post is due ([`next`]), not at the end of its interval.
//!
//! Events that come again (`RRULE`) are counted out day by day (`Rule`),
//! without the ones that were called off (`EXDATE`) or moved
//! (`RECURRENCE-ID`). Rules by the hour and by the number of the week are not
//! known: of such an event only the first one is an entry.

mod file;
mod rule;

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use chrono::{DateTime, Days, Local, NaiveDateTime, NaiveTime, TimeDelta, TimeZone, Utc};
use regex::Regex;
use serde_json::{Value, json};

use crate::parsers::Body;
use crate::words::pick;
use crate::zones::Zone;

pub use file::unfolded;
use file::{Calendar, Clock, Event, Moment, read};

/// So many entries a calendar has at once.
const ENTRIES: usize = 300;
/// An event without an end, or a short one, is news for so long.
const FRESH: TimeDelta = TimeDelta::hours(12);
/// The next post is looked for so far ahead.
const AHEAD: TimeDelta = TimeDelta::days(400);

pub fn is_calendar(body: &str) -> bool {
    let start = body.trim_start_matches(['\u{feff}', ' ', '\r', '\n']);
    let start = start.as_bytes().get(..15);
    start.is_some_and(|start| start.eq_ignore_ascii_case(b"BEGIN:VCALENDAR"))
}

pub fn answered(body: &Body) -> bool {
    is_calendar(&body.text)
}

/// `webcal://`: how a page asks a program for calendars to subscribe. It means
/// the same address over HTTPS.
pub fn over_https(url: &str) -> Option<String> {
    let (scheme, rest) = url.split_once("://")?;
    let own = ["webcal", "webcals"];
    let is_own = own.iter().any(|own| scheme.eq_ignore_ascii_case(own));
    is_own.then(|| format!("https://{rest}"))
}

/// Where the file of a calendar is that people share as a page:
/// `calendar.google.com/calendar/embed?src=…` and `…/calendar.html` of
/// Outlook. What somebody wishes (`#before=1h`) goes along.
pub fn address(url: &str) -> Option<String> {
    if let Some(url) = over_https(url) {
        return Some(address(&url).unwrap_or(url));
    }
    let (page, wishes) = url.split_once('#').unwrap_or((url, ""));
    let with_wishes = |file: String| match wishes {
        "" => file,
        wishes => format!("{file}#{wishes}"),
    };
    let parsed = url::Url::parse(page).ok()?;
    let host = parsed.host_str()?;
    if matches!(
        host,
        "outlook.live.com" | "outlook.office.com" | "outlook.office365.com"
    ) {
        let file = page.strip_suffix("/calendar.html")?;
        return Some(with_wishes(format!("{file}/calendar.ics")));
    }
    if !matches!(host, "calendar.google.com" | "www.google.com") || parsed.path().contains("/ical/")
    {
        return None;
    }
    if !parsed.path().starts_with("/calendar") {
        return None;
    }
    // (`cid` has the name in Base64, or the address of another calendar.)
    let mut query = parsed.query_pairs();
    let name = query.find_map(|(key, value)| match key.as_ref() {
        "src" => Some(value.into_owned()),
        "cid" if value.contains("://") || value.contains('@') => Some(value.into_owned()),
        "cid" => String::from_utf8(from_base64(&value)?).ok(),
        _ => None,
    })?;
    if name.contains("://") {
        let other = over_https(&name).unwrap_or(name);
        return Some(with_wishes(other));
    }
    if !name.contains('@') || name.contains(['/', ' ']) {
        return None;
    }
    let name: String = url::form_urlencoded::byte_serialize(name.as_bytes()).collect();
    Some(with_wishes(format!(
        "https://calendar.google.com/calendar/ical/{name}/public/basic.ics"
    )))
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let (mut out, mut bits, mut count) = (Vec::new(), 0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let six = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(six);
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count & 0xff) as u8);
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- what is asked

/// What stands after the `#` of the address.
#[derive(Debug, PartialEq)]
struct Options {
    /// So long before an event its post goes out, the longest time first.
    before: Vec<TimeDelta>,
    /// When the post of an event goes out that has a day and no hour.
    at: NaiveTime,
    new: bool,
}

/// "30m", "2h", "1d", "1w", "45" (minutes).
fn lead(text: &str) -> Option<TimeDelta> {
    let text = text.trim();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    let (number, unit) = text.split_at(end);
    let minutes = match unit.trim() {
        "" | "m" | "min" => 1,
        "h" => 60,
        "d" => 24 * 60,
        "w" => 7 * 24 * 60,
        _ => return None,
    };
    let lead = TimeDelta::minutes(number.parse::<i64>().ok().filter(|n| *n < 100_000)? * minutes);
    (lead <= TimeDelta::days(60)).then_some(lead)
}

/// The wishes of an address, and those that are none.
fn options(url: &str) -> (Options, Vec<&str>) {
    let mut options = Options {
        before: Vec::new(),
        at: NaiveTime::from_hms_opt(8, 0, 0).expect("a time"),
        new: false,
    };
    let mut unknown = Vec::new();
    let wishes = url.split_once('#').map_or("", |(_, wishes)| wishes);
    for wish in wishes.split('&').filter(|wish| !wish.is_empty()) {
        let (name, value) = wish.split_once('=').unwrap_or((wish, ""));
        match name {
            "new" if value.is_empty() => options.new = true,
            "before" => {
                let leads: Option<Vec<_>> = value.split(',').take(10).map(lead).collect();
                match leads {
                    Some(leads) => options.before = leads,
                    None => unknown.push(wish),
                }
            }
            "at" => match NaiveTime::parse_from_str(value, "%H:%M") {
                Ok(at) => options.at = at,
                Err(_) => unknown.push(wish),
            },
            _ => unknown.push(wish),
        }
    }
    if options.before.is_empty() && !options.new {
        options.before.push(TimeDelta::zero());
    }
    options.before.sort_by(|a, b| b.cmp(a));
    options.before.dedup();
    (options, unknown)
}

/// A wish after the `#` of a calendar's address that is not known.
pub fn problem(url: &str) -> Option<String> {
    let place = url.split(['?', '#']).next().unwrap_or(url);
    let place = place.to_ascii_lowercase();
    let is_file = [".ics", ".ical"].iter().any(|end| place.ends_with(end));
    if !is_file && address(url).is_none() {
        return None;
    }
    let (_, unknown) = options(url);
    (!unknown.is_empty()).then(|| {
        format!(
            "\"#{}\" is not known for a calendar: #before=1h (30m, 1d; several with commas), #at=07:30, #new, joined with &",
            unknown.join("&")
        )
    })
}

// ----------------------------------------------------------------- the entries

/// The times of this computer and of the calendar.
struct Here<'a> {
    zone: Option<&'a Zone>,
    /// When the day of an event begins for those who read of it.
    at: NaiveTime,
}

impl Here<'_> {
    fn local(clock: NaiveDateTime) -> DateTime<Utc> {
        let found = Local.from_local_datetime(&clock).earliest();
        // (An hour that the change of the clocks skips.)
        let found = found.or_else(|| {
            Local
                .from_local_datetime(&(clock + TimeDelta::hours(1)))
                .earliest()
        });
        found.map_or_else(|| clock.and_utc(), |at| at.to_utc())
    }

    fn utc(&self, moment: &Moment) -> DateTime<Utc> {
        match &moment.of {
            Clock::Utc => moment.clock.and_utc(),
            Clock::Zone(zone) => zone.utc(moment.clock),
            Clock::Day => Self::local(moment.clock.date().and_time(self.at)),
            Clock::Here => match self.zone {
                Some(zone) => zone.utc(moment.clock),
                None => Self::local(moment.clock),
            },
        }
    }
}

/// An event on one of its days.
struct Time<'a> {
    event: &'a Event,
    start: Moment,
    begins: DateTime<Utc>,
    /// When it is over. Of an event with no end: a while after it began.
    over: DateTime<Utc>,
    /// The last day, or the hour of the end, if it has one.
    until: Option<Moment>,
}

impl<'a> Time<'a> {
    fn of(event: &'a Event, start: Moment, here: &Here) -> Self {
        let begins = here.utc(&start);
        let first = event.start.as_ref().unwrap_or(&start);
        let day = start.of == Clock::Day;
        let lasts = match (&event.end, event.lasts) {
            (Some(end), _) if day => Some(end.clock - first.clock),
            (Some(end), _) => Some(here.utc(end) - here.utc(first)),
            (None, lasts) => lasts,
        };
        let lasts = lasts.filter(|lasts| *lasts > TimeDelta::zero());
        let (over, until) = match lasts {
            Some(lasts) if day => {
                // (The day after the last one is where it ends.)
                let after = start.clock + lasts;
                let last = after - TimeDelta::days(1);
                let several = last.date() > start.clock.date();
                let until = several.then(|| start.with(last.date()));
                (Here::local(after), until)
            }
            None if day => (Here::local(start.clock + TimeDelta::days(1)), None),
            Some(lasts) => {
                let over = begins + lasts;
                let until = Moment {
                    clock: over.naive_utc(),
                    of: Clock::Utc,
                };
                (over, Some(until))
            }
            None => (begins, None),
        };
        Self {
            event,
            start,
            begins,
            over,
            until,
        }
    }
}

impl Calendar {
    /// The events that are not over, each one of a series apart: those of a
    /// series until `to`, and all others.
    fn times(&self, here: &Here, from: DateTime<Utc>, to: DateTime<Utc>) -> Vec<Time<'_>> {
        let moved = self.events.iter().filter_map(|event| {
            let instead = event.instead_of.as_ref()?;
            Some((event.uid.as_str(), here.utc(instead)))
        });
        let moved: HashSet<(&str, DateTime<Utc>)> = moved.collect();
        let mut found = Vec::new();
        for event in &self.events {
            let Some(start) = &event.start else {
                continue;
            };
            let length = Time::of(event, start.clone(), here);
            let length = length.over - length.begins;
            // (A day more on both sides: the days are of the event's place.)
            let day = Days::new(1);
            let first = (from - length).date_naive().checked_sub_days(day);
            let last = to.date_naive().checked_add_days(day);
            let (Some(first), Some(last)) = (first, last) else {
                continue;
            };
            let mut starts: Vec<Moment> =
                match event.rule.as_ref().filter(|_| event.instead_of.is_none()) {
                    Some(rule) => {
                        let until = rule.until.as_ref();
                        let days = rule.days(start.clock.date(), first, last);
                        let days = days.into_iter().map(|day| start.with(day));
                        days.filter(|start| until.is_none_or(|until| !is_after(start, until, here)))
                            .collect()
                    }
                    None => vec![start.clone()],
                };
            starts.extend(event.also.iter().cloned());
            let off: HashSet<_> = event.not.iter().map(|moment| here.utc(moment)).collect();
            let days_off: HashSet<_> = event
                .not
                .iter()
                .filter(|moment| moment.of == Clock::Day)
                .map(|moment| moment.clock.date())
                .collect();
            for start in starts {
                let time = Time::of(event, start, here);
                let is_moved = || moved.contains(&(event.uid.as_str(), time.begins));
                let called_off = off.contains(&time.begins)
                    || days_off.contains(&time.start.clock.date())
                    || event.instead_of.is_none() && !moved.is_empty() && is_moved();
                if !called_off && time.over.max(time.begins + FRESH) >= from {
                    found.push(time);
                }
            }
        }
        found
    }
}

/// Whether a day of a series comes after its end.
fn is_after(start: &Moment, until: &Moment, here: &Here) -> bool {
    match until.of {
        Clock::Day => start.clock.date() > until.clock.date(),
        _ if start.of == Clock::Day => start.clock.date() > until.clock.date(),
        _ => here.utc(start) > here.utc(until),
    }
}

/// An event, and when it begins or its post is due (ms).
#[derive(Clone, Debug, PartialEq)]
pub struct Next {
    pub at: i64,
    pub title: String,
}

/// What lies ahead in a calendar, as its last answer had it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ahead {
    /// As the calendar calls itself: "Ekstraklasa".
    pub name: String,
    post: Option<Next>,
    /// The next ones of its events, three at most.
    pub events: Vec<Next>,
}

static AHEAD_OF: LazyLock<Mutex<HashMap<String, Ahead>>> = LazyLock::new(Mutex::default);

/// The next post of the calendar at this address.
pub fn next(url: &str) -> Option<Next> {
    AHEAD_OF.lock().expect("lock").get(url)?.post.clone()
}

/// What is known of the calendar at this address. `None`: it is none.
pub fn ahead(url: &str) -> Option<Ahead> {
    AHEAD_OF.lock().expect("lock").get(url).cloned()
}

/// When to look at this calendar for its next post (ms), a second after it is
/// due.
pub fn due(url: &str, now: u64) -> Option<u64> {
    let next = u64::try_from(next(url)?.at).ok()? + 1_000;
    (next > now).then_some(next)
}

/// "2027-02-12 20:30", by the clock of this computer.
pub fn local(at: i64) -> String {
    let at = DateTime::from_timestamp_millis(at).unwrap_or_default();
    at.with_timezone(&Local)
        .format("%Y-%m-%d %H:%M")
        .to_string()
}

/// Whether the last answer from this address was a calendar.
pub fn is_known(url: &str) -> bool {
    AHEAD_OF.lock().expect("lock").contains_key(url)
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !answered(body) {
        return Vec::new();
    }
    let (entries, ahead) = entries(url, &body.text, Utc::now());
    let mut known = AHEAD_OF.lock().expect("lock");
    known.insert(url.to_string(), ahead);
    entries
}

/// An event whose name is another one now is the same event: "Legia - Lech"
/// becomes "Legia - Lech (2-1)" after the match.
pub fn since(before: &[Value], mut items: Vec<Value>, _now: &str) -> Vec<Value> {
    let numbers = before.iter().filter_map(|entry| {
        let number = entry["event"].as_str()?;
        Some((number, entry))
    });
    let numbers: HashMap<&str, &Value> = numbers.collect();
    for item in &mut items {
        let number = item["event"].as_str();
        if let Some(last) = number.and_then(|number| numbers.get(number)) {
            for field in ["guid", "identityKey"] {
                item[field] = last[field].clone();
            }
        }
    }
    items
}

/// Which calendar an entry is from. Not by its whole address, which can be a
/// secret of its owner ("…/private-0a1b2c/basic.ics").
fn place(url: &str) -> String {
    use sha2::Digest as _;
    let url = url.split('#').next().unwrap_or(url);
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let hash = hex::encode(sha2::Sha256::digest(path.as_bytes()));
    format!("{host}/{}", &hash[..8])
}

fn entries(url: &str, text: &str, now: DateTime<Utc>) -> (Vec<Value>, Ahead) {
    let (options, _) = options(url);
    let calendar = read(text, now);
    let here = Here {
        zone: calendar.here.as_deref(),
        at: options.at,
    };
    let place = &place(url);
    let mut posts: Vec<(DateTime<Utc>, Value)> = Vec::new();
    let mut next: Option<Next> = None;
    let longest = options.before.first().copied().unwrap_or_default();
    let mut times = calendar.times(&here, now, now + longest + AHEAD);
    times.sort_by_key(|time| time.begins);
    let ahead = times.iter().filter(|time| time.begins > now);
    let first = ahead.clone().filter(|time| !time.event.cancelled).take(3);
    let events = first.map(|time| Next {
        at: time.begins.timestamp_millis(),
        title: title(&calendar, time.event),
    });
    let events = events.collect();
    if !options.before.is_empty() {
        for time in times.iter().filter(|time| !time.event.cancelled) {
            let due = |lead: &TimeDelta| time.begins - *lead;
            let coming = options.before.iter().map(due).filter(|at| *at > now).min();
            if let Some(at) = coming.map(|at| at.timestamp_millis())
                && next.as_ref().is_none_or(|next| at < next.at)
            {
                let title = title(&calendar, time.event);
                next = Some(Next { at, title });
            }
            // Of several posts only the last one that is due: after a day off
            // nobody wants to be told "tomorrow" and "in an hour" at once.
            let Some(lead) = options.before.iter().rfind(|lead| due(lead) <= now) else {
                continue;
            };
            let over = match *lead > TimeDelta::zero() {
                true => time.begins,
                false => time.over.max(time.begins + FRESH.min(time.fresh())),
            };
            if now < over {
                posts.push((
                    due(lead),
                    entry(&calendar, time, place, Said::Before(*lead)),
                ));
            }
        }
    }
    if options.new {
        let mut series = HashSet::new();
        for time in ahead {
            // (Of a series only the next one.)
            if time.event.rule.is_some() && !series.insert(std::ptr::from_ref(time.event)) {
                continue;
            }
            posts.push((time.begins, entry(&calendar, time, place, Said::New)));
        }
        // Those that come next are the ones that count.
        posts.truncate(ENTRIES * 4);
    }
    posts.sort_by_key(|(at, _)| std::cmp::Reverse(*at));
    if !options.new {
        posts.truncate(ENTRIES);
    }
    let mut seen = HashSet::new();
    let entries = posts.into_iter().map(|(_, entry)| entry);
    let entries = entries.filter(|entry| seen.insert(entry["guid"].to_string()));
    let ahead = Ahead {
        name: calendar.name.clone(),
        post: next,
        events,
    };
    (entries.collect(), ahead)
}

impl Time<'_> {
    /// For how long after its beginning an event is news.
    fn fresh(&self) -> TimeDelta {
        match self.start.of {
            // (Until the end of its last day.)
            Clock::Day => TimeDelta::zero(),
            _ => FRESH,
        }
    }
}

enum Said {
    Before(TimeDelta),
    New,
}

fn name(event: &Event) -> String {
    let words: Vec<&str> = event.summary.split_whitespace().collect();
    match words.is_empty() {
        true => pick("An event without a name", "Wydarzenie bez nazwy").to_string(),
        false => words.join(" "),
    }
}

/// The name of an event; of one that is only a version whose it is: "KDE
/// Plasma Release Schedule: 6.8.5".
fn title(calendar: &Calendar, event: &Event) -> String {
    static VERSION: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^v?[0-9]+(?:\.[0-9]+)+(?:\s|$)").expect("static regex"));
    let name = name(event);
    match VERSION.is_match(&name) && !calendar.name.is_empty() {
        true => format!("{}: {name}", calendar.name),
        false => name,
    }
}

/// The first address in a text.
fn link_in(text: &str) -> Option<&str> {
    static ADDRESS: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r#"https?://[^\s<>"\\]+"#).expect("static regex"));
    let found = ADDRESS.find(text)?.as_str();
    Some(found.trim_end_matches(['.', ',', ')', ';']))
}

/// The text of an event as HTML: some programs write it so, most have lines.
fn html(text: &str) -> String {
    static TAGS: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        ["br|div|html|li|ol|p|ul", "a|b|em|i|span|strong|u"].map(|names| {
            Regex::new(&format!(r"(?i)</?(?:{names})(?:\s[^>]*)?/?>")).expect("static regex")
        })
    });
    if TAGS[0].is_match(text) {
        return text.replace('\n', " ");
    }
    if TAGS[1].is_match(text) {
        return text.replace('\n', "<br>");
    }
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;").replace('\n', "<br>")
}

fn entry(calendar: &Calendar, time: &Time, place: &str, said: Said) -> Value {
    let event = time.event;
    let day = time.start.of == Clock::Day;
    let when = |moment: &Moment, at: DateTime<Utc>| match day {
        // (Noon: the same day nearly everywhere.)
        true => format!("{}T12:00:00.000Z", moment.clock.date()),
        false => crate::text::iso(at),
    };
    let starts = when(&time.start, time.begins);
    let until = time.until.as_ref().map(|until| when(until, time.over));
    let (name, full) = (name(event), title(calendar, event));
    let of_day = match day {
        true => time.start.clock.date().to_string(),
        false => time.begins.format("%Y-%m-%dT%H:%MZ").to_string(),
    };
    let words = match crate::once::words(&name) {
        // (Of a full moon there may be only its picture.)
        words if words.is_empty() => name.clone(),
        words => words,
    };
    let (when, sign, title) = match said {
        Said::Before(lead) if lead.is_zero() => (of_day, "🔔", full),
        Said::Before(lead) => (format!("{of_day} -{}m", lead.num_minutes()), "🔔", full),
        Said::New => {
            let first = event.start.as_ref().filter(|_| event.rule.is_some());
            let of = first.map_or(of_day, |first| format!("series {}", first.clock.date()));
            match event.cancelled {
                true => (
                    format!("cancelled {of}"),
                    "🚫",
                    format!("{}: {full}", pick("Cancelled", "Odwołane")),
                ),
                false => (format!("new {of}"), "🗓️", full),
            }
        }
    };
    // By its name: some programs give their events other numbers in every
    // answer (endoflife.date). The number helps when the name changes (`since`).
    let key = format!("{place}#{when} {words}");
    let number = match event.uid.as_str() {
        "" => Value::Null,
        uid => json!(format!("{when} {uid}")),
    };
    let mut text = String::new();
    if !event.place.is_empty() {
        let place = event.place.replace('\n', ", ");
        text = format!("<p>📍 {}</p>", html(&place));
    }
    if !event.about.is_empty() {
        text += &format!("<p>{}</p>", html(&event.about));
    }
    let own = Some(event.link.as_str()).filter(|link| link.starts_with("http"));
    let link = own.or_else(|| link_in(&event.place).or_else(|| link_in(&event.about)));
    let some = |text: &str| match text.is_empty() {
        true => Value::Null,
        false => json!(text),
    };
    let who = match event.who.is_empty() {
        true => &calendar.name,
        false => &event.who,
    };
    let mut entry = json!({
        "title": title,
        "link": link,
        "guid": key,
        "identityKey": key,
        "contentSnippet": crate::parsers::snippet(&text, 500),
        "isoDate": null,
        "enclosure": some(&event.picture),
        "author": some(who),
        "categories": event.categories,
        "sign": sign,
        "offer": { "status": "When", "starts": starts, "until": until, "day": day },
        "event": number,
    });
    let text = crate::parsers::rich(&text);
    if !text.is_empty() {
        entry["contentText"] = json!(text);
    }
    entry
}

#[cfg(test)]
mod tests;
