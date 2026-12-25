//! Giveaways and free weekends on Steam, from Steam itself:
//! `steampics://free`.
//!
//! To Steam a game that is free for some days is a package with a start and
//! an end: `freepromotion` to keep the game, `freeweekend` to play it until
//! then. SteamDB finds them there, too. Steam changes such a package when its
//! time comes, so whoever asks which packages changed (`steam_net`) knows of
//! it within seconds, whatever the game. The store has a list of giveaways
//! (`free_games`), and of a free weekend it tells when asked for that very
//! game.
//!
//! A package has neither a name nor a picture. The store's API has them for
//! its game, and what comes out is the entry that `free_games` makes, with
//! the same identity: a channel with both sources posts it once.
//!
//! ```text
//! steampics://free
//! steampics://free?cc=pl
//! ```
//!
//! With `cc` the usual price is that country's, and offers that country does
//! not get are left out.
//!
//! In three and a half months (September to December 2026) Steam had about
//! 25 giveaways and 35 free weekends, most of them from Thursday 19:00 CET.

use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::js::get;

/// The store's API takes the numbers of so many games at once.
const GAMES_AT_ONCE: usize = 50;

/// Whether `url` is this source, and the country it is for ("" = any).
pub fn country(url: &str) -> Option<String> {
    let url = url.trim();
    let (scheme, rest) = url.split_once("://")?;
    if !scheme.eq_ignore_ascii_case("steampics") {
        return None;
    }
    let (name, query) = rest.split_once('?').unwrap_or((rest, ""));
    if !name.trim_end_matches('/').eq_ignore_ascii_case("free") {
        return None;
    }
    let country = url::form_urlencoded::parse(query.as_bytes())
        .find(|(name, _)| name == "cc")
        .map(|(_, cc)| cc.to_ascii_uppercase())
        .filter(|cc| cc.len() == 2 && cc.bytes().all(|b| b.is_ascii_uppercase()));
    Some(country.unwrap_or_default())
}

// --------------------------------------------------------------- KeyValues

/// Text up to the next zero byte.
fn text(data: &mut &[u8]) -> Option<String> {
    let end = data.iter().position(|byte| *byte == 0)?;
    let text = String::from_utf8_lossy(&data[..end]).into_owned();
    *data = &data[end + 1..];
    Some(text)
}

/// The names and values up to the end of the current level of Valve's binary
/// KeyValues. `None` when they are damaged.
fn level(data: &mut &[u8], depth: u8) -> Option<Map<String, Value>> {
    fn number<const N: usize>(data: &mut &[u8]) -> Option<[u8; N]> {
        let (bytes, rest) = data.split_first_chunk::<N>()?;
        *data = rest;
        Some(*bytes)
    }
    let mut out = Map::new();
    loop {
        let (&kind, rest) = data.split_first()?;
        *data = rest;
        if matches!(kind, 8 | 11) {
            return Some(out);
        }
        let name = text(data)?;
        let value = match kind {
            0 if depth < 16 => Value::Object(level(data, depth + 1)?),
            1 => json!(text(data)?),
            2 | 4 | 6 => json!(i32::from_le_bytes(number(data)?)),
            3 => json!(f32::from_le_bytes(number(data)?)),
            7 => json!(u64::from_le_bytes(number(data)?)),
            10 => json!(i64::from_le_bytes(number(data)?)),
            _ => return None,
        };
        out.insert(name, value);
    }
}

/// A package as Steam sends it: the number 1, then its KeyValues under its
/// own number.
fn package(content: &[u8]) -> Option<Value> {
    let mut data = content.strip_prefix(&[1, 0, 0, 0])?;
    let (&0, rest) = data.split_first()? else {
        return None;
    };
    data = rest;
    text(&mut data)?;
    level(&mut data, 0).map(Value::Object)
}

// ------------------------------------------------------------------ offers

/// A game that is free for some time.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    /// To keep, or only to play until the end.
    pub keep: bool,
    /// What the package holds, the game it is about first.
    pub apps: Vec<u32>,
    pub starts: i64,
    pub ends: i64,
    /// Countries that do not get it, or (`true`) the only ones that do.
    pub countries: (bool, String),
}

impl Offer {
    /// The offer of a package, if it is one that has not ended.
    pub fn read(content: &[u8], now: i64) -> Option<Self> {
        let package = package(content)?;
        let more = get(&package, "extended");
        let number = |name: &str| {
            let value = get(more, name);
            value
                .as_i64()
                .or_else(|| value.as_str()?.trim().parse().ok())
                .unwrap_or(0)
        };
        let keep = number("freepromotion") == 1;
        // A demo that was taken from the store is a "free weekend" of 2020.
        if !keep && number("freeweekend") != 1 || number("deactivated_demo") == 1 {
            return None;
        }
        let ends = number("expirytime");
        if ends <= now {
            return None;
        }
        let mut apps: Vec<u32> = get(&package, "appids")
            .as_object()?
            .values()
            .filter_map(|app| u32::try_from(app.as_i64()?).ok())
            .collect();
        // An add-on's package may hold its game, too.
        let about = number("dontgrantifappidowned");
        apps.sort_by_key(|app| i64::from(*app) != about);
        Some(Self {
            keep,
            apps,
            starts: number("starttime"),
            ends,
            countries: (
                number("allowpurchasefromrestrictedcountries") == 1,
                get(more, "purchaserestrictedcountries")
                    .as_str()
                    .unwrap_or("")
                    .to_ascii_uppercase(),
            ),
        })
        .filter(|offer| !offer.apps.is_empty())
    }

    /// Whether `country` ("" = any) gets it.
    fn for_country(&self, country: &str) -> bool {
        let (only, countries) = &self.countries;
        country.is_empty()
            || countries.is_empty()
            || countries.split_whitespace().any(|c| c == country) == *only
    }
}

/// The offers that `country` gets as entries, with what the store says about
/// their games. An error when the store does not answer.
pub async fn entries(
    offers: &[Offer],
    country: &str,
    now: i64,
    cancel: &CancellationToken,
) -> Result<Vec<Value>, String> {
    let offers: Vec<&Offer> = offers
        .iter()
        .filter(|offer| offer.for_country(country))
        .collect();
    let mut apps: Vec<u32> = offers
        .iter()
        .flat_map(|offer| &offer.apps)
        .copied()
        .collect();
    apps.sort_unstable();
    apps.dedup();
    let mut items = Vec::new();
    for apps in apps.chunks(GAMES_AT_ONCE) {
        let ids: Vec<Value> = apps.iter().map(|app| json!({ "appid": app })).collect();
        let question = json!({
            "ids": ids,
            "context": { "language": crate::words::steam(), "steam_realm": 1,
                         "country_code": if country.is_empty() { "US" } else { country } },
            "data_request": { "include_basic_info": true, "include_assets": true,
                              "include_all_purchase_options": true },
        });
        let question = url::form_urlencoded::byte_serialize(question.to_string().as_bytes())
            .collect::<String>();
        let answer = crate::http::get(crate::http::Get {
            url: &format!("{}?input_json={question}", store_api()),
            headers: Vec::new(),
            cancel,
            timeout_ms: Some(20_000),
            first: None,
        })
        .await
        .map_err(|e| format!("Steam's store: {e}"))?;
        let answer: Value =
            serde_json::from_str(&answer.body).map_err(|e| format!("Steam's store: {e}"))?;
        if let Some(Value::Array(found)) = answer.pointer("/response/store_items") {
            items.extend(found.iter().cloned());
        }
    }
    Ok(with_games(&offers, &items, now))
}

fn store_api() -> String {
    #[cfg(test)]
    if let Some(url) = tests::STORE.lock().unwrap().clone() {
        return url;
    }
    "https://api.steampowered.com/IStoreBrowseService/GetItems/v1/".into()
}

fn with_games(offers: &[&Offer], items: &[Value], now: i64) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    for offer in offers {
        let sold: Vec<&Value> = offer
            .apps
            .iter()
            .filter_map(|app| {
                let is = |item: &&Value| get(item, "appid").as_u64() == Some((*app).into());
                items.iter().find(is)
            })
            .filter(|item| get(item, "name").is_string())
            .collect();
        // What an offer to play holds besides its game: servers, tests,
        // add-ons. What there is to keep comes first already.
        let game = sold
            .iter()
            .find(|item| offer.keep || get(item, "type").as_i64().unwrap_or(0) == 0)
            .or(sold.first());
        let entry = game.and_then(|game| {
            crate::free_games::offered(game, offer.keep, offer.starts, offer.ends, now)
        });
        // One for each part of the world is one offer.
        if let Some(entry) = entry
            && !out
                .iter()
                .any(|other| get(other, "guid") == get(&entry, "guid"))
        {
            out.push(entry);
        }
    }
    out
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The store's API, when a test sets another.
    pub(crate) static STORE: Mutex<Option<String>> = Mutex::new(None);

    /// Real packages (23.12.2026): "World of Warships — Starter Pack:
    /// Ishizuchi" to keep, Call of Duty's free weekend in Japan and in the
    /// Arab countries, a demo that was taken from the store.
    pub(crate) const KEEP: &str = "01000000003139313930333100027061636b61676569640037481d000262696c6c696e67747970650000000000026c6963656e736574797065000100000002737461747573000000000000657874656e6465640002626173657061636b61676500c70704000264697361626c6574726164696e676361726473000100000002646f6e746772616e74696661707069646f776e6564005ae40c000265787069727974696d650020af2e6b026672656570726f6d6f74696f6e000100000002737461727474696d650020ae116b0800617070696473000230005ae40c0008006465706f746964730008006170706974656d7300080808";
    const JAPAN: &str = "01000000003138383838383900027061636b61676569640079d21c000262696c6c696e6774797065000c000000026c6963656e736574797065000100000002737461747573000000000000657874656e6465640001616c6c6f7763726f7373726567696f6e74726164696e67616e6467696674696e670066616c73650002616c6c6f77707572636861736566726f6d72657374726963746564636f756e7472696573000100000002646f6e746772616e74696661707069646f776e65640022ae4300026578636c75646566726f6d73686172696e6700010000000265787069727974696d650020adf46a02667265657765656b656e64000100000001707572636861736572657374726963746564636f756e7472696573004a500002737461727474696d6500c031ee6a080061707069647300023000aa921d0002310022952a000232003827410008006465706f7469647300023000ab921d00023100ac921d00023200ad921d00023300ae921d00023400af921d00023500b0921d00023600b1921d00023700b2921d00023800b3921d00023900a8f21d0002313000a9f21d0002313100aaf21d0002313200abf21d0002313300acf21d0002313400adf21d00023135004ebb1e000231360088bb1e00023137006bda1e00023138000f952a000231390010952a000232300011952a000232310012952a000232320013952a000232330014952a000232340015952a000232350016952a000232360017952a000232370025952a000232380026952a000232390027952a000233300028952a000233310029952a00023332002a952a00023333002b952a0008006170706974656d7300080808";
    const ARABIA: &str = "01000000003138383838383800027061636b61676569640078d21c000262696c6c696e6774797065000c000000026c6963656e736574797065000100000002737461747573000000000000657874656e6465640001616c6c6f7763726f7373726567696f6e74726164696e67616e6467696674696e670066616c73650002616c6c6f77707572636861736566726f6d72657374726963746564636f756e7472696573000100000002646f6e746772616e74696661707069646f776e65640022ae4300026578636c75646566726f6d73686172696e6700010000000265787069727974696d650020adf46a02667265657765656b656e64000100000001707572636861736572657374726963746564636f756e7472696573005341204145204248204c42204f4d2051410002737461727474696d6500c031ee6a080061707069647300023000aa921d0002310022952a000232003827410008006465706f7469647300023000ab921d00023100ac921d00023200ad921d00023300ae921d00023400af921d00023500b0921d00023600b1921d00023700b2921d00023800b3921d00023900a8f21d0002313000a9f21d0002313100aaf21d0002313200abf21d0002313300acf21d0002313400adf21d00023135004ebb1e000231360089bb1e00023137006bda1e00023138000f952a000231390010952a000232300011952a000232310012952a000232320013952a000232330014952a000232340015952a000232350016952a000232360017952a000232370024952a000232380026952a000232390027952a000233300028952a000233310029952a00023332002a952a00023333002b952a0008006170706974656d7300080808";
    const DEMO: &str = "01000000003139333836333200027061636b616765696400c8941d000262696c6c696e6774797065000c000000026c6963656e736574797065000100000002737461747573000000000000657874656e646564000264656163746976617465645f64656d6f000100000002646f6e746772616e74696661707069646f776e65640070d055000265787069727974696d65007042e95e02667265657765656b656e64000100000002737461727474696d650088f3e85e08006170706964730002300034d5550008006465706f746964730002300035d5550008006170706974656d7300080808";

    fn read(package: &str, now: i64) -> Option<Offer> {
        Offer::read(&hex::decode(package).unwrap(), now)
    }

    /// An answer of the store's API: the two games with what is used of them.
    pub(crate) fn store() -> Value {
        json!({ "response": { "store_items": [
            { "item_type": 0, "id": 844890, "success": 1, "appid": 844890, "type": 4,
              "name": "World of Warships — Starter Pack: Ishizuchi",
              "store_url_path": "app/844890/World_of_Warships_Starter_Pack_Ishizuchi",
              "basic_info": { "short_description": "Start strong with a Premium battleship." },
              "assets": { "asset_url_format": "steam/apps/844890/${FILENAME}?t=1", "header": "header.jpg" },
              "best_purchase_option": { "packageid": 1919031, "final_price_in_cents": "0",
                  "original_price_in_cents": "9607", "formatted_final_price": "0,00 zł",
                  "formatted_original_price": "96,07 zł", "free_to_keep_ends": 1798221600 } },
            { "item_type": 0, "id": 4269880, "success": 15, "visible": false, "appid": 4269880,
              "store_url_path": "app/0/" },
            { "item_type": 0, "id": 1938090, "success": 1, "appid": 1938090, "type": 0,
              "name": "Call of Duty®", "store_url_path": "app/1938090/Call_of_Duty" },
        ] } })
    }

    #[test]
    fn urls() {
        assert_eq!(country("steampics://free").as_deref(), Some(""));
        assert_eq!(country(" SteamPICS://Free/?cc=pl ").as_deref(), Some("PL"));
        assert_eq!(country("steampics://free?cc=poland").as_deref(), Some(""));
        for other in ["steampics://730", "steampics://", "https://free", "free"] {
            assert_eq!(country(other), None, "{other}");
        }
    }

    #[test]
    fn real_packages() {
        let keep = read(KEEP, 1_798_000_000).unwrap();
        assert_eq!(
            keep,
            Offer {
                keep: true,
                apps: vec![844890],
                starts: 1_796_320_800,
                ends: 1_798_221_600,
                countries: (false, String::new()),
            }
        );
        assert!(keep.for_country("PL"));
        assert_eq!(read(KEEP, 1_798_221_600), None, "over");
        let japan = read(JAPAN, 1_794_300_000).unwrap();
        assert!(!japan.keep);
        assert_eq!(japan.apps, [1938090, 2790690, 4269880]);
        assert_eq!(japan.countries, (true, "JP".into()));
        assert!(japan.for_country("JP") && japan.for_country("") && !japan.for_country("PL"));
        let others = Offer {
            countries: (false, "RU BY".into()),
            ..japan
        };
        assert!(others.for_country("PL") && !others.for_country("BY"));
        assert_eq!(read(DEMO, 0), None);
        // Cut anywhere: no offer, no panic.
        let whole = hex::decode(ARABIA).unwrap();
        for end in 0..whole.len() - 2 {
            assert_eq!(Offer::read(&whole[..end], 0), None, "{end}");
        }
        assert_eq!(Offer::read(b"\x01\0\0\0", 0), None, "nothing shown");
    }

    #[test]
    fn the_entry_is_the_one_of_the_store() {
        let now = 1_798_000_000;
        let keep = read(KEEP, now).unwrap();
        let store = store();
        let items = store["response"]["store_items"].as_array().unwrap();
        let entries = with_games(&[&keep], items, now);
        assert_eq!(entries.len(), 1);
        let entry = &entries[0];
        assert_eq!(
            entry["title"],
            "World of Warships — Starter Pack: Ishizuchi"
        );
        assert_eq!(entry["offer"]["status"], "Free now");
        assert_eq!(entry["offer"]["price"], "96,07 zł");
        assert_eq!(entry["categories"], json!(["Free now", "Steam", "DLC"]));
        let url = "https://api.steampowered.com/IStoreQueryService/Query/v1/?input_json={}";
        let list = crate::free_games::parse(url, &crate::parsers::Body::new(store.to_string()));
        assert_eq!(*entry, list[0], "the store's list has the same");

        // The store does not show the offer yet: the usual price is known.
        let mut before = items.clone();
        let option = &mut before[0]["best_purchase_option"];
        *option = json!({ "final_price_in_cents": "9607", "formatted_final_price": "96,07 zł" });
        let early = with_games(&[&keep], &before, now);
        assert_eq!(early[0]["guid"], entry["guid"]);
        assert_eq!(early[0]["offer"], entry["offer"]);
        // Nor is it time yet.
        let upcoming = with_games(&[&keep], items, 1_796_000_000);
        assert_eq!(upcoming[0]["offer"]["status"], "Upcoming");
        assert_eq!(upcoming[0]["offer"]["starts"], "2026-12-03T18:00:00.000Z");
    }

    #[test]
    fn one_free_weekend_for_all_parts_of_the_world() {
        let now = 1_794_300_000;
        let (japan, arabia) = (read(JAPAN, now).unwrap(), read(ARABIA, now).unwrap());
        let store = store();
        let items = store["response"]["store_items"].as_array().unwrap();
        let entries = with_games(&[&japan, &arabia], items, now);
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0]["title"], "Call of Duty®");
        assert_eq!(entries[0]["identityKey"], "steam:1938090:fw:1793995200");
        assert_eq!(entries[0]["offer"]["status"], "Free weekend");
        assert_eq!(entries[0]["offer"]["until"], "2026-11-11T18:00:00.000Z");
        assert!(
            with_games(&[&japan], &[], now).is_empty(),
            "not in the store"
        );
    }

    /// Asks Steam itself and its store about packages:
    /// `STEAM_PACKAGES=1919031 cargo test -- --ignored --nocapture asks_the_store`.
    #[tokio::test]
    #[ignore = "needs the network"]
    async fn asks_the_store() {
        let proxy = std::env::var("HTTPS_PROXY").ok();
        crate::http::net().configure(&Default::default(), proxy, false);
        let packages: Vec<(u32, u64)> = std::env::var("STEAM_PACKAGES")
            .unwrap_or("1919031,1946142,1998885,1999404".into())
            .split(',')
            .filter_map(|id| Some((id.trim().parse().ok()?, 0)))
            .collect();
        let cancel = CancellationToken::new();
        let mut steam = crate::steam_net::Steam::connect(&cancel).await.unwrap();
        let info = steam.info(&[], &packages).await.unwrap();
        let now = chrono::Utc::now().timestamp();
        let offers: Vec<Offer> = info
            .packages
            .iter()
            .filter_map(|package| Offer::read(&package.content, now))
            .collect();
        crate::out!("{offers:#?}");
        let entries = entries(&offers, "PL", now, &cancel).await.unwrap();
        crate::out!("{}", serde_json::to_string_pretty(&entries).unwrap());
    }
}
