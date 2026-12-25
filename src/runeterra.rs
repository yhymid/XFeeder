//! Legends of Runeterra news from the site's own article API:
//!
//! ```text
//! https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10
//! ```
//!
//! The news page is a JavaScript app with no data in its HTML; it reads
//! this list (`{ "list": [...], "totalCount" }`, newest first; served as
//! `text/plain`). An article's page is `/<locale><url>/`; an article that
//! only points elsewhere (`external_link_option`, e.g. a YouTube post) is
//! linked there, as the site's own page redirects. Categories are the
//! article's category and tags (`Game Updates`, `Patch Notes`, …); YouTube
//! videos also get `Video`.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const ORIGIN: &str = "https://playruneterra.com";

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.scheme() == "https"
            && u.host_str() == Some("playruneterra.com")
            && u.path().trim_end_matches('/') == "/api/articles"
    })
}

/// The API answered with a list (maybe empty).
pub fn answered(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| get(json, "list").is_array())
}

fn http_url(value: &Value) -> Option<&str> {
    let text = js::trimmed_str(value)?;
    let url = url::Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(text)
}

fn video(link: &str) -> bool {
    url::Url::parse(link).ok().is_some_and(|u| {
        matches!(u.host_str(), Some("youtu.be"))
            || (matches!(
                u.host_str(),
                Some("www.youtube.com" | "youtube.com" | "m.youtube.com")
            ) && (u.path() == "/watch" || u.path().starts_with("/shorts/")))
    })
}

fn titles(list: &Value) -> impl Iterator<Item = String> + '_ {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| js::trimmed_str(get(item, "title")).map(str::to_string))
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let query_locale = url::Url::parse(url).ok().and_then(|u| {
        u.query_pairs()
            .find(|(k, _)| k == "locale")
            .map(|(_, v)| v.into_owned())
    });
    let mut entries: Vec<(String, Value)> = get(json, "list")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|article| {
            let uid = js::trimmed_str(get(article, "uid"))?;
            let title = js::collapse_ws(js::trimmed_str(get(article, "title"))?);
            let locale = js::trimmed_str(get(article, "locale"))
                .map(str::to_string)
                .or_else(|| query_locale.clone())
                .unwrap_or_else(|| "en-us".into());
            let external = (get(article, "external_link_option") == &json!(true))
                .then(|| http_url(get(article, "external_link")))
                .flatten();
            let link = match external {
                Some(link) => link.to_string(),
                None => {
                    let page = js::trimmed_str(path(article, &["url", "url"]))?;
                    if !page.starts_with('/') {
                        return None;
                    }
                    format!("{ORIGIN}/{locale}{}/", page.trim_end_matches('/'))
                }
            };
            let date = js::trimmed_str(get(article, "date"))
                .or_else(|| js::trimmed_str(path(article, &["publish_details", "time"])))
                .map(str::to_string);
            let mut categories: Vec<String> = titles(get(article, "category"))
                .chain(titles(get(article, "article_tags")))
                .collect();
            categories.dedup();
            if video(&link) {
                categories.push("Video".into());
            }
            let author = get(article, "author")
                .as_array()
                .and_then(|a| a.first())
                .and_then(|a| {
                    js::trimmed_str(get(a, "title")).or_else(|| js::trimmed_str(get(a, "name")))
                })
                .unwrap_or("Legends of Runeterra");
            let entry = json!({
                "title": title.trim(),
                "link": link,
                "identityKey": format!("runeterra:{uid}"),
                "whole": false,
                "contentSnippet": js::trimmed_str(get(article, "summary")).unwrap_or_default(),
                "isoDate": date,
                "enclosure": http_url(path(article, &["cover_image", "url"])),
                "author": author,
                "guid": uid,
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

    const NEWS: &str = "https://playruneterra.com/api/articles?locale=en-us&offset=0&limit=10";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // The answer of 19.12.2026 (two articles, shortened).
    fn answer() -> Value {
        json!({ "list": [
            { "uid": "d779af12-4875-4231-8b99-9c12b4db5430.en-us", "locale": "en-us",
              "title": "7.12 Patch Notes", "date": "2026-12-01T19:00:00.000Z",
              "publish_details": { "time": "2026-12-01T19:00:00.000Z" },
              "url": { "url": "/news/game-updates/7-12-patch-notes" },
              "external_link_option": false, "external_link": "",
              "summary": "Check out what’s coming in the latest update! Patch 7.12, featuring Lissandra & Vladimir, is live tomorrow.",
              "cover_image": { "url": "https://cmsassets.rgpub.io/sanity/images/dsfx7636/news_live/a914322eefb80451f82d" },
              "category": [{ "title": "Game Updates" }], "article_tags": [{ "title": "Patch Notes" }],
              "author": [] },
            { "uid": "0b5a.en-us", "locale": "en-us", "title": "Vladimir - New Champion Reveal",
              "date": "2026-12-01T17:00:00.000Z",
              "url": { "url": "/news/game-updates/vladimir---new-champion-reveal" },
              "external_link_option": true,
              "external_link": "https://www.youtube.com/post/UgkxI__lEBFbxkKwMO0s5z9GbDfMS-LBNGlS",
              "summary": "", "cover_image": { "url": "https://cmsassets.rgpub.io/sanity/images/x" },
              "category": [{ "title": "Game Updates" }], "article_tags": [], "author": [] },
            { "uid": "1c.en-us", "locale": "en-us", "title": "November Update 2026 | Dev Snapshot",
              "date": "2026-11-14T00:15:00.000Z", "url": { "url": "/news/game-updates/november-update" },
              "external_link_option": true, "external_link": "https://youtu.be/btfTAm6JXqA",
              "category": [{ "title": "Game Updates" }], "author": [] }
        ], "totalCount": 416 })
    }

    #[test]
    fn articles_and_external_posts() {
        let items = parse(NEWS, &body(answer()));
        assert_eq!(items.len(), 3);
        let notes = &items[0];
        assert_eq!(notes["title"], "7.12 Patch Notes");
        assert_eq!(
            notes["link"],
            "https://playruneterra.com/en-us/news/game-updates/7-12-patch-notes/"
        );
        assert_eq!(
            notes["identityKey"],
            "runeterra:d779af12-4875-4231-8b99-9c12b4db5430.en-us"
        );
        assert_eq!(notes["isoDate"], "2026-12-01T19:00:00.000Z");
        assert_eq!(notes["categories"], json!(["Game Updates", "Patch Notes"]));
        assert_eq!(notes["author"], "Legends of Runeterra");
        assert!(
            notes["contentSnippet"]
                .as_str()
                .unwrap()
                .starts_with("Check out")
        );
        // A YouTube post is linked where the site's page redirects; only a
        // video is a `Video`.
        assert_eq!(
            items[1]["link"],
            "https://www.youtube.com/post/UgkxI__lEBFbxkKwMO0s5z9GbDfMS-LBNGlS"
        );
        assert_eq!(items[1]["categories"], json!(["Game Updates"]));
        assert_eq!(items[2]["link"], "https://youtu.be/btfTAm6JXqA");
        assert_eq!(items[2]["categories"], json!(["Game Updates", "Video"]));
        assert!(items[2]["enclosure"].is_null());
    }

    #[test]
    fn only_the_article_list() {
        assert!(is_api(NEWS));
        assert!(is_api("https://playruneterra.com/api/articles"));
        assert!(!is_api("https://playruneterra.com/en-us/news/"));
        assert!(!is_api("https://example.com/api/articles"));
        let empty = body(json!({ "list": [], "totalCount": 0 }));
        assert!(answered(&empty));
        assert!(parse(NEWS, &empty).is_empty());
        assert!(!answered(&body(json!({ "error": "x" }))));
    }
}
