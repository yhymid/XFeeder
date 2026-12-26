//! What is wrong with the worker and its feeds, as a source of its own:
//! `xfeeder://problems` in the `RSS` of a channel.
//!
//! A worker that nobody watches says such things in its log and on the
//! dashboard, where nobody looks. In a channel they come as posts:
//!
//! - a feed that has not answered for a day (`xfeeder://problems?hours=6`),
//!   with the reason, and that it answers again;
//! - an address that leads to no feed;
//! - a feed that answers, but has had nothing new for much longer than it used
//!   to (sites leave a feed behind when they move);
//! - a channel whose webhook, thread or chat is gone;
//! - a `config.json` that cannot be read (the last one goes on), and what in
//!   it does nothing;
//! - a feed at which XFeeder itself stopped.
//!
//! Nobody is asked anything for it. The list of the last check says what is
//! known already ([`since`]): each thing is one post, and its end another.

use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use chrono::{DateTime, Duration, Utc};
use serde_json::{Value, json};
use url::Url;

use crate::config::Config;
use crate::diag::{sanitize_text, sanitize_url};
use crate::js::{self, get};
use crate::state::StateStore;
use crate::words::pick;

const ADDRESS: &str = "xfeeder://problems";
/// A feed that is away for less than this is none to write about.
const HOURS: i64 = 24;
/// So long the end of something stays on the list.
const KEPT_DAYS: i64 = 14;
/// Silence of less than this is none, and neither is one of less than eight
/// times what used to pass between two entries.
const QUIET_DAYS: i64 = 45;
/// The entries of all feeds are read for it: not at every check.
const QUIET_AGAIN: Duration = Duration::hours(6);
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

pub fn is_url(url: &str) -> bool {
    let address = url.trim().split(['?', '#']).next().unwrap_or("");
    address.trim_end_matches('/').eq_ignore_ascii_case(ADDRESS)
}

fn hours(url: &str) -> i64 {
    let said = url.split_once("hours=").map_or("", |(_, said)| said);
    let end = said.find(|c: char| !c.is_ascii_digit());
    let said = said[..end.unwrap_or(said.len())].parse().ok();
    said.filter(|hours| (1..=24 * 365).contains(hours))
        .unwrap_or(HOURS)
}

/// What no file says: noted by those who came across it.
#[derive(Default)]
struct Noted {
    /// Why `config.json` cannot be read.
    broken: Option<String>,
    /// What in it does nothing.
    config: Vec<String>,
    /// How the last post of a channel to a destination went since the start:
    /// what was answered instead of taking it.
    posts: BTreeMap<String, Option<String>>,
}

static NOTED: Mutex<Noted> = Mutex::new(Noted {
    broken: None,
    config: Vec::new(),
    posts: BTreeMap::new(),
});

fn noted() -> MutexGuard<'static, Noted> {
    NOTED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `config.json` was read (`None`), or could not be.
pub fn config_broken(error: Option<&str>) {
    noted().broken = error.map(sanitize_text);
}

pub fn config_problems(found: &[String]) {
    noted().config = found.to_vec();
}

fn destination(channel: &str, target: &str) -> String {
    format!("{channel} ({target})")
}

/// A destination took a post (`None`), or is gone.
pub fn posted(channel: &str, target: &str, refused: Option<&str>) {
    let refused = refused.map(sanitize_text);
    let name = destination(channel, target);
    let mut noted = noted();
    if noted.posts.get(&name) != Some(&refused) {
        noted.posts.insert(name, refused);
    }
}

/// The destinations that are gone, for the dashboard: what was answered, by
/// channel and `webhook`, `telegram` and the others.
pub fn refused() -> Value {
    let noted = noted();
    let mut all = json!({});
    for (name, answer) in &noted.posts {
        let Some((channel, target)) = name.rsplit_once(" (") else {
            continue;
        };
        if let Some(answer) = answer {
            all[channel][target.trim_end_matches(')')] = json!(answer);
        }
    }
    all
}

/// One thing that is wrong, before it is an entry.
#[derive(Default)]
struct Trouble {
    /// What it is, the same at every check.
    key: String,
    title: String,
    /// Paragraphs of HTML.
    text: Vec<String>,
    link: Value,
    since: Option<DateTime<Utc>>,
    category: &'static str,
    /// What the post says when it is over; empty: nothing.
    over: String,
}

/// What a check finds, by the keys of [`Trouble`].
#[derive(Default)]
struct Found {
    wrong: Vec<Trouble>,
    fine: HashSet<String>,
    /// Nothing is known of these now (no post since the start).
    open: HashSet<String>,
}

/// "example.com/blog/feed.xml", cut when it is long.
fn place(url: &str) -> String {
    let url = sanitize_url(url);
    let plain = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
    let plain = plain.strip_prefix("www.").unwrap_or(plain);
    let plain = plain.trim_end_matches('/');
    match plain.chars().count() > 70 {
        true => format!("{}…", plain.chars().take(69).collect::<String>()),
        false => plain.to_string(),
    }
}

/// What a feed is called in a title: "wasapiku (youtube.com)" where its
/// address has only a number, otherwise the address.
fn name(feed: &str, state: &StateStore) -> String {
    let host = |url: Url| Some(url.host_str()?.trim_start_matches("www.").to_string());
    let whose = crate::subject::of_feed(feed, &state.feed_items(feed));
    let named = whose.zip(Url::parse(feed).ok().and_then(host));
    named.map_or_else(|| place(feed), |(name, host)| format!("{name} ({host})"))
}

/// Why a feed does not answer, in words, for the dashboard, whose reader may
/// have another language than the posts.
pub fn why(problem: &str, say: impl Fn(&'static str, &'static str) -> &'static str) -> String {
    reason(problem, say).0
}

/// Why a feed does not answer, in words, and what helps.
fn reason(
    problem: &str,
    pick: impl Fn(&'static str, &'static str) -> &'static str,
) -> (String, &'static str) {
    let status = problem.split_once("status code ").map(|(_, code)| code);
    let status = status.and_then(|code| code.get(..3));
    let status = status.filter(|code| code.bytes().all(|b| b.is_ascii_digit()));
    let status = status.unwrap_or("");
    let has = |words: &[&str]| words.iter().any(|word| problem.contains(word));
    let patience = pick(
        "XFeeder goes on trying, and says when it is back.",
        "XFeeder próbuje dalej i napisze, gdy wróci.",
    );
    let look = pick(
        "The site may have moved it: put the address of the site itself in RSS, and XFeeder looks for its feed.",
        "Strona mogła go przenieść: wpisz w RSS adres samej strony, a XFeeder poszuka jej feedu.",
    );
    let (said, helps) = match status {
        "404" | "410" => (
            pick(
                "there is nothing at this address",
                "pod tym adresem nic nie ma",
            ),
            look,
        ),
        "401" | "402" | "403" | "451" => (
            pick(
                "the site does not let it be read",
                "strona nie pozwala go czytać",
            ),
            "",
        ),
        "429" => (
            pick("asked too often", "zbyt częste pytania"),
            pick(
                "A longer TimeChecker of the channel helps.",
                "Pomaga dłuższy TimeChecker kanału.",
            ),
        ),
        "" if has(&["ENOTFOUND"]) => (
            pick("there is no such domain", "nie ma takiej domeny"),
            look,
        ),
        "" if has(&["timeout", "timed out", "ECONN", "ERR_NETWORK"]) => (
            pick("the server does not answer", "serwer nie odpowiada"),
            patience,
        ),
        "" if has(&["ANTIBOT", "CHALLENGE", "Challenge", "BLOCKED_PAGE"]) => (
            pick(
                "a test for robots stands before it",
                "stoi przed nim test na robota",
            ),
            "",
        ),
        "" => return (js::prefix16(&sanitize_text(problem), 200).to_string(), ""),
        _ => (
            pick("a fault of the site", "błąd po stronie serwisu"),
            patience,
        ),
    };
    match status {
        "" => (said.to_string(), helps),
        status => (format!("{status}, {said}"), helps),
    }
}

fn html(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;")
}

fn line(name: &str, said: &str) -> String {
    format!("**{name}:** {}", html(said))
}

/// The feeds of the channels that are checked, with the names of these (not of
/// those that only follow other channels).
fn feeds(config: &Config) -> BTreeMap<&str, Vec<String>> {
    let mut feeds: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    for channel in config.channels.iter().filter(|channel| channel.enabled) {
        let own = |feed: &&String| !is_url(feed) && !channel.borrowed.contains_key(*feed);
        for feed in channel.feeds.iter().filter(own) {
            let labels = feeds.entry(feed).or_default();
            let label = channel.label();
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
    }
    feeds
}

/// When the last entry of a feed was, and how many days there were between
/// two before, when it has been silent for too long. `seen`: the newest that
/// it ever had.
fn silence(dates: &[i64], seen: Option<i64>, now: i64) -> Option<(i64, i64)> {
    let mut dates: Vec<i64> = dates.iter().copied().filter(|at| *at <= now).collect();
    dates.sort_unstable_by(|a, b| b.cmp(a));
    dates.dedup();
    let last = &dates[..dates.len().min(10)];
    let (newest, oldest) = (*last.first()?, *last.last()?);
    if last.len() < 8 {
        return None;
    }
    let pace = (newest - oldest) / (last.len() as i64 - 1);
    // (An old version of the feed, which some caches give now and then, does
    // not make it an old feed.)
    let newest = newest.max(seen.unwrap_or(0));
    let quiet = (now - newest) >= (QUIET_DAYS * DAY_MS).max(8 * pace);
    (quiet && pace <= 30 * DAY_MS).then_some((newest, (pace + DAY_MS / 2) / DAY_MS))
}

/// Of these silence is good, or the days are others than those of entries.
fn may_be_silent(feed: &str) -> bool {
    !feed.starts_with("http")
        || feed.contains('#')
        || crate::service_status::is_status(feed)
        || crate::alarms::is_warnings(feed)
        || crate::free_games::is_api(feed)
}

/// The feeds with their last entry and their pace ([`silence`]).
type Quiet = Vec<(String, i64, i64)>;

fn quiet(feeds: &BTreeMap<&str, Vec<String>>, state: &StateStore, now: DateTime<Utc>) -> Quiet {
    static LAST: Mutex<Option<(DateTime<Utc>, Quiet)>> = Mutex::new(None);
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let is_recent = |at: DateTime<Utc>| at <= now && now - at < QUIET_AGAIN;
    if let Some((_, quiet)) = last.as_ref().filter(|(at, _)| is_recent(*at)) {
        return quiet.clone();
    }
    let feeds = feeds.keys().filter(|feed| !may_be_silent(feed));
    let found = feeds.filter_map(|feed| {
        let items = state.feed_items(feed);
        // (What is watched, a price or a state, has days of its own.)
        if items.iter().any(|item| item.get("watched").is_some()) {
            return None;
        }
        let dates = crate::adaptive::dates(&items);
        let seen = state.newest_entry(feed);
        let (newest, days) = silence(&dates, seen, now.timestamp_millis())?;
        Some((feed.to_string(), newest, days))
    });
    let found: Quiet = found.collect();
    *last = Some((now, found.clone()));
    found
}

/// `name`: what the title calls it.
fn silent(feed: &str, name: &str, newest: i64, days: i64, labels: &[String]) -> Trouble {
    let last = DateTime::from_timestamp_millis(newest);
    let last = last.map(|at| at.format(pick("%-d %B %Y", "%-d.%m.%Y")).to_string());
    let pace = match days {
        0 => pick("several a day", "kilka dziennie").to_string(),
        1 => pick("one a day", "codziennie").to_string(),
        days => match pick("", "pl") {
            "" => format!("every {days} days"),
            _ => format!(
                "co {days} {}",
                crate::words::form(days as usize, "dzień", "dni", "dni")
            ),
        },
    };
    let left = pick(
        "The feed answers, but stands still: its author has stopped, or writes elsewhere now.",
        "Feed odpowiada, ale stoi w miejscu: autor przestał pisać albo robi to już gdzie indziej.",
    );
    Trouble {
        // (Silent again after another entry is another silence.)
        key: format!("quiet:{feed}:{newest}"),
        title: format!(
            "{}: {}",
            pick("Nothing new for long", "Od dawna nic nowego"),
            name
        ),
        text: vec![
            line(
                pick("Last entry", "Ostatni wpis"),
                &last.unwrap_or_default(),
            ),
            line(pick("Used to be", "Dawniej"), &pace),
            whose(labels),
            left.into(),
        ],
        link: json!(feed),
        category: "Quiet",
        ..Default::default()
    }
}

fn look(url: &str, config: &Config, state: &StateStore, now: DateTime<Utc>) -> Found {
    let mut found = Found::default();
    let longest = Duration::hours(hours(url));
    let feeds = feeds(config);
    for (feed, labels) in &feeds {
        found.feed(feed, labels, state, now, longest);
    }
    for (feed, newest, days) in quiet(&feeds, state, now) {
        if let Some(labels) = feeds.get(feed.as_str()) {
            let name = name(&feed, state);
            found.wrong.push(silent(&feed, &name, newest, days, labels));
        }
    }
    for (feed, stop) in crate::stopper::known() {
        if let Some(labels) = feeds.get(feed.as_str()) {
            let name = name(&feed, state);
            found.wrong.push(stopped(&feed, &name, &stop, labels));
        }
    }
    let noted = noted();
    found.config(noted.broken.as_deref(), &noted.config);
    for channel in &config.channels {
        let label = channel.label();
        for (target, set) in [
            ("webhook", channel.has_webhook()),
            ("telegram", channel.has_telegram()),
            ("slack", channel.slack.is_some()),
            ("mattermost", channel.mattermost.is_some()),
            ("json", channel.json_webhook.is_some()),
        ] {
            if set && channel.enabled {
                let name = destination(&label, target);
                found.destination(&name, noted.posts.get(&name));
            }
        }
    }
    found
}

fn time(ms: u64) -> Option<DateTime<Utc>> {
    DateTime::from_timestamp_millis(i64::try_from(ms).ok()?)
}

fn whose(labels: &[String]) -> String {
    let name = match labels.len() {
        1 => pick("Channel", "Kanał"),
        _ => pick("Channels", "Kanały"),
    };
    line(name, &labels.join(", "))
}

impl Found {
    fn feed(
        &mut self,
        feed: &str,
        labels: &[String],
        state: &StateStore,
        now: DateTime<Utc>,
        longest: Duration,
    ) {
        let (failing, times, problem, feedless) = state.with_feed_state(feed, |saved| {
            let number = |key: &str| get(get(saved, "health"), key).as_u64().unwrap_or(0);
            (
                number("failingSince"),
                number("consecutiveFailures"),
                js::to_string_or_empty(get(saved, "problem")),
                crate::feed::is_feedless(saved),
            )
        });
        let since = time(failing).filter(|_| times > 0 && failing > 0);
        let since = since.filter(|since| now - *since >= longest);
        let link = match feed.starts_with("http") {
            true => json!(feed),
            false => Value::Null,
        };
        let key = format!("feed:{feed}");
        if since.is_some() {
            let name = name(feed, state);
            let (reason, helps) = reason(&problem, pick);
            // (Not known yet when an earlier version of XFeeder wrote the state.)
            let mut text = match reason.is_empty() {
                true => Vec::new(),
                false => vec![line(pick("Reason", "Powód"), &reason)],
            };
            text.push(whose(labels));
            text.extend(Some(html(helps)).filter(|helps| !helps.is_empty()));
            self.wrong.push(Trouble {
                key,
                title: format!("{}: {name}", pick("Does not answer", "Nie odpowiada")),
                text,
                link,
                since,
                category: "Feed",
                over: format!("{}: {name}", pick("Answers again", "Znów odpowiada")),
            });
            return;
        }
        self.fine.insert(key);
        if times == 0 && feedless {
            let said = pick(
                "It is a page that names no feed, and none was found for it.",
                "To strona, która nie podaje feedu, i żadnego dla niej nie znaleziono.",
            );
            self.wrong.push(Trouble {
                key: format!("feedless:{feed}"),
                title: format!(
                    "{}: {}",
                    pick("No feed here", "Nie ma tu feedu"),
                    place(feed)
                ),
                text: vec![said.to_string(), whose(labels)],
                link,
                category: "Feed",
                ..Default::default()
            });
        }
    }

    fn config(&mut self, broken: Option<&str>, problems: &[String]) {
        let Some(error) = broken else {
            self.fine.insert("config".into());
            for problem in problems {
                self.wrong.push(Trouble {
                    key: format!("config:{}", crate::parsers::fnv(problem)),
                    title: pick(
                        "Something in config.json does nothing",
                        "Coś w config.json nic nie robi",
                    )
                    .into(),
                    text: vec![html(js::prefix16(problem, 600))],
                    category: "Configuration",
                    ..Default::default()
                });
            }
            return;
        };
        let goes_on = pick(
            "XFeeder goes on with the last one that was right.",
            "XFeeder działa dalej z ostatnim dobrym.",
        );
        self.wrong.push(Trouble {
            key: "config".into(),
            title: pick(
                "config.json cannot be read",
                "Nie da się odczytać config.json",
            )
            .into(),
            text: vec![html(js::prefix16(error, 600)), goes_on.into()],
            category: "Configuration",
            over: pick(
                "config.json can be read again",
                "config.json znów da się odczytać",
            )
            .into(),
            ..Default::default()
        });
        // (Whatever else it has, nobody knows now.)
    }

    /// `last`: how its last post went, `None` when there was none.
    fn destination(&mut self, name: &str, last: Option<&Option<String>>) {
        let key = format!("post:{name}");
        let Some(Some(answer)) = last.map(|last| last.as_deref().map(said)) else {
            let place = match last {
                None => &mut self.open,
                Some(_) => &mut self.fine,
            };
            place.insert(key);
            return;
        };
        let check = pick(
            "The webhook, the thread or the chat is gone or closed: look at its address in config.json. New entries wait.",
            "Webhook, wątek albo czat zniknął lub jest zamknięty: sprawdź jego adres w config.json. Nowe wpisy czekają.",
        );
        self.wrong.push(Trouble {
            key,
            title: format!("{}: {name}", pick("No post arrives", "Posty nie dochodzą")),
            text: vec![line(pick("Answer", "Odpowiedź"), &answer), check.into()],
            category: "Destination",
            over: format!(
                "{}: {name}",
                pick("Posts arrive again", "Posty znów dochodzą")
            ),
            ..Default::default()
        });
    }
}

/// What a service says of a post that it does not take: the words in its
/// answer (`{"message": "Unknown Webhook", "code": 10015}`), else all of it.
fn said(answer: &str) -> String {
    let words = ["message", "description", "error"].iter().find_map(|key| {
        let (_, rest) = answer.split_once(&format!("\"{key}\":"))?;
        let words = rest.trim_start().strip_prefix('"')?.split('"').next()?;
        (!words.trim().is_empty()).then_some(words)
    });
    js::prefix16(words.unwrap_or(answer), 300).to_string()
}

fn stopped(feed: &str, name: &str, stop: &crate::stopper::Stop, labels: &[String]) -> Trouble {
    let until = time(stop.until()).map(|at| at.format("%Y-%m-%d %H:%M UTC").to_string());
    let said = pick(
        "XFeeder itself stopped at this feed, started again and leaves it alone for some hours. That is a fault of XFeeder; the next line says where.",
        "Sam XFeeder zatrzymał się na tym feedzie, wystartował ponownie i omija go przez kilka godzin. To błąd XFeedera; następna linia mówi, w którym miejscu.",
    );
    Trouble {
        // (Each stop is one of its own.)
        key: format!("stop:{feed}:{}", stop.at),
        title: format!(
            "{}: {}",
            pick("Stopped at a feed", "Zatrzymanie na feedzie"),
            name
        ),
        text: vec![
            said.into(),
            format!("<code>{}</code>", html(&sanitize_text(&stop.error))),
            line(
                pick("Read again from", "Czytany znów od"),
                &until.unwrap_or_default(),
            ),
            whose(labels),
        ],
        since: time(stop.at),
        category: "Stop",
        ..Default::default()
    }
}

/// The list, for a check: what is wrong now, and what is over.
pub fn list(url: &str, config: &Config, state: &StateStore, now: DateTime<Utc>) -> Vec<Value> {
    let before = state.feed_items(url);
    let items = since(&before, look(url, config, state, now), now);
    if state.persist && items != before {
        state.set_feed_snapshot(url, "", "", &items, None, None);
    }
    items
}

/// Something that was wrong at the last check already keeps its number: it is
/// the same post. What is fine now gets an entry on its end.
fn since(before: &[Value], found: Found, now: DateTime<Utc>) -> Vec<Value> {
    let at = crate::text::iso(now);
    let is_over = |entry: &&Value| entry["trouble"]["over"] == json!(true);
    let mut open: BTreeMap<String, &Value> = BTreeMap::new();
    for entry in before.iter().filter(|entry| !is_over(entry)) {
        open.insert(js::to_string_or_empty(&entry["trouble"]["key"]), entry);
    }
    let mut items: Vec<Value> = Vec::new();
    for trouble in found.wrong {
        let last = open.remove(&trouble.key);
        let kept = |field: &str| last.map(|last| last[field].clone());
        let new = format!("{ADDRESS}#{}@{at}", trouble.key);
        let id = kept("guid").unwrap_or_else(|| json!(new));
        let text: String = trouble.text.iter().map(|p| format!("<p>{p}</p>")).collect();
        let mut entry = json!({
            "title": trouble.title,
            "link": trouble.link,
            "guid": id,
            "identityKey": id,
            "isoDate": kept("isoDate").unwrap_or_else(|| json!(at)),
            "author": "XFeeder",
            "contentSnippet": crate::parsers::snippet(&text, 500),
            "contentText": crate::parsers::rich(&text),
            "categories": [trouble.category, "Problem"],
            "sign": "⚠️",
            "whole": true,
            "trouble": { "key": trouble.key, "end": trouble.over },
        });
        if let Some(since) = trouble.since.filter(|_| trouble.category == "Feed") {
            entry["offer"] = json!({ "status": "Not working", "starts": crate::text::iso(since) });
        }
        items.push(entry);
    }
    for (key, last) in open {
        if found.open.contains(&key) {
            items.push(last.clone());
        }
        let end = js::trimmed_str(&last["trouble"]["end"]);
        if let Some(end) = end.filter(|_| found.fine.contains(&key)) {
            let id = format!("{}:over", js::to_string_or_empty(&last["guid"]));
            items.push(json!({
                "title": end,
                "link": last["link"],
                "guid": id,
                "identityKey": id,
                "isoDate": at,
                "author": "XFeeder",
                "contentSnippet": "",
                "contentText": "",
                "categories": [last["categories"][0], "Over"],
                "sign": "✅",
                "whole": true,
                "trouble": { "key": key, "over": true },
            }));
        }
    }
    let old = now - Duration::days(KEPT_DAYS);
    let lately = |entry: &&Value| {
        let at = js::trimmed_str(get(entry, "isoDate")).and_then(crate::text::parse_date_str);
        at.is_some_and(|at| at > old)
    };
    items.extend(before.iter().filter(is_over).filter(lately).cloned());
    items
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::words::in_polish;

    const URL: &str = "xfeeder://problems?hours=24";
    const DEAD: &str = "https://www.example.com/feed.xml";

    fn at(text: &str) -> DateTime<Utc> {
        crate::text::parse_date_str(text).unwrap()
    }

    fn config(channels: Value) -> Config {
        let root = json!({ "channels": channels });
        crate::config::from_value(&root, &crate::config::Env::new()).unwrap()
    }

    /// Title, text, identity and whether it is over, of every entry.
    fn shown(items: &[Value]) -> Vec<(String, String)> {
        let text = |entry: &Value, key: &str| js::to_string_or_empty(&entry[key]);
        let row = |entry: &Value| (text(entry, "title"), text(entry, "identityKey"));
        items.iter().map(row).collect()
    }

    #[test]
    fn whose_feeds_they_are() {
        let config = config(json!({
            "News": { "RSS": ["https://a.example/feed", "xfeeder://problems"], "Webhook": "x" },
            "Too": { "RSS": ["https://a.example/feed"], "Webhook": "x" },
            "Alerts": { "RSS": ["xfeeder://channels", "https://b.example/feed"], "Webhook": "x" },
        }));
        let named: Vec<String> = feeds(&config)
            .into_iter()
            .map(|(feed, channels)| format!("{feed}: {}", channels.join(", ")))
            .collect();
        assert_eq!(
            named,
            [
                "https://a.example/feed: News, Too",
                "https://b.example/feed: Alerts"
            ]
        );
    }

    #[test]
    fn the_address() {
        for (url, hours_of) in [
            ("xfeeder://problems", Some(24)),
            (" XFeeder://Problems/ ", Some(24)),
            ("xfeeder://problems?hours=6", Some(6)),
            ("xfeeder://problems?hours=0", Some(24)),
            ("xfeeder://problems?hours=x", Some(24)),
            ("xfeeder://other", None),
            ("https://a.example/xfeeder://problems", None),
        ] {
            assert_eq!(is_url(url).then(|| hours(url)), hours_of, "{url}");
        }
    }

    /// What the dashboard is told: who is gone now, and nobody who was.
    #[test]
    fn who_is_gone() {
        let of = |name: &str| refused()[name].clone();
        let name = "Refused (test)";
        posted(name, "webhook", Some("404"));
        posted(name, "telegram", None);
        assert_eq!(of(name), json!({ "webhook": "404" }));
        posted(name, "webhook", None);
        assert_eq!(of(name), Value::Null);
    }

    #[test]
    fn reasons_in_words() {
        for (problem, words, helps) in [
            (
                "ERR_BAD_REQUEST:Request failed with status code 404",
                "404, pod tym adresem nic nie ma",
                true,
            ),
            (
                "Request failed with status code 403",
                "403, strona nie pozwala go czytać",
                false,
            ),
            (
                "ERR_BAD_RESPONSE:Request failed with status code 502",
                "502, błąd po stronie serwisu",
                true,
            ),
            ("ENOTFOUND:dns error", "nie ma takiej domeny", true),
            (
                "ECONNABORTED:timeout exceeded",
                "serwer nie odpowiada",
                true,
            ),
            (
                "ANTIBOT_CHALLENGE_UNRESOLVED",
                "stoi przed nim test na robota",
                false,
            ),
            (
                "Request failed with status code 4é",
                "Request failed with status code 4é",
                false,
            ),
            ("What nobody foresaw", "What nobody foresaw", false),
        ] {
            let (said, help) = in_polish(|| reason(problem, pick));
            assert_eq!(
                (said.as_str(), !help.is_empty()),
                (words, helps),
                "{problem}"
            );
        }
    }

    #[test]
    fn a_feed_that_does_not_answer_and_does_again() {
        let dir = std::env::temp_dir().join(format!("xfeeder-trouble-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let config_with = |feed: &str| {
            config(
                json!({ "Gry": { "Webhook": "https://a.example/h", "RSS": [feed] },
                "Serwis": { "Webhook": "https://a.example/h", "RSS": [URL, feed] } }),
            )
        };
        let config = config_with(DEAD);
        let failing = |since: &str| {
            let health =
                json!({ "consecutiveFailures": 9, "failingSince": at(since).timestamp_millis() });
            let problem = "ERR_BAD_REQUEST:Request failed with status code 404";
            state.set_feed_state(DEAD, json!({ "health": health, "problem": problem }));
        };
        let look = |config: &Config, now: &str| {
            let items = in_polish(|| list(URL, config, &state, at(now)));
            // (Other tests note their own.)
            let own = |entry: &Value| {
                js::to_string_or_empty(&entry["trouble"]["key"]).starts_with("feed")
            };
            items.into_iter().filter(own).collect::<Vec<_>>()
        };
        failing("2026-12-25T10:00:00Z");
        assert!(look(&config, "2026-12-26T09:59:00Z").is_empty());
        let told = look(&config, "2026-12-26T10:00:00Z");
        assert_eq!(told.len(), 1);
        let entry = &told[0];
        assert_eq!(entry["title"], "Nie odpowiada: example.com/feed.xml");
        assert_eq!(
            entry["contentText"],
            "**Powód:** 404, pod tym adresem nic nie ma\n**Kanały:** Gry, Serwis\nStrona mogła go przenieść: wpisz w RSS adres samej strony, a XFeeder poszuka jej feedu."
        );
        assert_eq!(
            entry["offer"],
            json!({ "status": "Not working", "starts": "2026-12-25T10:00:00.000Z" })
        );
        assert_eq!(
            (&entry["link"], &entry["sign"]),
            (&json!(DEAD), &json!("⚠️"))
        );
        // Still away: the same post, whatever it answers now.
        failing("2026-12-25T10:00:00Z");
        let still = look(&config, "2026-12-27T10:00:00Z");
        assert_eq!(shown(&still), shown(&told));
        assert_eq!(still[0]["isoDate"], told[0]["isoDate"]);
        // Back: one entry on that, which stays for a while.
        state.set_feed_state(DEAD, json!({ "health": { "consecutiveFailures": 0 } }));
        let back = look(&config, "2026-12-28T10:00:00Z");
        assert_eq!(back.len(), 1);
        assert_eq!(back[0]["title"], "Znów odpowiada: example.com/feed.xml");
        assert_eq!(
            back[0]["identityKey"],
            format!("{}:over", told[0]["identityKey"].as_str().unwrap())
        );
        assert_eq!(look(&config, "2026-12-30T10:00:00Z"), back);
        // Away once more: another post, next to the old end.
        failing("2026-12-31T10:00:00Z");
        let again = look(&config, "2027-01-02T10:00:00Z");
        assert_eq!(again.len(), 2);
        assert_ne!(again[0]["identityKey"], told[0]["identityKey"]);
        assert_eq!(again[1], back[0]);
        // Its address was corrected: that is no end, and the old one goes.
        let corrected = config_with("https://www.example.com/rss");
        assert!(look(&corrected, "2027-01-12T10:00:00Z").is_empty());
        // One that a cache gives in an old version is not silent: it was not
        // long ago that it had a new one.
        let old = "https://www.example.com/old.xml";
        for last in ["2026-12-20T10:00:00Z", "2026-02-14T10:00:00Z"] {
            let day = |n| crate::text::iso(at(last) - Duration::days(n));
            let entry = |n| json!({ "title": "x", "isoDate": day(n) });
            let items: Vec<Value> = (0..10).map(entry).collect();
            state.set_feed_snapshot(old, "", "", &items, None, None);
        }
        let seen = state.newest_entry(old);
        assert_eq!(seen, Some(at("2026-12-20T10:00:00Z").timestamp_millis()));
        // Whose it is, where the address does not say it.
        let channel =
            "https://www.youtube.com/feeds/videos.xml?channel_id=UCj68f7cl5SyigARbeQplzOQ";
        assert!(name(channel, &state).starts_with("youtube.com/feeds/videos.xml?channel_id=UC"));
        let video = json!({ "title": "x", "author": "wasapiku", "link": "https://youtu.be/x" });
        state.set_feed_snapshot(channel, "", "", &[video.clone(), video], None, None);
        assert_eq!(name(channel, &state), "wasapiku (youtube.com)");
        assert_eq!(name(old, &state), "example.com/old.xml");
        // A page that leads nowhere.
        let page = "https://www.example.com/rss";
        state.set_feed_state(page, json!({ "feed": { "url": "", "searchAt": 5 } }));
        let nowhere = look(&corrected, "2027-01-12T11:00:00Z");
        assert_eq!(nowhere[0]["title"], "Nie ma tu feedu: example.com/rss");
        // An earlier version of XFeeder did not write down what it answered.
        let health = json!({ "consecutiveFailures": 9, "failingSince": 1 });
        state.set_feed_state(page, json!({ "health": health }));
        let unsaid = look(&corrected, "2027-01-12T12:00:00Z");
        assert_eq!(unsaid[0]["title"], "Nie odpowiada: example.com/rss");
        assert_eq!(unsaid[0]["contentText"], "**Kanały:** Gry, Serwis");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn destinations_and_the_config() {
        let check = |before: &[Value], look: &dyn Fn(&mut Found), now: &str| {
            let mut found = Found::default();
            look(&mut found);
            in_polish(|| since(before, found, at(now)))
        };
        let gone = |found: &mut Found| {
            in_polish(|| {
                let answer = r#"status=404 response={"message": "Unknown Webhook", "code": 10015}"#;
                found.destination("Gry (webhook)", Some(&Some(answer.into())))
            });
        };
        let first = check(&[], &gone, "2026-12-26T10:00:00Z");
        assert_eq!(first[0]["title"], "Posty nie dochodzą: Gry (webhook)");
        assert!(
            first[0]["contentText"]
                .as_str()
                .unwrap()
                .starts_with("**Odpowiedź:** Unknown Webhook\n")
        );
        // After a restart nobody knows, until something is posted.
        let unknown = |found: &mut Found| found.destination("Gry (webhook)", None);
        let later = check(&first, &unknown, "2026-12-26T12:00:00Z");
        assert_eq!(later, first);
        let fine = |found: &mut Found| found.destination("Gry (webhook)", Some(&None));
        let end = check(&later, &fine, "2026-12-26T13:00:00Z");
        assert_eq!(shown(&end)[0].0, "Posty znów dochodzą: Gry (webhook)");
        // The channel is not there any more: nothing to say.
        assert!(check(&first, &|_| {}, "2026-12-26T13:00:00Z").is_empty());

        let typo = "channels.Gry: \"TimeCheker\" is no key".to_string();
        let slip =
            |found: &mut Found| in_polish(|| found.config(None, std::slice::from_ref(&typo)));
        let first = check(&[], &slip, "2026-12-26T10:00:00Z");
        assert_eq!(first[0]["title"], "Coś w config.json nic nie robi");
        assert_eq!(
            first[0]["contentText"],
            "channels.Gry: \"TimeCheker\" is no key"
        );
        let broken = |found: &mut Found| {
            in_polish(|| found.config(Some("line 3 column 5: <expected> `,`"), &[]))
        };
        let second = check(&first, &broken, "2026-12-26T11:00:00Z");
        assert_eq!(second.len(), 1);
        assert_eq!(second[0]["title"], "Nie da się odczytać config.json");
        let right = |found: &mut Found| in_polish(|| found.config(None, &[]));
        let third = check(&second, &right, "2026-12-26T12:00:00Z");
        assert_eq!(shown(&third)[0].0, "config.json znów da się odczytać");
        assert!(check(&third, &right, "2027-01-26T12:00:00Z").is_empty());
    }

    #[test]
    fn silence_that_is_too_long() {
        let now = 1_000 * DAY_MS;
        // The newest entry so many days ago, and one every so many before.
        let feed = |ago: i64, every: i64, count: i64| -> Vec<i64> {
            (0..count)
                .map(|n| now - (ago + n * every) * DAY_MS)
                .collect()
        };
        for (ago, every, count, quiet) in [
            (44, 1, 20, false),
            (45, 1, 20, true),
            (60, 7, 20, true),
            (60, 10, 20, false),
            (80, 10, 20, true),
            // Too few to have a pace, and too slow a one.
            (300, 1, 7, false),
            (400, 40, 20, false),
        ] {
            let found = silence(&feed(ago, every, count), None, now);
            assert_eq!(
                found,
                quiet.then_some((now - ago * DAY_MS, every)),
                "{ago} {every}"
            );
        }
        // Several entries a day; one from the future says nothing.
        let mut busy: Vec<i64> = (0..20)
            .map(|n| now - 50 * DAY_MS - n * DAY_MS / 6)
            .collect();
        busy.push(now + DAY_MS);
        assert_eq!(silence(&busy, None, now), Some((now - 50 * DAY_MS, 0)));
        assert_eq!(silence(&[], None, now), None);
        // It had a newer one, which this version of it does not list.
        let (old, seen) = (feed(300, 1, 10), Some(now - 6 * DAY_MS));
        assert_eq!(silence(&old, seen, now), None);
        assert!(silence(&old, seen, now + 60 * DAY_MS).is_some());
        let said = in_polish(|| silent(DEAD, &place(DEAD), 1_790_000_000_000, 4, &["Gry".into()]));
        assert_eq!(said.title, "Od dawna nic nowego: example.com/feed.xml");
        assert_eq!(
            said.text[..2],
            ["**Ostatni wpis:** 21.09.2026", "**Dawniej:** co 4 dni"]
        );
        for (feed, may) in [
            (DEAD, false),
            ("https://status.epicgames.com/api/v2/summary.json", true),
            (
                "https://danepubliczne.imgw.pl/api/data/warningsmeteo#krakowski",
                true,
            ),
            ("steampics://730", true),
        ] {
            assert_eq!(may_be_silent(feed), may, "{feed}");
        }
    }

    #[test]
    fn answers_in_their_own_words() {
        for (answer, words) in [
            (
                r#"status=404 response={"message": "Unknown Webhook", "code": 10015}"#,
                "Unknown Webhook",
            ),
            (
                r#"400: {"ok":false,"description":"Bad Request: chat not found"}"#,
                "Bad Request: chat not found",
            ),
            (r#"{"message":"","error":"no_service"}"#, "no_service"),
            ("connection closed", "connection closed"),
            (r#"{"message": 5}"#, r#"{"message": 5}"#),
        ] {
            assert_eq!(said(answer), words);
        }
    }

    #[test]
    fn as_a_post() {
        let stop = crate::stopper::Stop {
            times: 1,
            at: 1_798_300_000_000,
            error: "src/text.rs:2970: index out of bounds".into(),
        };
        let mut found = Found::default();
        found.wrong.push(in_polish(|| {
            stopped(DEAD, &place(DEAD), &stop, &["Gry".into()])
        }));
        let items = in_polish(|| since(&[], found, at("2026-12-26T18:00:00Z")));
        let post = in_polish(|| crate::deliver::preview_payload(&items[0])).to_string();
        for part in [
            "⚠️ **Zatrzymanie na feedzie: example.com/feed.xml**",
            "`src/text.rs:2970: index out of bounds`",
            "**Kanał:** Gry",
        ] {
            assert!(post.contains(part), "{part} in {post}");
        }
        assert!(!post.contains("Not working") && !post.contains("Nie działa"));
    }
}
