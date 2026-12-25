//! Rockstar Games Newswire (Grand Theft Auto VI, GTA Online, Red Dead
//! Online, …) from the GraphQL API behind www.rockstargames.com/newswire.
//!
//! The Newswire is a JavaScript app without RSS. Its list comes from
//! `graph.rockstargames.com`, which also answers a GET with the query in the
//! URL (checked on 18.12.2026), so a feed URL is the query, URL-encoded:
//!
//! ```text
//! https://graph.rockstargames.com/?query={posts(page:1,locale:"en_us",limit:10,tagId:702){results{id_hash url title created primary_tags{name} secondary_tags{name}}}}
//! ```
//!
//! `tagId` keeps one game: 666 Grand Theft Auto VI, 702 GTA Online,
//! 736 Red Dead Online, 591 Grand Theft Auto V, 40 Red Dead Redemption;
//! without it every post is listed. A post has `id_hash`, `url` (a path on
//! www.rockstargames.com), `title`, `created` and its tags. `created`
//! ("12/10/26, 3:00 PM", with a narrow no-break space before PM) has no zone
//! and is UTC: the posts read 2:00 PM until the US clocks went back on
//! 1.11.2026 and 3:00 PM after it, one New York hour (10:00) written in UTC.
//! `locale` gives the titles in twelve languages ("pl_pl", "de_de", …), and
//! the date the way each of them writes it.
//! The list starts with a pinned post, so the entries are sorted by date.
//! The answer has no text and no image: a post is its title, link and tags.
//! An unknown field makes the whole answer an error (`data: null`).
use chrono::NaiveDate;
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const SITE: &str = "https://www.rockstargames.com";

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("graph.rockstargames.com")
            && u.query_pairs()
                .any(|(k, v)| k == "query" && v.contains("posts"))
    })
}

/// The API answered with a list: no posts is an empty feed.
pub fn answered(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| path(json, &["data", "posts", "results"]).is_array())
}

/// "12/10/26, 3:00 PM" (UTC) → ISO. Each language writes it in its own way:
/// "10.12.2026, 15:00" in Polish, "10/12/26, 3:00 p.m." in Mexico, "26. 12.
/// 10. 오후 3:00" in Korean. Only English has the month first.
fn created(text: &str) -> Option<String> {
    let has = |marks: &[&str]| marks.iter().any(|mark| text.contains(mark));
    let digits: Vec<&str> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .collect();
    let [first, second, third, hour, minute] = digits[..] else {
        return None;
    };
    let (year, month, day) = if first.len() == 4 || has(&["오전", "오후"]) {
        (first, second, third)
    } else if has(&["AM", "PM"]) {
        (third, first, second)
    } else {
        (third, second, first)
    };
    let number = |text: &str| text.parse::<u32>().ok();
    let year = number(year).map(|year| if year < 100 { year + 2000 } else { year })?;
    let hour = match number(hour)? {
        12 if has(&["AM", "a.m.", "오전", "凌晨"]) => 0,
        hour if hour < 12 && has(&["PM", "p.m.", "오후", "下午", "晚上"]) => hour + 12,
        hour => hour,
    };
    let date = NaiveDate::from_ymd_opt(year.try_into().ok()?, number(month)?, number(day)?)?;
    let time = date.and_hms_opt(hour, number(minute)?, 0)?;
    Some(crate::text::iso(time.and_utc()))
}

/// Where the site has its pages in the language of the list: "/pl" for
/// `locale:"pl_pl"`, "/br" for "pt_br", nothing for English.
fn language(url: &str) -> String {
    const LOCALES: [&str; 11] = [
        "de_de", "es_es", "es_mx", "fr_fr", "it_it", "ja_jp", "ko_kr", "pl_pl", "pt_br", "ru_ru",
        "zh_tw",
    ];
    let url = url::Url::parse(url).ok();
    let query = url.and_then(|url| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, _)| key == "query")
            .map(|(_, query)| query.into_owned())
    });
    let asked = |locale: &&&str| {
        let wanted = format!("\"{locale}\"");
        query.as_ref().is_some_and(|query| query.contains(&wanted))
    };
    let found = LOCALES.iter().find(asked);
    found.map_or(String::new(), |locale| format!("/{}", &locale[3..]))
}

fn tag_names(post: &Value) -> Vec<String> {
    ["primary_tags", "secondary_tags"]
        .iter()
        .flat_map(|key| get(post, key).as_array().into_iter().flatten())
        .filter_map(|tag| js::trimmed_str(get(tag, "name")).map(str::to_string))
        .fold(Vec::new(), |mut names, name| {
            if !names.contains(&name) {
                names.push(name);
            }
            names
        })
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let site = format!("{SITE}{}", language(url));
    let mut posts: Vec<(String, Value)> = path(json, &["data", "posts", "results"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|post| {
            let id = js::trimmed_str(get(post, "id_hash"))?;
            let title = js::trimmed_str(get(post, "title"))?;
            let link = js::trimmed_str(get(post, "url"))
                .filter(|p| p.starts_with("/newswire/"))
                .map(|p| format!("{site}{p}"))
                .unwrap_or_else(|| format!("{site}/newswire/article/{id}"));
            let date = js::trimmed_str(get(post, "created")).and_then(created);
            let categories = tag_names(post);
            let entry = json!({
                "title": title,
                "link": link,
                "identityKey": format!("rockstar:{id}"),
                "whole": false,
                "contentSnippet": "",
                "isoDate": date,
                "enclosure": Value::Null,
                "author": categories.first().cloned().unwrap_or_else(|| "Rockstar Games".to_string()),
                "guid": link,
                "categories": categories,
            });
            Some((date.unwrap_or_default(), entry))
        })
        .collect();
    // Newest first, as feeds are: the list puts a pinned post on top.
    posts.sort_by(|a, b| b.0.cmp(&a.0));
    posts.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const GTA_ONLINE: &str = "https://graph.rockstargames.com/?query=%7Bposts%28page%3A1%2Clocale%3A%22en_us%22%2Climit%3A10%2CtagId%3A702%29%7Bresults%7Bid_hash+url+title+created+primary_tags%7Bname%7D+secondary_tags%7Bname%7D%7D%7D%7D";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // The answer of 18.12.2026 without a tag (shortened): the pinned launch
    // post first, then by date.
    fn newswire() -> Value {
        json!({ "data": { "posts": { "results": [
            { "id_hash": "39akk424a9oo53",
              "url": "/newswire/article/39akk424a9oo53/grand-theft-auto-vi-now-available",
              "title": "Grand Theft Auto VI Now Available", "created": "11/19/26, 3:00\u{202f}PM",
              "primary_tags": [{ "name": "Grand Theft Auto VI" }], "secondary_tags": null },
            { "id_hash": "517818k95a4k58",
              "url": "/newswire/article/517818k95a4k58/gta-members-can-claim-a-supercar-and-more-in-gta-online",
              "title": "GTA+ Members Can Claim a Supercar and More in GTA Online",
              "created": "12/10/26, 3:00\u{202f}PM",
              "primary_tags": [{ "name": "GTA Online" }], "secondary_tags": null },
            { "id_hash": "178a115o743442", "url": "",
              "title": "GTA+ Members Can Now Claim a Free Grotti Itali RSX",
              "created": "11/6/26, 8:00\u{202f}PM",
              "primary_tags": [{ "name": "GTA Online" }],
              "secondary_tags": [{ "name": "GTA+" }, { "name": "GTA Online" }] }
        ] } }, "errors": null })
    }

    #[test]
    fn reads_the_newswire_newest_first_with_utc_dates() {
        let items = parse(GTA_ONLINE, &body(newswire()));
        assert_eq!(items.len(), 3);
        assert_eq!(
            items[0]["title"],
            "GTA+ Members Can Claim a Supercar and More in GTA Online"
        );
        assert_eq!(
            items[0]["link"],
            "https://www.rockstargames.com/newswire/article/517818k95a4k58/gta-members-can-claim-a-supercar-and-more-in-gta-online"
        );
        assert_eq!(items[0]["identityKey"], "rockstar:517818k95a4k58");
        assert_eq!(items[0]["isoDate"], "2026-12-10T15:00:00.000Z");
        assert_eq!(items[0]["author"], "GTA Online");
        assert_eq!(items[1]["title"], "Grand Theft Auto VI Now Available");
        assert_eq!(items[1]["isoDate"], "2026-11-19T15:00:00.000Z");
        // No path: the article link from the id; tags once each.
        assert_eq!(
            items[2]["link"],
            "https://www.rockstargames.com/newswire/article/178a115o743442"
        );
        assert_eq!(items[2]["isoDate"], "2026-11-06T20:00:00.000Z");
        assert_eq!(items[2]["categories"], json!(["GTA Online", "GTA+"]));
    }

    #[test]
    fn dates_take_any_space_before_the_hour_mark_and_a_short_month() {
        assert_eq!(
            created("5/6/25, 10:00 AM").as_deref(),
            Some("2025-05-06T10:00:00.000Z")
        );
        assert_eq!(
            created("11/6/25, 9:05\u{202f}PM").as_deref(),
            Some("2025-11-06T21:05:00.000Z")
        );
        assert_eq!(
            created("12/5/23,\u{a0}1:00\u{202f}PM").as_deref(),
            Some("2023-12-05T13:00:00.000Z")
        );
        assert_eq!(created("yesterday"), None);
        assert_eq!(created("31.2.2026, 15:00"), None);
    }

    /// The same four posts in each language, as they were on 25.12.2026.
    #[test]
    fn dates_of_each_language() {
        let days = [
            "2026-12-10T15:00:00.000Z",
            "2026-12-03T15:00:00.000Z",
            "2026-11-06T20:00:00.000Z",
            "2026-11-05T10:00:00.000Z",
        ];
        for (locale, dates) in [
            (
                "en_us",
                "12/10/26, 3:00\u{202f}PM|12/3/26, 3:00\u{202f}PM|11/6/26, 8:00\u{202f}PM|11/5/26, 10:00\u{202f}AM",
            ),
            (
                "pl_pl",
                "10.12.2026, 15:00|3.12.2026, 15:00|6.11.2026, 20:00|5.11.2026, 10:00",
            ),
            (
                "de_de",
                "10.12.26, 15:00|03.12.26, 15:00|06.11.26, 20:00|05.11.26, 10:00",
            ),
            (
                "fr_fr",
                "10/12/2026 15:00|03/12/2026 15:00|06/11/2026 20:00|05/11/2026 10:00",
            ),
            (
                "es_mx",
                "10/12/26, 3:00\u{202f}p.m.|03/12/26, 3:00\u{202f}p.m.|06/11/26, 8:00\u{202f}p.m.|05/11/26, 10:00\u{202f}a.m.",
            ),
            (
                "pt_br",
                "10/12/2026, 15:00|03/12/2026, 15:00|06/11/2026, 20:00|05/11/2026, 10:00",
            ),
            (
                "ja_jp",
                "2026/12/10 15:00|2026/12/03 15:00|2026/11/06 20:00|2026/11/05 10:00",
            ),
            (
                "ko_kr",
                "26. 12. 10. 오후 3:00|26. 12. 3. 오후 3:00|26. 11. 6. 오후 8:00|26. 11. 5. 오전 10:00",
            ),
            (
                "zh_tw",
                "2026/12/10 下午3:00|2026/12/3 下午3:00|2026/11/6 晚上8:00|2026/11/5 上午10:00",
            ),
        ] {
            let read: Vec<String> = dates.split('|').filter_map(created).collect();
            assert_eq!(read, days, "{locale}");
        }
        assert_eq!(
            created("1/2/26, 12:05 AM").as_deref(),
            Some("2026-01-02T00:05:00.000Z")
        );
        assert_eq!(
            created("1/2/26, 12:05 PM").as_deref(),
            Some("2026-01-02T12:05:00.000Z")
        );
    }

    #[test]
    fn a_list_in_polish_leads_to_the_polish_pages() {
        let polish = GTA_ONLINE.replace("en_us", "pl_pl");
        assert!(is_api(&polish));
        let (english, items) = (
            parse(GTA_ONLINE, &body(newswire())),
            parse(&polish, &body(newswire())),
        );
        assert_eq!(
            items[0]["link"],
            "https://www.rockstargames.com/pl/newswire/article/517818k95a4k58/gta-members-can-claim-a-supercar-and-more-in-gta-online"
        );
        assert_eq!(
            items[2]["link"],
            "https://www.rockstargames.com/pl/newswire/article/178a115o743442"
        );
        // The same posts for the history.
        assert!(
            items
                .iter()
                .zip(&english)
                .all(|(a, b)| a["identityKey"] == b["identityKey"])
        );
        assert_eq!(language(&GTA_ONLINE.replace("en_us", "pt_br")), "/br");
        assert_eq!(language(&GTA_ONLINE.replace("en_us", "zh_cn")), "");
        assert_eq!(language(GTA_ONLINE), "");
    }

    #[test]
    fn an_empty_list_is_an_answer_an_error_is_not_and_other_urls_are_not_read() {
        let empty = body(json!({ "data": { "posts": { "results": [] } }, "errors": null }));
        assert!(answered(&empty));
        assert!(parse(GTA_ONLINE, &empty).is_empty());
        let error = body(json!({ "data": null, "errors": [{ "message":
            "We were unable to process your request (FieldsOnCorrectType)." }] }));
        assert!(!answered(&error));
        assert!(parse(GTA_ONLINE, &error).is_empty());
        assert!(is_api(GTA_ONLINE));
        assert!(!is_api("https://graph.rockstargames.com/"));
        assert!(!is_api(
            "https://www.rockstargames.com/newswire?query=posts"
        ));
        assert!(parse("https://example.com/feed.json", &body(newswire())).is_empty());
    }
}
