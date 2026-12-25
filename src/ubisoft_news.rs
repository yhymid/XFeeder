//! Ubisoft game news pages (Rainbow Six Siege, …):
//!
//! ```text
//! https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates
//! ```
//!
//! Ubisoft has no RSS. The page is rendered on the server with its state
//! in `window.__PRELOADED_STATE__`: `Updates.highlight` (the featured
//! article) and `Updates.feed.items` (the newest six) with `id`, `title`,
//! `abstract`, `date` (JavaScript's `Date` text, "Fri Dec 18 2026 18:30:00
//! GMT+0000 (Coordinated Universal Time)"), `categories`, `thumbnail.url`
//! and `button.buttonUrl` (`/<id>/<slug>` under the news page). Checked on
//! 19.12.2026.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const MARKER: &str = "window.__PRELOADED_STATE__";

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        let p = u.path().trim_end_matches('/');
        u.scheme() == "https"
            && u.host_str() == Some("www.ubisoft.com")
            && p.ends_with("/news-updates")
            && p.split('/').nth(2) == Some("game")
    })
}

/// The `Updates` part of the page state.
fn updates(body: &Body) -> Option<Value> {
    let at = body.text.find(MARKER)? + MARKER.len();
    let rest = body.text[at..].trim_start().strip_prefix('=')?;
    // One JSON value; whatever script follows it is not read.
    let mut state = serde_json::Deserializer::from_str(rest).into_iter::<Value>();
    let mut state = state.next()?.ok()?;
    let updates = state.get_mut("Updates")?.take();
    path(&updates, &["feed", "items"])
        .is_array()
        .then_some(updates)
}

/// The page holds the news list (maybe empty).
pub fn answered(body: &Body) -> bool {
    updates(body).is_some()
}

/// "Fri Dec 18 2026 18:30:00 GMT+0000 (Coordinated Universal Time)".
fn js_date(text: &str) -> Option<String> {
    let text = text.split(" (").next()?.trim();
    let date = chrono::DateTime::parse_from_str(text, "%a %b %d %Y %H:%M:%S GMT%z")
        .or_else(|_| chrono::DateTime::parse_from_rfc3339(text))
        .ok()?;
    Some(
        date.with_timezone(&chrono::Utc)
            .format("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string(),
    )
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) {
        return Vec::new();
    }
    let Some(page) = url::Url::parse(url).ok() else {
        return Vec::new();
    };
    let base = format!(
        "https://www.ubisoft.com{}",
        page.path().trim_end_matches('/')
    );
    let Some(updates) = updates(body) else {
        return Vec::new();
    };
    let mut seen = std::collections::HashSet::new();
    let mut entries: Vec<(String, Value)> = std::iter::once(get(&updates, "highlight"))
        .chain(
            path(&updates, &["feed", "items"])
                .as_array()
                .into_iter()
                .flatten(),
        )
        .filter_map(|item| {
            let id = js::trimmed_str(get(item, "id"))?;
            let title = js::collapse_ws(js::trimmed_str(get(item, "title"))?);
            if !seen.insert(id.to_string()) {
                return None;
            }
            let target = js::trimmed_str(path(item, &["button", "buttonUrl"]))?;
            let link = if target.starts_with("https://") {
                target.to_string()
            } else if target.starts_with('/') {
                format!("{base}{target}")
            } else {
                return None;
            };
            let date = js::trimmed_str(get(item, "date")).and_then(js_date);
            let categories: Vec<String> = get(item, "categories")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|c| js::trimmed_str(c).map(str::to_string))
                .collect();
            let entry = json!({
                "title": title.trim(),
                "link": link,
                "identityKey": format!("ubisoft:{id}"),
                "whole": false,
                "contentSnippet": crate::parsers::snippet(
                    js::trimmed_str(get(item, "abstract")).unwrap_or_default(), 500),
                "isoDate": date,
                "enclosure": js::trimmed_str(path(item, &["thumbnail", "url"]))
                    .filter(|src| src.starts_with("https://")),
                "author": "Ubisoft",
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

    const SIEGE: &str = "https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates";

    fn page(updates: Value) -> Body {
        let state = json!({ "language": { "locale": "en-us" }, "Updates": updates });
        Body {
            text: format!(
                "<html><script>window.__PRELOADED_STATE__ = {state};window.__OTHER__ = {{}};</script></html>"
            ),
            json: None,
            xml: Default::default(),
        }
    }

    // The page of 19.12.2026 (shortened).
    fn siege() -> Value {
        json!({
            "highlight": { "id": "4PteOtn82gTSOQKGvlvaTR", "title": "Y11S4 Patch Notes Addendum",
                "abstract": "Changes to the Y11S4 patch.", "date": "Thu Dec 17 2026 09:00:00 GMT+0000 (Coordinated Universal Time)",
                "thumbnail": { "url": "https://staticctf.ubisoft.com/J3yJ/addendum.jpg" },
                "button": { "buttonUrl": "/4PteOtn82gTSOQKGvlvaTR/y11s4-patch-notes-addendum", "buttonType": "internal" } },
            "feed": { "items": [
                { "id": "1nbdKLg2LMwkBmEtiWcQMr", "title": "Y11S4.1 PATCH NOTES",
                  "abstract": "See the upcoming changes to Rainbow Six Siege with the release of Y11S4.1!",
                  "date": "Tue Dec 15 2026 10:30:00 GMT+0000 (Coordinated Universal Time)",
                  "categories": ["community"],
                  "thumbnail": { "url": "https://staticctf.ubisoft.com/J3yJ/patch.jpg" },
                  "button": { "buttonUrl": "/1nbdKLg2LMwkBmEtiWcQMr/y11s41-patch-notes", "buttonType": "internal" } },
                { "id": "4PteOtn82gTSOQKGvlvaTR", "title": "Y11S4 Patch Notes Addendum",
                  "button": { "buttonUrl": "/4PteOtn82gTSOQKGvlvaTR/y11s4-patch-notes-addendum" } },
                { "id": "2CAC86lOMeOrA5ukFFWErW", "title": "Rainbow Six Siege Year 11 Retrospective",
                  "date": "Fri Dec 18 2026 18:30:00 GMT+0000 (Coordinated Universal Time)", "categories": null,
                  "button": { "buttonUrl": "/2CAC86lOMeOrA5ukFFWErW/rainbow-six-siege-year-11-retrospective" } }
            ], "itemsCount": 1321 } })
    }

    #[test]
    fn highlight_and_feed_by_date() {
        let items = parse(SIEGE, &page(siege()));
        assert_eq!(items.len(), 3, "the highlight is not repeated");
        assert_eq!(items[0]["title"], "Rainbow Six Siege Year 11 Retrospective");
        assert_eq!(items[0]["isoDate"], "2026-12-18T18:30:00.000Z");
        assert_eq!(items[1]["title"], "Y11S4 Patch Notes Addendum");
        let notes = &items[2];
        assert_eq!(
            notes["link"],
            "https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates/1nbdKLg2LMwkBmEtiWcQMr/y11s41-patch-notes"
        );
        assert_eq!(notes["identityKey"], "ubisoft:1nbdKLg2LMwkBmEtiWcQMr");
        assert_eq!(notes["isoDate"], "2026-12-15T10:30:00.000Z");
        assert_eq!(notes["categories"], json!(["community"]));
        assert_eq!(
            notes["enclosure"],
            "https://staticctf.ubisoft.com/J3yJ/patch.jpg"
        );
    }

    #[test]
    fn only_news_pages() {
        assert!(is_page(SIEGE));
        assert!(is_page(
            "https://www.ubisoft.com/en-gb/game/the-division/the-division-2/news-updates/"
        ));
        assert!(!is_page(
            "https://www.ubisoft.com/en-us/game/rainbow-six/siege/news-updates/1nbd/y11s41-patch-notes"
        ));
        assert!(!is_page(
            "https://www.ubisoft.com/en-us/game/rainbow-six/siege"
        ));
        let empty = page(json!({ "feed": { "items": [] } }));
        assert!(answered(&empty));
        assert!(parse(SIEGE, &empty).is_empty());
        let none = Body {
            text: "<html></html>".into(),
            json: None,
            xml: Default::default(),
        };
        assert!(!answered(&none));
        assert_eq!(
            js_date("Tue Dec 01 2026 17:08:00 GMT+0000 (Coordinated Universal Time)").as_deref(),
            Some("2026-12-01T17:08:00.000Z")
        );
    }
}
