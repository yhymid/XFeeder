//! HoYoverse news (Genshin Impact, Honkai: Star Rail, Zenless Zone Zero)
//! from the content API behind the games' official news pages.
//!
//! The official sites have no RSS; their news pages read one JSON API per
//! game ("app key") and channel:
//!
//! ```text
//! https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us
//! https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=5&sLangKey=en-us&isPreview=0&iChanId=250
//! https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296
//! ```
//!
//! The answer is `{retcode: 0, data: {iTotal, list: [...]}}`; a post has
//! `iInfoId`, `sTitle`, `sIntro`, the whole article as HTML (`sContent`,
//! about 50 KB for an update note), `sExt` (a JSON string with the banner)
//! and `dtStartTime`, which has no zone: it is UTC+8 (an event's
//! `dtEndTime` "2026-12-23 03:59:00" is "2026/12/23 03:59:00 (UTC+8)" in
//! its text). The list is not in date order (pinned posts come first), so
//! the entries are sorted. `sUrl` is empty: the link is built for the known
//! games (Genshin `genshin.hoyoverse.com/en/news/detail/<id>`, Star Rail
//! `hsr.hoyoverse.com/en-us/news/<id>`, both checked on 17.12.2026;
//! Zenless Zone Zero `zenless.hoyoverse.com/en-us/news/<id>`, checked on
//! 18.12.2026, its channels 295 News, 296 Notices, 297 Events as the tabs of
//! its news page).
use chrono::{Duration, NaiveDateTime};
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const GENSHIN: &str = "a1b1f9d3315447cc";
const STAR_RAIL: &str = "113fe6d3b4514cdd";
const ZENLESS: &str = "3e9196a4b9274bd7";

pub fn is_api(url: &str) -> bool {
    app_key(url).is_some()
}

/// The game's app key from `…/content_v2_user/app/<key>/getContentList`.
fn app_key(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    if url.host_str() != Some("sg-public-api-static.hoyoverse.com") {
        return None;
    }
    let mut parts = url.path_segments()?;
    loop {
        if parts.next()? == "content_v2_user" {
            break;
        }
    }
    (parts.next()? == "app").then_some(())?;
    let key = parts.next()?.to_string();
    (parts.next()? == "getContentList" && !key.is_empty()).then_some(key)
}

/// The API answered (`retcode` 0 with a list): no posts is an empty feed.
pub fn answered(body: &Body) -> bool {
    body.json.as_ref().is_some_and(|json| {
        // `to_string_or_empty` reads 0 as empty, like JavaScript's `||`.
        matches!(get(json, "retcode"), Value::Number(n) if n.as_i64() == Some(0))
            && path(json, &["data", "list"]).is_array()
    })
}

fn query(url: &str, name: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

/// "2026-12-16 07:00:00" in UTC+8 → UTC.
fn start_time(text: &str) -> Option<String> {
    let local = NaiveDateTime::parse_from_str(text.trim(), "%Y-%m-%d %H:%M:%S").ok()?;
    let time = local.checked_sub_signed(Duration::hours(8))?;
    Some(crate::text::iso(time.and_utc()))
}

/// The web page of a post, for the games whose news pages are known.
fn web_link(key: &str, language: &str, id: &str) -> Option<String> {
    let language = language.trim().to_ascii_lowercase();
    match key {
        GENSHIN => {
            // The Genshin site uses "en", "ja", "zh-tw", …
            let site = match language.split_once('-') {
                Some(("zh", _)) | None => language.as_str(),
                Some((short, _)) => short,
            };
            let site = if site.is_empty() { "en" } else { site };
            Some(format!(
                "https://genshin.hoyoverse.com/{site}/news/detail/{id}"
            ))
        }
        STAR_RAIL | ZENLESS => {
            let site = if language.is_empty() {
                "en-us"
            } else {
                language.as_str()
            };
            let host = if key == STAR_RAIL {
                "hsr.hoyoverse.com"
            } else {
                "zenless.hoyoverse.com"
            };
            Some(format!("https://{host}/{site}/news/{id}"))
        }
        _ => None,
    }
}

fn game(key: &str) -> Option<&'static str> {
    match key {
        GENSHIN => Some("Genshin Impact"),
        STAR_RAIL => Some("Honkai: Star Rail"),
        ZENLESS => Some("Zenless Zone Zero"),
        _ => None,
    }
}

/// The channel's name, as the news pages call it.
fn channel(key: &str, id: &str) -> Option<&'static str> {
    match (key, id) {
        (GENSHIN, "396") => Some("Info"),
        (GENSHIN, "397") => Some("Updates"),
        (GENSHIN, "398") => Some("Events"),
        (STAR_RAIL, "249") => Some("News"),
        (STAR_RAIL, "250") => Some("Notices"),
        (STAR_RAIL, "251") => Some("Events"),
        (ZENLESS, "295") => Some("News"),
        (ZENLESS, "296") => Some("Notices"),
        (ZENLESS, "297") => Some("Events"),
        _ => None,
    }
}

/// The banner in `sExt`: `{"banner": [{url}]}` (Genshin),
/// `{"news-poster": [{url}]}` (Star Rail) or `{"news-banner": [{url}]}`
/// (Zenless Zone Zero).
fn banner(ext: &Value) -> Option<String> {
    let ext: Value = serde_json::from_str(ext.as_str()?).ok()?;
    ["banner", "news-poster", "news-banner"]
        .iter()
        .find_map(|key| {
            get(&ext, key)
                .as_array()?
                .iter()
                .find_map(|b| js::trimmed_str(get(b, "url")).map(str::to_string))
        })
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(key) = app_key(url) else {
        return Vec::new();
    };
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let language = query(url, "sLangKey").unwrap_or_default();
    let mut posts: Vec<(String, Value)> = path(json, &["data", "list"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|post| {
            let id = js::to_string_or_empty(get(post, "iInfoId"));
            let id = id.trim();
            let title = js::trimmed_str(get(post, "sTitle"))?;
            if id.is_empty() || id == "0" {
                return None;
            }
            let link = js::trimmed_str(get(post, "sUrl"))
                .filter(|u| u.starts_with("https://"))
                .map(str::to_string)
                .or_else(|| web_link(&key, &language, id))
                .unwrap_or_else(|| format!("{url}#{id}"));
            let content = js::to_string_or_empty(get(post, "sContent"));
            let intro = js::to_string_or_empty(get(post, "sIntro"));
            let image = banner(get(post, "sExt"))
                .or_else(|| crate::text::first_image_in_html(&content));
            let date = js::trimmed_str(get(post, "dtStartTime")).and_then(start_time);
            let mut categories: Vec<String> = get(post, "sChanId")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| channel(&key, js::to_string_or_empty(c).trim()))
                .map(str::to_string)
                .collect();
            categories.extend(
                get(post, "sTagName")
                    .as_array()
                    .into_iter()
                    .flatten()
                    .chain([get(post, "sCategoryName")])
                    .filter_map(|v| js::trimmed_str(v).map(str::to_string)),
            );
            categories.dedup();
            let snippet = if intro.trim().is_empty() {
                crate::parsers::snippet(&content, 500)
            } else {
                crate::parsers::snippet(&intro, 500)
            };
            let entry = json!({
                "title": title,
                "link": link,
                "identityKey": format!("hoyo:{key}:{id}"),
                "whole": true,
                "contentSnippet": snippet,
                "contentText": crate::parsers::rich(if content.trim().is_empty() { &intro } else { &content }),
                "isoDate": date,
                "enclosure": image,
                "author": js::trimmed_str(get(post, "sAuthor")).or(game(&key)),
                "guid": link,
                "categories": categories,
            });
            Some((date.unwrap_or_default(), entry))
        })
        .collect();
    // Newest first, as feeds are: the API puts pinned posts on top.
    posts.sort_by(|a, b| b.0.cmp(&a.0));
    posts.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GENSHIN_UPDATES: &str = "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/a1b1f9d3315447cc/getContentList?iAppId=32&iChanId=397&iPageSize=5&iPage=1&sLangKey=en-us";
    const STAR_RAIL_NOTICES: &str = "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/113fe6d3b4514cdd/getContentList?iPage=1&iPageSize=5&sLangKey=en-us&isPreview=0&iChanId=250";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // Shapes as the API answered on 17.12.2026 (texts shortened).
    fn genshin() -> Value {
        json!({ "retcode": 0, "message": "OK", "data": { "iTotal": 192, "list": [
            { "iInfoId": 167001, "sTitle": "Version 7.2 Update Details", "sIntro": "", "sUrl": "",
              "sAuthor": "", "sContent": "<p>Older notes</p>", "sExt": "{\"title\":\"\",\"banner\":[],\"path\":\"\"}",
              "dtStartTime": "2026-11-04 07:00:00", "dtEndTime": "2036-11-04 00:00:00",
              "sChanId": ["397"], "sTagName": [], "sCategoryName": "", "sSign": "" },
            { "iInfoId": 168359, "sTitle": "Version 7.3 \"The World She Loves\" Update Details",
              "sIntro": "Below are the details of the Version 7.3 update.", "sUrl": "", "sAuthor": "",
              "sContent": "<p><img src=\"https://fastcdn.hoyoverse.com/content-v2/hk4e/168359/body.jpg\"></p><p>Dear Traveler,</p><p>〓Update Schedule〓</p><p>Update maintenance begins 2026/12/16 06:00 (UTC+8).</p>",
              "sExt": "{\"title\":\"\",\"banner\":[{\"name\":\"EN.jpg\",\"url\":\"https://fastcdn.hoyoverse.com/content-v2/hk4e/168359/banner.jpg\"}],\"path\":\"\"}",
              "dtStartTime": "2026-12-16 07:00:00", "dtEndTime": "2036-12-16 00:00:00", "dtCreateTime": "2026-12-15 11:37:27",
              "sChanId": ["397"], "sTagName": [], "sCategoryName": "", "sSign": "" }
        ] } })
    }

    #[test]
    fn a_time_past_all_times_is_none() {
        assert_eq!(
            start_time("2026-12-16 07:00:00").as_deref(),
            Some("2026-12-15T23:00:00.000Z")
        );
        assert_eq!(start_time("-262143-01-01 00:00:00"), None);
    }

    #[test]
    fn reads_genshin_updates_newest_first() {
        let items = parse(GENSHIN_UPDATES, &body(genshin()));
        assert_eq!(items.len(), 2);
        let item = &items[0];
        assert_eq!(
            item["title"],
            "Version 7.3 \"The World She Loves\" Update Details"
        );
        assert_eq!(
            item["link"],
            "https://genshin.hoyoverse.com/en/news/detail/168359"
        );
        assert_eq!(item["identityKey"], "hoyo:a1b1f9d3315447cc:168359");
        // 07:00 at UTC+8.
        assert_eq!(item["isoDate"], "2026-12-15T23:00:00.000Z");
        assert_eq!(
            item["enclosure"],
            "https://fastcdn.hoyoverse.com/content-v2/hk4e/168359/banner.jpg"
        );
        assert_eq!(item["categories"], json!(["Updates"]));
        assert_eq!(item["author"], "Genshin Impact");
        assert_eq!(
            item["contentSnippet"],
            "Below are the details of the Version 7.3 update."
        );
        assert!(
            item["contentText"]
                .as_str()
                .unwrap()
                .contains("Update maintenance begins")
        );
        assert_eq!(items[1]["identityKey"], "hoyo:a1b1f9d3315447cc:167001");
        // No banner: no image in the text either.
        assert_eq!(items[1]["enclosure"], Value::Null);
    }

    #[test]
    fn reads_star_rail_with_its_own_banner_key_and_link() {
        let json = json!({ "retcode": 0, "message": "OK", "data": { "iTotal": 74, "list": [
            { "sChanId": ["250"], "sTitle": "\"Cosmic Aesthetics: Phantasia Showstage\" Outfit Draw Event Details",
              "sIntro": "Starlight and moonlight adorn the Lotto Goddess's bespoke outfit.", "sUrl": "", "sAuthor": "",
              "sContent": "<p><img src=\"https://fastcdn.hoyoverse.com/content-v2/hkrpg/167132/body.png\"></p><p>■ Event Period</p>",
              "sExt": "{\"news-date\":\"\",\"news-poster\":[{\"name\":\"EN.png\",\"url\":\"https://fastcdn.hoyoverse.com/content-v2/hkrpg/167132/poster.png\"}],\"news-self-path\":\"\"}",
              "dtStartTime": "2026-10-30 20:45:00", "dtEndTime": "2026-12-23 03:59:00", "dtCreateTime": "2026-10-29 18:00:05",
              "iInfoId": 167132, "sTagName": ["Outfit"], "sCategoryName": "", "sSign": "" }
        ] } });
        let items = parse(STAR_RAIL_NOTICES, &body(json));
        assert_eq!(
            items[0]["link"],
            "https://hsr.hoyoverse.com/en-us/news/167132"
        );
        assert_eq!(items[0]["identityKey"], "hoyo:113fe6d3b4514cdd:167132");
        assert_eq!(items[0]["isoDate"], "2026-10-30T12:45:00.000Z");
        assert_eq!(
            items[0]["enclosure"],
            "https://fastcdn.hoyoverse.com/content-v2/hkrpg/167132/poster.png"
        );
        assert_eq!(items[0]["categories"], json!(["Notices", "Outfit"]));
        assert_eq!(items[0]["author"], "Honkai: Star Rail");
    }

    #[test]
    fn reads_zenless_zone_zero_notices_with_their_banner_and_site() {
        // The answer of 18.12.2026 (texts shortened): a pinned post from 2024
        // comes first, the newest event after it.
        let json = json!({ "retcode": 0, "message": "OK", "data": { "iTotal": 468, "list": [
            { "sChanId": ["296"], "sTitle": "Signal Search Probability Details", "sIntro": "", "sUrl": "",
              "sAuthor": "", "sContent": "",
              "sExt": "{\"news-banner\":[{\"name\":\"EN.jpg\",\"url\":\"https://fastcdn.hoyoverse.com/content-v2/nap/123483/209321ca7d3b8b9666d422aa5932da64_5475751007942044126.jpg\"}],\"news-self-path\":\"-public\"}",
              "dtStartTime": "2024-07-04 10:00:00", "dtEndTime": "2035-01-01 00:00:00", "dtCreateTime": "2024-04-26 14:15:16",
              "iInfoId": 123483, "sTagName": [], "sCategoryName": "", "sSign": "" },
            { "sChanId": ["296"], "sTitle": "\"Unbelievable Heart!\" Event Details",
              "sIntro": "\"Unbelievable Heart!\" Event Details", "sUrl": "", "sAuthor": "",
              "sContent": "<h4>Event Duration</h4><p>2026/12/16 10:00 (server time) – 2027/01/04 03:59 (server time)</p>",
              "sExt": "{\"news-banner\":[{\"name\":\"EN-1920.png\",\"url\":\"https://fastcdn.hoyoverse.com/content-v2/nap/168282/ea513f556d9cccd4ad27167a81dbfb4c_2854737657889221143.png\"}],\"news-self-path\":\"\"}",
              "dtStartTime": "2026-12-14 12:00:00", "dtEndTime": "2035-01-01 00:00:00", "dtCreateTime": "2026-12-10 15:07:48",
              "iInfoId": 168282, "sTagName": [], "sCategoryName": "", "sSign": "" }
        ] } });
        let url = "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/3e9196a4b9274bd7/getContentList?iPageSize=5&iPage=1&sLangKey=en-us&iChanId=296";
        let items = parse(url, &body(json));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["title"], "\"Unbelievable Heart!\" Event Details");
        assert_eq!(
            items[0]["link"],
            "https://zenless.hoyoverse.com/en-us/news/168282"
        );
        assert_eq!(items[0]["identityKey"], "hoyo:3e9196a4b9274bd7:168282");
        // 12:00 at UTC+8; the site shows it as 2026/12/14.
        assert_eq!(items[0]["isoDate"], "2026-12-14T04:00:00.000Z");
        assert_eq!(
            items[0]["enclosure"],
            "https://fastcdn.hoyoverse.com/content-v2/nap/168282/ea513f556d9cccd4ad27167a81dbfb4c_2854737657889221143.png"
        );
        assert_eq!(items[0]["categories"], json!(["Notices"]));
        assert_eq!(items[0]["author"], "Zenless Zone Zero");
        assert_eq!(items[1]["identityKey"], "hoyo:3e9196a4b9274bd7:123483");
    }

    #[test]
    fn an_empty_channel_is_an_answer_and_other_urls_are_not_read() {
        let empty =
            body(json!({ "retcode": 0, "message": "OK", "data": { "iTotal": 0, "list": [] } }));
        assert!(answered(&empty));
        assert!(parse(GENSHIN_UPDATES, &empty).is_empty());
        let error = body(json!({ "retcode": -1, "message": "error", "data": null }));
        assert!(!answered(&error));
        assert!(is_api(STAR_RAIL_NOTICES));
        assert!(!is_api(
            "https://sg-public-api-static.hoyoverse.com/content_v2_user/app/x/getContent?iInfoId=1"
        ));
        assert!(!is_api(
            "https://example.com/content_v2_user/app/a1b1f9d3315447cc/getContentList"
        ));
        assert!(parse("https://example.com/feed.json", &body(genshin())).is_empty());
    }

    #[test]
    fn an_unknown_game_keeps_its_api_link_and_other_languages_their_site() {
        let url = GENSHIN_UPDATES.replace("a1b1f9d3315447cc", "0000000000000000");
        let items = parse(&url, &body(genshin()));
        assert_eq!(items[0]["link"], format!("{url}#168359"));
        assert_eq!(items[0]["author"], Value::Null);
        let url = GENSHIN_UPDATES.replace("en-us", "zh-tw");
        assert_eq!(
            parse(&url, &body(genshin()))[0]["link"],
            "https://genshin.hoyoverse.com/zh-tw/news/detail/168359"
        );
        let url = GENSHIN_UPDATES.replace("en-us", "ja-jp");
        assert_eq!(
            parse(&url, &body(genshin()))[0]["link"],
            "https://genshin.hoyoverse.com/ja/news/detail/168359"
        );
    }
}
