//! The wishlist of a Steam account as a source: a game on it costs less, gets
//! a day or another one, comes out, is given away or free for a weekend.
//!
//! ```text
//! https://store.steampowered.com/wishlist/profiles/<17 digits>/?cc=pl&l=polish
//! https://store.steampowered.com/wishlist/id/<name>/
//! https://store.steampowered.com/wishlist/id/<name>/?st=<token>
//! ```
//!
//! `IWishlistService/GetWishlistSortedFiltered` is a public part of Steam's
//! Web API: no key and no account, for a wishlist that everybody may see. One
//! that is not public has a "Share" button, whose address (`st`) is enough.
//! The page's own filters count, too, except the highest price, which the
//! page has only as a place in a list. With `#sales` (`#sales=50`: at least
//! 50 %) only what costs less is an entry, with `#new` only what comes out.
//!
//! The wishlist is the reader's own, so what it was made with is no news: a
//! game that was put on it a moment ago, or that came out before. Such
//! entries only go to the history (`oldEntry`). That a game is to come is
//! none either, but its day is (`steam_new::since_then`).

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::js::{self, get, path};

const API: &str = "https://api.steampowered.com/IWishlistService/GetWishlistSortedFiltered/v1/";
const DAY: i64 = 86_400;
/// Games in one answer, and answers to one question.
const PAGE: usize = 100;
const PAGES: usize = 5;
/// The longest discount at a game's start: the store allows two weeks.
const LAUNCH: i64 = 15 * DAY;

const PRIVATE: &str = "this wishlist is not public: give the address that its Share button makes, or set \"Game details\" to public at https://steamcommunity.com/my/edit/settings";
const EXPIRED: &str = "this shared address of a wishlist does not work any more: make a new one with its Share button";

/// The orders of the store's page (`discount`, `releasedate` in its script).
#[derive(Clone, Copy, PartialEq, Debug)]
enum Question {
    Discounts = 3,
    /// What is to come, the nearest first, then the newest, then what has no
    /// day at all.
    Releases = 6,
}

#[derive(Debug, PartialEq)]
enum Whose {
    Number(String),
    Name(String),
}

#[derive(Debug)]
struct List {
    whose: Whose,
    asked: Map<String, Value>,
    /// The smallest discount in percent. `None`: discounts are no entries.
    sales: Option<i64>,
    releases: bool,
}

pub struct Fetched {
    pub items: Vec<Value>,
    pub failure: Option<String>,
    pub cancelled: bool,
}

pub fn is_url(url: &str) -> bool {
    list(url).is_some()
}

fn list(url: &str) -> Option<List> {
    let page = url::Url::parse(url).ok()?;
    let parts: Vec<&str> = page.path_segments()?.filter(|p| !p.is_empty()).collect();
    let (by, who) = match (page.scheme(), page.host_str()?, parts.as_slice()) {
        ("https", "store.steampowered.com", ["wishlist", by, who])
        | ("https", "steamcommunity.com", [by, who, "wishlist"]) => (*by, *who),
        _ => return None,
    };
    let digits = who.bytes().all(|b| b.is_ascii_digit());
    let word = |b: u8| b.is_ascii_alphanumeric() || b"-_".contains(&b);
    let whose = match by {
        "profiles" if digits && who.len() == 17 => Whose::Number(who.to_string()),
        "id" if who.len() <= 64 && who.bytes().all(word) => Whose::Name(who.to_string()),
        _ => return None,
    };
    let pairs = page.query_pairs();
    let asked: Map<String, Value> = pairs
        .filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (name.into_owned(), json!(value.into_owned())))
        .collect();
    // `min_discount=any`, 50 or 75: the page shows discounts only.
    let least = match get_str(&asked, "min_discount") {
        "" => None,
        percent => Some(percent.parse().unwrap_or(1)),
    };
    let (sales, releases) = match page
        .fragment()
        .map(|f| f.split_once('=').unwrap_or((f, "")))
    {
        Some(("new", "")) => (None, true),
        Some(("sales", "")) => (Some(least.unwrap_or(1)), false),
        Some(("sales", percent)) => (Some(percent.parse().ok()?), false),
        _ => (Some(least.unwrap_or(1)), least.is_none()),
    };
    if sales.is_some_and(|percent| !(1..=100).contains(&percent)) {
        return None;
    }
    Some(List {
        whose,
        asked,
        sales,
        releases,
    })
}

fn get_str<'a>(asked: &'a Map<String, Value>, name: &str) -> &'a str {
    asked.get(name).and_then(Value::as_str).unwrap_or("")
}

impl List {
    /// The page's filters as Steam's API has them.
    fn filters(&self) -> Map<String, Value> {
        let has =
            |name: &str, value: &str| get_str(&self.asked, name).split(',').any(|v| v == value);
        let mut filters = Map::new();
        for (name, value, filter) in [
            ("platform", "mac", "macos_only"),
            ("platform", "linux", "steamos_linux_only"),
            ("type_filters", "games", "only_games"),
            ("type_filters", "software", "only_software"),
            ("type_filters", "dlc", "only_dlc"),
            ("max_price", "free", "only_free"),
            ("has_demo", "1", "has_demo"),
        ] {
            if has(name, value) {
                filters.insert(filter.into(), json!(true));
            }
        }
        for (group, wanted) in [
            (
                "exclude_types",
                [
                    ("exclude_early_access", "1", "exclude_early_access"),
                    ("exclude_prerelease", "1", "exclude_coming_soon"),
                    ("exclude_vr", "1", "exclude_vr_only"),
                ]
                .as_slice(),
            ),
            (
                "steam_deck_filters",
                &[
                    ("deck_filters", "verified", "include_verified"),
                    ("deck_filters", "playable", "include_playable"),
                ],
            ),
        ] {
            let wanted = wanted.iter().filter(|(name, value, _)| has(name, value));
            let wanted: Map<String, Value> = wanted
                .map(|(_, _, filter)| (filter.to_string(), json!(true)))
                .collect();
            if !wanted.is_empty() {
                filters.insert(group.into(), json!(wanted));
            }
        }
        for (name, filter) in [
            ("tagids", "tagids_must_match"),
            ("categoryids", "category_ids"),
        ] {
            let numbers = get_str(&self.asked, name).split(',');
            let numbers: Vec<u64> = numbers.filter_map(|n| n.trim().parse().ok()).collect();
            if !numbers.is_empty() {
                filters.insert(filter.into(), json!(numbers));
            }
        }
        // What the store shows to nobody who is not signed in: adults only.
        filters.insert("excluded_content_descriptors".into(), json!([3, 4]));
        filters
    }

    fn question(&self, steamid: &str, question: Question, start: usize) -> Value {
        let word = |name: &str, or: &str| {
            let word = get_str(&self.asked, name);
            let is_word = !word.is_empty() && word.bytes().all(|b| b.is_ascii_alphabetic());
            (if is_word { word } else { or }).to_string()
        };
        let mut filters = self.filters();
        if question == Question::Discounts {
            filters.insert(
                "min_discount_percent".into(),
                json!(self.sales.unwrap_or(1)),
            );
        }
        let mut input = json!({
            "steamid": steamid,
            "context": { "language": word("l", crate::words::steam()),
                         "country_code": word("cc", "US").to_ascii_uppercase(), "steam_realm": 1 },
            "data_request": { "include_assets": true, "include_release": true,
                              "include_basic_info": true, "include_platforms": true },
            "sort_order": question as u8,
            "filters": filters,
            "start_index": start,
            "page_size": PAGE,
        });
        let token = get_str(&self.asked, "st");
        if !token.is_empty() {
            input["share_token"] = json!(token);
        }
        input
    }

    /// The entries of one game.
    fn entries(&self, item: &Value, now: i64) -> Vec<Value> {
        let game = get(item, "store_item");
        let added = get(item, "date_added").as_i64().unwrap_or(0);
        let released = path(game, &["release", "steam_release_date"]).as_i64();
        let mut entries = Vec::new();
        let mut push = |entry: Value, known: bool| {
            let mut entry = entry;
            if known {
                entry["oldEntry"] = json!(true);
            }
            entries.push(entry);
        };
        let mut launch = None;
        if self.releases
            && let Some(entry) = crate::steam_new::of_item(game, now)
        {
            let soon = path(&entry, &["offer", "status"]) == &json!("Coming soon");
            launch = released.filter(|_| !soon);
            push(entry, soon || released.is_some_and(|day| added > day));
        }
        if let Some(least) = self.sales
            && let Some(entry) = crate::free_games::of_item(game, now, Some(least))
        {
            let until = path(&entry, &["offer", "until"]).as_str();
            let until = until.and_then(crate::text::parse_date_str);
            // The one it came out with is in the post that says so.
            let first = entry["categories"][0] == "Sale"
                && launch
                    .zip(until)
                    .is_some_and(|(day, until)| until.timestamp() <= day + LAUNCH);
            if !first {
                push(entry, added > now - DAY);
            }
        }
        entries
    }
}

/// Whether the games after those of an answer are of no interest: they came
/// out long ago, or have no day.
fn ends(question: Question, items: &[Value], now: i64) -> bool {
    question == Question::Releases
        && items.iter().any(|item| {
            let release = path(item, &["store_item", "release"]);
            let day = get(release, "steam_release_date").as_i64().unwrap_or(0);
            let soon = get(release, "is_coming_soon").as_bool() == Some(true);
            !soon && day > 0 && day < now - crate::steam_new::RECENT
        })
}

async fn get_text(url: &str, cancel: &CancellationToken) -> Result<crate::http::Response, String> {
    let response = crate::http::get(crate::http::Get {
        url,
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(20_000),
        first: None,
    })
    .await
    .map_err(|e| crate::diag::sanitize_text(&e.to_string()))?;
    match response.status {
        200 => Ok(response),
        status => Err(format!("HTTP {status}")),
    }
}

/// The number of an account with a name in its address. It never changes, so
/// it is looked up once.
async fn number(name: &str, cancel: &CancellationToken) -> Result<String, String> {
    static KNOWN: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
    let known = || KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(number) = known().get(name) {
        return Ok(number.clone());
    }
    let page = format!("https://steamcommunity.com/id/{name}/?xml=1");
    let answer = get_text(&page, cancel).await?;
    let number =
        number_in(&answer.body).ok_or_else(|| format!("Steam has no profile \"{name}\""))?;
    known().insert(name.to_string(), number.clone());
    Ok(number)
}

fn number_in(profile: &str) -> Option<String> {
    let (_, rest) = profile.split_once("<steamID64>")?;
    let (number, _) = rest.split_once('<')?;
    let digits = number.len() == 17 && number.bytes().all(|b| b.is_ascii_digit());
    digits.then(|| number.to_string())
}

/// The games of one answer.
async fn ask(question: &Value, cancel: &CancellationToken) -> Result<Vec<Value>, String> {
    let url = url::Url::parse_with_params(API, [("input_json", question.to_string())])
        .map_err(|e| e.to_string())?;
    let answer = get_text(url.as_str(), cancel).await?;
    match answer.header("x-eresult") {
        None | Some("1") => {}
        Some("15") => return Err(PRIVATE.into()),
        Some("27") => return Err(EXPIRED.into()),
        Some(code) => return Err(format!("Steam answered with its error {code}")),
    }
    let mut answer: Value =
        serde_json::from_str(&answer.body).map_err(|_| "Steam's answer is not JSON".to_string())?;
    // (`{"response":{}}`: nothing on it, or nothing that fits.)
    let items = answer.get_mut("response").map(Value::take);
    let items = items.ok_or("Steam's answer has no wishlist")?;
    Ok(match items {
        Value::Object(mut response) => match response.remove("items") {
            Some(Value::Array(items)) => items,
            _ => Vec::new(),
        },
        _ => Vec::new(),
    })
}

pub async fn fetch(url: &str, cancel: &CancellationToken) -> Fetched {
    let result = match list(url) {
        Some(list) => read(&list, cancel).await,
        None => Err("not a wishlist".into()),
    };
    let (items, failure) = match result {
        Ok(items) => (items, None),
        Err(failure) => (Vec::new(), Some(failure)),
    };
    Fetched {
        items,
        failure,
        cancelled: cancel.is_cancelled(),
    }
}

async fn read(list: &List, cancel: &CancellationToken) -> Result<Vec<Value>, String> {
    let steamid = match &list.whose {
        Whose::Number(number) => number.clone(),
        Whose::Name(name) => number(name, cancel).await?,
    };
    let now = chrono::Utc::now().timestamp();
    let questions = [
        list.sales.map(|_| Question::Discounts),
        list.releases.then_some(Question::Releases),
    ];
    let mut games = Vec::new();
    for question in questions.into_iter().flatten() {
        for page in 0..PAGES {
            let start = page * PAGE;
            // It lists all games, but says more only of those of the page.
            let items = ask(&list.question(&steamid, question, start), cancel).await?;
            let more = items.len() > start + PAGE && !ends(question, &items, now);
            games.extend(
                items
                    .into_iter()
                    .filter(|i| get(i, "store_item").is_object()),
            );
            if !more {
                break;
            }
        }
    }
    Ok(entries(list, &games, now))
}

fn entries(list: &List, games: &[Value], now: i64) -> Vec<Value> {
    let mut seen = HashSet::new();
    let entries = games.iter().flat_map(|game| list.entries(game, now));
    entries
        .filter(|entry| seen.insert(js::to_string_or_empty(get(entry, "guid"))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 25.12.2026, 9:00 in Warsaw: when the answers were read.
    const NOW: i64 = 1_798_185_600;
    const MINE: &str = "https://store.steampowered.com/wishlist/profiles/76561190000000001/";

    fn games(file: &str) -> Vec<Value> {
        let file: Value = serde_json::from_str(match file {
            "discounts" => include_str!("../tests/fixtures/steam-wishlist/discounts.json"),
            _ => include_str!("../tests/fixtures/steam-wishlist/releases.json"),
        })
        .unwrap();
        path(&file, &["response", "items"])
            .as_array()
            .unwrap()
            .clone()
    }

    /// The guids of all entries, those only for the history in brackets.
    fn read(url: &str, games: &[Value], now: i64) -> Vec<String> {
        let entries = entries(&list(url).unwrap(), games, now);
        let guid = |entry: &Value| entry["guid"].as_str().unwrap().replace("steam:", "");
        let guids = entries
            .iter()
            .map(|entry| match crate::moved::is_old(entry) {
                true => format!("({})", guid(entry)),
                false => guid(entry),
            });
        guids.collect()
    }

    #[test]
    fn addresses_of_wishlists() {
        let whose = |url: &str| list(url).map(|list| (list.whose, list.sales, list.releases));
        let number = || Whose::Number("76561190000000001".into());
        let name = || Whose::Name("some_name-1".into());
        for (url, expected) in [
            (MINE.to_string(), (number(), Some(1), true)),
            (format!("{MINE}?cc=pl&l=polish"), (number(), Some(1), true)),
            (format!("{MINE}#sales"), (number(), Some(1), false)),
            (format!("{MINE}#sales=50"), (number(), Some(50), false)),
            (format!("{MINE}#new"), (number(), None, true)),
            // The page with its filter "Discounts".
            (
                format!("{MINE}?min_discount=any"),
                (number(), Some(1), false),
            ),
            (
                format!("{MINE}?min_discount=75"),
                (number(), Some(75), false),
            ),
            (
                "https://store.steampowered.com/wishlist/id/some_name-1".into(),
                (name(), Some(1), true),
            ),
            (
                "https://steamcommunity.com/id/some_name-1/wishlist/".into(),
                (name(), Some(1), true),
            ),
        ] {
            assert_eq!(whose(&url), Some(expected), "{url}");
        }
        for other in [
            // One's own, for who is signed in.
            "https://store.steampowered.com/wishlist/",
            "https://store.steampowered.com/wishlist/profiles/123/",
            "https://store.steampowered.com/wishlist/id/a%2Fb/",
            "https://store.steampowered.com/wishlist/profiles/76561190000000001/#sales=0",
            "http://store.steampowered.com/wishlist/id/a/",
            "https://steamcommunity.com/id/some_name-1/",
            "https://example.com/wishlist/id/a/",
        ] {
            assert!(!is_url(other), "{other}");
        }
    }

    #[test]
    fn what_steam_is_asked() {
        let url = format!(
            "{MINE}?platform=linux&type_filters=games,dlc&exclude_vr=1&deck_filters=verified,playable&tagids=122,1716&has_demo=1&st=abc.DEF&cc=pl&l=polish#sales=30"
        );
        let list = list(&url).unwrap();
        let question = list.question("76561190000000001", Question::Discounts, 100);
        assert_eq!(
            question["filters"],
            json!({
                "steamos_linux_only": true, "only_games": true, "only_dlc": true, "has_demo": true,
                "exclude_types": { "exclude_vr_only": true },
                "steam_deck_filters": { "include_verified": true, "include_playable": true },
                "tagids_must_match": [122, 1716],
                "excluded_content_descriptors": [3, 4],
                "min_discount_percent": 30,
            })
        );
        assert_eq!(question["share_token"], "abc.DEF");
        assert_eq!(question["context"]["country_code"], "PL");
        assert_eq!(
            (&question["sort_order"], &question["start_index"]),
            (&json!(3), &json!(100))
        );
        // What opens a wishlist that is not public is in no log.
        let asked = url::Url::parse_with_params(API, [("input_json", question.to_string())]);
        for address in [url.as_str(), asked.unwrap().as_str()] {
            let shown = crate::diag::sanitize_url(address);
            assert!(!shown.contains("abc.DEF"), "{shown}");
            assert!(
                shown.contains("REDACTED") && shown.contains("76561190000000001"),
                "{shown}"
            );
        }
    }

    #[test]
    fn what_happens_to_the_games() {
        // As the store shows it: 90 % that it must not say, 70 %, 20 %; what
        // is to come goes to the history.
        assert_eq!(
            read(MINE, &[games("discounts"), games("releases")].concat(), NOW),
            [
                "1355090:sale:90:1799085600",
                "774171:sale:70:1799085600",
                "2934330:sale:20:1799085600",
                "(5168090:soon)",
                "(3230960:soon:2027-04-07)",
                "(3012600:soon)",
            ]
        );
        assert_eq!(
            read(&format!("{MINE}#new"), &games("releases"), NOW),
            [
                "(5168090:soon)",
                "(3230960:soon:2027-04-07)",
                "(3012600:soon)"
            ]
        );
        // On 2.10.2026, two days after Radiosol came out.
        let then = 1_790_899_200;
        let mut games: Vec<Value> = games("releases");
        games.retain(|game| game["appid"] == 2_934_330);
        assert_eq!(
            read(MINE, &games, then),
            ["2934330:out", "2934330:sale:20:1799085600"]
        );
        // The discount it came out with is in that post.
        let end = |games: &mut Vec<Value>, end: i64| {
            let option = &mut games[0]["store_item"]["best_purchase_option"];
            option["active_discounts"][0]["discount_end_date"] = json!(end);
        };
        end(&mut games, then + 10 * DAY);
        assert_eq!(read(MINE, &games, then), ["2934330:out"]);
        let sales = format!("{MINE}#sales");
        let sale = format!("2934330:sale:20:{}", then + 10 * DAY);
        assert_eq!(read(&sales, &games, then), [sale.as_str()]);
        // Put on the list yesterday, after it came out: no news, and an hour
        // ago, with the discount in sight.
        games[0]["date_added"] = json!(then - DAY - 60);
        end(&mut games, then + 30 * DAY);
        let sale = format!("2934330:sale:20:{}", then + 30 * DAY);
        assert_eq!(read(MINE, &games, then), ["(2934330:out)", sale.as_str()]);
        games[0]["date_added"] = json!(then - 3_600);
        assert_eq!(
            read(MINE, &games, then),
            ["(2934330:out)".to_string(), format!("({sale})")]
        );
    }

    /// Its day is news, also of a game whose first entry was none.
    #[test]
    fn a_day_for_a_game() {
        let games = games("releases");
        let list = list(MINE).unwrap();
        let known = ["steam:3230960:soon"];
        let mut now = entries(&list, &games, NOW);
        crate::steam_new::since_then(&mut now, &known);
        let news: Vec<_> = now.iter().filter(|e| !crate::moved::is_old(e)).collect();
        let exodus = news.iter().find(|e| e["title"] == "EXODUS").unwrap();
        assert_eq!(exodus["offer"]["status"], "Release date");
        assert_eq!(exodus["categories"][0], "Release date");
        // And only that one: the others are to come as they were.
        let soon = |e: &&&Value| e["guid"].as_str().unwrap().contains(":soon");
        assert_eq!(news.iter().filter(soon).count(), 1);
    }

    #[test]
    fn pages_and_profiles() {
        let games = games("releases");
        assert!(ends(Question::Releases, &games, NOW));
        assert!(!ends(Question::Discounts, &games, NOW));
        assert!(!ends(Question::Releases, &games[..2], NOW));
        // (steamcommunity.com, 25.12.2026)
        let profile = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><profile>\n\t<steamID64>76561190000000001</steamID64>\n\t<steamID><![CDATA[A]]></steamID>";
        assert_eq!(number_in(profile).as_deref(), Some("76561190000000001"));
        let none = "<response><error><![CDATA[The specified profile could not be found.]]></error></response>";
        assert_eq!(number_in(none), None);
    }
}
