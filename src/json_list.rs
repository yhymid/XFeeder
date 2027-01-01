//! The JSON answer of any API, read as a feed (`Settings.JsonLists`).
//!
//! ```json
//! "Settings": { "JsonLists": {
//!   "https://catalog.gog.com/v1/catalog": {
//!     "items": "products",
//!     "title": "{title}, {price.final}",
//!     "link": "https://www.gog.com/pl/game/{slug}",
//!     "image": "coverHorizontal",
//!     "id": "{id}:{price.final}"
//!   }
//! } }
//! ```
//!
//! XFeeder reads the usual names (`title`, `url`, `published_at`, …) by
//! itself (`parsers::parse_api_x`); this says where they are when an API calls
//! them something else, or puts them deeper. `HtmlLists` is the same for pages.
//!
//! Some APIs it knows (`known`): their address is enough, or that of the page
//! that people see (`https://www.protondb.com/app/1245620`).
//!
//! A value is a path into an entry: names and numbers with dots between them
//! (`mission.description`, `images.0.url`, `-1` for the last), `*` or a name on a list for each
//! of its members (`tags.name`), `|` for the first of several that is there
//! (`url|story_url`), `/` in front of what stands in the answer itself, next to
//! the list (`/currency`). With `{…}` in it, it is a text with paths in it. A list
//! of values is read until one says something. What stands in `items` is the
//! list; without it the answer itself is, or the one
//! entry. In an object of entries `@key` is the name of each.
//!
//! `id` is what makes an entry a new one (else its link does). `watch` is
//! something in it that changes, a price, a state: when it is not what it was
//! at the last check, the entry comes again and says what it was (`since`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::diag::{sanitize_text, sanitize_url};
use crate::js;
use crate::text::entry_identity;
use crate::words::pick;

/// At most this many entries from one answer. (Lists of all there is, with a
/// state for each that is watched: 1,167 games with an anti-cheat.)
const MAX_ITEMS: usize = 2_000;
/// So many entries that are watched are remembered when they are gone.
const GONE: usize = 100;

const KEYS: [&str; 13] = [
    "items",
    "title",
    "link",
    "text",
    "date",
    "image",
    "author",
    "id",
    "categories",
    "starts",
    "until",
    "watch",
    "maxItems",
];

fn lists(root: &Value) -> &Value {
    js::path(root, &["Settings", "JsonLists"])
}

/// The options for `url`: those of the longest beginning of it in the config,
/// else those of an API that is known. (Options for a whole catalog, without a
/// `?`, are not meant for its free games and discounts, which have a reader.)
pub fn options<'a>(root: &'a Value, url: &str) -> Option<Cow<'a, Map<String, Value>>> {
    let written = lists(root).as_object().and_then(|lists| {
        let read = crate::free_games::is_one_of_many(url);
        let ours = lists
            .iter()
            .filter(|(prefix, _)| !prefix.is_empty() && url.starts_with(prefix.as_str()))
            .filter(|(prefix, _)| !read || prefix.contains('?'));
        ours.max_by_key(|(prefix, _)| prefix.len())
    });
    match written {
        Some((_, options)) => options.as_object().map(Cow::Borrowed),
        None => match known(url)? {
            (_, Value::Object(options)) => Some(Cow::Owned(options)),
            _ => None,
        },
    }
}

/// The address of the API behind the page that people see.
pub fn api(url: &str) -> Option<String> {
    let (address, _) = known(url)?;
    (address != url.split('#').next().unwrap_or(url)).then_some(address)
}

/// APIs that XFeeder knows, looked at on 25.12.2026: the address to ask and
/// what stands where. None of them wants a key.
fn known(url: &str) -> Option<(String, Value)> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<&str> = parsed.path_segments()?.filter(|p| !p.is_empty()).collect();
    let asked = |names: [&str; 2]| {
        let mut pairs = parsed.query_pairs();
        let found = pairs.find(|(key, value)| names.contains(&key.as_ref()) && !value.is_empty());
        found.map(|(_, value)| value.into_owned())
    };
    let same = || url.split('#').next().unwrap_or(url).to_string();
    Some(match (host, parts.as_slice()) {
        // How well a game runs on Linux and the Steam Deck, by its players.
        ("protondb.com", ["app", app] | ["api", "v1", "reports", "summaries", app]) => {
            let app: u32 = app.strip_suffix(".json").unwrap_or(app).parse().ok()?;
            let address = format!("https://www.protondb.com/api/v1/reports/summaries/{app}.json");
            let how = json!({
                "title": "ProtonDB: {tier}",
                "text": pick(
                    "**Reports:** {total}<br>**Lately:** {trendingTier}<br>**At best:** {bestReportedTier}",
                    "**Raporty:** {total}<br>**Ostatnio:** {trendingTier}<br>**Najlepiej:** {bestReportedTier}",
                ),
                "link": format!("https://www.protondb.com/app/{app}"),
                "watch": "tier",
            });
            (address, how)
        }
        // Games with an anti-cheat, and whether they run on Linux.
        ("areweanticheatyet.com", []) => {
            let address = "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json";
            let how = json!({
                "title": "{name}: {status}",
                "text": "**Anti-cheat:** {anticheats}<br>{updates.-1.name}<br>{notes.*.0}",
                "image": ["logo", "https://cdn.cloudflare.steamstatic.com/steam/apps/{storeIds.steam}/header.jpg"],
                "link": "https://areweanticheatyet.com/game/{slug}",
                "date": "dateChanged",
                "categories": "status",
                "id": "slug",
                "watch": "status",
            });
            (address.into(), how)
        }
        // Launches into space; one that is put off comes again.
        ("ll.thespacedevs.com", [_, "launches", "upcoming"]) => {
            let text = pick(
                "{mission.description}<br>**From:** {pad.name}, {pad.location.name}<br>**Status:** {status.name}",
                "{mission.description}<br>**Skąd:** {pad.name}, {pad.location.name}<br>**Stan:** {status.name}",
            );
            let how = json!({
                "items": "results",
                "title": "{name}",
                "text": text,
                "image": "image.image_url",
                "author": "launch_service_provider.name",
                "link": "https://spacelaunchnow.me/launch/{slug}",
                "date": "last_updated",
                "starts": "net",
                "id": "id",
                "watch": "net",
            });
            (same(), how)
        }
        // Stories on Hacker News with a word in them: the search page's address.
        ("hn.algolia.com", [] | ["api", "v1", "search" | "search_by_date"]) => {
            let address = match parts.is_empty() {
                true => {
                    let word = asked(["query", "q"])?;
                    let form = url::form_urlencoded::byte_serialize(word.as_bytes());
                    let word: String = form.collect();
                    format!("https://hn.algolia.com/api/v1/search_by_date?tags=story&query={word}")
                }
                false => same(),
            };
            let discussion = "https://news.ycombinator.com/item?id={objectID}";
            let comments = pick("Comments", "Komentarze");
            let how = json!({
                "items": "hits",
                "title": "title|story_title",
                "link": ["url", discussion],
                "text": format!("{{story_text|comment_text}}<br><a href=\"{discussion}\">{comments} ({{num_comments}})</a>"),
                "date": "created_at",
                "author": "author",
                "id": "objectID",
            });
            (address, how)
        }
        // The Polish central bank: currencies and gold.
        ("api.nbp.pl", ["api", "exchangerates", "rates", _, _, ..]) => {
            let how = json!({
                "items": "rates",
                "title": "1 {/code} = {mid|ask} zł",
                "text": pick("Table {no}", "Tabela {no}"),
                "date": "effectiveDate",
                "id": "no",
            });
            (same(), how)
        }
        ("api.nbp.pl", ["api", "cenyzlota", ..]) => {
            let title = pick("Gold: {cena} zł/g", "Złoto: {cena} zł/g");
            (
                same(),
                json!({ "title": title, "date": "data", "id": "data" }),
            )
        }
        // The air at a station in Poland.
        ("api.gios.gov.pl", ["pjp-api", _, "rest", "aqindex", "getIndex", station]) => {
            let title = match pick("", "pl") {
                "" => format!("Air at station {station}: {{AqIndex.Nazwa kategorii indeksu}}"),
                _ => format!("Powietrze, stacja {station}: {{AqIndex.Nazwa kategorii indeksu}}"),
            };
            let how = json!({
                "title": title,
                "id": "AqIndex.Identyfikator stacji pomiarowej",
                "watch": "AqIndex.Nazwa kategorii indeksu",
            });
            (same(), how)
        }
        _ => return None,
    })
}

/// What is wrong with `Settings.JsonLists`.
pub fn problems(root: &Value) -> Vec<String> {
    let all = lists(root);
    if all.is_null() {
        return Vec::new();
    }
    let Some(lists) = all.as_object() else {
        return vec!["Settings.JsonLists must be an object of URL prefixes.".into()];
    };
    let mut problems = Vec::new();
    for (prefix, options) in lists {
        let label = format!("Settings.JsonLists[\"{}\"]", sanitize_url(prefix));
        if !(prefix.starts_with("https://") || prefix.starts_with("http://")) {
            problems.push(format!("{label} is not an http(s) URL prefix."));
        }
        let Some(options) = options.as_object() else {
            problems.push(format!(
                "{label} must be an object: {{ \"title\": \"…\" }}."
            ));
            continue;
        };
        if !options.contains_key("title") {
            problems.push(format!("{label} needs a title."));
        }
        for (key, value) in options {
            let number = |n: u64| (1..=MAX_ITEMS as u64).contains(&n);
            if !KEYS.contains(&key.as_str()) {
                let key = sanitize_text(key);
                problems.push(format!("{label}: \"{key}\" is ignored."));
            } else if key == "maxItems" {
                if !value.as_u64().is_some_and(number) {
                    problems.push(format!("{label}.maxItems must be 1 to {MAX_ITEMS}."));
                }
            } else if !(value.is_string() || key != "items" && texts(value)) {
                problems.push(format!("{label}.{key} must be a text."));
            }
        }
    }
    problems
}

/// Several ways to the same thing.
fn texts(value: &Value) -> bool {
    let list = value.as_array();
    list.is_some_and(|list| !list.is_empty() && list.iter().all(Value::is_string))
}

/// One entry of the answer, with its name when they are in an object.
#[derive(Clone, Copy)]
struct Item<'a> {
    key: Option<&'a str>,
    value: &'a Value,
    /// The whole answer.
    root: &'a Value,
}

impl<'a> Item<'a> {
    fn at(&self, path: &str) -> Vec<&'a Value> {
        match path.trim_start().strip_prefix('/') {
            Some(path) => at(self.root, path),
            None => at(self.value, path),
        }
    }
}

/// What stands at `path`: nothing, one thing or several.
fn at<'a>(value: &'a Value, path: &str) -> Vec<&'a Value> {
    let mut found = vec![value];
    for step in path.trim().split('.').filter(|step| !step.is_empty()) {
        let mut next: Vec<&Value> = Vec::new();
        for value in found {
            match (value, step) {
                (Value::Array(list), "*") => next.extend(list),
                (Value::Object(map), "*") => next.extend(map.values()),
                (Value::Array(list), step) => match step.parse::<isize>() {
                    // (`-1` is the last one.)
                    Ok(number) if number < 0 => {
                        let from_end = list.len().checked_sub(number.unsigned_abs());
                        next.extend(from_end.and_then(|at| list.get(at)));
                    }
                    Ok(number) => next.extend(list.get(number.unsigned_abs())),
                    Err(_) => next.extend(list.iter().filter_map(|member| member.get(step))),
                },
                (Value::Object(map), step) => next.extend(map.get(step)),
                _ => {}
            }
        }
        found = next;
    }
    found
}

/// A text, a number, or a list of them as "a, b".
fn said(value: &Value) -> String {
    match value {
        Value::Null | Value::Object(_) => String::new(),
        Value::Array(list) => {
            let all = list.iter().map(said).filter(|text| !text.is_empty());
            all.collect::<Vec<_>>().join(", ")
        }
        Value::String(text) => crate::text::clean_invisible(text).trim().to_string(),
        other => js::to_string(other),
    }
}

/// The first of the paths (`a|b`) that says something.
fn first(item: Item<'_>, paths: &str) -> String {
    for path in paths.split('|').map(str::trim) {
        if path == "@key" {
            return item.key.unwrap_or("").to_string();
        }
        let found = item.at(path).into_iter().map(said);
        let found: Vec<String> = found.filter(|text| !text.is_empty()).collect();
        if !found.is_empty() {
            return found.join(", ");
        }
    }
    String::new()
}

/// What a value is for.
#[derive(Clone, Copy, PartialEq)]
enum For {
    /// A line: the title, a name.
    Line,
    /// An address: nothing when a part of it is not there.
    Address,
    /// The text of the post, HTML.
    Text,
}

/// A path, or a text with paths in `{…}`.
fn fill(item: Item<'_>, how: &str, goal: For) -> String {
    let value = |paths: &str| {
        let value = first(item, paths);
        match goal {
            For::Text => markup(value),
            _ => value,
        }
    };
    // (An address is itself.)
    if how.starts_with("https://") && !how.contains('{') {
        return how.to_string();
    }
    if !how.contains('{') {
        return value(how);
    }
    let (mut out, mut rest) = (String::with_capacity(how.len() + 40), how);
    let (mut paths, mut empty) = (0, 0);
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|end| start + end) else {
            break;
        };
        out.push_str(&rest[..start]);
        let value = value(&rest[start + 1..end]);
        paths += 1;
        empty += usize::from(value.is_empty());
        out.push_str(&value);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    if (paths > 0 && empty == paths) || (goal == For::Address && empty > 0) {
        return String::new();
    }
    // "Falcon 9 – " when the last part is not there.
    let ends = |c: char| c.is_whitespace() || "–—-:·|,".contains(c);
    match empty {
        0 => out,
        _ => out.trim_matches(ends).to_string(),
    }
}

/// A value in a text of HTML.
fn markup(value: String) -> String {
    let html = crate::parsers::as_markup(value.clone());
    match html.contains('<') {
        true => html,
        false => html.replace("\r\n", "\n").replace('\n', "<br>"),
    }
}

/// The text of a post. A line of it (up to `<br>`) that has nothing to say is
/// left out: "Released: " of a game without a date.
fn text(item: Item<'_>, how: &str) -> String {
    let how = how.replace('\n', "<br>");
    let mut lines: Vec<String> = Vec::new();
    for line in how.split("<br>") {
        let filled = fill(item, line, For::Text);
        if !filled.is_empty() || line.trim().is_empty() {
            lines.push(filled);
        }
    }
    lines.join("<br>")
}

/// The answer of Hacker News' search with the lines that its authors typed.
fn typed(data: &Value) -> Value {
    let mut data = data.clone();
    let hits = data.get_mut("hits").and_then(Value::as_array_mut);
    for hit in hits.into_iter().flatten() {
        for key in ["story_text", "comment_text"] {
            if let Some(said) = hit.get_mut(key)
                && let Some(html) = said.as_str()
            {
                *said = Value::String(crate::typed::at_hacker_news(html));
            }
        }
    }
    data
}

/// The entries, or `None` when there is no list where one should be.
pub fn parse(url: &str, data: &Value, options: &Map<String, Value>) -> Option<Vec<Value>> {
    let lines =
        (url.starts_with("https://hn.algolia.com/") && crate::text::tidy()).then(|| typed(data));
    let data = lines.as_ref().unwrap_or(data);
    let ways = |key: &str| -> Vec<&str> {
        match options.get(key) {
            Some(Value::Array(ways)) => ways.iter().filter_map(Value::as_str).collect(),
            way => way.and_then(Value::as_str).into_iter().collect(),
        }
    };
    let place_of = ways("items").first().copied().unwrap_or("");
    let list = match place_of {
        "" => Some(data),
        path => at(data, path).into_iter().next(),
    }?;
    let one = |value| Item {
        key: None,
        value,
        root: data,
    };
    let items: Vec<Item> = match (list, place_of) {
        (Value::Array(list), _) => list.iter().map(one).collect(),
        // The answer is the entry.
        (Value::Object(_), "") => vec![one(list)],
        (Value::Object(map), _) => map
            .iter()
            .map(|(key, value)| Item {
                key: Some(key),
                value,
                root: data,
            })
            .collect(),
        _ => return None,
    };
    // What tells its entries apart, for `since`.
    let way = ["items", "id", "link", "title", "watch"].map(|key| match key {
        // (Another title is another entry only where nothing else is known.)
        "title" if options.contains_key("id") || options.contains_key("link") => Value::Null,
        key => options.get(key).cloned().unwrap_or(Value::Null),
    });
    let way = crate::parsers::fnv(&json!(way).to_string());
    let max = options.get("maxItems").and_then(Value::as_u64);
    let max = max.map_or(MAX_ITEMS, |n| (n as usize).clamp(1, MAX_ITEMS));
    let now = std::cell::OnceCell::new();
    let entries = items.into_iter().filter_map(|item| {
        // The first way that says something.
        let filled = |key: &str, goal: For| -> String {
            let mut said = ways(key).into_iter().map(|how| fill(item, how, goal));
            said.find(|text| !text.is_empty()).unwrap_or_default()
        };
        let title = filled("title", For::Line);
        if title.is_empty() {
            return None;
        }
        let some = |text: String| match text.is_empty() {
            true => Value::Null,
            false => json!(text),
        };
        let link = filled("link", For::Address);
        let mut texts = ways("text").into_iter().map(|how| text(item, how));
        let body = texts.find(|text| !text.is_empty()).unwrap_or_default();
        let time = |key: &str| {
            ways(key).into_iter().find_map(|how| {
                // (A number is a time as well.)
                let own = match how.contains(['{', '|']) {
                    false => item.at(how).into_iter().next().cloned(),
                    true => Some(some(fill(item, how, For::Line))),
                };
                crate::text::parse_date(&own?)
            })
        };
        let date = time("date");
        let date = date.unwrap_or_else(|| now.get_or_init(crate::text::now_iso).clone());
        let id = filled("id", For::Line);
        let guid = [&id, &link, &title]
            .into_iter()
            .find(|text| !text.is_empty());
        let categories = filled("categories", For::Line);
        let categories = categories.split(", ").filter(|word| !word.is_empty());
        let mut entry = json!({
            "title": title,
            "link": some(link.clone()),
            "contentSnippet": crate::parsers::snippet(&body, 500),
            "isoDate": date,
            "enclosure": some(filled("image", For::Address)),
            "author": some(filled("author", For::Line)),
            "guid": guid,
            "categories": categories.collect::<Vec<_>>(),
            "way": way,
        });
        let own = guid.map_or("", String::as_str).to_string();
        if options.contains_key("watch") {
            let watched = filled("watch", For::Line);
            // (A history knows the guid as well: not the number of what is
            // watched, or it would be sent once.)
            let key = json!(format!("{}#{own}:{watched}", place(url)));
            entry["guid"] = key.clone();
            entry["identityKey"] = key;
            entry["watched"] = json!([own, watched]);
        } else if !id.is_empty() {
            entry["identityKey"] = json!(format!("{}#{id}", place(url)));
        }
        let body = crate::parsers::rich(&body);
        if !body.is_empty() {
            entry["contentText"] = json!(body);
        }
        let (starts, until) = (time("starts"), time("until"));
        if starts.is_some() || until.is_some() {
            entry["offer"] = json!({ "status": "When", "starts": starts, "until": until });
        }
        Some(entry)
    });
    Some(entries.take(max).collect())
}

/// Whether the entries of `url` have numbers of their own.
pub fn has_ids(root: &Value, url: &str) -> bool {
    let own =
        |options: &Map<String, Value>| options.contains_key("id") || options.contains_key("watch");
    options(root, url).is_some_and(|options| own(&options))
}

/// How a list was read, when it was by `JsonLists`.
fn way(list: &[Value]) -> Option<&str> {
    list.iter().find_map(|entry| js::trimmed_str(&entry["way"]))
}

pub fn has_way(list: &[Value]) -> bool {
    way(list).is_some()
}

/// `items`, read now, compared with `before`, the list of the last check: an
/// entry whose watched value changed is a new one, also when it goes back to
/// a value that it had (a price goes up again, and down again). One whose
/// value is gone for once has not changed, and one that is gone from the list
/// stays at its end, or it would be new when it is back.
///
/// A list that is read in another way than the last one, since `JsonLists`
/// was added for it or changed, has other identities: all it has counts as
/// seen, or it would go out again.
pub fn since(before: &[Value], mut items: Vec<Value>, now: &str) -> Vec<Value> {
    // (Nothing on the list for once is no other way.)
    if !before.is_empty() && !items.is_empty() && way(before) != way(&items) {
        for item in &mut items {
            item["oldEntry"] = json!(true);
        }
        return items;
    }
    // `watched`: the entry's own number and the value.
    let part = |entry: &Value, at: usize| js::to_string_or_empty(&entry["watched"][at]);
    let watched = || before.iter().filter(|last| last["watched"].is_array());
    let known: HashMap<String, &Value> = watched().map(|last| (part(last, 0), last)).collect();
    for item in items.iter_mut().filter(|item| item["watched"].is_array()) {
        let Some(last) = known.get(&part(item, 0)) else {
            crate::price::changed(&Value::Null, item, now);
            continue;
        };
        let (value, had) = (part(item, 1), part(last, 1));
        let told = crate::price::told(last, item, &had, &value, now);
        let news = told.as_ref().map_or(value != had, |told| told.news);
        if value.is_empty() || value == had && !news {
            for field in ["watched", "was", "guid", "identityKey", "told", "held"] {
                if let Some(value) = last.get(field) {
                    item[field] = value.clone();
                }
            }
        } else {
            let key = json!(format!("{}@{now}", js::to_string(&item["identityKey"])));
            item["guid"] = key.clone();
            item["identityKey"] = key;
            item["was"] = json!(told.as_ref().map_or(had.as_str(), |told| &told.known));
            if !news {
                item["oldEntry"] = json!(true);
            }
        }
        if let Some(told) = told.filter(|told| !told.said.is_empty()) {
            item["told"] = json!(told.said);
            if let Some(held) = told.held {
                item["held"] = json!(held);
            }
        }
        if let Some(was) = crate::price::changed(last, item, now) {
            item["contentText"] = json!(was);
        } else if let Some(was) = js::trimmed_str(&item["was"]) {
            let was = format!("**{}:** {}", pick("Before", "Było"), readable(was));
            let text = js::to_string_or_empty(&item["contentText"]);
            item["contentText"] = json!(match text.is_empty() {
                true => was,
                false => format!("{text}\n{was}"),
            });
        }
    }
    // (Marked until it is gone: a channel may not have looked yet.)
    let old = before.iter().filter(|last| crate::moved::is_old(last));
    let old: HashSet<String> = old.map(|last| entry_identity(last, true)).collect();
    for item in &mut items {
        if old.contains(&entry_identity(item, true)) {
            item["oldEntry"] = json!(true);
        }
    }
    let listed: HashSet<String> = items.iter().map(|item| part(item, 0)).collect();
    let gone = watched().filter(|last| !listed.contains(&part(last, 0)));
    items.extend(gone.take(GONE).cloned());
    items
}

/// A time as people read it: "2026-12-26 11:40 UTC". Everything else as it is.
fn readable(value: &str) -> String {
    match chrono::DateTime::parse_from_rfc3339(value) {
        Ok(at) => at.to_utc().format("%Y-%m-%d %H:%M UTC").to_string(),
        Err(_) => value.to_string(),
    }
}

/// The address without its query, which says how many entries to give, in
/// which order, …
fn place(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn options_of(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    fn read(data: &Value, how: Value) -> Option<Vec<Value>> {
        parse(
            "https://api.example/v1/list?limit=5",
            data,
            &options_of(how),
        )
    }

    fn launches() -> Value {
        json!({ "count": 2, "results": [
            { "id": "a1", "name": "Falcon 9", "slug": "falcon-9", "net": "2026-12-27T10:00:00Z",
              "last_updated": "2026-12-25T06:50:18Z", "status": { "abbrev": "Go" }, "crew": null,
              "image": { "image_url": "https://img.example/f9.jpg" }, "stages": [{ "serial": "B1" }, { "serial": "B2" }],
              "mission": { "description": "27 satellites & a <cake>.\nSecond line.", "agencies": [{ "name": "SpaceX" }, { "name": "NASA" }] } },
            { "id": 7, "name": "Long March", "status": {}, "net": 1798285200 },
            { "id": "a3", "status": { "abbrev": "TBD" } } ] })
    }

    #[test]
    fn a_rule_for_a_catalog_leaves_its_free_games_alone() {
        let gog = "https://catalog.gog.com/v1/catalog";
        let free = format!("{gog}?limit=48&price=between:0,0&discounted=eq:true&countryCode=PL");
        let query = "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json=";
        let config = |key: &str| json!({ "Settings": { "JsonLists": { key: { "title": "t" } } } });
        let has = |key: &str, url: &str| options(&config(key), url).is_some();
        assert!(has(gog, &format!("{gog}?query=like:witcher")));
        assert!(!has(gog, &free));
        assert!(has(&format!("{gog}?limit=48&price"), &free), "meant for it");
        let steam = "https://api.steampowered.com/IStoreQueryService/";
        assert!(!has(
            steam,
            &format!("{query}%7B%22min_discount_percent%22%3A100%7D")
        ));
        assert!(has(
            steam,
            &format!("{query}%7B%22coming_soon_only%22%3Atrue%7D")
        ));
        // An address with one list: the rule is meant for it.
        let gamerpower = "https://www.gamerpower.com/api/giveaways";
        assert!(has(gamerpower, &format!("{gamerpower}?type=game")));
    }

    /// As the answer of 1 January 2027 has it.
    #[test]
    fn the_lines_of_a_post_at_hacker_news() {
        let data = json!({ "hits": [{ "objectID": "1", "title": "Show HN: Apt", "num_comments": 2,
            "story_text": "Hi HN,<p>How it works:<p>1. A table (~27,200 entries).\n2. Overrides.\n3. A guess.<p>- Pure Rust.\n- Also a flag.<p>&gt; It&#x27;s not\n&gt; possible.<p><pre><code>  a\n  b\n</code></pre>\nRepo: <a href=\"https:&#x2F;&#x2F;a.example&#x2F;\" rel=\"nofollow\">https:&#x2F;&#x2F;a.example&#x2F;</a>\nWeb: none" }] });
        let url = "https://hn.algolia.com/?query=rust";
        let config = json!({});
        let how = options(&config, url).unwrap();
        let items = parse(url, &data, &how).unwrap();
        let text = items[0]["contentText"].as_str().unwrap();
        assert_eq!(
            text.split("\n[").next().unwrap(),
            "Hi HN,\nHow it works:\n1\\. A table (\\~27,200 entries).\n2\\. Overrides.\n3\\. A guess.\n\
             • Pure Rust.\n• Also a flag.\n> It's not\n> possible.\n```\n  a\n  b\n```\nRepo: https://a.example/\nWeb: none"
        );
    }

    #[test]
    fn an_api_with_names_of_its_own() {
        let how = json!({
            "items": "results", "title": "{name} – {status.abbrev}", "link": "https://launch.example/{slug}",
            "text": "{mission.description}<br>**By:** {mission.agencies.name}<br>**Crew:** {crew}<br>**Stages:** {stages.*.serial}",
            "date": "last_updated", "image": "image.image_url", "author": "mission.agencies.0.name",
            "categories": "mission.agencies.name", "id": "{id}:{net}", "starts": "net" });
        let items = read(&launches(), how).unwrap();
        assert_eq!(
            items[0],
            json!({
                "title": "Falcon 9 – Go",
                "link": "https://launch.example/falcon-9",
                "contentSnippet": items[0]["contentSnippet"],
                "contentText": "27 satellites & a <cake>.\nSecond line.\n**By:** SpaceX, NASA\n**Stages:** B1, B2",
                "isoDate": "2026-12-25T06:50:18.000Z",
                "enclosure": "https://img.example/f9.jpg",
                "author": "SpaceX",
                "guid": "a1:2026-12-27T10:00:00Z",
                "identityKey": "https://api.example/v1/list#a1:2026-12-27T10:00:00Z",
                "categories": ["SpaceX", "NASA"],
                "way": items[0]["way"],
                "offer": { "status": "When", "starts": "2026-12-27T10:00:00.000Z", "until": null },
            })
        );
        // Parts that are not there: no half of an address, no loose dash. A
        // time as a number; no date: that of the check.
        assert_eq!(items[1]["title"], "Long March");
        assert_eq!(items[1]["link"], Value::Null);
        assert_eq!(items[1]["enclosure"], Value::Null);
        assert_eq!(items[1].get("contentText"), None);
        assert_eq!(items[1]["offer"]["starts"], "2026-12-26T11:40:00.000Z");
        assert_eq!(
            items[1]["identityKey"],
            "https://api.example/v1/list#7:1798285200"
        );
        assert!(items[1]["isoDate"].is_string());
        // "– TBD" is a title, if a poor one; without any there is no entry.
        assert_eq!(items[2]["title"], "TBD");
        let named = json!({ "items": "results", "title": "name" });
        assert_eq!(read(&launches(), named).unwrap().len(), 2);
    }

    #[test]
    fn where_the_list_is() {
        let titles = |data: &Value, how: Value| -> Option<Vec<String>> {
            let items = read(data, how)?;
            Some(items.iter().map(|i| js::to_string(&i["title"])).collect())
        };
        let (a, b) = (json!({ "n": "A" }), json!({ "n": "B" }));
        // The answer is the list, or the entry.
        assert_eq!(
            titles(&json!([a, b]), json!({ "title": "n" })).unwrap(),
            ["A", "B"]
        );
        assert_eq!(titles(&a, json!({ "title": "n" })).unwrap(), ["A"]);
        // Deeper; an object of entries with their names.
        let data = json!({ "data": { "games": { "730": a, "440": b } }, "none": [], "text": "x" });
        assert_eq!(
            titles(
                &data,
                json!({ "items": "data.games", "title": "{@key}: {n}" })
            )
            .unwrap(),
            ["730: A", "440: B"]
        );
        // An empty list is an answer; no list is none.
        let none = json!({ "items": "none", "title": "n" });
        assert_eq!(titles(&data, none).unwrap(), [""; 0]);
        for items in ["data.films", "text", "none.0"] {
            assert_eq!(
                titles(&data, json!({ "items": items, "title": "n" })),
                None,
                "{items}"
            );
        }
        // The last of a list.
        let list = json!([{ "n": [1, 2, 3] }, { "n": [] }]);
        assert_eq!(
            titles(&list, json!({ "title": ["n.-1", "@key", "{none}"] })).unwrap(),
            ["3"]
        );
        let two = json!({ "title": "n", "maxItems": 1 });
        assert_eq!(titles(&json!([a, b]), two).unwrap(), ["A"]);
    }

    #[test]
    fn the_first_that_is_there() {
        let data = json!([
            { "title": "Ask", "url": null, "story_url": "https://a.example/1", "points": 0, "tags": ["x", "", "y"], "open": true },
            { "title": "Show", "url": "https://a.example/2" },
        ]);
        let how = json!({ "title": "{title} ({points|none} {open})", "link": ["none", "url|story_url"], "categories": "tags" });
        let items = read(&data, how).unwrap();
        assert_eq!(items[0]["title"], "Ask (0 true)");
        assert_eq!(items[0]["link"], "https://a.example/1");
        assert_eq!(items[0]["guid"], "https://a.example/1");
        assert_eq!(items[0].get("identityKey"), None);
        assert_eq!(items[0]["categories"], json!(["x", "y"]));
        assert_eq!(items[1]["link"], "https://a.example/2");
        // A brace that is not closed is a brace.
        let items = read(&data, json!({ "title": "{title} {x" })).unwrap();
        assert_eq!(items[0]["title"], "Ask {x");
    }

    /// A price goes down, up and down again: three posts.
    #[test]
    fn a_value_that_is_watched() {
        let how = json!({ "title": "{name}: {price}", "id": "id", "watch": "price" });
        let shop = |prices: [Value; 2]| json!([{ "id": 1, "name": "A", "price": prices[0] }, { "id": 2, "name": "B", "price": prices[1] }]);
        let mut last: Vec<Value> = Vec::new();
        let mut check = |prices: [Value; 2], now: &str| {
            let items = read(&shop(prices), how.clone()).unwrap();
            last = since(&last, items, now);
            let said = |item: &Value| {
                let key = js::to_string(&item["identityKey"]);
                let key = key.rsplit('#').next().unwrap_or_default().to_string();
                let text = item["contentText"].as_str().unwrap_or("-");
                format!("{} | {key} | {text}", js::to_string(&item["title"]))
            };
            last.iter().map(said).collect::<Vec<_>>()
        };
        assert_eq!(
            check([json!(100), json!("9 zł")], "t1"),
            ["A: 100 | 1:100 | -", "B: 9 zł | 2:9 zł | -"]
        );
        // Nothing new: the same entries.
        assert_eq!(
            check([json!(100), json!("9 zł")], "t2")[0],
            "A: 100 | 1:100 | -"
        );
        assert_eq!(
            check([json!(50), json!("9 zł")], "t3"),
            ["A: 50 | 1:50@t3 | **Before:** 100", "B: 9 zł | 2:9 zł | -"]
        );
        // It stays what it is, with what it was.
        assert_eq!(
            check([json!(50), json!("9 zł")], "t4")[0],
            "A: 50 | 1:50@t3 | **Before:** 100"
        );
        // Gone for once, and back.
        assert_eq!(
            check([Value::Null, json!("9 zł")], "t5")[0],
            "A | 1:50@t3 | **Before:** 100"
        );
        assert_eq!(
            check([json!(100), json!("8 zł")], "t6"),
            [
                "A: 100 | 1:100@t6 | **Before:** 50",
                "B: 8 zł | 2:8 zł@t6 | **Before:** 9 zł"
            ]
        );
        assert_eq!(
            check([json!(50), json!("8 zł")], "t7")[0],
            "A: 50 | 1:50@t7 | **Before:** 100"
        );
        assert_eq!(
            readable("2026-12-26T12:40:00+01:00"),
            "2026-12-26 11:40 UTC"
        );
        assert_eq!(readable("2026-12-26"), "2026-12-26");
        // Not in the list for once: remembered, the same when it is back.
        let only = read(
            &json!([{ "id": 2, "name": "B", "price": "8 zł" }]),
            how.clone(),
        )
        .unwrap();
        let short = since(&last, only, "t8");
        assert_eq!(short.len(), 2);
        assert_eq!(short[1]["title"], "A: 50");
        let both = read(&shop([json!(50), json!("8 zł")]), how).unwrap();
        let back = since(&short, both, "t9");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0]["identityKey"], short[1]["identityKey"]);
    }

    #[test]
    fn apis_that_are_known() {
        let summary = "https://www.protondb.com/api/v1/reports/summaries/1245620.json";
        for (page, address) in [
            ("https://www.protondb.com/app/1245620", Some(summary)),
            ("https://www.protondb.com/app/1245620/", Some(summary)),
            (summary, None),
            ("https://www.protondb.com/app/elden", None),
            ("https://www.protondb.com/explore", None),
            (
                "https://areweanticheatyet.com/",
                Some(
                    "https://raw.githubusercontent.com/AreWeAntiCheatYet/AreWeAntiCheatYet/master/games.json",
                ),
            ),
            (
                "https://hn.algolia.com/?dateRange=all&query=steam%20deck",
                Some("https://hn.algolia.com/api/v1/search_by_date?tags=story&query=steam+deck"),
            ),
            ("https://hn.algolia.com/", None),
            ("https://a.example/app/730", None),
        ] {
            assert_eq!(api(page).as_deref(), address, "{page}");
        }
        let read = |url: &str, data: Value| {
            let none = json!({});
            let how = options(&none, url).unwrap();
            parse(url, &data, &how).unwrap().remove(0)
        };
        let tier = json!({ "bestReportedTier": "platinum", "score": 0.79, "tier": "gold", "total": 2115, "trendingTier": "platinum" });
        let entry = read("https://www.protondb.com/app/1245620", tier);
        assert_eq!(entry["title"], "ProtonDB: gold");
        assert_eq!(entry["link"], "https://www.protondb.com/app/1245620");
        assert_eq!(
            entry["contentText"],
            "**Reports:** 2115\n**Lately:** platinum\n**At best:** platinum"
        );
        assert_eq!(
            entry["watched"],
            json!(["https://www.protondb.com/app/1245620", "gold"])
        );
        let euro = json!({ "table": "A", "currency": "euro", "code": "EUR",
                           "rates": [{ "no": "249/A/NBP/2026", "effectiveDate": "2026-12-23", "mid": 4.4388 }] });
        let entry = read(
            "https://api.nbp.pl/api/exchangerates/rates/a/eur/last/5/",
            euro,
        );
        assert_eq!(entry["title"], "1 EUR = 4.4388 zł");
        let air = json!({ "AqIndex": { "Identyfikator stacji pomiarowej": 729, "Nazwa kategorii indeksu": "Dobry" } });
        let entry = crate::words::in_polish(|| {
            read(
                "https://api.gios.gov.pl/pjp-api/v1/rest/aqindex/getIndex/729",
                air,
            )
        });
        assert_eq!(entry["title"], "Powietrze, stacja 729: Dobry");
        assert_eq!(entry["watched"], json!(["729", "Dobry"]));
    }

    /// The setting is added to a source that was followed, or changed.
    #[test]
    fn a_list_read_in_another_way() {
        let data = json!([{ "id": 1, "name": "A" }, { "id": 2, "name": "B" }]);
        let old = |items: &[Value]| items.iter().filter(|i| crate::moved::is_old(i)).count();
        let by = |how: Value| read(&data, how).unwrap();
        let (by_id, by_name) = (
            json!({ "title": "name", "id": "id" }),
            json!({ "title": "name", "id": "name" }),
        );
        // As the general parser had it.
        let before = vec![json!({ "title": "A", "link": "https://api.example/v1/list#1" })];
        let first = since(&before, by(by_id.clone()), "t1");
        assert_eq!(old(&first), 2);
        // Still so at the next check; a new one is new.
        let mut more = by(by_id.clone());
        let mut third = more[0].clone();
        third["guid"] = json!("3");
        third["identityKey"] = json!("https://api.example/v1/list#3");
        more.push(third);
        let second = since(&first, more, "t2");
        assert_eq!((second.len(), old(&second)), (3, 2));
        assert_eq!(old(&since(&second, by(by_name), "t3")), 2);
        // Without the setting: read by the general parser again.
        let without = vec![json!({ "title": "A", "link": "https://api.example/v1/list#1" })];
        assert!(has_way(&second) && !has_way(&without));
        assert_eq!(old(&since(&second, without, "t3")), 1);
        // Another title is the same way, and so is the first list of all.
        let titled = json!({ "title": "{name}!", "id": "id" });
        assert_eq!(old(&since(&by(by_id), by(titled.clone()), "t4")), 0);
        assert_eq!(old(&since(&[], by(titled), "t5")), 0);
    }

    #[test]
    fn whose_settings_and_what_is_wrong_with_them() {
        let root = json!({ "Settings": { "JsonLists": {
            "https://api.example/": { "title": "a" },
            "https://api.example/v1/": { "title": "b", "maxItems": 5 },
            "ftp://x": { "title": 1, "Title": "x", "maxItems": 0, "link": ["a", "b"], "id": [1], "items": ["a"] },
            "https://b.example/": { "items": "list" },
            "https://c.example/": "title",
        } } });
        let title = |url: &str| options(&root, url).map(|options| options["title"].clone());
        // One of a known API goes before what is known.
        let own = json!({ "Settings": { "JsonLists": { "https://www.protondb.com/": { "title": "x" } } } });
        let page = "https://www.protondb.com/app/730";
        assert_eq!(options(&own, page).unwrap().len(), 1);
        assert_eq!(options(&root, page).unwrap()["watch"], "tier");
        assert_eq!(title("https://api.example/v1/list"), Some(json!("b")));
        assert_eq!(title("https://api.example/v2"), Some(json!("a")));
        assert_eq!(title("https://other.example/"), None);
        let list = problems(&root);
        assert_eq!(
            list,
            [
                "Settings.JsonLists[\"ftp://x/\"] is not an http(s) URL prefix.",
                "Settings.JsonLists[\"ftp://x/\"].title must be a text.",
                "Settings.JsonLists[\"ftp://x/\"]: \"Title\" is ignored.",
                "Settings.JsonLists[\"ftp://x/\"].maxItems must be 1 to 2000.",
                "Settings.JsonLists[\"ftp://x/\"].id must be a text.",
                "Settings.JsonLists[\"ftp://x/\"].items must be a text.",
                "Settings.JsonLists[\"https://b.example/\"] needs a title.",
                "Settings.JsonLists[\"https://c.example/\"] must be an object: { \"title\": \"…\" }.",
            ],
            "{list:#?}"
        );
        assert!(problems(&json!({})).is_empty());
        assert_eq!(
            problems(&json!({ "Settings": { "JsonLists": [] } })).len(),
            1
        );
    }
}
