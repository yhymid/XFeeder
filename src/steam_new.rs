//! What is new in Steam's store: the games of a studio, what belongs to a
//! game, what players look forward to.
//!
//! ```text
//! https://store.steampowered.com/developer/FromSoftware     (/publisher/…, /franchise/…)
//! https://store.steampowered.com/app/1245620/ELDEN_RING/#new
//! https://store.steampowered.com/search/?filter=popularcomingsoon#new
//! https://store.steampowered.com/search/?filter=popularwishlist#new
//! https://store.steampowered.com/search/?filter=popularnew#new
//! https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={…}#new
//! ```
//!
//! None of these pages has a feed. The store asks `IStoreQueryService/Query`
//! itself, which wants neither a key nor an account; its filters and orders
//! stand in the store's scripts and in Steam's own definitions, which SteamDB
//! collects (`SteamTracking/SteamTracking`, `SteamTracking/Protobufs`).
//!
//! A game is an entry when its page appears (`Coming soon`), when it gets a
//! day or another one, and when it is out. Each of these has an identity of
//! its own, so the history tells what is new, and what came out more than
//! [`RECENT`] days ago is none.

use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const API: &str = "https://api.steampowered.com/IStoreQueryService/Query/v1/";
const DAY: i64 = 86_400;
/// How long a release is new.
pub const RECENT: i64 = 60 * DAY;
/// How long a game counts among the new ones that sell best.
const FRESH: i64 = 14 * DAY;
/// One that has been out for longer than this is news only among the first
/// `TOP` of that list: it comes in at the end because another one left. At
/// Christmas 2026 those were 10 of the 12 posts of a day, 5 to 12 days old.
const LATE: i64 = 3 * DAY;
const TOP: usize = 10;
/// Orders of the store's lists, seen in its scripts and by asking.
const BY_SALES: u32 = 10;
const BY_NEW_WISHES: u32 = 20;
const BY_WISHES: u32 = 23;
const NEWEST_FIRST: u32 = 40;

fn page(url: &str) -> Option<url::Url> {
    let page = url::Url::parse(url).ok()?;
    (page.scheme() == "https").then_some(page)
}

/// Whether an address asks for what is new.
fn marked(page: &url::Url) -> bool {
    page.fragment() == Some("new")
}

fn asked(page: &url::Url, name: &str) -> Option<String> {
    let mut pairs = page.query_pairs();
    let (_, value) = pairs.find(|(key, _)| key == name)?;
    (!value.is_empty()).then(|| value.into_owned())
}

/// The question for `filters`: names in the page's language (`l`), prices of
/// its country (`cc`).
fn question(page: &url::Url, sort: u32, count: u32, filters: &Value) -> Option<String> {
    let word = |name: &str, or: &str| {
        asked(page, name)
            .filter(|word| word.bytes().all(|b| b.is_ascii_alphabetic()))
            .unwrap_or_else(|| or.to_string())
    };
    let input = json!({
        "query": { "start": 0, "count": count, "sort": sort, "filters": filters },
        "context": { "language": word("l", crate::words::steam()),
                     "country_code": word("cc", "US").to_ascii_uppercase(), "steam_realm": 1 },
        "data_request": { "include_assets": true, "include_release": true,
                          "include_basic_info": true, "include_platforms": true },
    });
    let mut api = url::Url::parse_with_params(API, [("input_json", input.to_string())]).ok()?;
    api.set_fragment(Some("new"));
    Some(api.to_string())
}

/// What to ask for a page of the store with `#new` at its end: what belongs
/// to a game, the games of a studio by its number, or one of the store's
/// lists.
pub fn api_address(url: &str) -> Option<String> {
    address_at(url, chrono::Utc::now().timestamp())
}

fn address_at(url: &str, now: i64) -> Option<String> {
    let page = page(url).filter(marked)?;
    if page.host_str() != Some("store.steampowered.com") {
        return None;
    }
    let parts: Vec<&str> = page.path_segments()?.filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        ["app", id, ..] => {
            let id: u32 = id.parse().ok()?;
            question(&page, NEWEST_FIRST, 50, &json!({ "parent_appids": [id] }))
        }
        // (`/curator/45188208-FromSoftware/`, too.)
        ["curator", id, ..] => {
            let id: u32 = id.split('-').next()?.parse().ok()?;
            let sale = json!({ "creator_clan_account_id": id });
            let filters = json!({ "store_page_filter": { "sale_filter": sale } });
            question(&page, NEWEST_FIRST, 50, &filters)
        }
        ["search", ..] => {
            // Neither pictures nor names that the store itself hides from
            // those who are not signed in (adults only).
            let mut filters = json!({
                "type_filters": { "include_games": true, "include_dlc": true, "include_hardware": true },
                "content_descriptors_excluded": [3, 4],
            });
            let (sort, count) = match asked(&page, "filter")?.as_str() {
                "popularcomingsoon" => (BY_NEW_WISHES, 30),
                "popularwishlist" => (BY_WISHES, 30),
                "popularnew" => {
                    filters["released_only"] = json!(true);
                    // (By the day: the same question all day long.)
                    let since = (now - FRESH) / DAY * DAY;
                    filters["release_date_filter"] =
                        json!({ "release_date_type": 1, "start_date": since });
                    (BY_SALES, 20)
                }
                _ => return None,
            };
            if sort != BY_SALES {
                filters["coming_soon_only"] = json!(true);
            }
            let numbers = |name: &str| -> Vec<u32> {
                let list = asked(&page, name).unwrap_or_default();
                let numbers = list.split(',').map(|n| n.trim().parse().ok());
                numbers.flatten().collect()
            };
            let tags = numbers("tags").into_iter();
            let tags: Vec<Value> = tags.map(|tag| json!({ "tagids": [tag] })).collect();
            if !tags.is_empty() {
                filters["tagids_must_match"] = json!(tags);
            }
            // 3 = verified, 2 = playable (device 1 = the Steam Deck).
            let deck = numbers("deck_compatibility");
            if !deck.is_empty() {
                filters["compatibility_filter"] = json!({ "device": 1, "categories": deck });
            }
            question(&page, sort, count, &filters)
        }
        _ => None,
    }
}

/// Whether a page is that of a developer, a publisher or a series.
fn is_creator(page: &url::Url) -> bool {
    let mut parts = page.path_segments().into_iter().flatten();
    page.host_str() == Some("store.steampowered.com")
        && matches!(
            parts.next(),
            Some("developer" | "publisher" | "franchise" | "curator")
        )
        && parts.next().is_some_and(|name| !name.is_empty())
}

/// The page of a developer, a publisher or a series.
pub fn is_studio(url: &str) -> bool {
    page(url).is_some_and(|page| is_creator(&page))
}

/// The address of a studio's games, whose page says its number:
/// `https://store.steampowered.com/curator/45188208/#new`. The history is
/// kept under it, so it has nothing that may change one day.
pub fn of_creator(url: &str, html: &str) -> Option<String> {
    static NUMBER: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?:Curator(?:Un)?FollowBtn_|FollowCurator\( ?|(?i:clanAccountID)(?:&quot;|")\s*:\s*)([0-9]{1,10})"#)
            .expect("static regex")
    });
    let mut page = page(url).filter(is_creator)?;
    let number: u32 = NUMBER.captures(html)?[1].parse().ok()?;
    let kept = ["cc", "l"].map(|name| (name, asked(&page, name)));
    page.set_path(&format!("/curator/{number}/"));
    page.set_query(None);
    for (name, value) in kept {
        if let Some(value) = value {
            page.query_pairs_mut().append_pair(name, &value);
        }
    }
    page.set_fragment(Some("new"));
    Some(page.to_string())
}

/// An address that only this module reads.
pub fn is_api(url: &str) -> bool {
    page(url).filter(marked).is_some_and(|page| {
        let api = page.host_str() == Some("api.steampowered.com")
            && (page.path().starts_with("/IStoreQueryService/Query/")
                || page.path().starts_with("/IStoreBrowseService/GetItems/"));
        api || is_creator(&page) || address_at(url, 0).is_some()
    })
}

/// The two questions behind one that says neither: what is to come, and what
/// came out in the last [`RECENT`] days. One answer has at most some of a
/// big publisher's 1,500 games and add-ons, those without a date last.
pub fn halves(url: &str) -> Option<[String; 2]> {
    let question = api_address(url).unwrap_or_else(|| url.to_string());
    let mut page = page(&question).filter(marked)?;
    if !page.path().starts_with("/IStoreQueryService/Query/") {
        return None;
    }
    let input: Value = serde_json::from_str(&asked(&page, "input_json")?).ok()?;
    let filters = path(&input, &["query", "filters"]);
    let says = |name: &str| !get(filters, name).is_null();
    if !filters.is_object()
        || ["released_only", "coming_soon_only", "release_date_filter"]
            .iter()
            .any(|name| says(name))
    {
        return None;
    }
    let mut with = |name: &str, value: Value| {
        let mut input = input.clone();
        input["query"]["filters"][name] = value;
        page.query_pairs_mut()
            .clear()
            .append_pair("input_json", &input.to_string());
        page.to_string()
    };
    let since = (chrono::Utc::now().timestamp() - RECENT) / DAY * DAY;
    Some([
        with("coming_soon_only", json!(true)),
        with(
            "release_date_filter",
            json!({ "release_date_type": 1, "start_date": since }),
        ),
    ])
}

/// Two answers as one.
pub fn joined(one: &str, two: &str) -> Option<String> {
    let mut items: Vec<Value> = Vec::new();
    for answer in [one, two] {
        let mut answer: Value = serde_json::from_str(answer).ok()?;
        let answer = answer.get_mut("response")?.as_object_mut()?;
        if let Some(Value::Array(list)) = answer.remove("store_items") {
            items.extend(list);
        }
    }
    Some(json!({ "response": { "store_items": items } }).to_string())
}

/// A valid answer, even when it has nothing new.
pub fn answered(body: &Body) -> bool {
    let answer = body
        .json
        .as_ref()
        .map_or(&Value::Null, |json| get(json, "response"));
    answer.is_object()
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(json) = body.json.as_ref().filter(|_| is_api(url)) else {
        return Vec::new();
    };
    entries(json, chrono::Utc::now().timestamp(), is_by_sales(url))
}

/// Whether a list is that of the new games that sell best.
fn is_by_sales(url: &str) -> bool {
    let Some(page) = page(url) else {
        return false;
    };
    let input: Value = asked(&page, "input_json")
        .and_then(|input| serde_json::from_str(&input).ok())
        .unwrap_or_default();
    asked(&page, "filter").as_deref() == Some("popularnew")
        || path(&input, &["query", "sort"]) == BY_SALES
            && path(&input, &["query", "filters", "released_only"]) == true
}

fn entries(json: &Value, now: i64, by_sales: bool) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    let items = path(json, &["response", "store_items"]).as_array();
    let late = |item: &Value| {
        let out = path(item, &["release", "steam_release_date"]).as_i64();
        out.is_some_and(|out| now - out > LATE)
    };
    items
        .into_iter()
        .flatten()
        .enumerate()
        .filter(|(place, item)| !by_sales || *place < TOP || !late(item))
        .filter_map(|(_, item)| of_item(item, now))
        .filter(|entry| seen.insert(get(entry, "guid").to_string()))
        .collect()
}

fn iso(seconds: i64) -> Value {
    chrono::DateTime::from_timestamp(seconds, 0).map_or(Value::Null, |d| {
        json!(d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    })
}

fn text(v: &Value) -> &str {
    js::trimmed_str(v).unwrap_or("")
}

/// What an item is when it is not a game (`EStoreAppType`).
fn kind(item: &Value) -> Option<&'static str> {
    Some(match get(item, "type").as_i64()? {
        1 => "Demo",
        2 => "Mod",
        3 | 7..=9 => "Video",
        4 => "DLC",
        6 => "Software",
        10 => "Hardware",
        11 => "Soundtrack",
        12 => "Playtest",
        _ => return None,
    })
}

/// The day of a game to come, when it is one: as precise as the store shows
/// it ("Q1 2027"), or in its own words ("To be announced").
fn day(release: &Value) -> (Option<i64>, Option<String>) {
    let date = get(release, "steam_release_date")
        .as_i64()
        .filter(|&date| date > 0);
    let words = text(get(release, "custom_release_date_message"));
    let shown = text(get(release, "coming_soon_display"));
    let Some(date) = date.filter(|_| !shown.starts_with("text")) else {
        let words = Some(words.to_string());
        // (What the status says already.)
        let soon = |words: &str| matches!(words, "Coming soon" | "Wkrótce dostępne");
        return (None, words.filter(|w| !w.is_empty() && !soon(w)));
    };
    // The last day of a year or a quarter stands for all of it: midnight in
    // Seattle, seven or eight hours behind.
    let there = chrono::DateTime::from_timestamp(date - 7 * 3_600, 0);
    let written = |pattern: &str| {
        let day = there?;
        let format = |pattern: &str| day.format(pattern).to_string();
        Some(crate::words::date(&day, format, pattern))
    };
    match shown {
        "date_year" => (None, written("%Y")),
        "date_quarter" => {
            let quarter = written("%m").and_then(|month| month.parse::<u32>().ok());
            let quarter = quarter.map(|month| month.div_ceil(3));
            let shown = quarter.zip(written("%Y"));
            (
                None,
                shown.map(|(quarter, year)| crate::words::quarter(quarter, &year)),
            )
        }
        "date_month" => (None, written("%B %Y")),
        _ => (Some(date), None),
    }
}

/// What is new about an item of the store.
pub fn of_item(item: &Value, now: i64) -> Option<Value> {
    let name = text(get(item, "name"));
    let id = js::or(&[get(item, "appid"), get(item, "id")]).as_i64()?;
    let of = match get(item, "item_type").as_i64().unwrap_or(0) {
        0 => format!("steam:{id}"),
        1 => format!("steam:sub:{id}"),
        _ => format!("steam:bundle:{id}"),
    };
    if name.is_empty()
        || get(item, "visible").as_bool() == Some(false)
        || get(item, "unlisted").as_bool() == Some(true)
    {
        return None;
    }
    let release = get(item, "release");
    let date = get(release, "steam_release_date").as_i64().unwrap_or(0);
    let flag = |of: &Value, name: &str| get(of, name).as_bool() == Some(true);
    // Some that are to come only have a day that has not come yet.
    let soon = flag(release, "is_coming_soon") || flag(item, "is_coming_soon") || date > now;
    let (guid, status, starts, when) = if soon {
        match day(release) {
            (Some(date), _) => {
                let day = chrono::DateTime::from_timestamp(date, 0)?.format("%Y-%m-%d");
                (format!("{of}:soon:{day}"), "Coming soon", iso(date), None)
            }
            (None, when) => (format!("{of}:soon"), "Coming soon", Value::Null, when),
        }
    } else if date > now - RECENT {
        let early = flag(release, "is_early_access") || flag(item, "is_early_access");
        match early {
            true => (format!("{of}:early"), "Early Access", iso(date), None),
            false => (format!("{of}:out"), "Out now", iso(date), None),
        }
    } else {
        return None;
    };
    let option = get(item, "best_purchase_option");
    let off = get(option, "discount_pct").as_i64().unwrap_or(0);
    let price = text(get(option, "formatted_final_price"));
    let costs = match () {
        () if flag(item, "is_free") && !soon => Some("Free".to_string()),
        () if price.is_empty() => None,
        () if off > 0 => Some(format!("{price} (−{off}%)")),
        () => Some(price.to_string()),
    };
    let regular = text(get(option, "formatted_original_price"));
    let names = |who: &str| {
        let list = path(item, &["basic_info", who]).as_array();
        let list = list.into_iter().flatten().map(|one| text(get(one, "name")));
        let names: Vec<&str> = list.filter(|name| !name.is_empty()).collect();
        (!names.is_empty()).then(|| names.join(", "))
    };
    let deck = match path(item, &["platforms", "steam_deck_compat_category"]).as_i64() {
        Some(3) => Some("Verified"),
        Some(2) => Some("Playable"),
        Some(1) => Some("Unsupported"),
        _ => None,
    };
    let page = text(get(item, "store_url_path"));
    let link = match page.is_empty() {
        true => format!("https://store.steampowered.com/app/{id}/"),
        false => format!("https://store.steampowered.com/{page}"),
    };
    // Store descriptions are plain text, some with HTML tags.
    let about = text(path(item, &["basic_info", "short_description"]));
    let about = crate::text::clean_invisible(about).replace('\n', "<br>");
    let mut categories = vec![status, "Steam"];
    categories.extend(kind(item));
    Some(json!({
        "title": name,
        "link": link,
        "contentSnippet": crate::parsers::snippet(&about, 500),
        "contentText": crate::parsers::rich(&about),
        "isoDate": if soon { Value::Null } else { iso(date) },
        "enclosure": crate::free_games::steam_image(item),
        "author": names("developers").or_else(|| names("publishers")),
        "guid": guid,
        // The store page is the link of all that happens to a game.
        "identityKey": guid,
        "categories": categories,
        "offer": { "status": status, "starts": starts, "when": when, "now": costs, "deck": deck,
                   "price": (off > 0 && !regular.is_empty()).then_some(regular) },
    }))
}

/// Whether an entry is one of this module's.
pub fn is_entry(entry: &Value) -> bool {
    get(entry, "guid").as_str().is_some_and(|guid| {
        guid.starts_with("steam:")
            && [":soon", ":early", ":out"]
                .iter()
                .any(|step| guid.contains(step))
    })
}

/// Says of a game that was posted before (`known`) what is new: its day, that
/// the day moved, or that it left Early Access.
pub fn since_then(entries: &mut [Value], known: &[&str]) {
    let known: std::collections::HashSet<&str> = known
        .iter()
        .map(|id| id.strip_prefix("guid:").unwrap_or(id))
        .filter(|id| id.starts_with("steam:"))
        .collect();
    if known.is_empty() {
        return;
    }
    for entry in entries {
        let Some(guid) = get(entry, "guid").as_str().map(str::to_string) else {
            continue;
        };
        if known.contains(guid.as_str()) {
            continue;
        }
        let status = if let Some((game, _)) = guid.split_once(":soon:") {
            let dated = format!("{game}:soon:");
            if known.iter().any(|id| id.starts_with(&dated)) {
                "New release date"
            } else if known.contains(format!("{game}:soon").as_str()) {
                "Release date"
            } else {
                continue;
            }
        } else if let Some(game) = guid.strip_suffix(":out")
            && known.contains(format!("{game}:early").as_str())
        {
            "Out of Early Access"
        } else {
            continue;
        };
        entry["offer"]["status"] = json!(status);
        entry["categories"][0] = json!(status);
        // (`steam_wishlist`: that it is to come was none.)
        if let Some(entry) = entry.as_object_mut() {
            entry.shift_remove("oldEntry");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 24.12.2026, 1:00 in Warsaw: when the answers were read.
    const NOW: i64 = 1_798_070_400;

    fn games() -> Value {
        let text = include_str!("../tests/fixtures/steam-new/games.json");
        serde_json::from_str(text).unwrap()
    }

    fn input(address: &str) -> Value {
        serde_json::from_str(&asked(&page(address).unwrap(), "input_json").unwrap()).unwrap()
    }

    #[test]
    fn studios() {
        let store = "https://store.steampowered.com";
        for (page, studio) in [
            ("/developer/FromSoftware?cc=pl", true),
            ("/franchise/battlefield/", true),
            ("/developer/", false),
            ("/app/730/", false),
        ] {
            assert_eq!(is_studio(&format!("{store}{page}")), studio, "{page}");
        }
    }

    #[test]
    fn pages_and_their_questions() {
        let store = "https://store.steampowered.com";
        let at = |page: &str| address_at(&format!("{store}{page}"), NOW);
        let game = at("/app/1245620/ELDEN_RING/?cc=pl&l=polish#new").unwrap();
        assert!(game.starts_with(API) && game.ends_with("#new"));
        let asks = input(&game);
        assert_eq!(
            asks["query"]["filters"],
            json!({ "parent_appids": [1_245_620] })
        );
        assert_eq!(asks["context"]["country_code"], "PL");
        assert_eq!(asks["context"]["language"], "polish");
        let wanted = input(&at("/search/?filter=popularwishlist&tags=1716,x,122#new").unwrap());
        assert_eq!(wanted["query"]["sort"], 23);
        assert_eq!(wanted["query"]["filters"]["coming_soon_only"], true);
        assert_eq!(
            wanted["query"]["filters"]["tagids_must_match"],
            json!([{ "tagids": [1716] }, { "tagids": [122] }])
        );
        let deck = &wanted["query"]["filters"]["compatibility_filter"];
        assert_eq!(*deck, Value::Null);
        let released = "/search/?filter=popularnew&deck_compatibility=3,2#new";
        let released = input(&at(released).unwrap());
        let deck = &released["query"]["filters"]["compatibility_filter"];
        assert_eq!(*deck, json!({ "device": 1, "categories": [3, 2] }));
        assert_eq!(released["query"]["filters"]["released_only"], true);
        assert_eq!(
            released["query"]["filters"]["coming_soon_only"],
            Value::Null
        );
        let since = &released["query"]["filters"]["release_date_filter"]["start_date"];
        assert_eq!(since.as_i64().unwrap(), (NOW - FRESH) / DAY * DAY);
        // The page itself, a sale, a list that the store has no order for.
        for page in [
            "/app/1245620/ELDEN_RING/",
            "/app/1245620/ELDEN_RING/#sales",
            "/search/?filter=topsellers#new",
            "/search/?tags=1716#new",
            "/app/x/#new",
        ] {
            assert_eq!(at(page), None, "{page}");
            assert!(!is_api(&format!("{store}{page}")), "{page}");
        }
        let query = format!("{API}?input_json=%7B%7D");
        assert!(is_api(&format!("{query}#new")) && !is_api(&query));
        assert!(!crate::free_games::is_api(&format!("{query}#new")));
        assert!(crate::free_games::is_api(&query));
        assert!(is_api(&format!("{store}/developer/valve#new")));
        assert!(!is_api(&format!("{store}/developer/valve")));
    }

    #[test]
    fn a_studio_by_its_page() {
        let page = "https://store.steampowered.com/developer/FromSoftware?snr=1_5&cc=pl";
        for html in [
            r#"<div role="button" id="CuratorFollowBtn_45188208" class="btn">"#,
            r#"<a onclick="FollowCurator( 45188208, true )">"#,
            r#"<div data-props="{&quot;clanAccountID&quot;:45188208,&quot;x&quot;:1}">"#,
        ] {
            let address = of_creator(page, html).unwrap();
            assert_eq!(
                address,
                "https://store.steampowered.com/curator/45188208/?cc=pl#new"
            );
            assert_eq!(
                crate::pages::feed_in_page(page, html).as_deref(),
                Some(address.as_str())
            );
            assert!(is_api(&address));
            let asks = input(&api_address(&address).unwrap());
            let filters = &asks["query"]["filters"];
            let sale = &filters["store_page_filter"]["sale_filter"];
            assert_eq!(sale["creator_clan_account_id"], 45_188_208);
            assert_eq!(asks["context"]["country_code"], "PL");
            // Asked twice: what is to come, and what came out.
            let [soon, out] = halves(&address).unwrap();
            let soon = &input(&soon)["query"]["filters"];
            assert_eq!(soon["coming_soon_only"], true);
            assert_eq!(soon["store_page_filter"], filters["store_page_filter"]);
            let out = &input(&out)["query"]["filters"];
            assert_eq!(out["coming_soon_only"], Value::Null);
            assert_eq!(out["release_date_filter"]["release_date_type"], 1);
        }
        assert_eq!(of_creator(page, "<html>"), None);
        // A search page, where Steam leads when there is no such studio.
        let search = "https://store.steampowered.com/search/?developer=x";
        assert_eq!(of_creator(search, "CuratorFollowBtn_4"), None);
        let named = "https://store.steampowered.com/curator/45188208-FromSoftware/#new";
        assert!(api_address(named).unwrap().contains("45188208"));
        // A game takes two questions as well, a list one.
        assert!(halves("https://store.steampowered.com/app/10/#new").is_some());
        let list = "https://store.steampowered.com/search/?filter=popularnew#new";
        assert_eq!(halves(list), None);
        assert_eq!(halves("https://store.steampowered.com/app/10/"), None);
    }

    #[test]
    fn the_end_of_the_list_of_new_games_that_sell() {
        let items: Vec<Value> = (0..20)
            .map(|n| {
                let days = if n % 2 == 0 { 9 } else { 1 };
                json!({ "appid": 100 + n, "name": format!("Game {n}"), "type": 0,
                    "release": { "steam_release_date": NOW - days * DAY } })
            })
            .collect();
        let list = json!({ "response": { "store_items": items } });
        let places = |by_sales: bool| -> Vec<i64> {
            let entries = entries(&list, NOW, by_sales);
            let id = |entry: &Value| text(&entry["guid"]).split(':').nth(1)?.parse::<i64>().ok();
            entries.iter().filter_map(|e| Some(id(e)? - 100)).collect()
        };
        assert_eq!(places(false), (0..20).collect::<Vec<_>>());
        assert_eq!(
            places(true),
            [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 13, 15, 17, 19]
        );
        let list = "https://store.steampowered.com/search/?filter=popularnew&cc=pl#new";
        assert!(is_by_sales(list) && is_by_sales(&address_at(list, NOW).unwrap()));
        for other in ["popularcomingsoon", "popularwishlist"] {
            let other = list.replace("popularnew", other);
            assert!(!is_by_sales(&other) && !is_by_sales(&address_at(&other, NOW).unwrap()));
        }
    }

    #[test]
    fn what_happens_to_a_game() {
        let entries = entries(&games(), NOW, false);
        let said: Vec<(&str, &str, &str, &str)> = entries
            .iter()
            .map(|e| {
                (
                    text(&e["guid"]),
                    text(&e["offer"]["status"]),
                    text(&e["offer"]["when"]),
                    text(&e["offer"]["now"]),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                ("steam:5660540:soon", "Coming soon", "To be announced", ""),
                ("steam:4029400:soon", "Coming soon", "2028", ""),
                ("steam:4200110:soon", "Coming soon", "Q1 2027", ""),
                ("steam:2861080:soon", "Coming soon", "May 2027", ""),
                (
                    "steam:3558670:soon:2027-02-12",
                    "Coming soon",
                    "",
                    "259,00 zł"
                ),
                ("steam:1637460:soon:2027-01-15", "Coming soon", "", ""),
                ("steam:4123270:soon:2026-12-30", "Coming soon", "", ""),
                ("steam:2694490:out", "Out now", "", "Free"),
                ("steam:5246700:early", "Early Access", "", "76,98 zł"),
                ("steam:2845310:out", "Out now", "", "49,47 zł (−29%)"),
                ("steam:4836560:out", "Out now", "", "27,00 zł"),
            ]
        );
        let witcher = &entries[0];
        assert_eq!(witcher["title"], "The Witcher 4");
        assert_eq!(witcher["author"], "CD PROJEKT RED");
        // The larger of its two pictures.
        assert!(text(&witcher["enclosure"]).contains("/header_2x.jpg?t="));
        assert_eq!(witcher["identityKey"], witcher["guid"]);
        assert_eq!(witcher["isoDate"], Value::Null);
        assert_eq!(witcher["categories"], json!(["Coming soon", "Steam"]));
        assert_eq!(entries[6]["categories"][2], "DLC");
        assert_eq!(entries[6]["offer"]["deck"], Value::Null);
        assert_eq!(entries[7]["offer"]["deck"], "Verified");
        assert_eq!(entries[8]["offer"]["deck"], "Playable");
        assert_eq!(entries[9]["offer"]["price"], "69,69 zł");
        assert_eq!(entries[9]["isoDate"], "2026-12-16T14:59:00.000Z");
        // Two months later nothing that is out by now is new; the add-on of
        // the 30th of December is.
        let later = super::entries(&games(), NOW + RECENT, false);
        let out = later
            .iter()
            .filter(|e| e["offer"]["status"] != "Coming soon");
        let out: Vec<&str> = out.map(|e| text(&e["guid"])).collect();
        assert_eq!(out, ["steam:4123270:out"]);
    }

    #[test]
    fn a_game_that_was_posted_before() {
        let status = |known: &[&str], guid: &str| {
            let mut entries = entries(&games(), NOW, false);
            since_then(&mut entries, known);
            let entry = entries.iter().find(|e| e["guid"] == guid).unwrap();
            assert_eq!(entry["categories"][0], entry["offer"]["status"]);
            text(&entry["offer"]["status"]).to_string()
        };
        let tomb = "steam:3558670:soon:2027-02-12";
        assert_eq!(status(&[], tomb), "Coming soon");
        assert_eq!(status(&["steam:3558670:soon"], tomb), "Release date");
        assert_eq!(
            status(
                &["guid:steam:3558670:soon", "steam:3558670:soon:2026-11-20"],
                tomb
            ),
            "New release date"
        );
        assert_eq!(
            status(&["steam:3558670:soon:2026-11-20", tomb], tomb),
            "Coming soon"
        );
        assert_eq!(status(&["steam:355867:soon"], tomb), "Coming soon");
        assert_eq!(
            status(&["steam:2694490:early"], "steam:2694490:out"),
            "Out of Early Access"
        );
        assert_eq!(
            status(&["steam:2694490:soon"], "steam:2694490:out"),
            "Out now"
        );
        assert!(entries(&games(), NOW, false).iter().all(is_entry));
        assert!(!is_entry(&json!({ "guid": "steam:1:sale:50:1" })));
    }

    #[test]
    fn two_answers_as_one() {
        let one = r#"{"response":{"metadata":{},"store_items":[{"id":1}]}}"#;
        let two = r#"{"response":{"metadata":{}}}"#;
        let all = |a, b| serde_json::from_str::<Value>(&joined(a, b).unwrap()).unwrap();
        assert_eq!(
            all(one, two)["response"]["store_items"],
            json!([{ "id": 1 }])
        );
        // What both list is one entry.
        let both = games().to_string();
        assert_eq!(
            entries(&all(&both, &both), NOW, false),
            entries(&games(), NOW, false)
        );
        assert_eq!(joined(one, "<html>"), None);
        assert!(answered(&Body::new(two.into())) && !answered(&Body::new("{}".into())));
    }
}
