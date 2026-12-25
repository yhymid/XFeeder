//! Steam's public lists as sources: what its client shows when it starts,
//! the week's best sellers and most played games, and the versions that
//! Valve's games ask for.
//!
//! ```text
//! https://api.steampowered.com/IMarketingMessagesService/GetActiveMarketingMessages/v1/?country=PL&anonymous_user=true&l=polish
//! https://store.steampowered.com/charts/topselling/PL
//! https://store.steampowered.com/charts/mostplayed
//! https://api.steampowered.com/IGCVersion_1422450/GetClientVersion/v1/
//! https://api.steampowered.com/ISteamApps/UpToDateCheck/v1/?appid=730&version=1
//! https://steamcommunity.com/stats/1245620/achievements
//! ```
//!
//! None of them has a feed, an account or a key. Found in SteamDB's lists of
//! Steam's API (`xPaw/SteamWebAPIDocumentation`, `SteamTracking/Protobufs`)
//! and in the store's own script for the messages.
//!
//! * A **message** is what the client's window of offers shows: the start of a
//!   sale, a weekend or midweek deal, a free weekend, a new game, a playtest.
//!   Chosen by Valve, with a picture in the reader's language (`l`), a start
//!   and an end. Known by its number.
//! * **Best sellers** are one entry a week (Tuesday to Tuesday) with the first
//!   ten: price, discount, and where the game was the week before. By revenue,
//!   free games included. `global` in place of the country is the whole world.
//! * The **most played** games are one entry a week, too: by players a day,
//!   with the most at one time.
//! * A **version** is what the servers of a game by Valve let in. It goes up
//!   when an update is out, also for a game whose builds Steam hides
//!   (Deadlock). `UpToDateCheck` says what version a game server needs.
//! * A game's **achievements**: see `achievements.rs`.

use std::fmt::Write as _;

use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;
use crate::words::pick;

/// How many of the best sellers are listed.
const BEST: usize = 10;

#[derive(Debug, PartialEq)]
enum List {
    Messages,
    TopSellers,
    MostPlayed,
    /// The app, and who needs the version.
    Version(u32, Side),
    /// The app's (`achievements.rs`).
    Achievements(u32),
}

#[derive(Debug, PartialEq, Clone, Copy)]
enum Side {
    Player,
    Server,
}

fn page(url: &str) -> Option<url::Url> {
    let page = url::Url::parse(url).ok()?;
    (page.scheme() == "https").then_some(page)
}

fn asked(page: &url::Url, name: &str) -> Option<String> {
    let mut pairs = page.query_pairs();
    let (_, value) = pairs.find(|(key, _)| key == name)?;
    (!value.is_empty()).then(|| value.into_owned())
}

/// A language or a country in an address.
fn word(page: &url::Url, name: &str) -> Option<String> {
    asked(page, name).filter(|word| word.bytes().all(|b| b.is_ascii_alphabetic()))
}

fn list(url: &str) -> Option<List> {
    let page = page(url)?;
    let parts: Vec<&str> = page.path_segments()?.filter(|p| !p.is_empty()).collect();
    match (page.host_str()?, parts.as_slice()) {
        ("store.steampowered.com", ["charts", "topselling" | "topsellers", ..])
        | ("api.steampowered.com", ["IStoreTopSellersService", "GetWeeklyTopSellers", ..]) => {
            Some(List::TopSellers)
        }
        ("store.steampowered.com", ["charts", "mostplayed", ..])
        | ("api.steampowered.com", ["ISteamChartsService", "GetMostPlayedGames", ..]) => {
            Some(List::MostPlayed)
        }
        (
            "api.steampowered.com",
            [
                "IMarketingMessagesService",
                "GetActiveMarketingMessages",
                ..,
            ],
        ) => Some(List::Messages),
        ("api.steampowered.com", ["ISteamApps", "UpToDateCheck", ..]) => {
            let app = asked(&page, "appid")?.parse().ok()?;
            Some(List::Version(app, Side::Server))
        }
        ("steamcommunity.com", ["stats", app, "achievements"]) => {
            Some(List::Achievements(app.parse().ok()?))
        }
        ("api.steampowered.com", ["IPlayerService", "GetGameAchievements", ..]) => {
            let app = asked(&page, "appid")?.parse().ok()?;
            Some(List::Achievements(app))
        }
        ("api.steampowered.com", [service, what, ..]) => {
            let app = service.strip_prefix("IGCVersion_")?.parse().ok()?;
            match *what {
                "GetClientVersion" => Some(List::Version(app, Side::Player)),
                "GetServerVersion" => Some(List::Version(app, Side::Server)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// The question behind the store's page of best sellers
/// (`/charts/topselling/PL`, `…/global`): prices are those of the country
/// (`cc` for the global list, US without it), names in the language `l`. And
/// behind those of the most played games (`/charts/mostplayed`) and of a
/// game's achievements.
pub fn chart_page(url: &str) -> Option<String> {
    let page = page(url).filter(|page| page.host_str() != Some("api.steampowered.com"))?;
    let language = word(&page, "l").unwrap_or_else(|| crate::words::steam().into());
    let ask = |what: &str, input: &Value| {
        let api = format!("https://api.steampowered.com/{what}/v1/");
        let api = url::Url::parse_with_params(&api, [("input_json", input.to_string())]);
        api.ok().map(|api| api.to_string())
    };
    match list(url)? {
        List::TopSellers => {}
        List::Achievements(app) => return Some(crate::achievements::api(app, &language)),
        List::MostPlayed => {
            // (A hundred games: 7 KB like this, 33 with pictures and prices.)
            let input = json!({
                "context": { "language": language, "country_code": "US" },
                "data_request": { "include_best_purchase_option": false },
            });
            return ask("ISteamChartsService/GetMostPlayedGames", &input);
        }
        _ => return None,
    }
    let country = page
        .path_segments()?
        .nth(2)
        .filter(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_alphabetic()))
        .map(str::to_ascii_uppercase);
    let prices = country
        .clone()
        .or_else(|| word(&page, "cc"))
        .unwrap_or_else(|| "US".into())
        .to_ascii_uppercase();
    let mut input = json!({
        "context": { "language": language, "country_code": prices },
        "data_request": { "include_assets": true },
        "page_count": BEST,
    });
    if let Some(country) = country {
        input["country_code"] = json!(country);
    }
    ask("IStoreTopSellersService/GetWeeklyTopSellers", &input)
}

/// An address that only this module reads.
pub fn is_api(url: &str) -> bool {
    list(url).is_some()
}

/// Whether an entry is told from the list of the last check
/// (`achievements::since`).
pub fn is_compared(url: &str) -> bool {
    matches!(list(url), Some(List::Achievements(_)))
}

/// A valid answer, even when it lists nothing.
pub fn answered(url: &str, body: &Body) -> bool {
    let Some(json) = body.json.as_ref() else {
        return false;
    };
    match list(url) {
        Some(List::Messages) => get(json, "response").is_object(),
        Some(List::TopSellers | List::MostPlayed) => path(json, &["response", "ranks"]).is_array(),
        Some(List::Version(..)) => {
            let answer = js::or(&[get(json, "result"), get(json, "response")]);
            get(answer, "success").as_bool() == Some(true)
        }
        Some(List::Achievements(_)) => crate::achievements::answered(json),
        None => false,
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let (Some(list), Some(json)) = (list(url), body.json.as_ref()) else {
        return Vec::new();
    };
    match list {
        List::Messages => {
            let language = page(url).and_then(|page| word(&page, "l"));
            messages(
                json,
                &language.unwrap_or_else(|| crate::words::steam().into()),
            )
        }
        List::TopSellers => top_sellers(url, json).into_iter().collect(),
        List::MostPlayed => most_played(json).into_iter().collect(),
        List::Version(app, side) => version(json, app, side).into_iter().collect(),
        List::Achievements(app) => crate::achievements::parse(app, body),
    }
}

fn iso(seconds: Option<i64>) -> Value {
    seconds
        .filter(|&s| s > 0)
        .and_then(|s| chrono::DateTime::from_timestamp(s, 0))
        .map_or(Value::Null, |d| {
            json!(d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        })
}

fn text(v: &Value) -> String {
    js::trimmed_str(v).unwrap_or("").to_string()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

// --- messages -------------------------------------------------------------

/// What a message is about (`EMarketingMessageType`), in the store's words.
fn kind(number: i64) -> &'static str {
    match number {
        1 => "Now available",
        2 => "Weekend deal",
        3 => "Pre-purchase now",
        4 => "Play now",
        5 => "Pre-load now",
        8 => "Gifts",
        10 => "Just updated",
        11 => "Midweek deal",
        12 => "Daily deal",
        13 => "New DLC",
        14 => "Free weekend",
        15 => "On sale now",
        16 => "Playtest",
        17 => "New game",
        _ => "Steam news",
    }
}

/// Steam's number of a language, as the pictures' addresses have it
/// (`ELanguage`).
fn language_number(name: &str) -> Option<usize> {
    const NAMES: [&str; 29] = [
        "english",
        "german",
        "french",
        "italian",
        "koreana",
        "spanish",
        "schinese",
        "tchinese",
        "russian",
        "thai",
        "japanese",
        "portuguese",
        "polish",
        "danish",
        "dutch",
        "finnish",
        "norwegian",
        "swedish",
        "hungarian",
        "czech",
        "romanian",
        "turkish",
        "brazilian",
        "bulgarian",
        "greek",
        "arabic",
        "ukrainian",
        "latam",
        "vietnamese",
    ];
    NAMES.iter().position(|known| *known == name)
}

/// The message's own picture, in `language` or in English; without one, that
/// of the game it is about.
fn picture(message: &Value, words: &Value, language: &str, app: Option<i64>) -> Option<String> {
    let gid = text(get(message, "gid"));
    let own = [language, "english"].iter().find_map(|language| {
        let file = js::trimmed_str(path(words, &["ll_image", language, "path"]))?;
        if file.contains("..") {
            return None;
        }
        if file.starts_with("images") {
            let old = "https://cdn.fastly.steamstatic.com/steam/marketing";
            return Some(format!("{old}/{gid}/{file}"));
        }
        let number = language_number(language)?;
        let cdn = "https://shared.fastly.steamstatic.com/store_item_assets/mm";
        Some(format!("{cdn}/{gid}/{number}/{file}"))
    });
    own.or_else(|| {
        let cdn = "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps";
        Some(format!("{cdn}/{}/header.jpg", app?))
    })
}

fn messages(json: &Value, language: &str) -> Vec<Value> {
    let list = path(json, &["response", "messages"]).as_array();
    let mut out: Vec<Value> = list
        .into_iter()
        .flatten()
        .filter_map(|message| {
            // (1 = only for those with the beta client.)
            if get(message, "visibility").as_i64() == Some(1) {
                return None;
            }
            let gid = text(get(message, "gid"));
            let words = get(message, "template_vars_json").as_str();
            let words: Value = words
                .and_then(|words| serde_json::from_str(words).ok())
                .unwrap_or(Value::Null);
            let id = get(message, "associated_id").as_i64().filter(|&id| id > 0);
            let about = |what: &str| {
                let id = id?;
                Some(format!("https://store.steampowered.com/{what}/{id}/"))
            };
            // An app, a package, a bundle.
            let (app, page) = match get(message, "association_type").as_i64() {
                Some(1) => (id, about("app")),
                Some(2) => (None, about("sub")),
                Some(5) => (None, about("bundle")),
                _ => (None, None),
            };
            let title = js::trimmed_str(get(message, "title"))
                .or_else(|| js::trimmed_str(get(message, "associated_name")))?
                .to_string();
            if gid.is_empty() {
                return None;
            }
            let link = js::trimmed_str(get(&words, "linkurl"))
                .filter(|link| link.starts_with("https://"))
                .map(str::to_string)
                .or(page)
                .unwrap_or_else(|| "https://store.steampowered.com/".into());
            // What the picture says, for those who do not see it.
            let said = [language, "english"]
                .iter()
                .find_map(|l| js::trimmed_str(path(&words, &["localized_alt_text", l])))
                .filter(|said| *said != title)
                .unwrap_or("");
            let kind = kind(get(message, "type").as_i64().unwrap_or(0));
            let starts = get(message, "start_date").as_i64();
            Some(json!({
                "title": title,
                "link": link,
                "contentSnippet": crate::parsers::snippet(&html(said), 500),
                "contentText": crate::parsers::rich(&html(said)),
                "isoDate": iso(starts),
                "enclosure": picture(message, &words, language, app),
                "author": Value::Null,
                "guid": format!("steam:message:{gid}"),
                // The store's front page is the link of many.
                "identityKey": format!("steam:message:{gid}"),
                "categories": [kind, "Steam"],
                "offer": { "status": kind, "starts": iso(starts),
                           "until": iso(get(message, "end_date").as_i64()) },
            }))
        })
        .collect();
    out.sort_by_key(|entry| std::cmp::Reverse(text(&entry["isoDate"])));
    out
}

// --- best sellers ---------------------------------------------------------

/// "15–21 December 2026", "29 December 2026 – 4 January 2027": `start` and
/// the six days after it.
fn week(start: i64) -> Option<String> {
    let first = chrono::DateTime::from_timestamp(start, 0)?;
    let last = first + chrono::Duration::days(6);
    let both = |format: &str| first.format(format).to_string() == last.format(format).to_string();
    let written = |day: chrono::DateTime<chrono::Utc>, pattern: &str| {
        let format = |pattern: &str| day.format(pattern).to_string();
        crate::words::date(&day, format, pattern)
    };
    let pattern = match () {
        () if both("%Y-%m") => "%-d",
        () if both("%Y") => "%-d %B ",
        () => "%-d %B %Y ",
    };
    let first = written(first, pattern);
    let space = if first.ends_with(' ') { " " } else { "" };
    Some(format!("{first}–{space}{}", written(last, "%-d %B %Y")))
}

fn top_sellers(url: &str, json: &Value) -> Option<Value> {
    let answer = get(json, "response");
    let start = get(answer, "start_date").as_i64()?;
    let ranks: Vec<&Value> = get(answer, "ranks").as_array()?.iter().take(BEST).collect();
    // The country is in the page's address or in the question.
    let page = page(url)?;
    let country = asked(&page, "input_json")
        .and_then(|input| serde_json::from_str::<Value>(&input).ok())
        .map(|input| text(get(&input, "country_code")))
        .or_else(|| {
            let country = page.path_segments()?.nth(2)?;
            (country.len() == 2).then(|| country.to_string())
        })
        .filter(|country| !country.is_empty())
        .map_or("global".to_string(), |country| country.to_ascii_uppercase());
    let mut lines = String::new();
    // The best newcomer, or who climbed most, is worth the picture: the
    // first place is the same for months.
    let mut shown: Option<(i64, String)> = None;
    for (at, rank) in ranks.iter().enumerate() {
        let item = get(rank, "item");
        let name = text(get(item, "name"));
        let app = get(rank, "appid").as_i64()?;
        if name.is_empty() {
            continue;
        }
        let place = get(rank, "rank").as_i64().unwrap_or(at as i64 + 1);
        let option = get(item, "best_purchase_option");
        let mut line = format!(
            "{place}. <a href=\"https://store.steampowered.com/app/{app}/\">{}</a>",
            html(&name)
        );
        let price = text(get(option, "formatted_final_price"));
        if get(item, "is_free").as_bool() == Some(true) {
            line.push_str(pick(" · free to play", " · darmowa"));
        } else if !price.is_empty() {
            let _ = write!(line, " · {}", html(&price));
            if let Some(off) = get(option, "discount_pct").as_i64().filter(|&off| off > 0) {
                let _ = write!(line, " (−{off}%)");
            }
        }
        let before = get(rank, "last_week_rank").as_i64().filter(|&r| r > 0);
        let new = get(rank, "first_top100").as_bool() == Some(true);
        let climbed = match before {
            _ if new => {
                line.push_str(" · 🆕");
                1000
            }
            Some(before) if before > place => {
                let _ = write!(line, " · ▲ {} {before}", pick("from", "z"));
                before - place
            }
            Some(before) if before < place => {
                let _ = write!(line, " · ▼ {} {before}", pick("from", "z"));
                0
            }
            Some(_) => 0,
            None => {
                line.push_str(pick(" · back", " · znowu"));
                1
            }
        };
        let _ = write!(lines, "<p>{line}</p>");
        if shown.as_ref().is_none_or(|(most, _)| climbed > *most)
            && let Some(image) = crate::free_games::steam_image(item)
        {
            shown = Some((climbed, image));
        }
    }
    if lines.is_empty() {
        return None;
    }
    let day = chrono::DateTime::from_timestamp(start, 0)?.format("%Y-%m-%d");
    let place = match country.as_str() {
        "global" => pick("worldwide", "cały świat").to_string(),
        country => country.to_string(),
    };
    let id = format!("steam:top-sellers:{country}:{start}");
    Some(json!({
        "title": format!("{}, {} ({place})", pick("Steam's best sellers", "Bestsellery Steama"), week(start)?),
        "link": format!("https://store.steampowered.com/charts/topsellers/{country}/{day}"),
        "contentSnippet": crate::parsers::snippet(&lines, 500),
        "contentText": crate::parsers::rich(&lines),
        // The list is whole when the week is over.
        "isoDate": iso(Some(start + 7 * 86_400)),
        "enclosure": shown.map(|(_, image)| image),
        "author": Value::Null,
        "guid": id,
        "identityKey": id,
        "categories": ["Best sellers", "Steam"],
    }))
}

fn most_played(json: &Value) -> Option<Value> {
    let answer = get(json, "response");
    // The Tuesday after the week that is counted.
    let end = get(answer, "rollup_date").as_i64().filter(|&end| end > 0)?;
    let mut lines = String::new();
    // The picture of who climbed most.
    let mut shown: Option<(i64, i64)> = None;
    for rank in get(answer, "ranks").as_array()?.iter().take(BEST) {
        let name = text(path(rank, &["item", "name"]));
        let (Some(app), Some(place)) = (get(rank, "appid").as_i64(), get(rank, "rank").as_i64())
        else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let mut line = format!(
            "{place}. <a href=\"https://store.steampowered.com/app/{app}/\">{}</a>",
            html(&name)
        );
        if let Some(most) = get(rank, "peak_in_game").as_i64().filter(|&most| most > 0) {
            let _ = write!(
                line,
                " · {} {}",
                crate::words::thousands(most),
                pick("at once", "naraz")
            );
        }
        let before = get(rank, "last_week_rank").as_i64().unwrap_or(0);
        let climbed = match before {
            1.. if before > place => {
                let _ = write!(line, " · ▲ {} {before}", pick("from", "z"));
                before - place
            }
            1.. if before < place => {
                let _ = write!(line, " · ▼ {} {before}", pick("from", "z"));
                0
            }
            1.. => 0,
            _ => {
                line.push_str(" · 🆕");
                1000
            }
        };
        let _ = write!(lines, "<p>{line}</p>");
        if shown.is_none_or(|(most, _)| climbed > most) {
            shown = Some((climbed, app));
        }
    }
    let (_, app) = shown?;
    let pictures = "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps";
    let id = format!("steam:most-played:{end}");
    Some(json!({
        "title": format!("{}, {}", pick("Steam's most played games", "Najczęściej grane na Steamie"), week(end - 7 * 86_400)?),
        "link": "https://store.steampowered.com/charts/mostplayed",
        "contentSnippet": crate::parsers::snippet(&lines, 500),
        "contentText": crate::parsers::rich(&lines),
        "isoDate": iso(Some(end)),
        // Guesses, looked for before the post goes out: a newer game keeps
        // its header under another address.
        "enclosure": format!("{pictures}/{app}/header.jpg"),
        "imageFallback": format!("{pictures}/{app}/library_hero.jpg"),
        "imageFallbackCheck": true,
        "author": Value::Null,
        "guid": id,
        // The page is the link of every week.
        "identityKey": id,
        "categories": ["Most played", "Steam"],
    }))
}

// --- versions -------------------------------------------------------------

fn game(app: u32) -> String {
    let known = match app {
        240 => "Counter-Strike: Source",
        440 => "Team Fortress 2",
        500 => "Left 4 Dead",
        550 => "Left 4 Dead 2",
        570 => "Dota 2",
        620 => "Portal 2",
        730 => "Counter-Strike 2",
        4000 => "Garry's Mod",
        583_950 => "Dota Underlords",
        1_422_450 => "Deadlock",
        _ => return format!("App {app}"),
    };
    known.into()
}

fn version(json: &Value, app: u32, side: Side) -> Option<Value> {
    let answer = js::or(&[get(json, "result"), get(json, "response")]);
    let number = [
        get(answer, "active_version"),
        get(answer, "required_version"),
    ];
    let number = number.iter().find_map(|n| n.as_i64()).filter(|&n| n > 0)?;
    // "Server version required: 1.42.0.2"
    let written = get(answer, "message")
        .as_str()
        .and_then(|message| message.rsplit(' ').next())
        .filter(|last| last.contains('.') && last.bytes().all(|b| b == b'.' || b.is_ascii_digit()));
    let shown = written.map_or_else(|| number.to_string(), str::to_string);
    let shown = shown.trim_end_matches('.');
    let (who, says) = match side {
        Side::Player => (
            "players",
            pick(
                "The game's servers now let in this version: the update is out.",
                "Serwery gry wpuszczają już tę wersję: aktualizacja wyszła.",
            ),
        ),
        Side::Server => (
            "servers",
            pick(
                "Game servers now need this version.",
                "Serwery gry potrzebują teraz tej wersji.",
            ),
        ),
    };
    let id = format!("steam:version:{who}:{app}:{number}");
    Some(json!({
        "title": format!("{}: {} {shown}", game(app), pick("version", "wersja")),
        // (The game's news say what is new, often some minutes later.)
        "link": format!("https://store.steampowered.com/news/app/{app}"),
        "contentSnippet": says,
        "contentText": says,
        "isoDate": Value::Null,
        "enclosure": format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app}/header.jpg"),
        "author": Value::Null,
        "guid": id,
        "identityKey": id,
        "categories": ["Version", "Steam"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MESSAGES: &str = "https://api.steampowered.com/IMarketingMessagesService/GetActiveMarketingMessages/v1/?country=PL&anonymous_user=true&l=polish";
    const CHART: &str = "https://store.steampowered.com/charts/topselling/PL?l=polish";

    fn fixture(name: &str) -> Body {
        let path = format!(
            "{}/tests/fixtures/steam-lists/{name}",
            env!("CARGO_MANIFEST_DIR")
        );
        Body::new(std::fs::read_to_string(path).expect("fixture"))
    }

    #[test]
    fn addresses() {
        assert_eq!(list(MESSAGES), Some(List::Messages));
        for (url, app, side) in [
            (
                "IGCVersion_1422450/GetClientVersion/v1/",
                1_422_450,
                Side::Player,
            ),
            ("IGCVersion_730/GetServerVersion/v1", 730, Side::Server),
            (
                "ISteamApps/UpToDateCheck/v1/?appid=550&version=1",
                550,
                Side::Server,
            ),
        ] {
            let url = format!("https://api.steampowered.com/{url}");
            assert_eq!(list(&url), Some(List::Version(app, side)));
            assert!(is_api(&url) && chart_page(&url).is_none());
        }
        for url in [
            "http://store.steampowered.com/charts/topselling/PL",
            "https://store.steampowered.com/charts/",
            "https://api.steampowered.com/IStoreQueryService/Query/v1/",
            "https://api.steampowered.com/ISteamApps/UpToDateCheck/v1/",
            "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/?appid=730",
        ] {
            assert!(!is_api(url), "{url}");
        }
    }

    #[test]
    fn the_chart_is_asked_for_a_country() {
        let input = |url: &str| -> Value {
            let api = page(&chart_page(url).unwrap()).unwrap();
            serde_json::from_str(&asked(&api, "input_json").unwrap()).unwrap()
        };
        let poland = input(CHART);
        assert_eq!(poland["country_code"], "PL");
        assert_eq!(
            poland["context"],
            json!({ "language": "polish", "country_code": "PL" })
        );
        let world =
            input("https://store.steampowered.com/charts/topsellers/global/2026-12-15?cc=de");
        assert_eq!(world["country_code"], Value::Null);
        assert_eq!(
            world["context"],
            json!({ "language": "english", "country_code": "DE" })
        );
        assert_eq!(
            input("https://store.steampowered.com/charts/topselling")["context"]["country_code"],
            "US"
        );
    }

    #[test]
    fn the_most_played_games_of_a_week() {
        let url = "https://store.steampowered.com/charts/mostplayed?l=polish";
        let api = chart_page(url).unwrap();
        assert!(api.starts_with("https://api.steampowered.com/ISteamChartsService/"));
        assert_eq!(list(&api), Some(List::MostPlayed));
        assert_eq!(chart_page(&api), None);
        let body = fixture("most-played.json");
        assert!(answered(url, &body) && !answered(url, &Body::new("{}".into())));
        let [entry] = parse(url, &body).try_into().expect("one entry a week");
        assert_eq!(
            entry["title"],
            "Steam's most played games, 15–21 December 2026"
        );
        assert_eq!(entry["identityKey"], "steam:most-played:1797897600");
        assert_eq!(entry["isoDate"], "2026-12-22T00:00:00.000Z");
        let lines: Vec<&str> = entry["contentText"].as_str().unwrap().lines().collect();
        assert_eq!(lines.len(), BEST);
        assert_eq!(
            lines[0],
            "1\\. [Counter-Strike 2](https://store.steampowered.com/app/730/) · 1,211,235 at once"
        );
        assert_eq!(
            lines[3],
            "4\\. [Wallpaper Engine](https://store.steampowered.com/app/431960/) · 113,204 at once · ▲ from 5"
        );
        assert!(lines[4].ends_with("500,435 at once · ▼ from 4"));
        // Of those who climbed, the first.
        assert!(text(&entry["enclosure"]).contains("/apps/431960/header.jpg"));
        let mut new = body.json.clone().unwrap();
        new["response"]["ranks"][5]["last_week_rank"] = json!(-1);
        let entry = most_played(&new).unwrap();
        assert!(text(&entry["contentText"]).contains("396,526 at once · 🆕"));
        assert!(!text(&entry["enclosure"]).contains("/431960/"));
    }

    #[test]
    fn steam_is_asked_in_the_language_of_the_posts() {
        let pages = [
            "https://store.steampowered.com/charts/topselling/PL",
            "https://store.steampowered.com/charts/mostplayed",
            "https://steamcommunity.com/stats/730/achievements",
        ];
        let asked = |page: &str| chart_page(page).unwrap();
        for page in pages {
            assert!(asked(page).contains("english"), "{page}");
            let polish = crate::words::in_polish(|| asked(page));
            assert!(polish.contains("polish"), "{polish}");
            let page = format!("{page}?l=german");
            let said = crate::words::in_polish(|| asked(&page));
            assert!(said.contains("german"), "{said}");
        }
    }

    #[test]
    fn what_the_client_shows() {
        let body = fixture("messages.json");
        assert!(answered(MESSAGES, &body));
        let entries = parse(MESSAGES, &body);
        assert_eq!(entries.len(), 2);
        let sale = &entries[0];
        assert_eq!(sale["title"], "Steam Winter Sale 2026");
        assert_eq!(sale["link"], "https://store.steampowered.com/");
        assert_eq!(sale["identityKey"], "steam:message:9072215194228960898");
        assert_eq!(sale["isoDate"], "2026-12-17T18:00:00.000Z");
        assert_eq!(sale["offer"]["until"], "2027-01-04T18:00:00.000Z");
        // The picture for Poland (12), checked on 23.12.2026.
        assert_eq!(
            sale["enclosure"],
            "https://shared.fastly.steamstatic.com/store_item_assets/mm/9072215194228960898/12/0619c2fd46f1ca95b73251d2039216d8ae63b718.jpg"
        );
        let replay = &entries[1];
        assert_eq!(replay["link"], "https://store.steampowered.com/replay/");
        assert_eq!(replay["categories"], json!(["Now available", "Steam"]));
        assert_eq!(
            replay["enclosure"],
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/2737110/header.jpg"
        );
        // In a language without a picture of its own: the English one.
        let other = parse(&MESSAGES.replace("polish", "czech"), &body);
        assert!(
            other[0]["enclosure"]
                .as_str()
                .unwrap()
                .contains("/0/cd3de1620af4")
        );
    }

    #[test]
    fn messages_of_every_kind() {
        let words = json!({
            "ll_image": { "english": { "path": "images/a.jpg" } },
            "localized_alt_text": { "english": "Play for free & save 50%" },
        });
        let message = |kind: i64, about: i64| {
            json!({ "gid": format!("9{kind}"), "title": "A Game", "type": kind, "visibility": 2,
                    "association_type": about, "associated_id": 440, "start_date": 1_797_530_400,
                    "end_date": 1_799_085_600, "template_vars_json": words.to_string() })
        };
        let mut list = vec![message(14, 1), message(2, 5), message(99, 2)];
        // Shown to those with the beta client only; without a number.
        list.push(json!({ "gid": "1", "title": "Beta", "type": 1, "visibility": 1 }));
        list.push(json!({ "title": "?", "type": 1, "visibility": 2 }));
        let body = Body::new(json!({ "response": { "messages": list } }).to_string());
        let entries = parse(MESSAGES, &body);
        let got: Vec<_> = entries
            .iter()
            .map(|e| {
                (
                    e["offer"]["status"].as_str().unwrap(),
                    e["link"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            got,
            [
                ("Free weekend", "https://store.steampowered.com/app/440/"),
                ("Weekend deal", "https://store.steampowered.com/bundle/440/"),
                ("Steam news", "https://store.steampowered.com/sub/440/"),
            ]
        );
        assert_eq!(entries[0]["contentText"], "Play for free & save 50%");
        assert_eq!(
            entries[0]["enclosure"],
            "https://cdn.fastly.steamstatic.com/steam/marketing/914/images/a.jpg"
        );
        let none = Body::new(json!({ "response": {} }).to_string());
        assert!(answered(MESSAGES, &none) && parse(MESSAGES, &none).is_empty());
    }

    #[test]
    fn the_best_sellers_of_a_week() {
        let body = fixture("top-sellers.json");
        let entries = parse(CHART, &body);
        assert_eq!(entries.len(), 1);
        let week = &entries[0];
        assert_eq!(
            week["title"],
            "Steam's best sellers, 15–21 December 2026 (PL)"
        );
        assert_eq!(
            week["link"],
            "https://store.steampowered.com/charts/topsellers/PL/2026-12-15"
        );
        assert_eq!(week["identityKey"], "steam:top-sellers:PL:1797292800");
        assert_eq!(week["isoDate"], "2026-12-22T00:00:00.000Z");
        let text = week["contentText"].as_str().unwrap();
        let lines: Vec<&str> = text.lines().filter(|line| !line.is_empty()).collect();
        assert_eq!(lines.len(), BEST);
        assert!(lines[0].contains(
            "[Counter-Strike 2](https://store.steampowered.com/app/730/) · free to play"
        ));
        assert!(
            lines[2].ends_with(" · 119,96 zł (−60%) · ▲ from 5"),
            "{}",
            lines[2]
        );
        assert!(
            lines[7].ends_with("](https://store.steampowered.com/app/5246700/) · 76,98 zł · 🆕"),
            "{}",
            lines[7]
        );
        // The same by the API's address, with the country in the question.
        assert_eq!(parse(&chart_page(CHART).unwrap(), &body), entries);
    }

    #[test]
    fn weeks_in_words() {
        for (start, words) in [
            (1_797_292_800, "15–21 December 2026"),
            (1_798_502_400, "29 December 2026 – 4 January 2027"),
            (1_795_478_400, "24–30 November 2026"),
            (1_793_059_200, "27 October – 2 November 2026"),
        ] {
            assert_eq!(week(start).unwrap(), words);
        }
    }

    #[test]
    fn versions_of_valves_games() {
        let api = "https://api.steampowered.com";
        let one = |url: &str, answer: &str| {
            let (url, body) = (format!("{api}/{url}"), Body::new(answer.into()));
            assert!(answered(&url, &body));
            parse(&url, &body).pop()
        };
        let deadlock = one(
            "IGCVersion_1422450/GetClientVersion/v1/",
            r#"{ "result": { "success": true, "min_allowed_version": 6950, "active_version": 6950 } }"#,
        )
        .unwrap();
        assert_eq!(deadlock["title"], "Deadlock: version 6950");
        assert_eq!(
            deadlock["identityKey"],
            "steam:version:players:1422450:6950"
        );
        let server = one(
            "ISteamApps/UpToDateCheck/v1/?appid=730&version=1",
            r#"{"response":{"success":true,"up_to_date":false,"version_is_listable":false,"required_version":14202,"message":"Server version required: 1.42.0.2"}}"#,
        )
        .unwrap();
        assert_eq!(server["title"], "Counter-Strike 2: version 1.42.0.2");
        assert_eq!(server["identityKey"], "steam:version:servers:730:14202");
        // CS2 does not say it here, and most games need no version.
        assert!(
            one(
                "IGCVersion_730/GetServerVersion/v1/",
                r#"{"result":{"success":true,"deploy_version":0,"active_version":0}}"#
            )
            .is_none()
        );
        assert!(
            one(
                "ISteamApps/UpToDateCheck/v1/?appid=10&version=1",
                r#"{"response":{"success":true,"up_to_date":true,"version_is_listable":true}}"#
            )
            .is_none()
        );
    }
}
