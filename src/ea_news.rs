//! EA game news pages (Apex Legends, EA SPORTS FC, …):
//!
//! ```text
//! https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates
//! https://www.ea.com/games/ea-sports-fc/fc-27/news
//! ```
//!
//! EA has no RSS. The page is a Next.js page whose data holds
//! `initialNewsData`: a `featured` article and `items` (`title`, `summary`,
//! `slug`, `publishingDate`, `type`, `image`). `?type=` (`news-article`,
//! `game-updates`, `patch-notes`, `guides`; the ones the game has) keeps one
//! type. An article is the news page's address plus its slug; the type is
//! its category and the game's developer the author.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

/// `/games/<franchise>/<game>/news`, with or without a language
/// (`/fr/games/…`).
fn news_path(url: &url::Url) -> Option<(String, String)> {
    let segments: Vec<&str> = url
        .path()
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .collect();
    let rest = match segments.first() {
        Some(&"games") => &segments[..],
        Some(_) if segments.get(1) == Some(&"games") => &segments[1..],
        _ => return None,
    };
    match rest {
        ["games", franchise, game, "news"] if !franchise.is_empty() && !game.is_empty() => Some((
            url.path().trim_end_matches('/').to_string(),
            (*game).to_string(),
        )),
        _ => None,
    }
}

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https" && u.host_str() == Some("www.ea.com") && news_path(&u).is_some()
    })
}

fn news(body: &Body) -> Option<(Value, Value)> {
    let data = crate::riot::next_data(&body.text)?;
    let props = path(&data, &["props", "pageProps"]);
    let news = get(props, "initialNewsData");
    get(news, "items")
        .is_array()
        .then(|| (news.clone(), get(props, "gameDetails").clone()))
}

/// The page holds the news list (maybe empty).
pub fn answered(body: &Body) -> bool {
    news(body).is_some()
}

fn utc(text: &str) -> Option<String> {
    let date = chrono::DateTime::parse_from_rfc3339(text.trim()).ok()?;
    Some(
        date.with_timezone(&chrono::Utc)
            .format("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string(),
    )
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(page) = url::Url::parse(url)
        .ok()
        .filter(|u| u.host_str() == Some("www.ea.com"))
    else {
        return Vec::new();
    };
    let Some((news_path, game)) = news_path(&page) else {
        return Vec::new();
    };
    let Some((news, details)) = news(body) else {
        return Vec::new();
    };
    let author = js::trimmed_str(get(&details, "developer"))
        .or_else(|| js::trimmed_str(get(&details, "publisher")))
        .unwrap_or("Electronic Arts")
        .to_string();
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<(String, Value)> = std::iter::once(get(&news, "featured"))
        .chain(get(&news, "items").as_array().into_iter().flatten())
        .filter_map(|item| {
            let title = js::collapse_ws(js::trimmed_str(get(item, "title"))?);
            let slug = js::trimmed_str(get(item, "slug"))?;
            if !seen.insert(slug.to_string()) {
                return None;
            }
            let link = format!("https://www.ea.com{news_path}/{slug}");
            let date = js::trimmed_str(get(item, "publishingDate")).and_then(utc);
            let image = ["ar16X9", "ar2X1", "ar4X3", "ar1X1"]
                .iter()
                .find_map(|key| js::trimmed_str(path(item, &["image", key])))
                .filter(|src| src.starts_with("https://"));
            let categories: Vec<String> = js::trimmed_str(get(item, "type"))
                .map(str::to_string)
                .into_iter()
                .chain(
                    get(item, "tags")
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|tag| {
                            js::trimmed_str(tag)
                                .or_else(|| js::trimmed_str(get(tag, "name")))
                                .map(str::to_string)
                        }),
                )
                .collect();
            let entry = json!({
                "title": title.trim(),
                "link": link,
                "identityKey": format!("ea:{game}:{slug}"),
                "whole": false,
                "contentSnippet": crate::parsers::snippet(
                    js::trimmed_str(get(item, "summary")).unwrap_or_default(), 500),
                "isoDate": date,
                "enclosure": image,
                "author": author,
                "guid": link,
                "categories": categories,
            });
            Some((date.unwrap_or_default(), entry))
        })
        .collect();
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const APEX: &str = "https://www.ea.com/games/apex-legends/apex-legends/news?type=game-updates";

    fn page(news: Value) -> Body {
        let data = json!({ "props": { "pageProps": {
            "gameDetails": { "developer": "Respawn Entertainment", "publisher": "Electronic Arts" },
            "initialNewsData": news } }, "page": "/games/[franchiseSlug]/[gameSlug]/news" });
        Body {
            text: format!(
                "<html><body><script id=\"__NEXT_DATA__\" type=\"application/json\">{data}</script></body></html>"
            ),
            json: None,
            xml: Default::default(),
        }
    }

    // The page of 19.12.2026 (shortened).
    fn apex() -> Value {
        json!({ "featured": { "title": "Winter Express returns for the holidays in Apex Legends",
                "summary": "Climb aboard and claim festive rewards.", "slug": "winter-express-event",
                "publishingDate": "2026-12-03T10:00:00.000-06:00", "type": "Game Updates", "tags": [],
                "image": { "ar16X9": "https://drop-assets.ea.com/images/4vTJ/winter.jpg" } },
            "items": [
                { "title": "Survive a Godzilla attack in the Apex Legends | Godzilla Event",
                  "summary": "Gather your squad.", "slug": "godzilla-event",
                  "publishingDate": "2026-11-05T08:30:00.000-07:00", "type": "Game Updates", "tags": [],
                  "image": { "ar16X9": "https://drop-assets.ea.com/images/x/godzilla.jpg" } },
                { "title": "Winter Express returns for the holidays in Apex Legends",
                  "slug": "winter-express-event", "publishingDate": "2026-12-03T10:00:00.000-06:00",
                  "type": "Game Updates" }
            ], "totalItems": 65 })
    }

    #[test]
    fn featured_and_items_by_date() {
        let items = parse(APEX, &page(apex()));
        assert_eq!(items.len(), 2, "the featured article is not repeated");
        assert_eq!(
            items[0]["link"],
            "https://www.ea.com/games/apex-legends/apex-legends/news/winter-express-event"
        );
        assert_eq!(items[0]["isoDate"], "2026-12-03T16:00:00.000Z");
        assert_eq!(items[0]["author"], "Respawn Entertainment");
        assert_eq!(items[0]["categories"], json!(["Game Updates"]));
        assert_eq!(
            items[0]["identityKey"],
            "ea:apex-legends:winter-express-event"
        );
        assert_eq!(
            items[1]["enclosure"],
            "https://drop-assets.ea.com/images/x/godzilla.jpg"
        );
        assert_eq!(items[1]["isoDate"], "2026-11-05T15:30:00.000Z");
    }

    #[test]
    fn only_news_pages() {
        assert!(is_page(APEX));
        assert!(is_page("https://www.ea.com/games/ea-sports-fc/fc-27/news"));
        assert!(is_page(
            "https://www.ea.com/fr/games/ea-sports-fc/fc-27/news/"
        ));
        assert!(!is_page(
            "https://www.ea.com/games/apex-legends/apex-legends/news/godzilla-event"
        ));
        assert!(!is_page("https://www.ea.com/games/apex-legends"));
        assert!(!is_page("https://example.com/games/a/b/news"));
        let empty = page(json!({ "items": [], "totalItems": 0 }));
        assert!(answered(&empty));
        assert!(parse(APEX, &empty).is_empty());
        let other = Body {
            text: "<html>no data</html>".into(),
            json: None,
            xml: Default::default(),
        };
        assert!(!answered(&other));
    }
}
