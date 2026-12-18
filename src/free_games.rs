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
//! Only offers that are free **and** normally paid become entries: sales,
//! demos and free-to-play games are left out. Every entry carries `offer`
//! (`status`, `starts`, `until`, `price`), shown as a "Free until …" line, and
//! the categories `Free now` or `Upcoming` plus the store (GamerPower: its
//! platforms, e.g. `Epic Games Store`, `Itch.io`). A channel that reads both
//! the Epic backend and GamerPower can drop GamerPower's copies of Epic offers
//! with `"Filters": { "Exclude": ["/^Epic Games Store$/"], "Fields": ["categories"] }`.
//!
//! The entry id includes the offer's start (Epic, Steam) so a game that is
//! free again months later is posted again.

use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Store {
    Epic,
    Steam,
    Gog,
    GamerPower,
}

fn store(url: &str) -> Option<Store> {
    let u = url::Url::parse(url).ok()?;
    if u.scheme() != "https" {
        return None;
    }
    match (u.host_str()?, u.path()) {
        ("store-site-backend-static.ak.epicgames.com", "/freeGamesPromotions") => Some(Store::Epic),
        ("api.steampowered.com", p)
            if p.starts_with("/IStoreQueryService/Query/")
                || p.starts_with("/IStoreBrowseService/GetItems/") =>
        {
            Some(Store::Steam)
        }
        ("catalog.gog.com", "/v1/catalog") => Some(Store::Gog),
        ("www.gamerpower.com" | "gamerpower.com", "/api/giveaways" | "/api/filter") => {
            Some(Store::GamerPower)
        }
        _ => None,
    }
}

/// A URL this module reads (its answers go to `parseFreeGames` only).
pub fn is_api(url: &str) -> bool {
    store(url).is_some()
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
        Some(Store::Steam) => steam(json, now),
        Some(Store::Gog) => gog(json),
        Some(Store::GamerPower) => gamerpower(json),
        None => Vec::new(),
    }
}

fn iso(seconds: i64) -> Value {
    chrono::DateTime::from_timestamp(seconds, 0).map_or(Value::Null, |d| {
        json!(d.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
    })
}

fn text(v: &Value) -> String {
    js::trimmed_str(v).unwrap_or("").to_string()
}

/// Adds the category `DLC` for add-ons, so `Filters` can keep or drop them.
fn with_dlc(mut categories: Vec<String>, dlc: bool) -> Vec<String> {
    if dlc {
        categories.push("DLC".into());
    }
    categories
}

#[allow(clippy::too_many_arguments)]
fn entry(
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
        let upcoming = epic_free(game, "upcomingPromotionalOffers")
            .into_iter()
            .filter(|(start, _)| *start > now);
        for ((start, end), status) in current
            .map(|o| (o, "Free now"))
            .chain(upcoming.map(|o| (o, "Upcoming")))
        {
            let guid = format!(
                "epic:{id}:{start}{}",
                if status == "Upcoming" {
                    ":upcoming"
                } else {
                    ""
                }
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
/// `Claim`. One post per free weekend: before it starts as `Upcoming`,
/// otherwise as `Free weekend`.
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
    let mut entry = entry(
        format!("steam:{appid}:fw:{start}"),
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
    entry["identityKey"] = json!(format!("steam:{appid}:fw:{start}"));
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

fn steam_image(item: &Value) -> Option<String> {
    let assets = get(item, "assets");
    js::trimmed_str(get(assets, "asset_url_format"))
        .zip(
            js::trimmed_str(get(assets, "header"))
                .or_else(|| js::trimmed_str(get(assets, "main_capsule"))),
        )
        .map(|(format, file)| {
            format!(
                "https://shared.akamai.steamstatic.com/store_item_assets/{}",
                format.replace("${FILENAME}", file)
            )
        })
}

fn steam(json: &Value, now: i64) -> Vec<Value> {
    let Some(items) = path(json, &["response", "store_items"]).as_array() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let option = get(item, "best_purchase_option");
            if let Some(weekend) = steam_free_weekend(item, now) {
                return Some(weekend);
            }
            // Free to keep: nothing to pay now, but normally paid.
            if cents(get(option, "final_price_in_cents"))? != 0
                || cents(get(option, "original_price_in_cents")).unwrap_or(0) <= 0
            {
                return None;
            }
            let appid = get(item, "appid")
                .as_i64()
                .or_else(|| get(item, "id").as_i64())?;
            let name = text(get(item, "name"));
            if name.is_empty() {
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
            let link = steam_link(item, appid);
            let image = steam_image(item);
            let normal = text(get(option, "formatted_original_price"));
            Some(entry(
                format!("steam:{appid}:{}", until.unwrap_or(0)),
                name,
                link,
                &text(path(item, &["basic_info", "short_description"])),
                image,
                Value::Null,
                json!({ "status": "Free now", "starts": Value::Null,
                        "until": until.map_or(Value::Null, iso),
                        "price": (!normal.is_empty()).then_some(normal) }),
                // Steam's app type 4 is DLC (the two free items on
                // 2026-12-16 were both DLC).
                with_dlc(
                    vec!["Free now".into(), "Steam".into()],
                    get(item, "type").as_i64() == Some(4),
                ),
            ))
        })
        .collect()
}

// --- GOG ------------------------------------------------------------------

fn gog(json: &Value) -> Vec<Value> {
    let Some(products) = get(json, "products").as_array() else {
        return Vec::new();
    };
    let amount = |v: &Value| text(v).replace(',', ".").parse::<f64>().ok();
    products
        .iter()
        .filter_map(|p| {
            let price = get(p, "price");
            if amount(path(price, &["finalMoney", "amount"]))? != 0.0
                || amount(path(price, &["baseMoney", "amount"])).unwrap_or(0.0) <= 0.0
            {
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
            Some(entry(
                format!("gog:{id}"),
                title,
                link,
                "",
                js::trimmed_str(get(p, "coverHorizontal")).map(str::to_string),
                Value::Null,
                json!({ "status": "Free now", "starts": Value::Null, "until": Value::Null,
                        "price": normal.trim() }),
                with_dlc(
                    vec!["Free now".into(), "GOG".into()],
                    text(get(p, "productType")) == "dlc",
                ),
            ))
        })
        .collect()
}

// --- GamerPower -----------------------------------------------------------

/// GamerPower dates (`2026-11-27 18:24:43`, or `N/A`), read as UTC.
fn gp_date(v: &Value) -> Value {
    js::trimmed_str(v)
        .and_then(|s| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S").ok())
        .map_or(Value::Null, |d| iso(d.and_utc().timestamp()))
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
            Some(entry(
                format!("gamerpower:{id}"),
                title,
                link,
                &description,
                js::trimmed_str(get(g, "image"))
                    .or_else(|| js::trimmed_str(get(g, "thumbnail")))
                    .map(str::to_string),
                gp_date(get(g, "published_date")),
                json!({ "status": "Free now", "starts": Value::Null,
                        "until": gp_date(get(g, "end_date")), "price": worth }),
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
    fn urls() {
        assert!(is_api(EPIC));
        assert!(is_api(
            "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={}"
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
        // The placeholder has an identity of its own, the revealed game none.
        assert_eq!(
            items[1]["identityKey"],
            json!("epic:7b086ec5e2da42aa95a0197c4bea79e2:1797609600:upcoming")
        );
        assert_eq!(items[0].get("identityKey"), None);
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
        let items = steam(&json, start - 3_600);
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
        let items = steam(&json, start + 60);
        assert_eq!(items[0]["categories"], json!(["Free weekend", "Steam"]));
        assert_eq!(items[0]["offer"]["status"], json!("Free weekend"));
        assert_eq!(
            items[0]["identityKey"],
            json!(format!("steam:236390:fw:{start}"))
        );
        // Over, or broken: nothing (the game is paid).
        assert!(steam(&json, end).is_empty());
        let backwards = json!({ "start_time": end, "end_time": start });
        let json = json!({ "response": { "store_items": [item(236390, backwards)] } });
        assert!(steam(&json, start).is_empty());
        // The next free weekend of the same game is another entry.
        let later = json!({ "start_time": start + 30 * 86_400, "end_time": end + 30 * 86_400 });
        let json = json!({ "response": { "store_items": [item(236390, later)] } });
        assert_ne!(
            steam(&json, start)[0]["identityKey"],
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
        let items = steam(&json, 0);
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
        assert!(steam(&empty, 0).is_empty());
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
        let items = steam(&json, 0);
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
        let items = gog(&gog_json);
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
        );
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["guid"], json!("gog:1"));
        assert_eq!(items[0]["offer"]["price"], json!("29.99 PLN"));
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
        assert_eq!(items[0]["isoDate"], json!("2026-11-27T18:24:43.000Z"));
        assert_eq!(
            items[0]["offer"]["until"],
            json!("2026-12-06T23:59:00.000Z")
        );
        assert_eq!(items[0]["offer"]["price"], json!("$2.99"));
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
