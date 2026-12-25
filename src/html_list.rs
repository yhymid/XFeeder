//! Pages without a feed, read as a list of cards with CSS selectors
//! (`Settings.HtmlLists`).
//!
//! ```json
//! "Settings": { "HtmlLists": {
//!   "https://example.com/news": {
//!     "itemSelector": "article.card",
//!     "titleSelector": "h3",
//!     "linkSelector": "a[href]",
//!     "dateSelector": "time"
//!   }
//! } }
//! ```
//!
//! The longest matching URL prefix wins, as in `Settings.RequestHeaders`.
//! Every element that `itemSelector` finds is one entry: the title is the
//! text of the first `titleSelector` match (an item without one is left
//! out), the link the `href` of the first `linkSelector` match or of the
//! item itself (a card that is one `<a>`), the date the `datetime`
//! attribute or the text of the first `dateSelector` match (else its
//! `data-date` attribute), the picture the
//! first `imageSelector` match (`src`, `data-src` or the first `srcset`
//! address), and the post text the HTML of the first `contentSelector`
//! match (none unless it is set). The link is the entry's identity, so a
//! card that moves or changes its text is not posted again.
//!
//! Only for a URL listed here, and only when the answer is an HTML page;
//! a page whose selectors find nothing goes on to the other parsers, as
//! before. The same list form works for pages that come through Scrapling
//! with `htmlParseOptions` (`scrapling.rs`); this one is for plain requests.

use std::cell::OnceCell;

use scraper::{ElementRef, Html, Selector};
use serde_json::{Map, Value, json};

use crate::diag::sanitize_url;

/// At most this many entries from one page.
const MAX_ITEMS: usize = 100;

const KEYS: [&str; 7] = [
    "itemSelector",
    "titleSelector",
    "linkSelector",
    "dateSelector",
    "imageSelector",
    "contentSelector",
    "maxItems",
];

/// The `Settings.HtmlLists` options for `url`: the longest matching prefix.
pub fn options(root: &Value, url: &str) -> Option<Map<String, Value>> {
    let lists = root
        .get("Settings")
        .and_then(|s| s.get("HtmlLists"))
        .and_then(Value::as_object)?;
    lists
        .iter()
        .filter(|(prefix, _)| !prefix.is_empty() && url.starts_with(prefix.as_str()))
        .max_by_key(|(prefix, _)| prefix.len())
        .and_then(|(_, options)| options.as_object().cloned())
}

/// Config warnings for `Settings.HtmlLists`.
pub fn problems(root: &Value) -> Vec<String> {
    let Some(raw) = root.get("Settings").and_then(|s| s.get("HtmlLists")) else {
        return Vec::new();
    };
    let Some(lists) = raw.as_object() else {
        return vec!["Settings.HtmlLists must be an object of URL prefixes.".into()];
    };
    let mut problems = Vec::new();
    for (prefix, options) in lists {
        let label = sanitize_url(prefix);
        if !(prefix.starts_with("https://") || prefix.starts_with("http://")) {
            problems.push(format!(
                "Settings.HtmlLists: \"{label}\" is not an http(s) URL prefix."
            ));
        }
        let Some(options) = options.as_object() else {
            problems.push(format!(
                "Settings.HtmlLists[\"{label}\"] must be an object of selectors."
            ));
            continue;
        };
        if !options.get("itemSelector").is_some_and(Value::is_string) {
            problems.push(format!(
                "Settings.HtmlLists[\"{label}\"] needs an itemSelector."
            ));
        }
        for (key, value) in options {
            if !KEYS.contains(&key.as_str()) {
                problems.push(format!(
                    "Settings.HtmlLists[\"{label}\"]: \"{}\" is ignored.",
                    crate::diag::sanitize_text(key)
                ));
            } else if key == "maxItems" {
                if !value
                    .as_u64()
                    .is_some_and(|n| (1..=MAX_ITEMS as u64).contains(&n))
                {
                    problems.push(format!(
                        "Settings.HtmlLists[\"{label}\"].maxItems must be 1 to {MAX_ITEMS}."
                    ));
                }
            } else if !value.as_str().is_some_and(|s| Selector::parse(s).is_ok()) {
                problems.push(format!(
                    "Settings.HtmlLists[\"{label}\"].{key} is not a CSS selector."
                ));
            }
        }
    }
    problems
}

fn text(el: &ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn first<'a>(item: &ElementRef<'a>, selector: &Selector) -> Option<ElementRef<'a>> {
    item.select(selector).next()
}

/// The picture of an `<img>` (or `<source>`): `src`, `data-src`, or the
/// first address of `srcset`; not an inline `data:` image.
pub(crate) fn image(el: &ElementRef<'_>) -> Option<String> {
    let value = el.value();
    value
        .attr("src")
        .or_else(|| value.attr("data-src"))
        .or_else(|| {
            value
                .attr("srcset")
                .and_then(|set| set.split(',').next())
                .and_then(|first| first.split_whitespace().next())
        })
        .map(str::trim)
        .filter(|src| !src.is_empty() && !src.starts_with("data:"))
        .map(str::to_string)
}

/// Entries of one page; empty when the page is a block page, too deep to
/// parse safely, or the selectors find nothing.
pub fn parse(html: &str, options: &Map<String, Value>) -> Vec<Value> {
    if crate::parsers::is_blocked_page(html, 200, &Map::new())
        || crate::parsers::html_too_deep(html)
    {
        return Vec::new();
    }
    let selector = |key: &str, fallback: Option<&str>| -> Option<Option<Selector>> {
        match options.get(key).and_then(Value::as_str).or(fallback) {
            None => Some(None),
            Some(text) => Selector::parse(text).ok().map(Some),
        }
    };
    let (
        Some(Some(item_sel)),
        Some(Some(title_sel)),
        Some(Some(link_sel)),
        Some(Some(date_sel)),
        Some(Some(image_sel)),
        Some(content_sel),
    ) = (
        selector("itemSelector", None),
        selector("titleSelector", Some("h1, h2, h3, h4, .title")),
        selector("linkSelector", Some("a[href]")),
        selector("dateSelector", Some("time")),
        selector("imageSelector", Some("img")),
        selector("contentSelector", None),
    )
    else {
        return Vec::new();
    };
    let max = options
        .get("maxItems")
        .and_then(Value::as_u64)
        .map_or(MAX_ITEMS, |n| (n as usize).clamp(1, MAX_ITEMS));
    let doc = Html::parse_document(html);
    let now = OnceCell::new();
    let mut items = Vec::new();
    for item in doc.select(&item_sel) {
        if items.len() >= max {
            break;
        }
        let Some(title) = first(&item, &title_sel)
            .map(|el| text(&el))
            .filter(|t| !t.is_empty())
        else {
            continue;
        };
        let link = first(&item, &link_sel)
            .and_then(|el| el.value().attr("href"))
            .or_else(|| item.value().attr("href"))
            .map(str::trim)
            .filter(|href| !href.is_empty() && !href.starts_with('#'))
            .map(str::to_string);
        let date = first(&item, &date_sel)
            .and_then(|el| {
                let written = el
                    .value()
                    .attr("datetime")
                    .map(str::to_string)
                    .unwrap_or_else(|| text(&el));
                crate::text::parse_date_str(&written).or_else(|| {
                    // "Last updated: 3 days ago" with the date in `data-date`
                    // (Call of Duty patch notes).
                    crate::text::parse_date_str(el.value().attr("data-date")?)
                })
            })
            .map(crate::text::iso)
            .unwrap_or_else(|| now.get_or_init(crate::text::now_iso).clone());
        let picture = first(&item, &image_sel).and_then(|el| image(&el));
        let body = content_sel
            .as_ref()
            .and_then(|sel| first(&item, sel))
            .map(|el| el.inner_html());
        let mut entry = json!({
            "title": title,
            "link": link,
            "contentSnippet": body.as_deref().map(|b| crate::parsers::snippet(b, 500)).unwrap_or_default(),
            "isoDate": date,
            "enclosure": picture,
            "guid": link.clone().unwrap_or_else(|| title.clone()),
            "categories": [],
        });
        if let Some(body) = &body {
            let text = crate::parsers::rich(body);
            if !text.is_empty() {
                entry["contentText"] = json!(text);
            }
        }
        items.push(entry);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(value: Value) -> Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    const PAGE: &str = r#"<!doctype html><html><body>
        <nav><a href="/news">News</a></nav>
        <a class="card" href="/news/grok-4-7"><img srcset="/a.jpg 1x, /a2.jpg 2x" alt="">
          <span class="tag">Product</span><h3>Introducing  Grok 4.7</h3><time>Sep 21, 2026</time></a>
        <a class="card" href="/news/partners"><h3>Partner Network</h3>
          <time datetime="2026-10-22T09:30:00Z">Oct 22</time></a>
        <a class="card" href="/news/untitled"><time>Oct 1, 2026</time></a>
        <div class="card"><h3>No link, no date</h3><div class="body"><p>Hello <b>world</b></p></div></div>
      </body></html>"#;

    #[test]
    fn a_date_in_data_date_when_the_text_is_none() {
        let page = r#"<html><body>
            <div class="card"><a href="/pn/s1"><span class="t">Season 1</span></a>
              <div class="when" data-date="December 02, 2026">Last updated: <span>…</span></div></div>
            <div class="card"><a href="/pn/s0"><span class="t">Season 0</span></a>
              <div class="when" data-date="December 02, 2026">November 02, 2026</div></div>
        </body></html>"#;
        let items = parse(
            page,
            &opts(
                json!({ "itemSelector": ".card", "titleSelector": ".t", "dateSelector": ".when" }),
            ),
        );
        assert_eq!(items[0]["isoDate"], "2026-12-02T00:00:00.000Z");
        // A date in the text wins, as before.
        assert_eq!(items[1]["isoDate"], "2026-11-02T00:00:00.000Z");
    }

    #[test]
    fn cards_become_entries() {
        let items = parse(
            PAGE,
            &opts(json!({ "itemSelector": ".card", "contentSelector": ".body" })),
        );
        let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
        // The card without a title is left out.
        assert_eq!(
            titles,
            [
                "Introducing Grok 4.7",
                "Partner Network",
                "No link, no date"
            ]
        );
        // A card that is one <a>: its own href; srcset's first address.
        assert_eq!(items[0]["link"], "/news/grok-4-7");
        assert_eq!(items[0]["enclosure"], "/a.jpg");
        assert_eq!(items[0]["isoDate"], "2026-09-21T00:00:00.000Z");
        assert_eq!(items[1]["isoDate"], "2026-10-22T09:30:00.000Z");
        // No link: the title is the guid; no date: the check time.
        assert_eq!(items[2]["link"], Value::Null);
        assert_eq!(items[2]["guid"], "No link, no date");
        assert!(items[2]["isoDate"].is_string());
        assert_eq!(items[2]["contentSnippet"], "Hello world");
        assert_eq!(items[2]["contentText"], "Hello world");
        assert_eq!(items[0]["contentSnippet"], "");
        assert!(items[0].get("contentText").is_none());
    }

    #[test]
    fn settings_by_longest_prefix_and_their_problems() {
        let root = json!({ "Settings": { "HtmlLists": {
            "https://a.example/": { "itemSelector": "li" },
            "https://a.example/news": { "itemSelector": ".card", "maxItems": 2 },
            "ftp://b": { "itemSelector": "[[", "bogus": 1, "maxItems": 0 },
            "https://c.example/": { "titleSelector": "h2" },
        } } });
        let found = options(&root, "https://a.example/news?page=1").unwrap();
        assert_eq!(found["itemSelector"], ".card");
        assert_eq!(
            options(&root, "https://a.example/blog").unwrap()["itemSelector"],
            "li"
        );
        assert!(options(&root, "https://other.example/").is_none());
        let items = parse(PAGE, &found);
        assert_eq!(items.len(), 2);
        let problems = problems(&root);
        for expected in [
            "\"ftp://b/\" is not an http(s) URL prefix",
            "itemSelector is not a CSS selector",
            "\"bogus\" is ignored",
            "maxItems must be 1 to 100",
            "\"https://c.example/\"] needs an itemSelector",
        ] {
            assert!(
                problems.iter().any(|p| p.contains(expected)),
                "{expected}: {problems:?}"
            );
        }
        assert!(super::problems(&json!({})).is_empty());
    }

    #[test]
    fn block_pages_and_bad_selectors_give_nothing() {
        let challenge = "<html><head><title>Just a moment...</title></head><body>Checking your browser</body></html>";
        assert!(parse(challenge, &opts(json!({ "itemSelector": "body" }))).is_empty());
        assert!(parse(PAGE, &opts(json!({ "itemSelector": "[[" }))).is_empty());
        assert!(parse(PAGE, &opts(json!({}))).is_empty());
    }
}
