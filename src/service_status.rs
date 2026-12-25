//! Whether a service works: the status pages of games, stores and consoles.
//!
//! ```text
//! https://status.epicgames.com/api/v2/summary.json     Statuspage: Epic, Discord, GitHub, Cloudflare, …
//! https://status.riotgames.com/lol?region=eun1         Riot, a game in a region
//! https://status.playstation.com/data/statuses/region/SCEE.json#PL
//! https://xnotify.xboxlive.com/servicestatusv6/PL/pl-PL
//! https://www.nintendo.co.jp/netinfo/en_US/status.json
//! ```
//!
//! The first is the documented API of Statuspage, which every page made with
//! it has; the others are the files that the makers' own pages load (looked
//! at on 25.12.2026, no key, no login). All of them list what is wrong *now*:
//! a problem that is over is gone from the list, and nothing says so. So the
//! list is compared with the one of the last check (`since`), and there is a
//! post when something breaks, one when maintenance is planned, and one when
//! it is over, with how long it took. What breaks at once is one post: a
//! console's network has a hundred services.
//!
//! What stays is the state itself, one entry that is never posted again
//! ("Discord: all systems work"); the first check of a channel marks it as
//! seen, as with any feed.
//!
//! After `#`: `incidents` leaves the maintenance out (Cloudflare plans some
//! every day); for PlayStation the country, whose services and language the
//! file has (`#PL`, `#PL,incidents`).

use chrono::{DateTime, Duration, Utc};
use serde_json::{Map, Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;
use crate::words::{form, pick};

/// The field with what is wrong now, by number.
const FIELD: &str = "problems";
/// How many earlier entries stay in the feed's list.
const KEPT: usize = 8;
/// How many of the things that broke at once a post names.
const SHOWN: usize = 12;

#[derive(Debug, PartialEq)]
enum Page {
    Statuspage,
    /// The game's host and the region.
    Riot(&'static str, String),
    /// The country, when one is asked for.
    PlayStation(Option<String>),
    Xbox,
    Nintendo,
}

/// Riot's games: how its page calls them in an address, the host of the file.
const RIOT: [(&[&str], &str, &str); 6] = [
    (&["lol", "leagueoflegends"], "lol", "League of Legends"),
    (&["valorant", "ares"], "valorant", "VALORANT"),
    (
        &["tft", "teamfighttactics"],
        "teamfighttactics",
        "Teamfight Tactics",
    ),
    (
        &["lor", "legendsofruneterra"],
        "bacon",
        "Legends of Runeterra",
    ),
    (&["wildrift"], "wildrift", "Wild Rift"),
    (&["2xko", "lion"], "lion", "2XKO"),
];

fn page(url: &str) -> Option<Page> {
    let url = url::Url::parse(url).ok()?;
    let parts: Vec<&str> = url.path_segments()?.filter(|p| !p.is_empty()).collect();
    let asked = |name: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.to_ascii_lowercase())
    };
    let plain = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphanumeric());
    match (url.host_str()?, parts.as_slice()) {
        ("status.riotgames.com", [game, ..]) => {
            let game = RIOT.iter().find(|(names, ..)| names.contains(game))?.1;
            let region = asked("region").filter(|region| plain(region))?;
            Some(Page::Riot(game, region))
        }
        (host, ["channels", "public", "x", "status", file])
            if host.ends_with(".secure.dyn.riotcdn.net") =>
        {
            let game = host.split('.').next()?;
            let game = RIOT.iter().find(|(_, known, _)| *known == game)?.1;
            let region = file.strip_suffix(".json").filter(|region| plain(region))?;
            Some(Page::Riot(game, region.to_string()))
        }
        ("status.playstation.com", ["data", "statuses", "region", _]) => {
            let country = options(url.fragment()).find(|word| word.len() == 2);
            Some(Page::PlayStation(country.map(str::to_ascii_uppercase)))
        }
        ("xnotify.xboxlive.com", ["servicestatusv6", _, _])
        | ("support.xbox.com", [_, "xbox-live-status"]) => Some(Page::Xbox),
        ("www.nintendo.co.jp", ["netinfo", _, "status.json"]) => Some(Page::Nintendo),
        (_, ["api", "v2", "summary.json" | "incidents.json"]) => Some(Page::Statuspage),
        _ => None,
    }
}

fn options(fragment: Option<&str>) -> impl Iterator<Item = &str> {
    fragment.unwrap_or("").split([',', '&', '+'])
}

/// Whether the maintenance is left out (`#incidents`).
fn only_incidents(url: &str) -> bool {
    let fragment = url.split_once('#').map(|(_, fragment)| fragment);
    options(fragment).any(|word| word.eq_ignore_ascii_case("incidents"))
}

pub fn is_status(url: &str) -> bool {
    page(url).is_some()
}

/// The file behind a page that people see.
pub fn api(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    match (parsed.host_str()?, page(url)?) {
        ("status.riotgames.com", Page::Riot(game, region)) => Some(format!(
            "https://{game}.secure.dyn.riotcdn.net/channels/public/x/status/{region}.json"
        )),
        ("support.xbox.com", Page::Xbox) => {
            let language = parsed.path_segments()?.next()?;
            let (_, country) = language.split_once('-')?;
            let plain = |word: &str| word.bytes().all(|b| b.is_ascii_alphabetic() || b == b'-');
            (plain(language) && country.len() == 2).then(|| {
                format!(
                    "https://xnotify.xboxlive.com/servicestatusv6/{}/{language}",
                    country.to_ascii_uppercase()
                )
            })
        }
        _ => None,
    }
}

/// A valid answer, also when nothing is wrong.
pub fn answered(url: &str, body: &Body) -> bool {
    let Some(json) = &body.json else {
        return false;
    };
    match page(url) {
        // (incident.io, which has the same API, leaves out what is empty.)
        Some(Page::Statuspage) => {
            get(json, "page").is_object()
                && (get(json, "incidents").is_array() || get(json, "status").is_object())
        }
        Some(Page::Riot(..)) => get(json, "incidents").is_array(),
        Some(Page::PlayStation(_)) => get(json, "countries").is_array(),
        Some(Page::Xbox) => get(json, "CoreServices").is_array(),
        Some(Page::Nintendo) => get(json, "operational_statuses").is_array(),
        None => false,
    }
}

/// How bad it is.
#[derive(Clone, Copy, PartialEq)]
enum Level {
    /// It works, but.
    Some = 1,
    Bad = 2,
    /// Maintenance, planned or under way.
    Planned = 0,
}

/// One thing that is wrong now.
struct Problem {
    id: String,
    title: String,
    /// What the maker says about it, as HTML.
    text: String,
    level: Level,
    since: Option<String>,
    /// The planned end of maintenance.
    until: Option<String>,
    /// The parts or devices it is about.
    about: Vec<String>,
    link: Option<String>,
}

struct Service {
    /// For identities.
    key: String,
    name: String,
    link: String,
}

fn text(value: &Value) -> String {
    let text = js::trimmed_str(value).unwrap_or("");
    crate::text::clean_invisible(text).trim().to_string()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// Paragraphs of plain text.
fn paragraphs(text: &str) -> String {
    let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.map(|line| format!("<p>{}</p>", html(line))).collect()
}

fn time(value: &Value) -> Option<String> {
    let at = crate::text::parse_date_str(js::trimmed_str(value)?)?;
    Some(crate::text::iso(at))
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let (Some(page), Some(json)) = (page(url), &body.json) else {
        return Vec::new();
    };
    if !answered(url, body) {
        return Vec::new();
    }
    let read = match page {
        Page::Statuspage => Some(statuspage(json)),
        Page::Riot(game, region) => Some(riot(url, json, game, &region)),
        Page::PlayStation(country) => playstation(json, country.as_deref()),
        Page::Xbox => Some(xbox(url, json)),
        Page::Nintendo => Some(nintendo(url, json)),
    };
    let Some((service, mut problems)) = read else {
        return Vec::new();
    };
    if only_incidents(url) {
        problems.retain(|problem| problem.level != Level::Planned);
    }
    vec![state(&service, problems)]
}

/// The state of a service: what `since` compares.
fn state(service: &Service, problems: Vec<Problem>) -> Value {
    let mut known = Map::new();
    let wrong = problems.iter().filter(|p| p.level != Level::Planned);
    let sign = light(problems.iter().any(|problem| problem.level == Level::Bad));
    let title = match wrong.count() {
        0 => format!(
            "🟢 {}: {}",
            service.name,
            pick("all systems work", "wszystko działa")
        ),
        count => format!("{sign} {}: {}", service.name, counted(count)),
    };
    let mut lines = String::new();
    for (at, problem) in problems.into_iter().enumerate() {
        // (Planned maintenance is no news here.)
        if problem.level != Level::Planned && at < SHOWN {
            lines.push_str(&named(&problem.title, &problem.text));
        }
        known.insert(
            problem.id,
            json!({ "title": problem.title, "text": problem.text, "level": problem.level as u8,
                    "since": problem.since, "until": problem.until, "about": problem.about,
                    "link": problem.link }),
        );
    }
    let mut entry = entry(service, &title, &lines, "");
    entry["service"] = json!([service.key, service.name, service.link]);
    entry[FIELD] = Value::Object(known);
    entry
}

fn light(bad: bool) -> &'static str {
    if bad { "🔴" } else { "🟠" }
}

/// One of several problems in a post.
fn named(title: &str, text: &str) -> String {
    format!("<p>**{}**</p>{text}", html(title))
}

/// "3 problems".
fn counted(count: usize) -> String {
    let english = if count == 1 { "problem" } else { "problems" };
    let what = form(count, "problem", "problemy", "problemów");
    format!("{count} {}", pick(english, what))
}

/// `id`: what this entry is about, none for the state.
fn entry(service: &Service, title: &str, lines: &str, id: &str) -> Value {
    let key = match id {
        "" => format!("status:{}", service.key),
        id => format!("status:{}:{id}", service.key),
    };
    json!({
        "title": title,
        "link": service.link,
        "contentSnippet": crate::parsers::snippet(lines, 500),
        "contentText": crate::parsers::rich(lines),
        "isoDate": Value::Null,
        "enclosure": Value::Null,
        "author": Value::Null,
        "guid": key,
        "identityKey": key,
        // All there is: no article to read for more.
        "whole": true,
        "categories": ["Status"],
    })
}

/// What changed in `items`, read now, since `before`, the list of the last
/// check: entries of their own in front of the earlier ones.
pub fn since(before: &[Value], items: Vec<Value>, now: &str) -> Vec<Value> {
    let Some(all) = items.first().and_then(|entry| entry[FIELD].as_object()) else {
        return items;
    };
    let Some(had) = before.first().and_then(|entry| entry[FIELD].as_object()) else {
        return items;
    };
    let of = |at: usize| text(&items[0]["service"][at]);
    let service = Service {
        key: of(0),
        name: of(1),
        link: of(2),
    };
    let new: Vec<(&String, &Value)> = all
        .iter()
        .filter(|(id, _)| !had.contains_key(*id))
        .collect();
    let over: Vec<(&String, &Value)> = had
        .iter()
        .filter(|(id, _)| !all.contains_key(*id))
        .collect();
    let planned = |(_, problem): &&(&String, &Value)| problem["level"] == json!(0);
    // The newest first, and the oldest is posted first: that something works
    // again before what broke since.
    let mut list: Vec<Value> = Vec::new();
    let broke: Vec<(&String, &Value)> = new.iter().filter(|new| !planned(new)).copied().collect();
    if !broke.is_empty() {
        list.push(started(&service, &broke, now));
    }
    for (id, problem) in new.iter().filter(planned) {
        list.push(maintenance(&service, id, problem, now));
    }
    if !over.is_empty() {
        let wrong = all.values().filter(|problem| problem["level"] != json!(0));
        list.push(ended(&service, &over, wrong.count(), now));
    }
    list.extend(before.iter().cloned());
    for (at, entry) in list.iter_mut().enumerate() {
        match at {
            0 => {
                entry[FIELD] = Value::Object(all.clone());
                entry["service"] = items[0]["service"].clone();
            }
            _ => {
                if let Some(entry) = entry.as_object_mut() {
                    entry.remove(FIELD);
                    entry.remove("service");
                }
            }
        }
    }
    list.truncate(KEPT);
    list
}

/// The parts it is about, unless its title names them.
fn about(problem: &Value) -> String {
    let title = text(&problem["title"]).to_lowercase();
    let parts: Vec<String> = self::list(&problem["about"])
        .map(text)
        .filter(|part| !part.is_empty() && !title.contains(&part.to_lowercase()))
        .take(SHOWN)
        .collect();
    match parts.is_empty() {
        true => String::new(),
        false => format!(
            "<p>{}: {}</p>",
            pick("Affected", "Dotyczy"),
            html(&parts.join(", "))
        ),
    }
}

fn names(problems: &[(&String, &Value)]) -> Value {
    let mut names = vec!["Status".to_string()];
    for name in problems.iter().flat_map(|(_, p)| self::list(&p["about"])) {
        let name = text(name);
        if !names.contains(&name) && names.len() < 20 {
            names.push(name);
        }
    }
    json!(names)
}

/// `at` when it is a time of the last days: a date of long ago or to come
/// says nothing about when this was found.
fn recent(at: &Value, now: &str) -> Option<String> {
    let (at, now) = (moment(at.as_str()?)?, moment(now)?);
    (at <= now && now - at < Duration::days(3)).then(|| crate::text::iso(at))
}

fn moment(text: &str) -> Option<DateTime<Utc>> {
    crate::text::parse_date_str(text)
}

/// An id for the entry on these problems.
fn key(problems: &[(&String, &Value)]) -> String {
    match problems {
        [(one, _)] => one.to_string(),
        many => {
            let ids: Vec<&str> = many.iter().map(|(id, _)| id.as_str()).collect();
            crate::parsers::fnv(&ids.join("\n"))
        }
    }
}

fn started(service: &Service, problems: &[(&String, &Value)], now: &str) -> Value {
    let bad = problems.iter().any(|(_, p)| p["level"] == json!(2));
    let sign = light(bad);
    let (title, lines) = match problems {
        [(_, one)] => {
            let body = format!("{}{}", js::to_string_or_empty(&one["text"]), about(one));
            (text(&one["title"]), body)
        }
        many => {
            let mut lines = String::new();
            for (_, one) in many.iter().take(SHOWN) {
                let said = js::to_string_or_empty(&one["text"]);
                lines.push_str(&named(&text(&one["title"]), &said));
            }
            if many.len() > SHOWN {
                let more = many.len() - SHOWN;
                lines.push_str(&match crate::words::pick("", "pl") {
                    "" => format!("<p>…and {more} more</p>"),
                    _ => format!("<p>…i jeszcze {more}</p>"),
                });
            }
            (counted(many.len()), lines)
        }
    };
    let id = key(problems);
    let mut entry = entry(
        service,
        &format!("{sign} {}: {title}", service.name),
        &lines,
        &id,
    );
    let first = problems
        .iter()
        .filter_map(|(_, p)| recent(&p["since"], now));
    entry["isoDate"] = json!(first.min().unwrap_or_else(|| now.to_string()));
    entry["categories"] = names(problems);
    link(&mut entry, service, problems, &id);
    entry
}

/// The page of the only problem, else the service's, with the id: links tell
/// posts apart.
fn link(entry: &mut Value, service: &Service, problems: &[(&String, &Value)], id: &str) {
    let own = match problems {
        [(_, one)] => js::trimmed_str(&one["link"]).map(str::to_string),
        _ => None,
    };
    entry["link"] = json!(own.unwrap_or_else(|| {
        let id = id.replace([' ', '#', '%'], "-");
        format!("{}#{id}", service.link)
    }));
}

fn maintenance(service: &Service, id: &str, problem: &Value, now: &str) -> Value {
    let title = format!("🔧 {}: {}", service.name, text(&problem["title"]));
    let lines = format!(
        "{}{}",
        js::to_string_or_empty(&problem["text"]),
        about(problem)
    );
    let one = [(&id.to_string(), problem)];
    let mut entry = entry(service, &title, &lines, id);
    entry["isoDate"] = json!(now);
    entry["categories"] = names(&one);
    entry["offer"] =
        json!({ "status": "Maintenance", "starts": problem["since"], "until": problem["until"] });
    link(&mut entry, service, &one, id);
    entry
}

/// `left`: how many problems there still are.
fn ended(service: &Service, problems: &[(&String, &Value)], left: usize, now: &str) -> Value {
    let work = problems.iter().all(|(_, p)| p["level"] == json!(0));
    let done = match work {
        true => pick("maintenance is over", "koniec prac"),
        false => pick("fixed", "naprawione"),
    };
    let title = match (problems, left) {
        ([(_, one)], _) => format!("{} – {done}", text(&one["title"])),
        (_, 0) => pick("all systems work again", "wszystko znowu działa").to_string(),
        (many, _) => format!("{} – {done}", counted(many.len())),
    };
    let mut lines = String::new();
    if let [_, _, ..] = problems {
        for (_, one) in problems.iter().take(SHOWN) {
            lines.push_str(&format!("<li>{}</li>", html(&text(&one["title"]))));
        }
        lines = format!("<ul>{lines}</ul>");
    }
    let first = problems
        .iter()
        .filter_map(|(_, p)| moment(p["since"].as_str()?));
    if let (Some(from), Some(now)) = (first.min(), moment(now))
        && let Some(took) = lasted(now - from)
    {
        lines.push_str(&format!("<p>{} {took}.</p>", pick("It took", "Trwało")));
    }
    let id = format!("{}:over", key(problems));
    let mut entry = entry(
        service,
        &format!("🟢 {}: {title}", service.name),
        &lines,
        &id,
    );
    entry["isoDate"] = json!(now);
    entry["categories"] = names(problems);
    link(&mut entry, service, problems, &id);
    if let Some(link) = entry["link"].as_str().filter(|link| !link.contains('#')) {
        entry["link"] = json!(format!("{link}#over"));
    }
    entry
}

/// "2 h 15 min", "3 days 4 h". Nothing for a time that cannot be.
fn lasted(took: Duration) -> Option<String> {
    let minutes = took.num_minutes();
    if minutes < 1 {
        return None;
    }
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    let day = |days: i64| {
        let english = if days == 1 { "day" } else { "days" };
        let what = form(days.unsigned_abs() as usize, "dzień", "dni", "dni");
        format!("{days} {}", pick(english, what))
    };
    let hour = pick("h", "godz.");
    let parts = match (days, hours, minutes) {
        (0, 0, minutes) => vec![format!("{minutes} min")],
        (0, hours, 0) => vec![format!("{hours} {hour}")],
        (0, hours, minutes) => vec![format!("{hours} {hour}"), format!("{minutes} min")],
        (days, 0, _) => vec![day(days)],
        (days, hours, _) => vec![day(days), format!("{hours} {hour}")],
    };
    let mut took = parts.join(" ");
    // (The sentence it ends has its own full stop.)
    if took.ends_with('.') {
        took.pop();
    }
    Some(took)
}

// --- the pages --------------------------------------------------------------

/// `api/v2/summary.json` of a page made with Statuspage: the incidents that
/// are not resolved and the maintenance to come or under way, each with its
/// updates, the newest first. Pages of incident.io have the same (OpenAI,
/// Docker, Notion, FACEIT, …).
fn statuspage(json: &Value) -> (Service, Vec<Problem>) {
    let page = get(json, "page");
    let link = text(get(page, "url")).replacen("http://", "https://", 1);
    let link = link.trim_end_matches('/').to_string();
    // "Epic Games Public", "Cloudflare Status".
    let name = text(get(page, "name"));
    let name = name.trim_end_matches(" Status").trim_end_matches(" Public");
    let service = Service {
        key: text(get(page, "id")),
        name: name.to_string(),
        link: link.clone(),
    };
    let read = |incident: &Value, planned: bool| {
        let (id, title) = (text(get(incident, "id")), text(get(incident, "name")));
        if id.is_empty() || title.is_empty() {
            return None;
        }
        let said = self::list(get(incident, "incident_updates")).next();
        let said = said.map(|update| js::to_string_or_empty(get(update, "body")));
        let said = said.unwrap_or_default();
        let level = match (planned, get(incident, "impact").as_str()) {
            (true, _) => Level::Planned,
            (_, Some("major" | "critical")) => Level::Bad,
            _ => Level::Some,
        };
        let when = |keys: [&str; 2]| keys.iter().find_map(|key| time(get(incident, key)));
        Some(Problem {
            // (`shortlink` leads there by way of stspg.io.)
            link: (!link.is_empty()).then(|| format!("{link}/incidents/{id}")),
            id,
            title,
            // (Markup in some pages, plain lines in others.)
            text: match said.contains("</") || said.contains("<br") {
                true => said,
                false => paragraphs(&said),
            },
            level,
            since: match planned {
                true => time(get(incident, "scheduled_for")),
                false => when(["started_at", "created_at"]),
            },
            until: time(get(incident, "scheduled_until")).filter(|_| planned),
            about: self::list(get(incident, "components"))
                .map(|part| text(get(part, "name")))
                .collect(),
        })
    };
    // (`incidents.json` has the solved ones, too.)
    let open = |incident: &&Value| {
        let status = get(incident, "status").as_str().unwrap_or("");
        !matches!(status, "resolved" | "postmortem" | "completed")
    };
    let incidents = self::list(get(json, "incidents")).filter(open);
    let incidents = incidents.filter_map(|incident| read(incident, false));
    let work = self::list(get(json, "scheduled_maintenances")).filter(open);
    let work = work.filter_map(|work| read(work, true));
    let mut problems: Vec<Problem> = incidents.chain(work).collect();
    // Something is wrong, and no incident says what.
    let state = get(json, "status");
    let indicator = get(state, "indicator").as_str().unwrap_or("none");
    if !get(json, "incidents").is_array() && !matches!(indicator, "none" | "maintenance") {
        let parts = self::list(get(json, "components"));
        let broken = parts.filter(|part| {
            let state = get(part, "status").as_str().unwrap_or("operational");
            !matches!(state, "operational" | "under_maintenance")
        });
        problems.push(Problem {
            id: "state".into(),
            title: text(get(state, "description")),
            text: String::new(),
            level: match indicator {
                "minor" => Level::Some,
                _ => Level::Bad,
            },
            since: None,
            until: None,
            about: broken.map(|part| text(get(part, "name"))).collect(),
            link: None,
        });
    }
    (service, problems)
}

/// The text in the language of the posts, else in English, else the first.
fn in_words(texts: &Value, wanted: Option<&str>) -> String {
    let own = pick("en_US", "pl_PL");
    let find = |locale: &str| {
        let mut texts = self::list(texts);
        let found = texts.find(|text| {
            let named = get(text, "locale").as_str().unwrap_or("");
            named.replace('-', "_").eq_ignore_ascii_case(locale)
        });
        found.map(|found| text(get(found, "content")))
    };
    let locales = [wanted.unwrap_or(own), own, "en_US", "en_GB"];
    let found = locales.iter().find_map(|locale| find(locale));
    let first = || self::list(texts).next().map(|t| text(get(t, "content")));
    found.or_else(first).unwrap_or_default()
}

/// Riot's file for a game in a region: maintenance and incidents with their
/// texts in all languages.
fn riot(url: &str, json: &Value, game: &'static str, region: &str) -> (Service, Vec<Problem>) {
    let wanted = url::Url::parse(url).ok().and_then(|url| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, _)| key == "locale")
            .map(|(_, value)| value.replace('-', "_"))
    });
    let wanted = wanted.as_deref();
    let (names, _, title) = RIOT
        .iter()
        .find(|(_, host, _)| *host == game)
        .unwrap_or(&RIOT[0]);
    // As players call them.
    let place = match region.to_ascii_lowercase().as_str() {
        "eun1" => "EUNE".to_string(),
        "euw1" => "EUW".to_string(),
        "na1" => "NA".to_string(),
        "la1" => "LAN".to_string(),
        "la2" => "LAS".to_string(),
        "oc1" => "OCE".to_string(),
        _ => Some(text(get(json, "name")))
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| region.to_uppercase()),
    };
    let locale = wanted.unwrap_or(pick("en_US", "pl_PL"));
    let service = Service {
        key: format!("riot:{game}:{region}"),
        name: format!("{title} ({place})"),
        link: format!(
            "https://status.riotgames.com/{}?region={region}&locale={locale}",
            names[0]
        ),
    };
    let read = |incident: &Value, planned: bool| {
        let id = js::to_string_or_empty(get(incident, "id"));
        let title = in_words(get(incident, "titles"), wanted);
        if id.is_empty() || title.is_empty() {
            return None;
        }
        // The newest update that is shown.
        let shown = |update: &&Value| get(update, "publish").as_bool() != Some(false);
        let updates = self::list(get(incident, "updates")).filter(shown);
        let newest = updates.max_by_key(|update| time(get(update, "created_at")));
        let said = newest.map(|update| in_words(get(update, "translations"), wanted));
        Some(Problem {
            id,
            title,
            text: paragraphs(&said.unwrap_or_default()),
            level: match (planned, get(incident, "incident_severity").as_str()) {
                (true, _) => Level::Planned,
                (_, Some("critical")) => Level::Bad,
                _ => Level::Some,
            },
            since: time(get(incident, "created_at")),
            until: None,
            about: self::list(get(incident, "platforms"))
                .filter_map(|name| {
                    let name = text(name);
                    Some(match name.as_str() {
                        "" => return None,
                        "windows" => "Windows".into(),
                        "macos" => "macOS".into(),
                        "android" => "Android".into(),
                        "ios" => "iOS".into(),
                        "ps4" | "ps5" => name.to_uppercase(),
                        "xbox" => "Xbox".into(),
                        "switch" => "Switch".into(),
                        _ => name,
                    })
                })
                .collect(),
            link: None,
        })
    };
    let work = self::list(get(json, "maintenances")).filter_map(|i| read(i, true));
    let incidents = self::list(get(json, "incidents")).filter_map(|i| read(i, false));
    (service, work.chain(incidents).collect())
}

/// PlayStation Network in a region: by country the services, each with parts,
/// and what is wrong with any of them. The texts are in the country's
/// language.
fn playstation(json: &Value, country: Option<&str>) -> Option<(Service, Vec<Problem>)> {
    let region = text(get(json, "regionName"));
    let mut countries = self::list(get(json, "countries"));
    let place = match country {
        Some(code) => {
            Some(countries.find(|place| get(place, "countryCode").as_str() == Some(code))?)
        }
        None => None,
    };
    let code = country.unwrap_or(&region);
    let service = Service {
        key: format!("playstation:{code}"),
        name: match country {
            Some(code) => format!("PlayStation Network ({code})"),
            None => "PlayStation Network".to_string(),
        },
        link: "https://status.playstation.com/".into(),
    };
    let mut problems: Vec<Problem> = Vec::new();
    let mut read = |statuses: &Value, part: String| {
        for status in self::list(statuses) {
            let id = text(get(status, "statusId"));
            if id.is_empty() {
                continue;
            }
            if let Some(known) = problems.iter_mut().find(|problem| problem.id == id) {
                // (In front of the devices.)
                if !part.is_empty() && !known.about.contains(&part) {
                    let first = usize::from(known.about.first() == Some(&known.title));
                    known.about.insert(first, part.clone());
                }
                continue;
            }
            let messages = path(status, &["message", "messages"]).as_object();
            let said = messages.and_then(|all| {
                let own = pick("en-", "pl-");
                let mut found = all.iter().find(|(locale, _)| locale.starts_with(own));
                found = found.or_else(|| all.iter().next());
                found.map(|(_, said)| text(said))
            });
            let kind = text(get(status, "statusType"));
            let planned = kind.to_lowercase().contains("maintenance");
            let mut about = vec![part.clone()];
            about.extend(self::list(get(status, "devices")).map(|device| {
                let known = text(path(device, &["deviceName"]));
                known.replace("PlayStation ", "PS")
            }));
            about.retain(|name| !name.is_empty() && name != "Other");
            problems.push(Problem {
                id,
                title: match part.is_empty() {
                    true => kind.clone(),
                    false => part.clone(),
                },
                text: paragraphs(&said.unwrap_or_default()),
                level: match (planned, kind.as_str()) {
                    (true, _) => Level::Planned,
                    (_, "Outage") => Level::Bad,
                    _ => Level::Some,
                },
                since: time(get(status, "startDate")),
                until: time(get(status, "endDate")).filter(|_| planned),
                about,
                link: None,
            });
        }
    };
    // In the country's language, or as the file calls it.
    let name = |thing: &Value, key: &str| {
        let own = get(thing, "i18n").as_object();
        let own = own.and_then(|names| {
            let wanted = pick("en-", "pl-");
            names.iter().find(|(locale, _)| locale.starts_with(wanted))
        });
        own.map_or_else(|| text(get(thing, key)), |(_, name)| text(name))
    };
    let places: Vec<&Value> = match place {
        Some(place) => vec![place],
        None => self::list(get(json, "countries")).collect(),
    };
    // (A country has once more what its services have, without their names.)
    for place in places {
        for service in self::list(get(place, "services")) {
            read(get(service, "status"), name(service, "serviceName"));
            for part in self::list(get(service, "resources")) {
                read(get(part, "status"), name(part, "resourceName"));
            }
        }
        read(get(place, "status"), String::new());
    }
    if country.is_none() {
        read(get(json, "status"), String::new());
    }
    Some((service, problems))
}

/// The Xbox network: groups of things people do ("Sign in"), each with its
/// state, in the language of the address.
fn xbox(url: &str, json: &Value) -> (Service, Vec<Problem>) {
    let asked = api(url).unwrap_or_else(|| url.to_string());
    let language = asked.split('/').next_back().unwrap_or("en-US");
    let language = language.split(['?', '#']).next().unwrap_or("en-US");
    let service = Service {
        key: "xbox".into(),
        name: "Xbox".into(),
        link: format!("https://support.xbox.com/{language}/xbox-live-status"),
    };
    let groups = ["CoreServices", "Titles"];
    let groups = groups.iter().flat_map(|key| self::list(get(json, key)));
    let mut problems = Vec::new();
    for scenario in groups.flat_map(|group| self::list(get(group, "Scenarios"))) {
        let state = text(path(scenario, &["Status", "Name"]));
        let title = text(get(scenario, "Name"));
        if title.is_empty() || matches!(state.as_str(), "" | "None") {
            continue;
        }
        let incident = self::list(get(scenario, "Incidents")).next();
        let incident = incident.unwrap_or(&Value::Null);
        let since = time(get(incident, "Begin"));
        let stage = text(path(incident, &["Stage", "Message"]));
        let mut said = paragraphs(&text(get(scenario, "Description")));
        said.push_str(&paragraphs(&stage));
        let id = js::to_string_or_empty(get(scenario, "Id"));
        problems.push(Problem {
            // The same thing may break again: another incident.
            id: format!("{id}:{}", since.as_deref().unwrap_or("")),
            title,
            text: said,
            level: match state.as_str() {
                "Impacted" => Level::Bad,
                _ => Level::Some,
            },
            since,
            until: None,
            about: Vec::new(),
            link: None,
        });
    }
    (service, problems)
}

/// Nintendo's network: what is wrong and the maintenance, written by hand.
/// `event_status`, after the page's script: of a problem 1 now, 0 over; of
/// maintenance 0 to come, 1 and 2 now, 3 over.
fn nintendo(url: &str, json: &Value) -> (Service, Vec<Problem>) {
    let service = Service {
        key: "nintendo".into(),
        name: "Nintendo".into(),
        link: url
            .split(['?', '#'])
            .next()
            .unwrap_or(url)
            .replace("status.json", "index.html"),
    };
    let read = |one: &Value, planned: bool| {
        let status = js::to_string_or_empty(get(one, "event_status"));
        if status.trim() == if planned { "3" } else { "0" } {
            return None;
        }
        let parts = |key: &str| -> Vec<String> {
            match get(one, key) {
                Value::Array(names) => names.iter().map(text).collect(),
                one => vec![text(one)],
            }
            .into_iter()
            .filter(|name| !name.is_empty())
            .collect()
        };
        let mut title = text(get(one, "software_title"));
        let services = parts("services");
        if title.is_empty() {
            title = services.join(", ");
        }
        if title.is_empty() {
            title = pick("Network service", "Usługi sieciowe").to_string();
        }
        let said = js::to_string_or_empty(get(one, "message"));
        let more = js::to_string_or_empty(get(one, "free_write"));
        let begin = text(get(one, "begin"));
        let id = crate::parsers::fnv(&format!("{planned}\n{title}\n{begin}"));
        // (Its times are those of the page's country, without a zone.)
        let when = [begin, text(get(one, "end"))].map(|time| html(&time));
        let when = when.join(" – ");
        let when = when.trim_matches([' ', '–']);
        let mut lines = format!("<p>{said}</p><p>{more}</p>");
        if !when.is_empty() {
            lines.push_str(&format!("<p>{when}</p>"));
        }
        let mut about = services;
        about.extend(parts("platform"));
        Some(Problem {
            id,
            title,
            text: lines,
            level: if planned { Level::Planned } else { Level::Bad },
            since: None,
            until: None,
            about,
            link: None,
        })
    };
    let wrong = self::list(get(json, "operational_statuses")).filter_map(|one| read(one, false));
    let work = self::list(get(json, "temporary_maintenances")).filter_map(|one| read(one, true));
    let problems = wrong.chain(work).collect();
    (service, problems)
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-25T18:00:00.000Z";
    const DISCORD: &str = "https://discordstatus.com/api/v2/summary.json";
    const LOL: &str = "https://status.riotgames.com/lol?region=eun1";

    fn check(url: &str, before: &[Value], answer: &Value, now: &str) -> Vec<Value> {
        let body = Body::new(answer.to_string());
        assert!(answered(url, &body), "{answer}");
        since(before, parse(url, &body), now)
    }

    fn statuspage(incidents: Value, work: Value) -> Value {
        json!({ "page": { "id": "srhpyqt94yxb", "name": "Discord", "url": "https://discordstatus.com" },
            "components": [], "incidents": incidents, "scheduled_maintenances": work,
            "status": { "indicator": "none", "description": "All Systems Operational" } })
    }

    /// As Cloudflare's page had them on 25.12.2026.
    fn incident(id: &str, name: &str, impact: &str) -> Value {
        json!({ "id": id, "name": name, "status": "investigating", "impact": impact,
            "created_at": "2026-12-25T16:45:00.797Z", "started_at": "2026-12-25T16:45:00.797Z",
            "resolved_at": null, "shortlink": format!("https://stspg.io/{id}"),
            "components": [{ "id": "c1", "name": "API" }, { "id": "c2", "name": "Gateway" }],
            "incident_updates": [
                { "id": "u2", "status": "investigating", "body": "Messages <1% late.\nWe're looking into it.", "display_at": "2026-12-25T16:50:00.000Z" },
                { "id": "u1", "status": "investigating", "body": "Older.", "display_at": "2026-12-25T16:45:00.000Z" }] })
    }

    #[test]
    fn what_breaks_and_works_again() {
        let quiet = statuspage(json!([]), json!([]));
        let first = check(DISCORD, &[], &quiet, NOW);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0]["title"], "🟢 Discord: all systems work");
        assert_eq!(first[0]["identityKey"], "status:srhpyqt94yxb");
        assert_eq!(check(DISCORD, &first, &quiet, NOW), first, "nothing new");

        let broken = statuspage(
            json!([incident("i1", "Message delays", "major")]),
            json!([]),
        );
        let red = check(DISCORD, &first, &broken, NOW);
        assert_eq!(red.len(), 2);
        assert_eq!(red[0]["title"], "🔴 Discord: Message delays");
        assert_eq!(
            red[0]["contentText"],
            "Messages <1% late.\nWe're looking into it.\nAffected: API, Gateway"
        );
        assert_eq!(red[0]["isoDate"], "2026-12-25T16:45:00.797Z");
        assert_eq!(red[0]["link"], "https://discordstatus.com/incidents/i1");
        assert_eq!(red[0]["categories"], json!(["Status", "API", "Gateway"]));
        assert_eq!(red[1]["identityKey"], first[0]["identityKey"]);
        assert!(red[1].get(FIELD).is_none() && red[1].get("service").is_none());
        assert_eq!(check(DISCORD, &red, &broken, NOW), red, "still broken");

        let green = check(DISCORD, &red, &quiet, "2026-12-25T19:00:00.000Z");
        assert_eq!(green.len(), 3);
        assert_eq!(green[0]["title"], "🟢 Discord: Message delays – fixed");
        assert_eq!(green[0]["contentText"], "It took 2 h 14 min.");
        assert_eq!(green[0]["isoDate"], "2026-12-25T19:00:00.000Z");
        assert_eq!(
            green[0]["link"],
            "https://discordstatus.com/incidents/i1#over"
        );
        let ids: std::collections::HashSet<&str> = green
            .iter()
            .filter_map(|e| e["identityKey"].as_str())
            .collect();
        assert_eq!(ids.len(), 3);
        assert_eq!(check(DISCORD, &green, &quiet, NOW), green);
        // Back for a moment: the same entry, which was posted.
        let again = check(DISCORD, &green, &broken, NOW);
        assert_eq!(again[0]["identityKey"], red[0]["identityKey"]);
        // As a post: the light in place of 📰, and in Polish.
        let text = crate::deliver::preview_payload(&red[0]).to_string();
        assert!(
            text.contains(r#""content":"**🔴 Discord: Message delays**""#),
            "{text}"
        );
        crate::words::in_polish(|| {
            let red = check(DISCORD, &first, &broken, NOW);
            assert!(
                red[0]["contentText"]
                    .as_str()
                    .unwrap()
                    .ends_with("Dotyczy: API, Gateway")
            );
            let green = check(DISCORD, &red, &quiet, "2026-12-28T18:00:00.000Z");
            assert_eq!(green[0]["title"], "🟢 Discord: Message delays – naprawione");
            assert_eq!(green[0]["contentText"], "Trwało 3 dni 1 godz.");
        });
    }

    #[test]
    fn much_at_once_is_one_post() {
        let first = check(DISCORD, &[], &statuspage(json!([]), json!([])), NOW);
        let three = json!([
            incident("i1", "Voice", "minor"),
            incident("i2", "Login", "critical"),
            incident("i3", "Media", "none"),
        ]);
        let red = check(DISCORD, &first, &statuspage(three, json!([])), NOW);
        assert_eq!(red.len(), 2);
        assert_eq!(red[0]["title"], "🔴 Discord: 3 problems");
        assert!(
            red[0]["contentText"]
                .as_str()
                .unwrap()
                .starts_with("**Voice**\nMessages <1% late."),
            "{}",
            red[0]["contentText"]
        );
        assert!(
            red[0]["link"]
                .as_str()
                .unwrap()
                .starts_with("https://discordstatus.com#")
        );
        // Two are over, one stays.
        let left = statuspage(json!([incident("i2", "Login", "critical")]), json!([]));
        let some = check(DISCORD, &red, &left, NOW);
        assert_eq!(some[0]["title"], "🟢 Discord: 2 problems – fixed");
        assert_eq!(
            some[0]["contentText"],
            "• Voice\n• Media\nIt took 1 h 14 min."
        );
        let all = check(DISCORD, &red, &statuspage(json!([]), json!([])), NOW);
        assert_eq!(all[0]["title"], "🟢 Discord: all systems work again");
        // The list does not grow for ever.
        let mut list = first;
        for round in 0..20 {
            let one = json!([incident(&format!("r{round}"), "Voice", "minor")]);
            list = check(DISCORD, &list, &statuspage(one, json!([])), NOW);
        }
        assert_eq!(list.len(), KEPT);
        assert_eq!(list[0]["title"], "🟠 Discord: Voice");
        assert_eq!(list[1]["title"], "🟢 Discord: Voice – fixed");
    }

    #[test]
    fn maintenance_has_its_times() {
        let mut work = incident("m1", "Database upgrade", "maintenance");
        work["scheduled_for"] = json!("2026-12-28T09:00:00.000Z");
        work["scheduled_until"] = json!("2026-12-28T12:00:00.000Z");
        let planned = statuspage(json!([]), json!([work]));
        let first = check(DISCORD, &[], &statuspage(json!([]), json!([])), NOW);
        let list = check(DISCORD, &first, &planned, NOW);
        assert_eq!(list[0]["title"], "🔧 Discord: Database upgrade");
        assert_eq!(list[0]["isoDate"], NOW);
        let text = crate::deliver::preview_payload(&list[0]).to_string();
        assert!(
            text.contains("🔧 **Maintenance** · from <t:1798448400:f> (<t:1798448400:R>) until <t:1798459200:f> (<t:1798459200:R>)"),
            "{text}"
        );
        assert!(!text.contains("Claim"));
        let over = check(
            DISCORD,
            &list,
            &statuspage(json!([]), json!([])),
            "2026-12-28T11:30:00.000Z",
        );
        assert_eq!(
            over[0]["title"],
            "🟢 Discord: Database upgrade – maintenance is over"
        );
        assert_eq!(over[0]["contentText"], "It took 2 h 30 min.");
        // Taken back before it began: no time.
        let gone = check(DISCORD, &list, &statuspage(json!([]), json!([])), NOW);
        assert_eq!(gone[0]["contentText"], "");
        // Left out when asked for.
        let quiet = format!("{DISCORD}#incidents");
        let first = check(&quiet, &[], &statuspage(json!([]), json!([])), NOW);
        assert_eq!(check(&quiet, &first, &planned, NOW), first);
    }

    /// OpenAI's page, made with incident.io.
    #[test]
    fn a_page_that_leaves_out_what_is_empty() {
        let page = json!({ "id": "01J", "name": "OpenAI", "url": "https://status.openai.com/" });
        let state =
            |indicator: &str, words: &str| json!({ "indicator": indicator, "description": words });
        let part = |name: &str, status: &str| json!({ "name": name, "status": status });
        let quiet = json!({ "page": page, "status": state("none", "All Systems Operational"),
            "components": [part("Sora", "operational"), part("Login", "operational")] });
        let url = "https://status.openai.com/api/v2/summary.json";
        let first = check(url, &[], &quiet, NOW);
        assert_eq!(first[0]["title"], "🟢 OpenAI: all systems work");
        let mut broken = quiet.clone();
        broken["incidents"] = json!([incident("01M", "Errors", "critical")]);
        broken["status"] = state("critical", "Major Outage");
        let list = check(url, &first, &broken, NOW);
        assert_eq!(list[0]["title"], "🔴 OpenAI: Errors");
        assert_eq!(list[0]["link"], "https://status.openai.com/incidents/01M");
        // Broken, and no incident that says what.
        let mut dumb = quiet.clone();
        dumb["status"] = state("minor", "Partially Degraded Service");
        dumb["components"] = json!([part("Sora", "partial_outage"), part("Login", "operational")]);
        let list = check(url, &first, &dumb, NOW);
        assert_eq!(list[0]["title"], "🟠 OpenAI: Partially Degraded Service");
        assert_eq!(list[0]["contentText"], "Affected: Sora");
        // The list of all incidents: the solved ones do not count.
        let url = "https://status.openai.com/api/v2/incidents.json";
        let mut solved = incident("01L", "Older", "major");
        solved["status"] = json!("resolved");
        let list = |incidents: Value| json!({ "page": page, "incidents": incidents });
        let first = check(url, &[], &list(json!([solved])), NOW);
        assert_eq!(first[0]["title"], "🟢 OpenAI: all systems work");
        let answer = list(json!([incident("01M", "Errors", "critical"), solved]));
        assert_eq!(
            check(url, &first, &answer, NOW)[0]["title"],
            "🔴 OpenAI: Errors"
        );
    }

    // Shortened from the file of 25.12.2026.
    fn riot_file(incidents: Value) -> Value {
        json!({ "id": "EUN1", "name": "EU Nordic & East", "locales": ["en_US", "pl_PL"], "maintenances": [], "incidents": incidents })
    }

    fn riot_incident() -> Value {
        json!({ "id": 13987, "created_at": "2026-12-25T08:58:28.743029+00:00", "updated_at": null,
            "titles": [{ "locale": "de_DE", "content": "Probleme mit dem Gameplay" }, { "locale": "en_US", "content": "Gameplay Issues" }, { "locale": "pl_PL", "content": "Problemy z rozgrywką" }],
            "updates": [
                { "id": 1, "created_at": "2026-12-25T08:58:28.743027+00:00", "publish": true,
                  "translations": [{ "locale": "en_US", "content": "We're aware of an issue." }, { "locale": "pl_PL", "content": "Wiemy o problemie." }] },
                { "id": 2, "created_at": "2026-12-25T09:58:28.743027+00:00", "publish": true,
                  "translations": [{ "locale": "en_US", "content": "A fix is on its way." }, { "locale": "pl_PL", "content": "Naprawa w drodze." }] },
                { "id": 3, "created_at": "2026-12-25T10:58:28.743027+00:00", "publish": false, "translations": [{ "locale": "en_US", "content": "Hidden." }] }],
            "platforms": ["macos", "windows"], "incident_severity": "critical" })
    }

    #[test]
    fn riot_in_the_language_of_the_posts() {
        let file = "https://lol.secure.dyn.riotcdn.net/channels/public/x/status/eun1.json";
        assert_eq!(api(LOL).as_deref(), Some(file));
        assert_eq!(api(file), None, "the file itself");
        assert_eq!(
            api("https://status.riotgames.com/tft?region=euw1&locale=pl_PL").as_deref(),
            Some(
                "https://teamfighttactics.secure.dyn.riotcdn.net/channels/public/x/status/euw1.json"
            )
        );
        for url in [LOL, file] {
            let first = check(url, &[], &riot_file(json!([])), NOW);
            assert_eq!(
                first[0]["title"],
                "🟢 League of Legends (EUNE): all systems work"
            );
            let list = check(url, &first, &riot_file(json!([riot_incident()])), NOW);
            assert_eq!(
                list[0]["title"],
                "🔴 League of Legends (EUNE): Gameplay Issues"
            );
            assert_eq!(
                list[0]["contentText"],
                "A fix is on its way.\nAffected: macOS, Windows"
            );
            assert_eq!(
                list[0]["link"],
                "https://status.riotgames.com/lol?region=eun1&locale=en_US#13987"
            );
            assert_eq!(list[0]["identityKey"], "status:riot:lol:eun1:13987");
        }
        crate::words::in_polish(|| {
            let first = check(LOL, &[], &riot_file(json!([])), NOW);
            let list = check(LOL, &first, &riot_file(json!([riot_incident()])), NOW);
            assert_eq!(
                list[0]["title"],
                "🔴 League of Legends (EUNE): Problemy z rozgrywką"
            );
            assert_eq!(
                list[0]["contentText"],
                "Naprawa w drodze.\nDotyczy: macOS, Windows"
            );
        });
        let german = format!("{LOL}&locale=de_DE");
        let first = check(&german, &[], &riot_file(json!([])), NOW);
        let list = check(&german, &first, &riot_file(json!([riot_incident()])), NOW);
        assert_eq!(
            list[0]["title"],
            "🔴 League of Legends (EUNE): Probleme mit dem Gameplay"
        );
    }

    // Shortened from the file of 25.12.2026, Russia's part as Poland's.
    #[test]
    fn playstation_by_country() {
        let status = json!([{ "statusId": "5ea803e2", "startDate": "2026-12-25T05:56:50.091+00:00", "statusType": "Outage",
            "devices": [{ "deviceName": "PlayStation 5" }, { "deviceName": "Web" }, { "deviceName": "Other" }],
            "message": { "messageKey": "tbone.playStationStore.outage", "messages": { "pl-PL": "Możesz mieć problemy ze sklepem." } } }]);
        let file = |status: Value, foreign: Value| {
            let store = |status: Value| {
                json!({ "serviceId": "PlayStation_Store", "serviceName": "PlayStation Store", "i18n": { "pl-PL": "Sklep PlayStation" },
                "status": status, "resources": [{ "status": status, "resourceName": "Browse", "i18n": {} }] })
            };
            json!({ "regionName": "SCEE", "status": foreign.clone(), "countries": [
                { "countryCode": "RU", "countryName": "Russia", "status": [], "services": [store(foreign)] },
                { "countryCode": "PL", "countryName": "Poland", "status": [], "services": [store(status)] }] })
        };
        let url = "https://status.playstation.com/data/statuses/region/SCEE.json#PL";
        let first = check(url, &[], &file(json!([]), status.clone()), NOW);
        assert_eq!(
            first[0]["title"], "🟢 PlayStation Network (PL): all systems work",
            "Russia's"
        );
        let list = check(url, &first, &file(status.clone(), json!([])), NOW);
        assert_eq!(
            list[0]["title"],
            "🔴 PlayStation Network (PL): PlayStation Store"
        );
        assert_eq!(
            list[0]["contentText"],
            "Możesz mieć problemy ze sklepem.\nAffected: Browse, PS5, Web"
        );
        crate::words::in_polish(|| {
            let list = check(url, &first, &file(status, json!([])), NOW);
            assert_eq!(
                list[0]["title"],
                "🔴 PlayStation Network (PL): Sklep PlayStation"
            );
        });
        // A country that is not in the file: nothing is known.
        let none = Body::new(file(json!([]), json!([])).to_string());
        assert!(
            parse(
                "https://status.playstation.com/data/statuses/region/SCEE.json#US",
                &none
            )
            .is_empty()
        );
    }

    #[test]
    fn xbox_by_what_people_do() {
        let file = |state: &str, incidents: Value| {
            let scenario = |id: u32, name: &str, state: &str, incidents: Value| {
                json!({ "Id": id, "Name": name,
                "Status": { "Name": state, "Id": 2 }, "Devices": [], "Incidents": incidents, "Description": "You may not be able to sign in." })
            };
            json!({ "Status": { "Overall": { "State": state, "Id": 2, "LastUpdated": NOW } },
                "CoreServices": [{ "Id": 23, "Name": "Account & profile", "Status": { "Name": state }, "Scenarios": [
                    scenario(35048, "Sign-in", state, incidents), scenario(35049, "Profile", "None", json!([]))] }],
                "Titles": [] })
        };
        let page = "https://support.xbox.com/pl-PL/xbox-live-status";
        assert_eq!(
            api(page).as_deref(),
            Some("https://xnotify.xboxlive.com/servicestatusv6/PL/pl-PL")
        );
        let first = check(page, &[], &file("None", json!([])), NOW);
        assert_eq!(first[0]["title"], "🟢 Xbox: all systems work");
        assert_eq!(first[0]["link"], page);
        // As it was on 22.12.2026.
        let incident = json!([{ "Id": 1, "Begin": "2026-12-25T10:30:00.0000000+00:00", "End": null, "Stage": { "Name": "Working", "Message": "We're working on the issue" } }]);
        let list = check(page, &first, &file("Impacted", incident), NOW);
        assert_eq!(list[0]["title"], "🔴 Xbox: Sign-in");
        assert_eq!(
            list[0]["contentText"],
            "You may not be able to sign in.\nWe're working on the issue"
        );
        assert_eq!(list[0]["isoDate"], "2026-12-25T10:30:00.000Z");
        // The file's own address, and one without a language.
        let api = "https://xnotify.xboxlive.com/servicestatusv6/PL/pl-PL";
        assert_eq!(
            check(api, &[], &file("None", json!([])), NOW)[0]["link"],
            page
        );
        assert_eq!(
            super::api("https://support.xbox.com/xbox-live-status"),
            None
        );
    }

    #[test]
    fn nintendos_notices() {
        let url = "https://www.nintendo.co.jp/netinfo/en_US/status.json";
        let file = |wrong: Value, work: Value| json!({ "lang": "en_US", "categories": [], "operational_statuses": wrong, "temporary_maintenances": work });
        let one = |status: &str| {
            json!({ "software_title": "Nintendo eShop", "platform": ["Nintendo Switch"], "services": ["Network services"],
            "message": "Some users cannot connect.<br>We are sorry.", "begin": "Friday, December 25, 2026 9 :00 AM", "end": "", "event_status": status })
        };
        let first = check(url, &[], &file(json!([]), json!([])), NOW);
        assert_eq!(
            first[0]["link"],
            "https://www.nintendo.co.jp/netinfo/en_US/index.html"
        );
        let list = check(url, &first, &file(json!([one("1")]), json!([])), NOW);
        assert_eq!(list[0]["title"], "🔴 Nintendo: Nintendo eShop");
        assert_eq!(
            list[0]["contentText"],
            "Some users cannot connect.\nWe are sorry.\nFriday, December 25, 2026 9 :00 AM\nAffected: Network services, Nintendo Switch"
        );
        // Said to be over while it is still in the file.
        let over = check(url, &list, &file(json!([one("0")]), json!([])), NOW);
        assert_eq!(over[0]["title"], "🟢 Nintendo: Nintendo eShop – fixed");
        let work = check(url, &first, &file(json!([]), json!([one("0")])), NOW);
        assert_eq!(work[0]["title"], "🔧 Nintendo: Nintendo eShop");
        assert_eq!(
            check(url, &work, &file(json!([]), json!([one("1")])), NOW),
            work,
            "it began"
        );
        let over = check(url, &work, &file(json!([]), json!([one("3")])), NOW);
        assert_eq!(
            over[0]["title"],
            "🟢 Nintendo: Nintendo eShop – maintenance is over"
        );
    }

    #[test]
    fn other_addresses_and_answers() {
        for url in [
            "https://discordstatus.com/history.atom",
            "https://status.riotgames.com/lol",
            "https://status.riotgames.com/unknown?region=eun1",
            "https://status.riotgames.com/lol?region=../x",
            "https://xnotify.xboxlive.com/servicestatusv6",
        ] {
            assert!(!is_status(url), "{url}");
        }
        for answer in ["", "[]", "{}", "<html>", r#"{"page":{},"incidents":null}"#] {
            assert!(!answered(DISCORD, &Body::new(answer.into())), "{answer}");
            assert!(parse(DISCORD, &Body::new(answer.into())).is_empty());
        }
        // A list saved by another version has no state: a beginning.
        let answer = statuspage(json!([incident("i1", "A", "major")]), json!([]));
        let list = check(DISCORD, &[json!({ "title": "x" })], &answer, NOW);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["title"], "🔴 Discord: 1 problem");
        assert_eq!(
            list[0]["contentText"],
            "**A**\nMessages <1% late.\nWe're looking into it."
        );
    }
}
