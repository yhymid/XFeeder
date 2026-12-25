//! Blizzard news (World of Warcraft, Diablo II/III/IV/Immortal, StarCraft II,
//! Heroes of the Storm, Overwatch news).
//!
//! Blizzard has no RSS (`news.blizzard.com/en-us/rss` is 404). Its news site
//! reads one JSON API per game, chosen by the game's `cxpProductId`:
//!
//! ```text
//! https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt795c314400d7ded9
//! ```
//!
//! Entries are `feed.contentItems[].properties`, newest first (24 per
//! answer). `newsId` identifies an article: `lastUpdated`, the only date,
//! moves on every edit and the slug in `newsUrl` can change with the title.
//! One product id per request (with two, the API answers only the first);
//! the Diablo III feed also lists Diablo IV articles, so entries of another
//! product than the one asked for are dropped. `category` is unreliable, so
//! the categories are the game (`cxpProduct.title`) and that category;
//! `Filters` on the title (`/patch notes/i`) keep only patch notes.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("news.blizzard.com") && u.path().ends_with("/api/news/blizzard")
    })
}

/// Product ids the URL asks for (`feedCxpProductIds[]`).
fn products(url: &str) -> Vec<String> {
    url::Url::parse(url)
        .map(|u| {
            u.query_pairs()
                .filter(|(k, _)| k == "feedCxpProductIds[]" || k == "feedCxpProductIds")
                .map(|(_, v)| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .collect()
        })
        .unwrap_or_default()
}

/// An image address as the API gives it, made absolute (`//host/…`).
fn absolute(image: &str) -> String {
    if let Some(rest) = image.strip_prefix("//") {
        format!("https://{rest}")
    } else {
        image.to_string()
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let wanted = products(url);
    path(json, &["feed", "contentItems"])
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            let props = get(item, "properties");
            let id = js::to_string_or_empty(get(props, "newsId"));
            let title = js::trimmed_str(get(props, "title"))?;
            if id.trim().is_empty() {
                return None;
            }
            let product = js::to_string_or_empty(js::or(&[
                get(props, "cxpProductId"),
                path(props, &["cxpProduct", "cxpProductId"]),
            ]));
            if !wanted.is_empty() && !product.is_empty() && !wanted.contains(&product) {
                return None;
            }
            let link = js::trimmed_str(get(props, "newsUrl"))
                .map(str::to_string)
                .or_else(|| {
                    js::trimmed_str(get(props, "newsPath"))
                        .map(|p| format!("https://news.blizzard.com{p}"))
                })?;
            let image = js::trimmed_str(path(props, &["staticAsset", "imageUrl"]))
                .or_else(|| js::trimmed_str(path(props, &["staticTextlessAsset", "imageUrl"])))
                .map(absolute);
            let summary = js::to_string_or_empty(get(props, "summary"));
            let categories: Vec<String> = [
                path(props, &["cxpProduct", "title"]),
                get(props, "category"),
            ]
            .into_iter()
            .filter_map(js::trimmed_str)
            // (The Polish "Zapowiedź" ends with an invisible mark.)
            .map(|name| name.trim_matches(['\u{200e}', '\u{200f}', ' ']).to_string())
            .collect();
            Some(json!({
                "title": title,
                "link": link,
                "identityKey": format!("blizzard:{}", id.trim()),
                "whole": false,
                "contentSnippet": crate::parsers::snippet(&summary, 500),
                "contentText": crate::parsers::rich(&summary),
                "isoDate": get(props, "lastUpdated"),
                "enclosure": image,
                "author": js::trimmed_str(get(props, "author")),
                "guid": link,
                "categories": categories,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const D3: &str = "https://news.blizzard.com/en-us/api/news/blizzard?feedCxpProductIds%5B%5D=blt2031aef34200656d";

    fn body(items: Value) -> Body {
        let json = json!({ "layoutId": "x", "feed": { "contentItems": items, "pagination": {} } });
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    fn item(id: u64, title: &str, product: &str, game: &str) -> Value {
        json!({ "contentId": "blt1", "contentType": "blogs", "properties": {
            "title": title, "cxpProductId": product,
            "cxpProduct": { "cxpProductId": product, "title": game },
            "summary": "Season <b>events</b> & fixes.", "category": "Patch Notes",
            "staticAsset": { "imageUrl": "//bnetcmsus-a.akamaihd.net/cms/blog_thumbnail/x.png" },
            "lastUpdated": "2026-12-17T18:00:00Z", "author": "Blizzard Entertainment",
            "newsUrl": format!("https://news.blizzard.com/en-us/article/{id}/slug"),
            "newsPath": format!("/en-us/article/{id}/slug"), "newsId": id } })
    }

    #[test]
    fn reads_articles_of_the_product_asked_for() {
        let items = parse(
            D3,
            &body(json!([
                item(
                    24_322_001,
                    "Diablo III Patch 2.7.9",
                    "blt2031aef34200656d",
                    "Diablo III"
                ),
                // The Diablo III feed mixes in Diablo IV articles.
                item(
                    24_322_563,
                    "Brave the Midwinter Blight",
                    "blt795c314400d7ded9",
                    "Diablo IV"
                ),
            ])),
        );
        assert_eq!(items.len(), 1);
        let entry = &items[0];
        assert_eq!(entry["title"], json!("Diablo III Patch 2.7.9"));
        assert_eq!(entry["identityKey"], json!("blizzard:24322001"));
        assert_eq!(
            entry["link"],
            json!("https://news.blizzard.com/en-us/article/24322001/slug")
        );
        assert_eq!(
            entry["enclosure"],
            json!("https://bnetcmsus-a.akamaihd.net/cms/blog_thumbnail/x.png")
        );
        assert_eq!(entry["isoDate"], json!("2026-12-17T18:00:00Z"));
        assert_eq!(entry["categories"], json!(["Diablo III", "Patch Notes"]));
        let mut polish = item(1, "Sezon 41", "blt2031aef34200656d", "Diablo III");
        polish["properties"]["category"] = json!("Zapowiedź\u{200e}");
        let polish = &parse(D3, &body(json!([polish])))[0];
        assert_eq!(polish["categories"], json!(["Diablo III", "Zapowiedź"]));
        assert_eq!(entry["contentSnippet"], json!("Season events & fixes."));
    }

    #[test]
    fn only_its_own_api() {
        assert!(is_api(D3));
        assert!(!is_api("https://news.blizzard.com/en-us/"));
        assert!(!is_api("https://example.com/en-us/api/news/blizzard"));
        let page = Body {
            text: "{}".into(),
            json: Some(json!({})),
            xml: Default::default(),
        };
        assert!(parse(D3, &page).is_empty());
        assert!(parse("https://example.com/feed.json", &body(json!([]))).is_empty());
    }
}
