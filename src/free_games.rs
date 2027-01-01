//! Free games as feed sources: Epic Games, Steam, GOG and GamerPower.
//!
//! None of these stores has an RSS feed for giveaways. Each URL below is the
//! store's own backend (GamerPower is a public giveaway API that also lists
//! itch.io, Ubisoft, EA, Prime Gaming and other stores):
//!
//! ```text
//! https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=PL&allowCountries=PL
//! https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={"query":{"start":0,"count":50,"filters":{"price_filters":{"min_discount_percent":99},"type_filters":{"include_apps":true,"include_dlc":true}}},"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true,"include_all_purchase_options":true}}
//! https://catalog.gog.com/v1/catalog?limit=48&price=between:0,0&discounted=eq:true&productType=in:game,pack,dlc&countryCode=PL&locale=en-US&currencyCode=PLN&order=desc:trending&page=1
//! https://www.gamerpower.com/api/giveaways?type=game
//! https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":236390}],"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true}}
//! ```
//!
//! The last one watches chosen Steam games for free weekends (the game stays
//! paid: `Free weekend`, not `Free now`).
//!
//! With `#sales` at the end of a Steam or GOG address discounts are entries,
//! too (`#sales=50`: of at least 50 %; the server never sees the `#…`), and a
//! game's store page is enough for one game:
//!
//! ```text
//! https://store.steampowered.com/app/1245620/ELDEN_RING/?cc=pl#sales=30
//! ```
//!
//! What Valve puts on the store's front page (daily deals, the best discounts)
//! is a list of its own:
//!
//! ```text
//! https://api.steampowered.com/IStoreMarketingService/GetItemsToFeature/v1/?input_json={"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_assets":true,"include_basic_info":true},"include_dailydeals":true,"include_top_specials_count":10}#sales
//! ```
//!
//! Otherwise only offers that are free **and** normally paid become entries:
//! sales, demos and free-to-play games are left out. Every entry carries `offer`
//! (`status`, `starts`, `until`, `price`), shown as a "Free until …" line, and
//! the categories `Free now` or `Upcoming` plus the store (GamerPower: its
//! platforms, e.g. `Epic Games Store`, `Itch.io`). A channel that reads a
//! store and GamerPower posts a giveaway once (`giveaway`, `once.rs`).
//!
//! A game is known by its store page. One that Epic or Steam gives away again
//! after some weeks is a new entry all the same, and so is one that was
//! announced (`Upcoming`) when it begins (`given_again`).

use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;
use crate::words::pick;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Store {
    Epic,
    Steam,
    Gog,
    GamerPower,
}

fn store(url: &str) -> Option<Store> {
    let u = url::Url::parse(url).ok()?;
    // (`#new`: `steam_new`.)
    if u.scheme() != "https" || u.fragment() == Some("new") {
        return None;
    }
    match (u.host_str()?, u.path()) {
        ("store.steampowered.com", _) => sale_page(url).map(|_| Store::Steam),
        ("store-site-backend-static.ak.epicgames.com", "/freeGamesPromotions") => Some(Store::Epic),
        ("api.steampowered.com", p)
            if p.starts_with("/IStoreQueryService/Query/")
                || p.starts_with("/IStoreBrowseService/GetItems/")
                || p.starts_with("/IStoreMarketingService/GetItemsToFeature/") =>
        {
            Some(Store::Steam)
        }
        ("catalog.gog.com", "/v1/catalog") => Some(Store::Gog),
        ("www.gog.com" | "gog.com", _) => crate::gog::ask(url).map(|_| Store::Gog),
        ("www.gamerpower.com" | "gamerpower.com", "/api/giveaways" | "/api/filter") => {
            Some(Store::GamerPower)
        }
        _ => None,
    }
}

/// The smallest discount, in percent, that an address asks for (`#sales`).
fn sales(url: &str) -> Option<i64> {
    let (_, fragment) = url.split_once('#')?;
    match fragment.split_once('=') {
        None => (fragment == "sales").then_some(1),
        Some(("sales", percent)) => percent.parse().ok().filter(|p| (1..=100).contains(p)),
        Some(_) => None,
    }
}

/// What to ask for the sales of one game, named by its page in Steam's store
/// (`…/app/<id>/…#sales`). Prices are those of the country `cc` (US without
/// one), texts in the language `l`.
pub fn sale_page(url: &str) -> Option<String> {
    sales(url)?;
    let page = url::Url::parse(url).ok()?;
    if page.scheme() != "https" || page.host_str() != Some("store.steampowered.com") {
        return None;
    }
    let mut parts = page.path_segments()?;
    let id: u32 = (parts.next()? == "app")
        .then(|| parts.next())??
        .parse()
        .ok()?;
    let asked = |name: &str, default: &str| {
        page.query_pairs()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
            .filter(|value| !value.is_empty() && value.bytes().all(|b| b.is_ascii_alphabetic()))
            .unwrap_or_else(|| default.to_string())
    };
    let input = json!({
        "ids": [{ "appid": id }],
        "context": { "language": asked("l", crate::words::steam()), "country_code": asked("cc", "US").to_uppercase(), "steam_realm": 1 },
        "data_request": { "include_assets": true, "include_basic_info": true },
    });
    let api = "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/";
    let api = url::Url::parse_with_params(api, [("input_json", input.to_string())]).ok()?;
    Some(api.to_string())
}

/// A URL this module reads (its answers go to `parseFreeGames` only).
pub fn is_api(url: &str) -> bool {
    store(url).is_some()
}

/// Whether an address asks for discounts, where the store has other lists at
/// the same one, told apart by what follows the `?` (GOG's catalog, Steam's
/// store).
pub fn is_one_of_many(url: &str) -> bool {
    matches!(store(url), Some(Store::Steam | Store::Gog))
        && url
            .split_once('?')
            .is_some_and(|(_, query)| query.contains("discount"))
}

/// A valid store answer, even when it holds no free game today.
pub fn answered(url: &str, body: &Body) -> bool {
    let Some(json) = body.json.as_ref() else {
        return false;
    };
    match store(url) {
        Some(Store::Epic) => path(json, &["data", "Catalog", "searchStore", "elements"]).is_array(),
        Some(Store::Steam) => get(json, "response").is_object(),
        Some(Store::Gog) => get(json, "products").is_array(),
        // GamerPower answers `{"status":0,"status_message":"No active giveaways…"}`
        // when nothing matches.
        Some(Store::GamerPower) => json.is_array() || get(json, "status").as_i64() == Some(0),
        None => false,
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(json) = body.json.as_ref() else {
        return Vec::new();
    };
    let now = chrono::Utc::now().timestamp();
    match store(url) {
        Some(Store::Epic) => epic(json, now),
        Some(Store::Steam) => steam(json, now, sales(url)),
        Some(Store::Gog) => {
            // (The front page's, `gog.rs`; the catalog may have it, too.)
            let given = crate::gog::giveaway(json, now);
            let mut all = gog(json, sales(url));
            let key = given.as_ref().map(|given| &given["identityKey"]);
            all.retain(|game| Some(&game["link"]) != key);
            given.into_iter().chain(all).collect()
        }
        Some(Store::GamerPower) => gamerpower(json),
        None => Vec::new(),
    }
}

pub(crate) fn iso(seconds: i64) -> Value {
    chrono::DateTime::from_timestamp(seconds, 0).map_or(Value::Null, |d| {
        json!(d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    })
}

fn text(v: &Value) -> String {
    js::trimmed_str(v).unwrap_or("").to_string()
}

/// Adds the category `DLC` for add-ons, so `Filters` can keep or drop them.
pub(crate) fn with_dlc(mut categories: Vec<String>, dlc: bool) -> Vec<String> {
    if dlc {
        categories.push("DLC".into());
    }
    categories
}

/// The end of a guid of an offer that has not begun.
const SOON: &str = ":upcoming";

/// Days after which a game that is given away again is another giveaway.
pub const AGAIN: i64 = 30;

/// `Settings.GiveawayStarts` (on unless `false`): a giveaway or a free weekend
/// that was posted before it began is posted again when it does. The first
/// post has nothing to claim, and is a week old by then. One that has no name
/// yet ("Mystery Game 11 - Holiday Sale 2026") is not posted before it has.
static STARTS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_starts(root: &Value) {
    let on = get(get(root, "Settings"), "GiveawayStarts") != &json!(false);
    STARTS.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub fn starts() -> bool {
    STARTS.load(std::sync::atomic::Ordering::Relaxed)
}

/// Gives the game of a new giveaway another identity than its first one had:
/// both have the store page as their link, so the second looked like sent.
///
/// When the game was free before is in the history (`known`): the guid that
/// stands there next to the link has the day on which the offer began (Epic)
/// or ends (Steam). A day that moves by less than `AGAIN` is the same offer.
///
/// `starts`: one that was announced has an identity of its own when it has
/// begun, too. That it was announced is in the history the same way. (One
/// that has begun when the history knows its guid already was taken for the
/// announced one by an earlier version.)
pub fn given_again(entries: &mut [Value], known: &[&str], starts: bool) {
    for entry in entries {
        let guid = text(get(entry, "guid"));
        let status = text(get(get(entry, "offer"), "status"));
        if status == "Free weekend" && starts {
            if known.contains(&format!("guid:{guid}{SOON}").as_str()) {
                entry["identityKey"] = json!(format!("{guid}:now"));
            }
            continue;
        }
        let free = matches!(status.as_str(), "Free now" | "Upcoming");
        // (GOG's giveaway is known by the game's page, not by its link.)
        let known_by = js::trimmed_str(get(entry, "identityKey")).map(str::to_string);
        if !free || known_by.is_some() && !guid.starts_with("gog:") {
            continue;
        }
        let offer = |id: &str| {
            let id = id.strip_suffix(SOON).unwrap_or(id);
            let (game, day) = id.rsplit_once(':')?;
            let of_store = ["epic:", "steam:", "gog:"]
                .iter()
                .any(|store| game.starts_with(store));
            let day = day.parse::<i64>().ok().filter(|&day| day > 0 && of_store)?;
            Some((game.to_string(), day))
        };
        let Some((game, day)) = offer(&guid) else {
            continue;
        };
        let mut before: Vec<i64> = known
            .iter()
            .filter_map(|id| offer(id.strip_prefix("guid:")?))
            .filter(|(other, then)| *other == game && *then < day)
            .map(|(_, then)| then)
            .collect();
        before.sort_unstable();
        // Back to the first day of this giveaway.
        let mut first = day;
        while let Some(&then) = before.last()
            && first - then < AGAIN * 86_400
        {
            first = then;
            before.pop();
        }
        let link = known_by.unwrap_or_else(|| text(get(entry, "link")));
        if !before.is_empty() {
            entry["identityKey"] = json!(format!("{link}#offer:{first}"));
        }
        let announced = || {
            let ids = known.iter().filter_map(|id| id.strip_prefix("guid:"));
            let mut ids = ids.filter(|id| id.ends_with(SOON)).filter_map(offer);
            ids.any(|(other, then)| other == game && (day - then).abs() < AGAIN * 86_400)
        };
        if starts && status == "Free now" && announced() {
            let key = format!("{link}#now:{first}");
            let seen = known.contains(&format!("guid:{guid}").as_str());
            if !seen || known.contains(&key.as_str()) {
                entry["identityKey"] = json!(key);
            }
        }
    }
}

/// `Settings.GiveawayEnds`: so many hours before its end a free game is posted
/// once more (0: not).
static ENDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn set_ends(root: &Value) {
    let hours = get(get(root, "Settings"), "GiveawayEnds").as_f64();
    let hours = hours.filter(|hours| *hours > 0.0 && *hours <= 168.0);
    let minutes = hours.map_or(0, |hours| (hours * 60.0) as u32);
    ENDS.store(minutes, std::sync::atomic::Ordering::Relaxed);
}

/// Makes a reminder of each game that is in the history (`known`) and free for
/// less than `GiveawayEnds` hours: another identity, "Last hours" for "Free
/// now". Returns the identities of the reminders of those that come so late
/// that their first post says it: to be counted as seen.
pub fn ending(entries: &mut [Value], known: &[&str], now: i64) -> Vec<String> {
    let minutes = ENDS.load(std::sync::atomic::Ordering::Relaxed);
    ending_within(entries, known, now, i64::from(minutes) * 60)
}

/// Whether one of the entries may need a reminder.
pub fn may_end(entries: &[Value]) -> bool {
    let free = |entry: &Value| get(get(entry, "offer"), "status") == "Free now";
    ENDS.load(std::sync::atomic::Ordering::Relaxed) > 0 && entries.iter().any(free)
}

fn ending_within(entries: &mut [Value], known: &[&str], now: i64, within: i64) -> Vec<String> {
    let mut late = Vec::new();
    for entry in entries {
        let offer = get(entry, "offer");
        let until = get(offer, "until").as_str();
        let until = until.and_then(crate::text::parse_date_str);
        let Some(until) = until.map(|until| until.timestamp()) else {
            continue;
        };
        if get(offer, "status") != "Free now" || until <= now || until - now > within {
            continue;
        }
        let id = crate::text::entry_identity(entry, false);
        // (An end that moves by some hours is the same one. Not `link#…`: that
        // would say that several entries have this link.)
        let reminder = format!("ends:{}|{id}", until / 86_400);
        if !known.contains(&id.as_str()) {
            late.push(reminder);
            continue;
        }
        if known.contains(&reminder.as_str()) {
            continue;
        }
        entry["identityKey"] = json!(reminder);
        entry["guid"] = json!(format!("{}:ends", text(get(entry, "guid"))));
        entry["offer"]["ending"] = json!(true);
        if let Some(categories) = entry["categories"].as_array_mut() {
            categories.push(json!("Last hours"));
        }
        if let Some(entry) = entry.as_object_mut() {
            entry.shift_remove("oldEntry");
        }
    }
    late
}

/// What a giveaway has in common with the same one of another source: its
/// store (and whether it is an add-on), and the words of the game's name.
/// Steam's "Vampire Party" is "Vampire Party (Steam) Giveaway" at GamerPower.
///
/// Nothing for keys that a site hands out while they last: the store's own
/// offer is another. Nor for a game of several stores at once. One that has
/// not begun is another one than when it has (`starts`), and so is the
/// reminder before it ends.
pub fn giveaway(entry: &Value) -> Option<(String, String)> {
    const STORES: [(&str, [&str; 2]); 3] = [
        ("epic", ["epic games store", "epic games"]),
        ("steam", ["steam store", "steam"]),
        ("gog", ["gog com", "gog"]),
    ];
    let soon = match get(get(entry, "offer"), "status").as_str()? {
        "Upcoming" if starts() => " soon",
        "Free now" if get(get(entry, "offer"), "ending") == true => " ending",
        "Free now" | "Upcoming" => "",
        _ => return None,
    };
    let categories: Vec<String> = get(entry, "categories")
        .as_array()?
        .iter()
        .map(|category| crate::once::words(&text(category)))
        .collect();
    let mut stores = STORES
        .iter()
        .filter(|(_, names)| categories.iter().any(|c| names.contains(&c.as_str())));
    let (store, names) = stores.next().filter(|_| stores.next().is_none())?;
    let title = crate::once::words(&text(get(entry, "title")));
    let mut game = title.as_str();
    if let Some(short) = game.strip_suffix(" giveaway") {
        let last = short.rsplit(' ').next()?;
        if matches!(last, "key" | "keys" | "code" | "codes") {
            return None;
        }
        game = short.strip_suffix(" dlc").unwrap_or(short);
        let named = |name: &&str| game.strip_suffix(*name)?.strip_suffix(' ');
        game = names.iter().find_map(named).unwrap_or(game);
    }
    let dlc = categories.iter().any(|c| c == "dlc");
    game = game.strip_suffix(" dlc").unwrap_or(game);
    let kind = if dlc { " dlc" } else { "" };
    (!game.is_empty()).then(|| (format!("giveaway {store}{soon}{kind}"), game.to_string()))
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn entry(
    id: String,
    title: String,
    link: String,
    description: &str,
    image: Option<String>,
    date: Value,
    offer: Value,
    categories: Vec<String>,
) -> Value {
    // Store descriptions are plain text, some with HTML tags (Steam): read
    // as HTML with line breaks kept, through the shared text path.
    let html = crate::text::clean_invisible(description.trim()).replace('\n', "<br>");
    json!({
        "title": title,
        "link": link,
        "contentSnippet": crate::parsers::snippet(&html, 500),
        "contentText": crate::parsers::rich(&html),
        "isoDate": date,
        "enclosure": image,
        "author": Value::Null,
        "guid": id,
        "categories": categories,
        "offer": offer,
    })
}

// --- Epic Games -----------------------------------------------------------

fn epic_slug(game: &Value) -> Option<String> {
    let page = |list: &Value| {
        list.as_array()?
            .iter()
            .filter(|m| get(m, "pageType") == &json!("productHome"))
            .find_map(|m| js::trimmed_str(get(m, "pageSlug")).map(str::to_string))
    };
    page(get(game, "offerMappings"))
        .or_else(|| page(path(game, &["catalogNs", "mappings"])))
        .or_else(|| {
            js::trimmed_str(get(game, "productSlug"))
                .map(|s| s.trim_end_matches("/home").to_string())
        })
        .filter(|s| !s.is_empty() && !s.starts_with('['))
}

fn epic_image(game: &Value) -> Option<String> {
    let images = get(game, "keyImages").as_array()?;
    [
        "OfferImageWide",
        "DieselStoreFrontWide",
        "Thumbnail",
        "OfferImageTall",
    ]
    .iter()
    .find_map(|kind| {
        images
            .iter()
            .find(|i| get(i, "type") == &json!(kind))
            .and_then(|i| js::trimmed_str(get(i, "url")))
    })
    .map(str::to_string)
}

/// The free (`discountPercentage == 0` is "pay 0 %") offers of one group.
fn epic_free(game: &Value, key: &str) -> Vec<(i64, i64)> {
    let parse = |v: &Value| {
        js::trimmed_str(v)
            .and_then(crate::text::parse_date_str)
            .map(|d| d.timestamp())
    };
    get(get(game, "promotions"), key)
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| get(g, "promotionalOffers").as_array().into_iter().flatten())
        .filter(|o| path(o, &["discountSetting", "discountPercentage"]).as_i64() == Some(0))
        .filter_map(|o| Some((parse(get(o, "startDate"))?, parse(get(o, "endDate"))?)))
        .collect()
}

fn epic(json: &Value, now: i64) -> Vec<Value> {
    let Some(games) = path(json, &["data", "Catalog", "searchStore", "elements"]).as_array() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for game in games {
        let price = path(game, &["price", "totalPrice"]);
        let priced = price
            .get("originalPrice")
            .and_then(Value::as_i64)
            .unwrap_or(0)
            > 0;
        // A free-to-play game in the promo slot has no price to save; a
        // mystery game of the holiday sale has no price either, but is one.
        let mystery = epic_vault(game);
        if !priced && !mystery {
            continue;
        }
        let id = text(get(game, "id"));
        let title = text(get(game, "title"));
        if id.is_empty() || title.is_empty() {
            continue;
        }
        let slug = epic_slug(game);
        let link = slug.as_ref().map_or_else(
            || "https://store.epicgames.com/en-US/free-games".to_string(),
            |slug| format!("https://store.epicgames.com/en-US/p/{slug}"),
        );
        // Not revealed yet: "Mystery Game 3 - Holiday Sale 2026", no slug.
        let hidden = mystery && slug.is_none();
        let normal = if priced {
            text(path(price, &["fmtPrice", "originalPrice"]))
        } else {
            String::new()
        };
        let current = epic_free(game, "promotionalOffers")
            .into_iter()
            .filter(|(start, end)| *start <= now && now < *end)
            .filter(|_| price.get("discountPrice").and_then(Value::as_i64) == Some(0));
        // Epic's list is made anew some minutes after an offer has begun: until
        // then it stands with those to come. One whose game is not known yet
        // stays there and is asked for every minute (`on_time`).
        let on_time = crate::on_time::on();
        let upcoming = epic_free(game, "upcomingPromotionalOffers")
            .into_iter()
            .filter_map(|(start, end)| match start > now {
                true => Some(((start, end), "Upcoming")),
                false if !on_time || end <= now => None,
                false if hidden => {
                    (starts() && now < start + 30 * 60).then_some(((start, end), "Upcoming"))
                }
                false => Some(((start, end), "Free now")),
            });
        let mut seen = std::collections::HashSet::new();
        for ((start, end), status) in current
            .map(|o| (o, "Free now"))
            .chain(upcoming)
            .filter(|(offer, _)| seen.insert(*offer))
        {
            let guid = format!(
                "epic:{id}:{start}{}",
                if status == "Upcoming" { SOON } else { "" }
            );
            let mut item = entry(
                guid.clone(),
                title.clone(),
                link.clone(),
                &text(get(game, "description")),
                epic_image(game),
                iso(start),
                json!({ "status": status, "starts": iso(start), "until": iso(end),
                        "price": (!normal.is_empty()).then_some(normal.clone()) }),
                with_mystery(
                    with_dlc(
                        vec![status.into(), "Epic Games".into()],
                        matches!(text(get(game, "offerType")).as_str(), "ADD_ON" | "DLC"),
                    ),
                    hidden,
                ),
            );
            // Every placeholder links to the free-games page, and the link
            // was its identity: the second day's placeholder looked already
            // sent (18.12: "Mystery Game 4" after "Mystery Game 3"). Revealed,
            // a game gets its store page as link and identity, as before.
            if hidden {
                item["identityKey"] = json!(guid);
                // Two of them at once must not get another key than one
                // alone has (`parsers::mark_shared_links`).
                item["guid"] = json!(link);
                // Seen, but no post: that there will be a game says nothing,
                // and what it is comes with its name and when it begins.
                if starts() {
                    item["oldEntry"] = json!(true);
                }
            }
            out.push(item);
        }
    }
    out
}

/// A game of Epic's holiday "mystery games" (December): an offer of the
/// free-games vault (`freegames/vaulted`, `urlSlug`
/// `holidaysale-mysterygame2-2026`) without a price. Once revealed it has
/// the game's title and slug; before, a placeholder title and slug `"[]"`.
fn epic_vault(game: &Value) -> bool {
    let vaulted = get(game, "categories")
        .as_array()
        .into_iter()
        .flatten()
        .any(|c| get(c, "path") == &json!("freegames/vaulted"));
    vaulted
        || js::trimmed_str(get(game, "urlSlug"))
            .is_some_and(|slug| slug.to_ascii_lowercase().contains("mysterygame"))
}

/// Adds the category `Mystery` for a mystery game not revealed yet.
fn with_mystery(mut categories: Vec<String>, hidden: bool) -> Vec<String> {
    if hidden {
        categories.push("Mystery".into());
    }
    categories
}

// --- Steam ----------------------------------------------------------------

fn cents(v: &Value) -> Option<i64> {
    v.as_i64().or_else(|| v.as_str()?.parse().ok())
}

/// A free weekend of a Steam game (`StoreItem.free_weekend`: `start_time`,
/// `end_time`, `text`, `appid`, from Steam's own protobuf definitions,
/// `steammessages_storebrowse.steamclient.proto`, 16.12.2026). Steam lists
/// them on the item when the store is asked for it (`GetItems` with the
/// app's id); the game stays paid, so it is not `Free now` and has no
/// `Claim`. Before it starts it is `Upcoming`, then `Free weekend`.
fn steam_free_weekend(item: &Value, now: i64) -> Option<Value> {
    let weekend = get(item, "free_weekend");
    let (start, end) = (
        get(weekend, "start_time").as_i64()?,
        get(weekend, "end_time").as_i64()?,
    );
    if end <= now || end <= start {
        return None;
    }
    let appid = get(item, "appid")
        .as_i64()
        .or_else(|| get(item, "id").as_i64())?;
    let name = text(get(item, "name"));
    if name.is_empty() {
        return None;
    }
    let status = if start > now {
        "Upcoming"
    } else {
        "Free weekend"
    };
    let mut categories: Vec<String> = vec![status.into(), "Steam".into()];
    if status == "Upcoming" {
        categories.insert(1, "Free weekend".into());
    }
    let description = js::trimmed_str(get(weekend, "text"))
        .map(str::to_string)
        .unwrap_or_else(|| text(path(item, &["basic_info", "short_description"])));
    let id = format!("steam:{appid}:fw:{start}");
    let soon = if status == "Upcoming" { SOON } else { "" };
    let mut entry = entry(
        format!("{id}{soon}"),
        name,
        steam_link(item, appid),
        &description,
        steam_image(item),
        iso(start),
        json!({ "status": status, "starts": iso(start), "until": iso(end) }),
        categories,
    );
    // The store page is the link of every offer of the game: the free
    // weekend is identified by its start, so the next one is posted too.
    entry["identityKey"] = json!(id);
    Some(entry)
}

fn steam_link(item: &Value, appid: i64) -> String {
    let path_part = text(get(item, "store_url_path"));
    if path_part.is_empty() {
        format!("https://store.steampowered.com/app/{appid}/")
    } else {
        format!("https://store.steampowered.com/{path_part}")
    }
}

/// The picture of a game in the store: twice as large (920×430) where Steam
/// has it.
pub(crate) fn steam_image(item: &Value) -> Option<String> {
    let assets = get(item, "assets");
    let file = ["header_2x", "header", "main_capsule"]
        .iter()
        .find_map(|name| js::trimmed_str(get(assets, name)));
    js::trimmed_str(get(assets, "asset_url_format"))
        .zip(file)
        .map(|(format, file)| {
            format!(
                "https://shared.akamai.steamstatic.com/store_item_assets/{}",
                format.replace("${FILENAME}", file)
            )
        })
}

/// A discount of at least `least` percent. One post per sale: its id has the
/// percent and the end.
///
/// Where a game was as cheap within the last 30 days, shops in the EU must
/// not call it a discount: Steam then gives the same price twice and 0 %,
/// but still what is taken off.
fn steam_sale(item: &Value, now: i64, least: i64) -> Option<Value> {
    let option = get(item, "best_purchase_option");
    let price = cents(get(option, "final_price_in_cents")).filter(|&price| price > 0)?;
    let before = cents(get(option, "original_price_in_cents")).unwrap_or(price);
    let discounts = || {
        let list = get(option, "active_discounts").as_array();
        list.into_iter().flatten()
    };
    let off: i64 = discounts()
        .filter_map(|d| cents(get(d, "discount_amount")))
        .sum();
    let recent = before <= price;
    let regular = if recent { price + off } else { before };
    if regular <= price {
        return None;
    }
    let percent = get(option, "discount_pct")
        .as_i64()
        .filter(|&percent| percent > 0)
        .unwrap_or((100 * (regular - price) + regular / 2) / regular);
    let until = discounts()
        .filter_map(|d| get(d, "discount_end_date").as_i64())
        .filter(|&end| end > 0)
        .min();
    if percent < least || until.is_some_and(|until| until <= now) {
        return None;
    }
    let appid = get(item, "appid")
        .as_i64()
        .or_else(|| get(item, "id").as_i64())?;
    let name = text(get(item, "name"));
    if name.is_empty() {
        return None;
    }
    let mut about = text(path(item, &["basic_info", "short_description"]));
    let lowest = cents(get(option, "lowest_recent_price_in_cents")).unwrap_or(price);
    let note = if lowest < price {
        let lowest = text(get(option, "formatted_lowest_recent_price"));
        let what = pick(
            "Lowest price of the last 30 days",
            "Najniższa cena z ostatnich 30 dni",
        );
        format!("{what}: {lowest}")
    } else if recent {
        let what = "Tak samo tanio w ciągu ostatnich 30 dni.";
        pick("As cheap within the last 30 days.", what).to_string()
    } else {
        String::new()
    };
    if !note.is_empty() {
        about = format!("{about}\n{note}");
    }
    let regular = text(get(option, "formatted_original_price"));
    let id = format!("steam:{appid}:sale:{percent}:{}", until.unwrap_or(price));
    let mut entry = entry(
        id.clone(),
        format!(
            "{name} −{percent}%: {}",
            text(get(option, "formatted_final_price"))
        ),
        steam_link(item, appid),
        &about,
        steam_image(item),
        Value::Null,
        json!({ "status": format!("Sale −{percent}%"), "starts": Value::Null,
                "until": until.map_or(Value::Null, iso),
                "price": (!recent && !regular.is_empty()).then_some(regular) }),
        with_dlc(
            vec!["Sale".into(), "Steam".into()],
            get(item, "type").as_i64() == Some(4),
        ),
    );
    // The store page is the link of every sale of the game.
    entry["identityKey"] = json!(id);
    Some(entry)
}

fn steam(json: &Value, now: i64, least: Option<i64>) -> Vec<Value> {
    let answer = get(json, "response");
    let list = |name: &str| get(answer, name).as_array().into_iter().flatten();
    // What the store's front page shows has the game inside.
    let featured = ["daily_deals", "spotlights", "specials"]
        .into_iter()
        .flat_map(list)
        .map(|shown| js::or(&[get(shown, "item"), get(shown, "associated_item")]));
    let mut seen = std::collections::HashSet::new();
    list("store_items")
        .chain(featured)
        // (A daily deal is one of the best discounts, too.)
        .filter(|item| {
            let id = get(item, "id")
                .as_i64()
                .or_else(|| get(item, "appid").as_i64());
            id.is_none_or(|id| seen.insert((get(item, "item_type").as_i64(), id)))
        })
        .filter_map(|item| of_item(item, now, least))
        .collect()
}

/// The offer for a game of Steam's store: a free weekend, a discount of at
/// least `least` percent, or free to keep.
pub fn of_item(item: &Value, now: i64, least: Option<i64>) -> Option<Value> {
    let option = get(item, "best_purchase_option");
    if let Some(weekend) = steam_free_weekend(item, now) {
        return Some(weekend);
    }
    if let Some(sale) = least.and_then(|least| steam_sale(item, now, least)) {
        return Some(sale);
    }
    // Free to keep: nothing to pay now, but normally paid.
    if cents(get(option, "final_price_in_cents"))? != 0
        || cents(get(option, "original_price_in_cents")).unwrap_or(0) <= 0
    {
        return None;
    }
    // Free-to-keep promotions carry their end in `free_to_keep_ends`
    // (checked 2026-12-16; `active_discounts` was absent); an older
    // answer had it only in `active_discounts`.
    let until = get(option, "free_to_keep_ends")
        .as_i64()
        .filter(|&t| t > 0)
        .or_else(|| {
            get(option, "active_discounts")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|d| get(d, "discount_end_date").as_i64())
                .max()
        });
    steam_giveaway(item, None, until)
}

/// A game to keep for nothing, from `starts` (`None` = already) to `until`.
fn steam_giveaway(item: &Value, starts: Option<i64>, until: Option<i64>) -> Option<Value> {
    let appid = get(item, "appid")
        .as_i64()
        .or_else(|| get(item, "id").as_i64())?;
    let name = text(get(item, "name"));
    if name.is_empty() {
        return None;
    }
    let status = if starts.is_some() {
        "Upcoming"
    } else {
        "Free now"
    };
    let option = get(item, "best_purchase_option");
    // Where the store does not show the offer yet, the game has only a price.
    let paid = |name| cents(get(option, name)).is_some_and(|price| price > 0);
    let normal = text(match () {
        () if paid("original_price_in_cents") => get(option, "formatted_original_price"),
        () if paid("final_price_in_cents") => get(option, "formatted_final_price"),
        () => &Value::Null,
    });
    Some(entry(
        format!("steam:{appid}:{}", until.unwrap_or(0)),
        name,
        steam_link(item, appid),
        &text(path(item, &["basic_info", "short_description"])),
        steam_image(item),
        Value::Null,
        json!({ "status": status, "starts": starts.map_or(Value::Null, iso),
                "until": until.map_or(Value::Null, iso),
                "price": (!normal.is_empty()).then_some(normal) }),
        // Steam's app type 4 is DLC (the two free items on
        // 2026-12-16 were both DLC).
        with_dlc(
            vec![status.into(), "Steam".into()],
            get(item, "type").as_i64() == Some(4),
        ),
    ))
}

/// An offer known from Steam's packages (`steam_free`) as the entry the
/// store's own answer makes. The store may not show it yet.
pub fn offered(item: &Value, keep: bool, starts: i64, ends: i64, now: i64) -> Option<Value> {
    if keep {
        return steam_giveaway(item, (starts > now).then_some(starts), Some(ends));
    }
    let mut item = item.clone();
    let words = get(get(&item, "free_weekend"), "text").clone();
    item["free_weekend"] = json!({ "start_time": starts, "end_time": ends, "text": words });
    steam_free_weekend(&item, now)
}

// --- GOG ------------------------------------------------------------------

fn gog(json: &Value, least: Option<i64>) -> Vec<Value> {
    let Some(products) = get(json, "products").as_array() else {
        return Vec::new();
    };
    let amount = |v: &Value| text(v).replace(',', ".").parse::<f64>().ok();
    products
        .iter()
        .filter_map(|p| {
            let price = get(p, "price");
            let now = amount(path(price, &["finalMoney", "amount"]))?;
            let regular = amount(path(price, &["baseMoney", "amount"])).unwrap_or(0.0);
            let percent = (100.0 * (1.0 - now / regular)).round() as i64;
            let sale = now > 0.0 && least.is_some_and(|least| percent >= least);
            if regular <= 0.0 || !(now == 0.0 || sale) {
                return None;
            }
            let id = text(get(p, "id"));
            let title = text(get(p, "title"));
            let link = text(get(p, "storeLink"));
            if id.is_empty() || title.is_empty() || !link.starts_with("https://") {
                return None;
            }
            let base = path(price, &["baseMoney"]);
            let normal = format!(
                "{} {}",
                text(get(base, "amount")),
                text(get(base, "currency"))
            );
            let (guid, title, status, kind) = if sale {
                let price = text(get(price, "final"));
                (
                    format!("gog:{id}:sale:{percent}:{now}"),
                    format!("{title} −{percent}%: {price}"),
                    format!("Sale −{percent}%"),
                    "Sale",
                )
            } else {
                let free = "Free now";
                (format!("gog:{id}"), title, free.to_string(), free)
            };
            let mut entry = entry(
                guid.clone(),
                title,
                link,
                "",
                js::trimmed_str(get(p, "coverHorizontal")).map(str::to_string),
                Value::Null,
                json!({ "status": status, "starts": Value::Null, "until": Value::Null,
                        "price": normal.trim() }),
                with_dlc(
                    vec![kind.into(), "GOG".into()],
                    text(get(p, "productType")) == "dlc",
                ),
            );
            if sale {
                entry["identityKey"] = json!(guid);
            }
            Some(entry)
        })
        .collect()
}

// --- GamerPower -----------------------------------------------------------

/// GamerPower's times (`2026-11-27 18:24:43`, or `N/A`) are those of New York:
/// what Epic gave away from 16:00 UTC on 2026-12-25 stands there as 11:01.
fn gp_date(v: &Value) -> Option<chrono::NaiveDateTime> {
    chrono::NaiveDateTime::parse_from_str(js::trimmed_str(v)?, "%Y-%m-%d %H:%M:%S").ok()
}

/// When an offer ends, and whether that is a day alone: nearly all end at
/// 23:59 there, also those of Epic, which end at 16:00 UTC.
fn gp_end(v: &Value) -> (Value, bool) {
    use chrono::Timelike;
    let Some(end) = gp_date(v) else {
        return (Value::Null, false);
    };
    if (end.hour(), end.minute()) != (23, 59) {
        return (iso(crate::dates::of_new_york(end).timestamp()), false);
    }
    // (A time at which it is that day from America to Poland.)
    let day = end.date().and_time(chrono::NaiveTime::MIN).and_utc();
    (iso(day.timestamp() + 22 * 3600 - 60), true)
}

fn gamerpower(json: &Value) -> Vec<Value> {
    let Some(list) = json.as_array() else {
        return Vec::new();
    };
    list.iter()
        .filter(|g| text(get(g, "status")).eq_ignore_ascii_case("active"))
        .filter_map(|g| {
            let id = get(g, "id").as_i64()?;
            let title = text(get(g, "title"));
            let link = [get(g, "gamerpower_url"), get(g, "open_giveaway_url")]
                .into_iter()
                .map(text)
                // A giveaway without a page has `gamerpower_url` ".../n-a".
                .find(|l| l.starts_with("https://") && !l.ends_with("/n-a"))?;
            if title.is_empty() {
                return None;
            }
            let worth = text(get(g, "worth"));
            let worth = (!worth.is_empty() && worth != "N/A").then_some(worth);
            let mut categories = vec!["Free now".to_string()];
            categories.extend(
                text(get(g, "platforms"))
                    .split(',')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .map(str::to_string),
            );
            let categories = with_dlc(categories, text(get(g, "type")) == "DLC");
            // The claim steps ("1. Click …\r\n2. …") as a numbered list.
            let esc = |t: &str| {
                t.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
            };
            let mut description = format!("<p>{}</p>", esc(&text(get(g, "description"))));
            let steps: Vec<String> = text(get(g, "instructions"))
                .lines()
                .map(|l| l.trim().trim_start_matches(|c: char| c.is_ascii_digit()))
                .map(|l| l.strip_prefix('.').unwrap_or(l).trim())
                .filter(|l| !l.is_empty())
                .map(|l| format!("<li>{}</li>", esc(l)))
                .collect();
            if !steps.is_empty() {
                description.push_str(&format!("<ol>{}</ol>", steps.concat()));
            }
            let published = gp_date(get(g, "published_date")).map(crate::dates::of_new_york);
            let (until, day) = gp_end(get(g, "end_date"));
            let mut offer = json!({ "status": "Free now", "starts": Value::Null,
                        "until": until, "price": worth });
            if day {
                offer["day"] = json!(true);
            }
            Some(entry(
                format!("gamerpower:{id}"),
                title,
                link,
                &description,
                js::trimmed_str(get(g, "image"))
                    .or_else(|| js::trimmed_str(get(g, "thumbnail")))
                    .map(str::to_string),
                published.map_or(Value::Null, |at| iso(at.timestamp())),
                offer,
                categories,
            ))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(v: Value) -> Body {
        Body {
            text: String::new(),
            json: Some(v),
            xml: Default::default(),
        }
    }

    const EPIC: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions?locale=en-US&country=PL&allowCountries=PL";

    fn offer(start: &str, end: &str, pct: i64) -> Value {
        json!({ "promotionalOffers": [{ "startDate": start, "endDate": end,
                "discountSetting": { "discountType": "PERCENTAGE", "discountPercentage": pct } }] })
    }

    #[test]
    fn a_game_given_away_again() {
        const DAY: i64 = 86_400;
        let link = "https://store.example/p/beta";
        // The identity of a game whose offer is that of `guid`.
        let identity = |guid: &str, known: &[&str]| {
            let status = if guid.ends_with(SOON) {
                "Upcoming"
            } else {
                "Free now"
            };
            let mut entries = [json!({
                "guid": guid, "link": link, "offer": { "status": status },
            })];
            given_again(&mut entries, known, false);
            entries[0]["identityKey"].as_str().map(str::to_string)
        };
        let then = 1_798_000_000;
        let epic = |day: i64| format!("epic:b:{}", then + day * DAY);
        let was = format!("guid:{}", epic(0));
        let again = Some(format!("{link}#offer:{}", then + 90 * DAY));
        assert_eq!(identity(&epic(0), &[]), None, "never free before");
        assert_eq!(identity(&epic(0), &[link, &was]), None, "still the same");
        assert_eq!(identity(&epic(29), &[link, &was]), None, "it was moved");
        assert_eq!(identity(&epic(90), &[link, &was]), again);
        assert_eq!(identity(&format!("{}:upcoming", epic(90)), &[&was]), again);
        // Known by now, also when its day moves.
        let now = format!("guid:{}:upcoming", epic(90));
        assert_eq!(identity(&epic(90), &[&was, &now]), again);
        assert_eq!(identity(&epic(97), &[&was, &now]), again);
        assert_eq!(identity(&epic(0), &[&was, &now]), None);
        let other = was.replace(":b:", ":c:");
        assert_eq!(identity(&epic(90), &[&other]), None, "another game");
        let steam = |day: i64| format!("steam:7:{}", then + day * DAY);
        assert_eq!(
            identity(&steam(90), &[&format!("guid:{}", steam(0))]),
            again
        );
        assert_eq!(identity(&steam(90), &["guid:steam:7:0"]), None, "no end");
        assert_eq!(identity("steam:7:0", &["guid:steam:7:0"]), None);
        assert_eq!(identity("gog:7", &["guid:gog:7", "guid:gog:7:1"]), None);
        // GOG's front page: known by the game, not by the page.
        let game = "https://www.gog.com/en/game/memoria";
        let gog = |day: i64, known: &[&str]| {
            let mut entries = [
                json!({ "guid": format!("gog:7:{}", then + day * DAY), "identityKey": game,
                "link": "https://www.gog.com/#giveaway", "offer": { "status": "Free now" } }),
            ];
            given_again(&mut entries, known, true);
            text(&entries[0]["identityKey"])
        };
        let known = [game, &format!("guid:gog:7:{then}")];
        assert_eq!(gog(0, &[]), game);
        assert_eq!(gog(1, &known), game, "a day longer");
        assert_eq!(
            gog(200, &known),
            format!("{game}#offer:{}", then + 200 * DAY)
        );
        let sale = "guid:steam:7:sale:35:1798000000";
        assert_eq!(identity(&steam(90), &[sale]), None, "a sale before");
    }

    /// DEATHLOOP was posted as upcoming at 16:05 on 2026-12-25, and not when
    /// it was free at 17:00.
    #[test]
    fn an_announced_giveaway_begins() {
        const DAY: i64 = 86_400;
        let link = "https://store.example/p/beta";
        let then = 1_798_000_000;
        let epic = |day: i64| format!("epic:b:{}", then + day * DAY);
        let guid = |day: i64| format!("guid:{}", epic(day));
        let soon = |day: i64| format!("guid:{}{SOON}", epic(day));
        let offer = |guid: &str, status: &str, known: &[&str], starts: bool| {
            let mut entries =
                [json!({ "guid": guid, "link": link, "offer": { "status": status } })];
            given_again(&mut entries, known, starts);
            entries[0]["identityKey"].as_str().map(str::to_string)
        };
        let begun = |day: i64, known: &[&str]| offer(&epic(day), "Free now", known, true);
        let now = |day: i64| format!("{link}#now:{}", then + day * DAY);
        assert_eq!(begun(7, &[link, &soon(7)]), Some(now(7)));
        // Posted: the same one from now on, also when its day moves.
        let known = [link, &soon(7), &now(7), &guid(7)];
        assert_eq!(begun(7, &known), Some(now(7)));
        assert_eq!(begun(8, &known), Some(now(7)));
        assert_eq!(begun(8, &[link, &soon(7)]), Some(now(7)));
        // An earlier version took it for the announced one: not posted late.
        assert_eq!(begun(7, &[link, &soon(7), &guid(7)]), None);
        // Never announced, another game, the switch off.
        assert_eq!(begun(7, &[]), None);
        assert_eq!(begun(7, &[link, &guid(7)]), None);
        assert_eq!(begun(7, &[&soon(7).replace(":b:", ":c:")]), None);
        assert_eq!(offer(&epic(7), "Free now", &[link, &soon(7)], false), None);
        // The announcement itself stays what it was.
        let coming = format!("{}{SOON}", epic(7));
        assert_eq!(offer(&coming, "Upcoming", &[link, &soon(7)], true), None);
        // Given away again after three months, announced first.
        let known = [link, &guid(0), &soon(90)];
        assert_eq!(begun(90, &known), Some(now(90)));
        let old = [link, &soon(0), &guid(0), &now(0)];
        assert_eq!(
            begun(90, &old),
            Some(format!("{link}#offer:{}", then + 90 * DAY))
        );
        // A free weekend.
        let weekend = |known: &[&str]| offer("steam:7:fw:5", "Free weekend", known, true);
        assert_eq!(weekend(&["steam:7:fw:5"]), None);
        let known = ["steam:7:fw:5", "guid:steam:7:fw:5:upcoming"];
        assert_eq!(weekend(&known).as_deref(), Some("steam:7:fw:5:now"));
    }

    #[test]
    fn giveaways_by_store_and_game() {
        let of = |title: &str, categories: &[&str]| {
            giveaway(&json!({
                "title": title, "categories": categories, "offer": { "status": categories[0] },
            }))
            .map(|(kind, game)| format!("{kind}: {game}"))
        };
        let game = |title: &str, store: &str| of(title, &["Free now", "PC", store]).unwrap();
        for (title, store, is) in [
            ("Vampire Party", "Steam", "giveaway steam: vampire party"),
            (
                "Vampire Party (Steam) Giveaway",
                "Steam",
                "giveaway steam: vampire party",
            ),
            (
                "3on3 FreeStyle: Memory Pack Steam Giveaway",
                "Steam",
                "giveaway steam: 3on3 freestyle memory pack",
            ),
            ("Fullsteam Giveaway", "Steam", "giveaway steam: fullsteam"),
            (
                "Dungeon Clawler (Epic Games) Giveaway",
                "Epic Games Store",
                "giveaway epic: dungeon clawler",
            ),
            (
                "Dungeon Clawler",
                "Epic Games",
                "giveaway epic: dungeon clawler",
            ),
            ("SOMA (GOG.com) Giveaway", "GOG", "giveaway gog: soma"),
        ] {
            assert_eq!(game(title, store), is);
        }
        assert_eq!(
            of(
                "Endless Space 2 - Untold Tales DLC (Steam) Giveaway",
                &["Free now", "Steam", "DLC"]
            )
            .unwrap(),
            "giveaway steam dlc: endless space 2 untold tales"
        );
        // Announced: another post than when it can be claimed.
        assert_eq!(
            of("Dungeon Clawler", &["Upcoming", "Epic Games"]).as_deref(),
            Some("giveaway epic soon: dungeon clawler")
        );
        for (title, categories) in [
            ("Dwarven Realms (Steam) Key Giveaway", ["Free now", "Steam"]),
            ("Everwind Pack Steam Key Giveaway", ["Free now", "Steam"]),
            ("Rulebound (itch.io) Giveaway", ["Free now", "Itch.io"]),
            ("ELDEN RING −35%: 161,85 zł", ["Sale", "Steam"]),
            ("ELDEN RING", ["Free weekend", "Steam"]),
        ] {
            assert_eq!(of(title, &categories), None, "{title}");
        }
        assert_eq!(
            of("DungeonLoot", &["Free now", "Steam", "Epic Games Store"]),
            None
        );
        assert_eq!(giveaway(&json!({ "title": "News" })), None);
    }

    #[test]
    fn a_store_page_with_sales() {
        let page = "https://store.steampowered.com/app/1245620/ELDEN_RING/?cc=pl&l=polish#sales=30";
        assert_eq!(sales(page), Some(30));
        assert!(is_api(page));
        let api = url::Url::parse(&sale_page(page).unwrap()).unwrap();
        assert_eq!(api.path(), "/IStoreBrowseService/GetItems/v1/");
        let input: Value = serde_json::from_str(&api.query_pairs().next().unwrap().1).unwrap();
        assert_eq!(input["ids"], json!([{ "appid": 1245620 }]));
        assert_eq!(input["context"]["country_code"], "PL");
        assert_eq!(input["context"]["language"], "polish");
        let plain = sale_page("https://store.steampowered.com/app/730#sales").unwrap();
        assert!(plain.contains("US") && plain.contains("english"), "{plain}");
        for url in [
            "https://store.steampowered.com/app/730/",
            "https://store.steampowered.com/app/730/#sales=0",
            "https://store.steampowered.com/app/730/#sale",
            "https://store.steampowered.com/app/abc/#sales",
            "https://store.steampowered.com/bundle/730/#sales",
            "https://example.com/app/730/#sales",
        ] {
            assert_eq!(sale_page(url), None, "{url}");
        }
        assert!(!is_api("https://store.steampowered.com/feeds/news/app/730"));
    }

    /// As the store answered on 23.12.2026.
    #[test]
    fn steam_sales() {
        let now = 1_798_000_000;
        let item = |id: i64, name: &str, option: Value| {
            json!({ "id": id, "appid": id, "name": name, "type": 0,
                "store_url_path": format!("app/{id}/X"), "best_purchase_option": option })
        };
        let end = json!([{ "discount_amount": "8715", "discount_end_date": 1_799_085_600 }]);
        let json = json!({ "response": { "store_items": [
            item(1245620, "ELDEN RING", json!({
                "final_price_in_cents": "16185", "original_price_in_cents": "24900",
                "formatted_final_price": "161,85 zł", "formatted_original_price": "249,00 zł",
                "discount_pct": 35, "active_discounts": end,
                "lowest_recent_price_in_cents": "14900", "formatted_lowest_recent_price": "149,00 zł" })),
            // On sale two weeks ago, too: no percent, twice the same price.
            item(1091500, "Cyberpunk 2077", json!({
                "final_price_in_cents": "5970", "original_price_in_cents": "5970",
                "formatted_final_price": "59,70 zł", "formatted_original_price": "59,70 zł",
                "discount_pct": 0, "active_discounts": [{ "discount_amount": "13930", "discount_end_date": 1_799_085_600 }],
                "lowest_recent_price_in_cents": "5970" })),
            item(1, "Full price", json!({
                "final_price_in_cents": "5970", "original_price_in_cents": "5970", "discount_pct": 0 })),
            item(2, "Free to play", Value::Null),
        ] } });
        assert!(steam(&json, now, None).is_empty(), "only where asked for");
        let items = steam(&json, now, Some(1));
        assert_eq!(items.len(), 2);
        let ring = &items[0];
        assert_eq!(ring["title"], "ELDEN RING −35%: 161,85 zł");
        assert_eq!(ring["identityKey"], "steam:1245620:sale:35:1799085600");
        assert_eq!(ring["link"], "https://store.steampowered.com/app/1245620/X");
        assert_eq!(ring["categories"], json!(["Sale", "Steam"]));
        assert_eq!(
            ring["offer"],
            json!({ "status": "Sale −35%", "starts": null, "until": "2027-01-04T18:00:00.000Z", "price": "249,00 zł" })
        );
        assert_eq!(
            ring["contentText"],
            "Lowest price of the last 30 days: 149,00 zł"
        );
        let again = &items[1];
        assert_eq!(again["title"], "Cyberpunk 2077 −70%: 59,70 zł");
        assert_eq!(again["contentText"], "As cheap within the last 30 days.");
        assert_eq!(again["offer"]["price"], Value::Null);
        // At least 50 %; and nothing once it is over.
        let half = steam(&json, now, Some(50));
        assert_eq!(half.len(), 1);
        assert_eq!(half[0]["title"], again["title"]);
        assert!(steam(&json, 1_799_085_600, Some(1)).is_empty());
        // The front page has the same games, each inside a capsule and some
        // twice (`GetItemsToFeature`).
        let games = &json["response"]["store_items"];
        let shown = |game: usize| json!({ "item_id": {}, "item": games[game] });
        let front = json!({ "response": {
            "daily_deals": [shown(0)],
            "spotlights": [{ "associated_item": games[1], "spotlight_title": "x" }, { "spotlight_title": "y" }],
            "specials": [shown(0), shown(1), shown(2)],
            "purchase_recommendations": [shown(3)],
        } });
        assert_eq!(steam(&front, now, Some(1)), items);
    }

    #[test]
    fn urls() {
        assert!(is_api(EPIC));
        assert!(is_api(
            "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={}"
        ));
        assert!(is_api(
            "https://api.steampowered.com/IStoreMarketingService/GetItemsToFeature/v1/?input_json={}#sales"
        ));
        assert!(is_api("https://catalog.gog.com/v1/catalog?limit=48"));
        assert!(is_api("https://www.gamerpower.com/api/filter?platform=pc"));
        assert!(!is_api(
            "https://api.steampowered.com/ISteamNews/GetNewsForApp/v2/"
        ));
        assert!(!is_api("http://www.gamerpower.com/api/giveaways"));
    }

    #[test]
    fn epic_current_upcoming_sales_and_free_to_play() {
        let now = crate::text::parse_date_str("2026-11-28T12:00:00Z")
            .unwrap()
            .timestamp();
        let game = |title: &str, discount: i64, original: i64, promos: Value, upcoming: Value| {
            json!({ "title": title, "id": format!("id-{title}"), "description": "Fun.",
                "keyImages": [{ "type": "Thumbnail", "url": "https://img/t" }, { "type": "OfferImageWide", "url": "https://img/w" }],
                "productSlug": null,
                "offerMappings": [{ "pageSlug": format!("{}-1a2b", title.to_lowercase()), "pageType": "productHome" }],
                "price": { "totalPrice": { "discountPrice": discount, "originalPrice": original,
                    "fmtPrice": { "originalPrice": "PLN 63.00" } } },
                "promotions": { "promotionalOffers": [promos], "upcomingPromotionalOffers": [upcoming] } })
        };
        let none = json!({ "promotionalOffers": [] });
        let json = json!({ "data": { "Catalog": { "searchStore": { "elements": [
            game("Bread", 0, 6300, offer("2026-11-26T16:00:00.000Z", "2026-12-03T16:00:00.000Z", 0), none.clone()),
            game("Sale", 1680, 8400, offer("2026-11-27T16:00:00.000Z", "2026-12-01T15:00:00.000Z", 20), none.clone()),
            game("Firestone", 0, 0, offer("2026-11-26T16:00:00.000Z", "2026-12-03T16:00:00.000Z", 0), none.clone()),
            game("Strange", 7500, 7500, none.clone(), offer("2026-12-03T16:00:00.000Z", "2026-12-10T16:00:00.000Z", 0)),
        ] } } } });
        let items = epic(&json, now);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["title"], json!("Bread"));
        assert_eq!(
            items[0]["link"],
            json!("https://store.epicgames.com/en-US/p/bread-1a2b")
        );
        assert_eq!(items[0]["enclosure"], json!("https://img/w"));
        assert_eq!(
            items[0]["offer"]["until"],
            json!("2026-12-03T16:00:00.000Z")
        );
        assert_eq!(items[0]["offer"]["price"], json!("PLN 63.00"));
        assert_eq!(items[0]["categories"], json!(["Free now", "Epic Games"]));
        assert_eq!(items[1]["title"], json!("Strange"));
        assert_eq!(items[1]["categories"][0], json!("Upcoming"));
        assert_ne!(items[0]["guid"], items[1]["guid"]);
        assert!(answered(EPIC, &body(json)));
    }

    #[test]
    fn epic_holiday_mystery_games() {
        // The answer of 17.12.2026, 16:30 UTC (trimmed): today's mystery
        // game revealed, tomorrow's still a placeholder. Neither has a price.
        let now = crate::text::parse_date_str("2026-12-17T16:30:00Z")
            .unwrap()
            .timestamp();
        let vault = |title: &str,
                     id: &str,
                     slug: &str,
                     url_slug: &str,
                     promos: Value,
                     upcoming: Value| {
            json!({ "title": title, "id": id, "namespace": "d5241c76f178492ea1540fce45616757",
                "description": title, "offerType": "OTHERS", "isCodeRedemptionOnly": true,
                "keyImages": [{ "type": "OfferImageWide", "url": format!("https://cdn1.epicgames.com/{id}-wide") },
                    { "type": "VaultClosed", "url": "https://cdn1.epicgames.com/vault-closed" }],
                "seller": { "name": "Epic Dev Test Account" },
                "productSlug": slug, "urlSlug": url_slug, "offerMappings": [],
                "categories": [{ "path": "freegames/vaulted" }, { "path": "freegames" }, { "path": "games" }, { "path": "applications" }],
                "price": { "totalPrice": { "discountPrice": 0, "originalPrice": 0,
                    "fmtPrice": { "originalPrice": "0", "discountPrice": "0" } } },
                "promotions": { "promotionalOffers": [promos], "upcomingPromotionalOffers": [upcoming] } })
        };
        let none = json!({ "promotionalOffers": [] });
        let json = json!({ "data": { "Catalog": { "searchStore": { "elements": [
            vault("My Time at Sandrock", "b5d4165634b946f2a40e5162a7b6288f", "my-time-at-sandrock",
                "holidaysale-mysterygame2-2026",
                offer("2026-12-17T16:00:00.000Z", "2026-12-18T16:00:00.000Z", 0), none.clone()),
            vault("Mystery Game 3 - Holiday Sale 2026", "7b086ec5e2da42aa95a0197c4bea79e2", "[]",
                "holidaysale-mysterygame3-2026",
                none.clone(), offer("2026-12-18T16:00:00.000Z", "2026-12-19T16:00:00.000Z", 0)),
        ] } } } });
        let items = epic(&json, now);
        assert_eq!(items.len(), 2, "{items:#?}");
        assert_eq!(items[0]["title"], json!("My Time at Sandrock"));
        assert_eq!(
            items[0]["link"],
            json!("https://store.epicgames.com/en-US/p/my-time-at-sandrock")
        );
        assert_eq!(items[0]["categories"], json!(["Free now", "Epic Games"]));
        assert_eq!(
            items[0]["offer"]["until"],
            json!("2026-12-18T16:00:00.000Z")
        );
        // No normal price to show: not "0".
        assert_eq!(items[0]["offer"]["price"], Value::Null);
        assert_eq!(
            items[1]["title"],
            json!("Mystery Game 3 - Holiday Sale 2026")
        );
        assert_eq!(
            items[1]["link"],
            json!("https://store.epicgames.com/en-US/free-games")
        );
        assert_eq!(
            items[1]["categories"],
            json!(["Upcoming", "Epic Games", "Mystery"])
        );
        assert!(crate::moved::is_old(&items[1]) && !crate::moved::is_old(&items[0]));
        // The placeholder has an identity of its own, the revealed game none.
        assert_eq!(
            items[1]["identityKey"],
            json!("epic:7b086ec5e2da42aa95a0197c4bea79e2:1797609600:upcoming")
        );
        assert_eq!(items[0].get("identityKey"), None);
        // Two placeholders at once, with the same link: the same identity.
        let mut two = json.clone();
        let elements = two["data"]["Catalog"]["searchStore"]["elements"]
            .as_array_mut()
            .unwrap();
        let mut next = elements[1].clone();
        next["id"] = json!("next");
        elements.push(next);
        let two = crate::parsers::finish(EPIC, epic(&two, now));
        assert_eq!(two.len(), 3);
        assert_eq!(two[1]["identityKey"], items[1]["identityKey"]);
        // The answer of 18.12.2026, 16:06 UTC (trimmed): Mystery Game 3 kept
        // its id when revealed as PlateUp!, and Mystery Game 4 is the next
        // placeholder. The game of 17.12 has no promotion left.
        let later = crate::text::parse_date_str("2026-12-18T16:06:00Z")
            .unwrap()
            .timestamp();
        let mut sandrock = json["data"]["Catalog"]["searchStore"]["elements"][0].clone();
        sandrock["promotions"] = Value::Null;
        sandrock["categories"] = json!([{ "path": "games" }, { "path": "applications" }]);
        let next = json!({ "data": { "Catalog": { "searchStore": { "elements": [
            sandrock,
            vault("PlateUp!", "7b086ec5e2da42aa95a0197c4bea79e2", "plateup-a99631",
                "holidaysale-mysterygame3-2026",
                offer("2026-12-18T16:00:00.000Z", "2026-12-19T16:00:00.000Z", 0), none.clone()),
            vault("Mystery Game 4 - Holiday Sale 2026", "72467132b3e742c79481a79eaf6c9acc", "[]",
                "holidaysale-mysterygame4-2026",
                none.clone(), offer("2026-12-19T16:00:00.000Z", "2026-12-20T16:00:00.000Z", 0)),
        ] } } } });
        let next_items = crate::parsers::finish(
            "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions",
            epic(&next, later),
        );
        assert_eq!(next_items.len(), 2, "{next_items:#?}");
        assert_eq!(next_items[0]["title"], json!("PlateUp!"));
        assert_eq!(
            next_items[0]["categories"],
            json!(["Free now", "Epic Games"])
        );
        let identity = |item: &Value| crate::text::entry_identity(item, false);
        let first = crate::parsers::finish(
            "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions",
            items.clone(),
        );
        // Before: both placeholders had the free-games page as identity.
        let without_key = |item: &Value| {
            let mut item = item.clone();
            item.as_object_mut().unwrap().remove("identityKey");
            identity(&item)
        };
        assert_eq!(without_key(&first[1]), without_key(&next_items[1]));
        // Every post of the two days has an identity of its own.
        let ids: std::collections::HashSet<String> =
            first.iter().chain(&next_items).map(identity).collect();
        assert_eq!(ids.len(), 4, "{ids:?}");
        assert_eq!(
            identity(&next_items[0]),
            "https://store.epicgames.com/en-US/p/plateup-a99631"
        );
        // A free-to-play game without a price is still left out.
        let mut f2p = json["data"]["Catalog"]["searchStore"]["elements"][0].clone();
        f2p["categories"] = json!([{ "path": "games" }]);
        f2p["urlSlug"] = json!("some-f2p-game");
        let json = json!({ "data": { "Catalog": { "searchStore": { "elements": [f2p] } } } });
        assert!(epic(&json, now).is_empty());
    }

    /// Epic's list is some minutes old when an offer begins: what it has under
    /// "upcoming" is free by then.
    #[test]
    fn an_epic_game_is_free_when_its_time_has_come() {
        let begins = 1_798_041_600; // 2026-12-23T16:00:00Z
        let game = |title: &str, slug: &str, price: i64, now: Value, coming: Value| {
            json!({ "title": title, "id": title, "offerType": "BASE_GAME", "productSlug": slug,
                "categories": [{ "path": "freegames/vaulted" }],
                "price": { "totalPrice": { "discountPrice": price, "originalPrice": price,
                    "fmtPrice": { "originalPrice": "20 zł", "discountPrice": "20 zł" } } },
                "promotions": { "promotionalOffers": [now], "upcomingPromotionalOffers": [coming] } })
        };
        let none = || json!({ "promotionalOffers": [] });
        let day = || offer("2026-12-23T16:00:00.000Z", "2026-12-24T16:00:00.000Z", 0);
        let list = |games: Value| json!({ "data": { "Catalog": { "searchStore": { "elements": games } } } });
        let seen = |games: &Value, now: i64| -> Vec<String> {
            let entries = epic(&list(games.clone()), now);
            let said = entries.iter().map(|entry| {
                let status = entry["offer"]["status"].as_str().unwrap();
                let hidden = if crate::moved::is_old(entry) {
                    ", hidden"
                } else {
                    ""
                };
                format!(
                    "{}: {status}{hidden}, {}",
                    entry["title"].as_str().unwrap(),
                    entry["guid"].as_str().unwrap()
                )
            });
            said.collect()
        };
        let before = json!([game(
            "Fortune Seller",
            "fortune-seller",
            2_000,
            none(),
            day()
        )]);
        let after = json!([game("Fortune Seller", "fortune-seller", 0, day(), none())]);
        let free = ["Fortune Seller: Free now, epic:Fortune Seller:1798041600"];
        assert_eq!(
            seen(&before, begins - 1),
            ["Fortune Seller: Upcoming, epic:Fortune Seller:1798041600:upcoming"]
        );
        assert_eq!(seen(&before, begins + 1), free);
        // The same entry when the list knows it, and once when both have it.
        let mut priced = after.clone();
        priced[0]["price"]["totalPrice"]["originalPrice"] = json!(2_000);
        assert_eq!(seen(&priced, begins + 300), free);
        priced[0]["promotions"]["upcomingPromotionalOffers"] = json!([day()]);
        assert_eq!(seen(&priced, begins + 300), free);
        assert!(seen(&before, begins + 24 * 3_600).is_empty());

        // One without a name stays what it was, and is asked for until it has
        // one, but not for ever.
        let hidden = json!([game("Mystery Game 8", "[]", 0, none(), day())]);
        let link = "https://store.epicgames.com/en-US/free-games";
        for (now, there) in [
            (begins - 60, true),
            (begins + 60, true),
            (begins + 1_801, false),
        ] {
            let said = seen(&hidden, now);
            let expected = format!("Mystery Game 8: Upcoming, hidden, {link}");
            assert_eq!(said, if there { vec![expected] } else { vec![] }, "{now}");
        }
    }

    #[test]
    fn steam_free_weekends() {
        let url = r#"https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={"ids":[{"appid":236390},{"appid":1172470}],"context":{"language":"english","country_code":"PL","steam_realm":1},"data_request":{"include_basic_info":true,"include_assets":true}}"#;
        assert!(is_api(url));
        let start = 1_797_699_600; // 2026-12-19T17:00:00Z
        let end = start + 3 * 86_400 + 3_600;
        let item = |appid: i64, weekend: Value| {
            json!({ "item_type": 0, "id": appid, "success": 1, "visible": true, "name": format!("Game {appid}"),
                "store_url_path": format!("app/{appid}/Game_{appid}/"), "appid": appid, "type": 0,
                "basic_info": { "short_description": "A game." },
                "assets": { "asset_url_format": format!("steam/apps/{appid}/${{FILENAME}}?t=1"), "header": "header.jpg" },
                "best_purchase_option": { "final_price_in_cents": "5999", "original_price_in_cents": "5999",
                    "formatted_final_price": "59,99zł" },
                "free_weekend": weekend })
        };
        let weekend = json!({ "start_time": start, "end_time": end, "text": "Play for free this weekend!", "appid": 236390 });
        let json = json!({ "response": { "store_items": [item(236390, weekend.clone()), item(1172470, Value::Null)] } });
        // Before it starts: one Upcoming entry; the game without one: nothing.
        let items = steam(&json, start - 3_600, None);
        assert_eq!(items.len(), 1, "{items:#?}");
        assert_eq!(items[0]["title"], json!("Game 236390"));
        assert_eq!(
            items[0]["link"],
            json!("https://store.steampowered.com/app/236390/Game_236390/")
        );
        assert_eq!(
            items[0]["categories"],
            json!(["Upcoming", "Free weekend", "Steam"])
        );
        assert_eq!(
            items[0]["identityKey"],
            json!(format!("steam:236390:fw:{start}"))
        );
        assert_eq!(items[0]["offer"]["status"], json!("Upcoming"));
        assert_eq!(
            items[0]["offer"]["starts"],
            json!("2026-12-19T17:00:00.000Z")
        );
        assert_eq!(
            items[0]["offer"]["until"],
            json!("2026-12-22T18:00:00.000Z")
        );
        assert_eq!(
            items[0]["offer"].get("price"),
            None,
            "a free weekend shows no price to save"
        );
        assert_eq!(
            items[0]["contentSnippet"],
            json!("Play for free this weekend!")
        );
        assert_eq!(
            items[0]["enclosure"],
            json!(
                "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/236390/header.jpg?t=1"
            )
        );
        // Running: the same identity, so a post made before it started stays the only one.
        let items = steam(&json, start + 60, None);
        assert_eq!(items[0]["categories"], json!(["Free weekend", "Steam"]));
        assert_eq!(items[0]["offer"]["status"], json!("Free weekend"));
        assert_eq!(
            items[0]["identityKey"],
            json!(format!("steam:236390:fw:{start}"))
        );
        // Over, or broken: nothing (the game is paid).
        assert!(steam(&json, end, None).is_empty());
        let backwards = json!({ "start_time": end, "end_time": start });
        let json = json!({ "response": { "store_items": [item(236390, backwards)] } });
        assert!(steam(&json, start, None).is_empty());
        // The next free weekend of the same game is another entry.
        let later = json!({ "start_time": start + 30 * 86_400, "end_time": end + 30 * 86_400 });
        let json = json!({ "response": { "store_items": [item(236390, later)] } });
        assert_ne!(
            steam(&json, start, None)[0]["identityKey"],
            json!(format!("steam:236390:fw:{start}"))
        );
    }

    #[test]
    fn steam_free_to_keep_only() {
        let item = |appid: i64, fin: &str, orig: &str| {
            json!({ "appid": appid, "name": format!("Game {appid}"), "store_url_path": format!("app/{appid}/Game"),
                "basic_info": { "short_description": "A <b>game</b>." },
                "assets": { "asset_url_format": format!("steam/apps/{appid}/${{FILENAME}}?t=1"), "header": "h.jpg" },
                "best_purchase_option": { "final_price_in_cents": fin, "original_price_in_cents": orig,
                    "formatted_original_price": "45,99 zł", "active_discounts": [{ "discount_end_date": 1_796_061_600 }] } })
        };
        let json = json!({ "response": { "store_items": [item(1, "0", "4599"), item(2, "873", "4599"), item(3, "0", "0")] } });
        let items = steam(&json, 0, None);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0]["link"],
            json!("https://store.steampowered.com/app/1/Game")
        );
        assert_eq!(items[0]["guid"], json!("steam:1:1796061600"));
        assert_eq!(items[0]["contentText"], json!("A game."));
        assert_eq!(
            items[0]["enclosure"],
            json!("https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/1/h.jpg?t=1")
        );
        assert_eq!(items[0]["offer"]["price"], json!("45,99 zł"));
        let empty = json!({ "response": {} });
        assert!(steam(&empty, 0, None).is_empty());
        assert!(answered(
            "https://api.steampowered.com/IStoreQueryService/Query/v1/",
            &body(empty)
        ));
    }

    /// The shape Steam answered on 2026-12-16: the end of a free-to-keep
    /// promotion only in `free_to_keep_ends`, no `active_discounts`.
    #[test]
    fn steam_free_to_keep_ends() {
        let json = json!({ "response": { "store_items": [{
            "item_type": 0, "id": 3_896_600, "appid": 3_896_600, "type": 4, "is_free": true,
            "name": "Edge of Memories - Legacy Costume Pack",
            "store_url_path": "app/3896600/Edge_of_Memories_Legacy_Costume_Pack",
            "related_items": { "parent_appid": 2_738_170 },
            "best_purchase_option": { "packageid": 1_949_180, "final_price_in_cents": "0",
                "original_price_in_cents": "1249", "formatted_final_price": "0,00 zł",
                "formatted_original_price": "12,49 zł", "discount_pct": 100, "is_free_to_keep": true,
                "free_to_keep_ends": 1_797_498_000_i64 },
            "is_free_temporarily": true }] } });
        let items = steam(&json, 0, None);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["guid"], json!("steam:3896600:1797498000"));
        assert_eq!(
            items[0]["offer"]["until"],
            json!("2026-12-17T09:00:00.000Z")
        );
        assert_eq!(items[0]["offer"]["price"], json!("12,49 zł"));
        assert_eq!(items[0]["categories"], json!(["Free now", "Steam", "DLC"]));
    }

    #[test]
    fn dlc_is_a_category() {
        let epic_json = json!({ "data": { "Catalog": { "searchStore": { "elements": [{
            "title": "Lost Castle: The Old Ones Awaken", "id": "4a88", "offerType": "ADD_ON",
            "price": { "totalPrice": { "originalPrice": 1700, "discountPrice": 0 } },
            "promotions": { "promotionalOffers": [
                offer("2026-12-10T16:00:00.000Z", "2026-12-17T16:00:00.000Z", 0)] } }] } } } });
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-16T12:00:00Z")
            .unwrap()
            .timestamp();
        let items = epic(&epic_json, now);
        assert_eq!(items.len(), 1);
        assert_eq!(
            items[0]["categories"],
            json!(["Free now", "Epic Games", "DLC"])
        );
        let gog_json = json!({ "products": [
            { "id": "1", "title": "Base", "productType": "game", "storeLink": "https://www.gog.com/en/game/base",
              "price": { "finalMoney": { "amount": "0.00" }, "baseMoney": { "amount": "9.99", "currency": "PLN" } } },
            { "id": "2", "title": "Add-on", "productType": "dlc", "storeLink": "https://www.gog.com/en/game/addon",
              "price": { "finalMoney": { "amount": "0.00" }, "baseMoney": { "amount": "4.99", "currency": "PLN" } } }] });
        let items = gog(&gog_json, None);
        assert_eq!(items[0]["categories"], json!(["Free now", "GOG"]));
        assert_eq!(items[1]["categories"], json!(["Free now", "GOG", "DLC"]));
    }

    #[test]
    fn gog_paid_games_at_zero() {
        let p = |id: &str, fin: &str, base: &str| {
            json!({ "id": id, "title": format!("G{id}"), "storeLink": format!("https://www.gog.com/en/game/g{id}"),
                "coverHorizontal": "https://img/c.jpg",
                "price": { "finalMoney": { "amount": fin, "currency": "PLN" }, "baseMoney": { "amount": base, "currency": "PLN" } } })
        };
        let items = gog(
            &json!({ "products": [p("1", "0.00", "29.99"), p("2", "0.00", "0.00"), p("3", "5.00", "29.99")] }),
            None,
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["guid"], json!("gog:1"));
        assert_eq!(items[0]["offer"]["price"], json!("29.99 PLN"));
        // `#sales=80`: a discount, too.
        let mut sale = p("3", "5.00", "29.99");
        sale["price"]["final"] = json!("5,00 zł");
        let json = json!({ "products": [p("1", "0.00", "29.99"), sale] });
        assert_eq!(gog(&json, Some(84)).len(), 1);
        let items = gog(&json, Some(80));
        assert_eq!(items[0]["title"], "G1");
        assert_eq!(items[1]["title"], "G3 −83%: 5,00 zł");
        assert_eq!(items[1]["identityKey"], "gog:3:sale:83:5");
        assert_eq!(items[1]["categories"], json!(["Sale", "GOG"]));
        assert_eq!(items[1]["offer"]["status"], "Sale −83%");
    }

    #[test]
    fn gamerpower_platforms_and_dates() {
        let json = json!([
            { "id": 3863, "title": "Lonely in the Winter (itch.io) Giveaway", "worth": "$2.99",
              "image": "https://gp/1b.jpg", "description": "Claim it.", "instructions": "1. Click.\r\n2. Claim.",
              "open_giveaway_url": "https://www.gamerpower.com/open/x", "gamerpower_url": "https://www.gamerpower.com/x",
              "published_date": "2026-11-27 18:24:43", "end_date": "2026-12-06 23:59:00",
              "platforms": "PC, Itch.io, DRM-Free", "status": "Active", "type": "Game" },
            { "id": 2, "title": "Old", "gamerpower_url": "https://www.gamerpower.com/old", "status": "Expired",
              "platforms": "PC", "end_date": "N/A", "published_date": "N/A" },
            { "id": 3, "title": "No page", "gamerpower_url": "https://www.gamerpower.com/n-a",
              "open_giveaway_url": "https://www.gamerpower.com/open/no-page", "status": "Active", "platforms": "PC" },
        ]);
        let items = gamerpower(&json);
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[1]["link"],
            json!("https://www.gamerpower.com/open/no-page")
        );
        assert_eq!(
            items[0]["categories"],
            json!(["Free now", "PC", "Itch.io", "DRM-Free"])
        );
        assert_eq!(items[0]["isoDate"], json!("2026-11-27T23:24:43.000Z"));
        // A day alone: neither the next one in Poland nor an hour that is none.
        assert_eq!(
            items[0]["offer"],
            json!({ "status": "Free now", "starts": null, "price": "$2.99",
                "until": "2026-12-06T21:59:00.000Z", "day": true })
        );
        assert_eq!(items[1]["offer"]["until"], Value::Null);
        let end = |end: &str| gp_end(&json!(end));
        assert_eq!(
            end("2027-07-01 11:00:00"),
            (json!("2027-07-01T15:00:00.000Z"), false)
        );
        assert_eq!(end("N/A"), (Value::Null, false));
        assert_eq!(
            items[0]["contentText"],
            json!("Claim it.\n1\\. Click.\n2\\. Claim.")
        );
        let none = json!({ "status": 0, "status_message": "No active giveaways available at the moment." });
        assert!(gamerpower(&none).is_empty());
        assert!(answered(
            "https://www.gamerpower.com/api/giveaways?type=game",
            &body(none)
        ));
    }
}
