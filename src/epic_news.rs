//! Fortnite and Rocket League news from the data route behind their news
//! pages (Epic's sites).
//!
//! The news pages are React Router apps without RSS. Every page has a data
//! twin at the same path with `.data` added, which the site reads when it
//! moves between pages (checked on 18.12.2026; Fall Guys' site is another
//! framework and answers 404):
//!
//! ```text
//! https://www.fortnite.com/news.data?lang=en-US
//! https://www.fortnite.com/news/tag/battle-royale.data?lang=en-US
//! https://www.rocketleague.com/news.data?lang=en
//! ```
//!
//! The answer is React Router's turbo-stream encoding: one JSON array in
//! which index 0 is the root, an object is `{"_<key index>": <value index>}`,
//! an array is a list of indexes and a negative index is null (`-5`) or
//! undefined. The page's data is under the route.
//!
//! Fortnite (`routes/news._index`, `routes/news.tag.$tag`):
//! `recentNewsItems.newsItems` (12 per page, not in date order),
//! `featuredNewsItems` and `heroNewsItem`. A news item has `heading`, `slug`
//! (`/news/<name>`), `date` ("Dec 17, 2026", the day only), `imgSrc`, `tags`
//! (`{tagId, label}`), `originId` (the CMS id) and `external`.
//!
//! Rocket League (`routes/news/index`): `articles` (12 per page),
//! `featuredArticles` and `heroArticle`. An article has `title`, `slug`
//! (the name under `/news/`), `publicationDate` ("2026-12-14") and its card
//! image in `blogConfig.blogLandingCard.asset.url`; no tags.
//!
//! A whole answer is 80-200 KB, most of it the site's translations and
//! redirects; only the route is decoded.
//!
//! Fall Guys' news page is a Next.js page instead (checked on 19.12.2026):
//! `https://www.fallguys.com/news?lang=en-US` holds `newsList` (20 per
//! page, newest first) in `__NEXT_DATA__`. An item has `id`, `path`
//! (`/news/<name>`), `activeDate` and a `header` with `title`,
//! `description`, `dateStr` ("Team Fall Guys / March 10, 2026") and
//! `image.imageAsset.url`.
use chrono::NaiveDate;
use serde_json::{Map, Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

/// The sites read, with the name their posts are signed with.
const SITES: [(&str, &str); 2] = [
    ("www.fortnite.com", "Fortnite"),
    ("www.rocketleague.com", "Rocket League"),
];
/// Nesting kept when decoding: the news data is about 6 levels deep.
const MAX_DEPTH: usize = 32;

/// The site of a news data URL: its host and name.
fn site(url: &str) -> Option<(&'static str, &'static str)> {
    let u = url::Url::parse(url).ok()?;
    let host = u.host_str()?;
    let site = SITES.iter().find(|(h, _)| *h == host)?;
    (u.path() == "/news.data"
        || (u.path().starts_with("/news/tag/") && u.path().ends_with(".data")))
    .then_some(*site)
}

const FALL_GUYS: &str = "www.fallguys.com";

fn fall_guys_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some(FALL_GUYS)
            && u.path().trim_end_matches('/') == "/news"
    })
}

pub fn is_page(url: &str) -> bool {
    site(url).is_some() || fall_guys_page(url)
}

fn fall_guys_list(body: &Body) -> Option<Vec<Value>> {
    let data = crate::riot::next_data(&body.text)?;
    match path(&data, &["props", "pageProps", "newsList"]) {
        Value::Array(list) => Some(list.clone()),
        _ => None,
    }
}

/// A Fall Guys image: `imageAsset.url` or `src.url`.
fn picture(image: &Value) -> Option<&str> {
    js::trimmed_str(path(image, &["imageAsset", "url"]))
        .or_else(|| js::trimmed_str(path(image, &["src", "url"])))
        .filter(|src| src.starts_with("https://"))
}

fn fall_guys(url: &str, body: &Body) -> Vec<Value> {
    let Some(list) = fall_guys_list(body) else {
        return Vec::new();
    };
    let language = query(url, "lang").filter(|l| !l.trim().is_empty());
    let mut news: Vec<(String, Value)> = list
        .iter()
        .filter_map(|item| {
            let id = js::trimmed_str(get(item, "id"))?;
            let header = get(item, "header");
            let title = js::trimmed_str(get(header, "title"))
                .or_else(|| js::trimmed_str(get(item, "contentTitle")))?;
            let page = js::trimmed_str(get(item, "path")).filter(|p| p.starts_with('/'))?;
            let link = match &language {
                Some(language) => format!("https://{FALL_GUYS}{page}?lang={language}"),
                None => format!("https://{FALL_GUYS}{page}"),
            };
            let date = js::trimmed_str(get(item, "activeDate"))
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                .map(|d| {
                    d.with_timezone(&chrono::Utc)
                        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                        .to_string()
                });
            let author = js::trimmed_str(get(header, "dateStr"))
                .and_then(|s| s.split(" / ").next())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Fall Guys");
            let about = js::trimmed_str(get(header, "description")).unwrap_or_default();
            // The card's picture, else the header's.
            let image = path(item, &["newsLandingConfig", "options"])
                .as_array()
                .into_iter()
                .flatten()
                .find_map(|option| picture(get(option, "image")))
                .or_else(|| picture(get(header, "image")));
            Some((
                date.clone().unwrap_or_default(),
                json!({
                    "title": js::collapse_ws(title).trim(),
                    "link": link,
                    "identityKey": format!("fallguys:{id}"),
                    "whole": false,
                    "contentSnippet": crate::parsers::snippet(about, 500),
                    "isoDate": date,
                    "enclosure": image,
                    "author": author,
                    "guid": link,
                    "categories": [],
                }),
            ))
        })
        .collect();
    news.sort_by(|a, b| b.0.cmp(&a.0));
    news.into_iter().map(|(_, entry)| entry).collect()
}

/// The value at `index` of a turbo-stream array, as plain JSON.
fn decode(values: &[Value], index: i64, depth: usize) -> Value {
    if index < 0 || depth > MAX_DEPTH {
        return Value::Null;
    }
    let Some(value) = values.get(index as usize) else {
        return Value::Null;
    };
    match value {
        Value::Object(fields) => {
            let mut out = Map::new();
            for (key, at) in fields {
                let Some(key) = key
                    .strip_prefix('_')
                    .and_then(|k| k.parse::<usize>().ok())
                    .and_then(|k| values.get(k))
                    .and_then(Value::as_str)
                else {
                    continue;
                };
                let at = at.as_i64().unwrap_or(-1);
                out.insert(key.to_string(), decode(values, at, depth + 1));
            }
            Value::Object(out)
        }
        // A typed value (`["D", 1700000000000]` a date, `["P", …]` a
        // promise, …) starts with its tag: kept as null.
        Value::Array(items) if items.first().is_some_and(Value::is_string) => Value::Null,
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|at| decode(values, at.as_i64().unwrap_or(-1), depth + 1))
                .collect(),
        ),
        primitive => primitive.clone(),
    }
}

/// The data of the news route (`routes/news…`), decoded on its own.
fn route_data(values: &[Value]) -> Option<Value> {
    let Value::Object(root) = values.first()? else {
        return None;
    };
    root.iter().find_map(|(key, at)| {
        let name = key
            .strip_prefix('_')
            .and_then(|k| k.parse::<usize>().ok())
            .and_then(|k| values.get(k))
            .and_then(Value::as_str)?;
        if !name.starts_with("routes/news") {
            return None;
        }
        let route = decode(values, at.as_i64()?, 0);
        let data = get(&route, "data");
        (path(data, &["recentNewsItems", "newsItems"]).is_array()
            || get(data, "articles").is_array())
        .then(|| data.clone())
    })
}

/// The route's data from the answer (a turbo-stream array, maybe followed
/// by more lines), without copying the answer.
fn news_data(body: &Body) -> Option<Value> {
    match &body.json {
        Some(Value::Array(values)) => route_data(values),
        _ => {
            let first = body.text.lines().next()?;
            match serde_json::from_str(first).ok()? {
                Value::Array(values) => route_data(&values),
                _ => None,
            }
        }
    }
}

/// The page answered with its news list: no news is an empty feed.
pub fn answered(body: &Body) -> bool {
    news_data(body).is_some() || fall_guys_list(body).is_some()
}

/// "Dec 17, 2026" (Fortnite; "17 gru 2026" with `?lang=pl`) or "2026-12-14"
/// (Rocket League) → midnight UTC.
fn day(text: &str) -> Option<String> {
    let text = text.trim();
    let date = NaiveDate::parse_from_str(text, "%b %d, %Y")
        .or_else(|_| NaiveDate::parse_from_str(text, "%Y-%m-%d"))
        .ok()
        .or_else(|| crate::text::parse_date_str(text).map(|at| at.date_naive()));
    Some(crate::text::iso(date?.and_hms_opt(0, 0, 0)?.and_utc()))
}

fn query(url: &str, name: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == name)
        .map(|(_, v)| v.into_owned())
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if fall_guys_page(url) {
        return fall_guys(url, body);
    }
    let Some((host, name)) = site(url) else {
        return Vec::new();
    };
    let Some(data) = news_data(body) else {
        return Vec::new();
    };
    let origin = format!("https://{host}");
    let fortnite = host == "www.fortnite.com";
    // Fortnite's article pages keep the list's language in `?lang=`.
    let language = query(url, "lang").filter(|l| fortnite && !l.trim().is_empty());
    let items = ["heroNewsItem", "heroArticle"]
        .iter()
        .map(|key| get(&data, key))
        .chain(
            ["featuredNewsItems", "featuredArticles", "articles"]
                .iter()
                .flat_map(|key| get(&data, key).as_array().into_iter().flatten()),
        )
        .chain(
            path(&data, &["recentNewsItems", "newsItems"])
                .as_array()
                .into_iter()
                .flatten(),
        );
    let mut seen = std::collections::HashSet::new();
    let mut news: Vec<(String, Value)> = items
        .filter_map(|item| {
            let title = js::trimmed_str(get(item, "heading"))
                .or_else(|| js::trimmed_str(get(item, "title")))?;
            let slug = js::trimmed_str(get(item, "slug"))
                .or_else(|| js::trimmed_str(get(item, "link")))?;
            let mut link = if slug.starts_with("https://") {
                slug.to_string()
            } else if slug.starts_with('/') {
                format!("{origin}{slug}")
            } else {
                format!("{origin}/news/{slug}")
            };
            if let Some(language) = &language
                && link.starts_with(&origin)
            {
                link = format!("{link}?lang={language}");
            }
            let id = js::trimmed_str(get(item, "originId")).unwrap_or(slug);
            if !seen.insert(id.to_string()) {
                return None;
            }
            let date = js::trimmed_str(get(item, "date"))
                .or_else(|| js::trimmed_str(get(item, "publicationDate")))
                .and_then(day);
            let categories: Vec<String> = get(item, "tags")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|tag| js::trimmed_str(get(tag, "label")).map(str::to_string))
                .collect();
            let about = js::trimmed_str(get(item, "description")).unwrap_or_default();
            let image = js::trimmed_str(get(item, "imgSrc"))
                .or_else(|| {
                    js::trimmed_str(path(
                        item,
                        &["blogConfig", "blogLandingCard", "asset", "url"],
                    ))
                })
                .filter(|src| src.starts_with("https://"));
            let tag = name.to_ascii_lowercase().replace(' ', "");
            Some((
                date.clone().unwrap_or_default(),
                json!({
                    "title": title,
                    "link": link,
                    "identityKey": format!("{tag}:{id}"),
                    "whole": false,
                    "contentSnippet": crate::parsers::snippet(about, 500),
                    "isoDate": date,
                    "enclosure": image,
                    "author": name,
                    "guid": link,
                    "categories": categories,
                }),
            ))
        })
        .collect();
    news.sort_by(|a, b| b.0.cmp(&a.0));
    news.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fall_guys_news_from_the_next_page() {
        const NEWS: &str = "https://www.fallguys.com/news?lang=en-US";
        // The page of 19.12.2026 (two items, shortened).
        let data = json!({ "props": { "pageProps": { "newsList": [
            { "id": "cmme04vd07qbf07n0wdbzdxap", "contentTitle": "Price Increases",
              "slug": "price-increases-for-fall-guys-show-bucks-coming-april-8",
              "path": "/news/price-increases-for-fall-guys-show-bucks-coming-april-8",
              "activeDate": "2026-03-10T04:00:00+00:00",
              "header": { "title": "Price Increases for Fall Guys Show-Bucks Coming April 8",
                "description": "Read the exact changes.", "dateStr": "Team Fall Guys / March 10, 2026",
                "image": { "imageAsset": { "url": "https://cms-assets.unrealengine.com/ATvR/show-bucks" } } } },
            { "id": "c2", "contentTitle": "Falloween-2024-update", "path": "/news/falloween-2024-update",
              "activeDate": "2024-10-04T13:00:00+00:00",
              "header": { "description": "<p>Stumble, stumble, toil and tumble…</p>" },
              "newsLandingConfig": { "options": [{ "image": { "src": {
                "url": "https://cdn2.unrealengine.com/fall-guys-falloween-3840x2160-4ba5d201befb.png" } } }] } }
        ], "total": 131 } } });
        let body = Body {
            text: format!(
                "<html><script id=\"__NEXT_DATA__\" type=\"application/json\">{data}</script></html>"
            ),
            json: None,
            xml: Default::default(),
        };
        assert!(is_page(NEWS) && is_page("https://www.fallguys.com/news/"));
        assert!(!is_page(
            "https://www.fallguys.com/news/falloween-2024-update"
        ));
        assert!(answered(&body));
        let items = parse(NEWS, &body);
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0]["title"],
            "Price Increases for Fall Guys Show-Bucks Coming April 8"
        );
        assert_eq!(
            items[0]["link"],
            "https://www.fallguys.com/news/price-increases-for-fall-guys-show-bucks-coming-april-8?lang=en-US"
        );
        assert_eq!(
            items[0]["identityKey"],
            "fallguys:cmme04vd07qbf07n0wdbzdxap"
        );
        assert_eq!(items[0]["isoDate"], "2026-03-10T04:00:00.000Z");
        assert_eq!(items[0]["author"], "Team Fall Guys");
        assert_eq!(
            items[0]["enclosure"],
            "https://cms-assets.unrealengine.com/ATvR/show-bucks"
        );
        // Without a header title, the content title; the text without tags.
        assert_eq!(items[1]["title"], "Falloween-2024-update");
        assert_eq!(items[1]["author"], "Fall Guys");
        assert_eq!(
            items[1]["contentSnippet"],
            "Stumble, stumble, toil and tumble…"
        );
        assert_eq!(
            items[1]["enclosure"],
            "https://cdn2.unrealengine.com/fall-guys-falloween-3840x2160-4ba5d201befb.png"
        );
    }

    const NEWS: &str = "https://www.fortnite.com/news.data?lang=en-US";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    /// The turbo-stream form of a value, as React Router writes it (without
    /// its sharing of repeated strings, which reading does not need).
    fn encode(value: &Value) -> Value {
        fn put(value: &Value, out: &mut Vec<Value>) -> i64 {
            match value {
                Value::Null => -5,
                Value::Object(map) => {
                    let at = out.len();
                    out.push(Value::Null);
                    let mut fields = Map::new();
                    for (key, val) in map {
                        let key = put(&Value::String(key.clone()), out);
                        let val = put(val, out);
                        fields.insert(format!("_{key}"), json!(val));
                    }
                    out[at] = Value::Object(fields);
                    at as i64
                }
                Value::Array(items) => {
                    let at = out.len();
                    out.push(Value::Null);
                    let items: Vec<Value> = items.iter().map(|i| json!(put(i, out))).collect();
                    out[at] = Value::Array(items);
                    at as i64
                }
                other => {
                    out.push(other.clone());
                    out.len() as i64 - 1
                }
            }
        }
        let mut out = Vec::new();
        put(value, &mut out);
        Value::Array(out)
    }

    fn item(
        heading: &str,
        slug: &str,
        date: &str,
        id: &str,
        image: &str,
        tag: Option<&str>,
    ) -> Value {
        json!({ "external": false, "date": date, "description": null, "imgAlt": "",
            "imgSrc": image, "locale": "en-US", "origin": "hygraph", "originId": id,
            "slug": slug, "tags": tag.map(|t| vec![json!({"tagId": "battle-royale", "label": t})]).unwrap_or_default(),
            "heading": heading, "link": slug })
    }

    /// The shape of the answer of 18.12.2026, shortened: the featured item,
    /// two recent ones (the older first, as the list had them), one of them
    /// listed twice.
    fn answer() -> Value {
        let winterfest = item(
            "Fortnite Winterfest 2026: There’s Snow Place Like Home",
            "/news/fortnite-winterfest-2026-theres-snow-place-like-home",
            "Dec 17, 2026",
            "cmxozn8eo2uqt08mxp5zmc4hf",
            "https://cms-assets.unrealengine.com/cm6l5gfpm05kr07my04cqgy2x/cmxozixpo2suy07n06hivh5n5",
            Some("Battle Royale"),
        );
        let doomsday = item(
            "Doomsday Descends into Fortnite Reload",
            "/news/doomsday-descends-into-fortnite-reload",
            "Dec 14, 2026",
            "cmxj5ukqf0b7x07omsipqxw5s",
            "https://cms-assets.unrealengine.com/cm6l5gfpm05kr07my04cqgy2x/cmxmkq4u801t808n2g1tmax4u",
            Some("Reload"),
        );
        let tecca = item(
            "Lil Tecca Takes the Stage as Fortnite Festival’s Season 15 Icon",
            "/news/lil-tecca-takes-the-stage-as-fortnite-festivals-season-15-icon",
            "Jul 27, 2026",
            "cmrxvxrzg0f3r07n7lx78v68f",
            "https://cms-assets.unrealengine.com/cm6l5gfpm05kr07my04cqgy2x/cmrxvvs8a0du107n7acf1pbaw",
            None,
        );
        encode(&json!({
            "root": { "data": { "countryCode": "US" } },
            "routes/news._index": { "data": {
                "featuredNewsItems": [winterfest],
                "featuredSource": "articles",
                "heroNewsItem": null,
                "recentNewsItems": {
                    "newsItems": [tecca, doomsday.clone(), doomsday],
                    "pagination": { "currentPage": 1, "hasNext": true, "hasPrev": false, "total": 1439 }
                },
                "seo": { "title": "Fortnite News – Get the Latest Updates" }
            } }
        }))
    }

    #[test]
    fn decodes_turbo_stream_objects_arrays_and_nulls() {
        let values = vec![
            json!({"_1": 2, "_3": -5, "_4": 5}),
            json!("a"),
            json!([6, 7]),
            json!("b"),
            json!("c"),
            json!(["D", 1_700_000_000_000_i64]),
            json!(1),
            json!(true),
        ];
        assert_eq!(
            decode(&values, 0, 0),
            json!({"a": [1, true], "b": null, "c": null})
        );
    }

    /// The day as the site wrote it in each language on 25.12.2026.
    #[test]
    fn days_in_the_language_of_the_list() {
        for text in [
            "Dec 02, 2026",
            "02 gru 2026",
            "02. Dez. 2026",
            "02 déc. 2026",
            "02 dic 2026",
            "02 de dez. de 2026",
            "2026-12-02",
        ] {
            assert_eq!(
                day(text).as_deref(),
                Some("2026-12-02T00:00:00.000Z"),
                "{text}"
            );
        }
        assert_eq!(day("soon"), None);
    }

    #[test]
    fn reads_the_news_newest_first_without_doubles() {
        let items = parse(NEWS, &body(answer()));
        assert_eq!(items.len(), 3, "{items:#?}");
        assert_eq!(
            items[0]["title"],
            "Fortnite Winterfest 2026: There’s Snow Place Like Home"
        );
        assert_eq!(
            items[0]["link"],
            "https://www.fortnite.com/news/fortnite-winterfest-2026-theres-snow-place-like-home?lang=en-US"
        );
        assert_eq!(
            items[0]["identityKey"],
            "fortnite:cmxozn8eo2uqt08mxp5zmc4hf"
        );
        assert_eq!(items[0]["isoDate"], "2026-12-17T00:00:00.000Z");
        assert_eq!(
            items[0]["enclosure"],
            "https://cms-assets.unrealengine.com/cm6l5gfpm05kr07my04cqgy2x/cmxozixpo2suy07n06hivh5n5"
        );
        assert_eq!(items[0]["categories"], json!(["Battle Royale"]));
        assert_eq!(items[1]["title"], "Doomsday Descends into Fortnite Reload");
        assert_eq!(items[1]["isoDate"], "2026-12-14T00:00:00.000Z");
        assert_eq!(items[1]["categories"], json!(["Reload"]));
        assert_eq!(items[2]["isoDate"], "2026-07-27T00:00:00.000Z");
        assert_eq!(items[2]["categories"], json!([]));
        assert!(answered(&body(answer())));
    }

    #[test]
    fn reads_rocket_league_articles_with_their_card_image() {
        // The shape of 18.12.2026 (shortened): articles without tags, the
        // day as "2026-12-14", the slug without its /news/ folder.
        let article = |title: &str, slug: &str, date: &str, image: Option<&str>| {
            json!({ "publicationDate": date, "slug": slug, "title": title,
                "blogConfig": { "blogLandingCard": { "asset": { "altText": null, "url": image } } } })
        };
        let answer = encode(&json!({
            "root": { "data": { "locale": "en" } },
            "routes/news/index": { "data": {
                "articles": [
                    article("Rocket League S25 Patch Notes v2.80", "rocket-league-s25-patch-notes-v280", "2026-12-14",
                        Some("https://cms-assets.unrealengine.com/cmkr1i7c9047e07n0es5291ez/resize=fit:clip,height:720,width:1280/quality=value:50/output=format:webp/cmxnizx224c4h07ojm6xc3f96")),
                    article("Unlock the Magic of KINGDOM HEARTS in Rocket League Starting September 17",
                        "unlock-the-magic-of-kingdom-hearts-in-rocket-league-starting-september-17", "2026-09-17", None)
                ],
                "canonical": "https://www.rocketleague.com/news", "locale": "en",
                "pagination": { "currentPage": 1, "hasNext": true, "hasPrev": false },
                "newsFilter": null, "heroArticle": null, "featuredArticles": []
            } }
        }));
        let url = "https://www.rocketleague.com/news.data?lang=en";
        let items = parse(url, &body(answer));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["title"], "Rocket League S25 Patch Notes v2.80");
        assert_eq!(
            items[0]["link"],
            "https://www.rocketleague.com/news/rocket-league-s25-patch-notes-v280"
        );
        assert_eq!(
            items[0]["identityKey"],
            "rocketleague:rocket-league-s25-patch-notes-v280"
        );
        assert_eq!(items[0]["isoDate"], "2026-12-14T00:00:00.000Z");
        assert_eq!(items[0]["author"], "Rocket League");
        assert!(
            items[0]["enclosure"]
                .as_str()
                .unwrap()
                .ends_with("/cmxnizx224c4h07ojm6xc3f96")
        );
        assert_eq!(items[1]["enclosure"], Value::Null);
        assert_eq!(items[1]["isoDate"], "2026-09-17T00:00:00.000Z");
    }

    #[test]
    fn other_pages_and_answers_are_not_read() {
        assert!(is_page(NEWS));
        assert!(is_page(
            "https://www.fortnite.com/news/tag/battle-royale.data?lang=en-US"
        ));
        assert!(!is_page("https://www.fortnite.com/news?lang=en-US"));
        assert!(!is_page("https://www.fortnite.com/news/some-article.data"));
        assert!(is_page("https://www.rocketleague.com/news.data?lang=en"));
        assert!(!is_page("https://www.fallguys.com/news.data?lang=en-US"));
        assert!(parse("https://example.com/news.data", &body(answer())).is_empty());
        let other = body(json!([{"_1": 2}, "routes/item", {"_3": 4}, "data", {}]));
        assert!(!answered(&other));
        assert!(parse(NEWS, &other).is_empty());
    }
}
