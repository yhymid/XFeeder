//! Overwatch patch notes from the official patch-notes pages.
//!
//! ```text
//! https://overwatch.blizzard.com/en-us/news/patch-notes/
//! https://overwatch.blizzard.com/en-us/news/patch-notes/live/2026/12/
//! ```
//!
//! Blizzard's news API (read by `blizzard.rs`) has news only; the patch
//! notes are one page per month. Each patch is a block holding its day
//! ("December 17, 2026"), an `<h3>` title ("Overwatch Retail Patch Notes –
//! December 17, 2026"), the notes (`<h4>` sections, `<h5>` heroes, lists)
//! and a "Top of post" link to `#patch-2026-12-17`. Two patches on one day
//! (a technical test and a retail patch on 17.12.2026) share that anchor,
//! so an entry is identified by the day and the title. The page is edited
//! in place: a changed patch keeps its id and is not posted again.
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};

use crate::parsers::Body;

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("overwatch.blizzard.com") && u.path().contains("/news/patch-notes")
    })
}

fn text(el: &ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn slug(text: &str) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(12)
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

static ANCHOR_DAY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#patch-([0-9]{4}-[0-9]{2}-[0-9]{2})").unwrap());

/// What kind of notes, when the title says it (in English).
fn kind(title: &str) -> Option<&'static str> {
    let lower = title.to_lowercase();
    if lower.contains("experimental") {
        Some("Experimental")
    } else if lower.contains("technical test") {
        Some("Technical test")
    } else if lower.contains("retail") {
        Some("Retail")
    } else {
        None
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) {
        return Vec::new();
    }
    static H3: LazyLock<Selector> = LazyLock::new(|| Selector::parse("h3").unwrap());
    // (An `<a>` until December 2026, then a `<blz-button>` in a `<div>`.)
    static TOP: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("[href^='#patch-']").unwrap());
    if crate::parsers::html_too_deep(&body.text) {
        return Vec::new();
    }
    let doc = Html::parse_document(&body.text);
    let page = url.split(['?', '#']).next().unwrap_or(url);
    let mut out = Vec::new();
    for title_el in doc.select(&H3) {
        let Some(block) = title_el.parent().and_then(ElementRef::wrap) else {
            continue;
        };
        let title = text(&title_el);
        if title.is_empty() {
            continue;
        }
        let anchor = block
            .select(&TOP)
            .next()
            .and_then(|a| a.value().attr("href"))
            .map(str::to_string);
        // The day before the title; the anchor's day if there is none.
        let mut day = None;
        let mut html = String::new();
        let mut before_title = true;
        for child in block.children().filter_map(ElementRef::wrap) {
            if child.id() == title_el.id() {
                before_title = false;
                continue;
            }
            if before_title {
                if day.is_none() {
                    day = crate::text::parse_date_str(&text(&child));
                }
                continue;
            }
            // The "Top of post" link is not part of the notes.
            let leads_up = || TOP.matches(&child) || child.select(&TOP).next().is_some();
            if !(text(&child).chars().count() <= 40 && leads_up()) {
                html.push_str(&child.html());
            }
        }
        let day = day.or_else(|| {
            let found = anchor.as_deref().and_then(|a| ANCHOR_DAY.captures(a))?;
            crate::text::parse_date_str(&found[1])
        });
        // Not a patch block: an h3 elsewhere on the page.
        if day.is_none() && anchor.is_none() {
            continue;
        }
        let categories: Vec<&str> = ["Patch notes"].into_iter().chain(kind(&title)).collect();
        let iso = day.map(crate::text::iso);
        let day_key = iso
            .as_deref()
            .map_or_else(|| "undated".to_string(), |d| d[..10].to_string());
        let link = match &anchor {
            Some(anchor) => format!("{page}{anchor}"),
            None => page.to_string(),
        };
        out.push(json!({
            "title": title,
            "link": link,
            "identityKey": format!("overwatch:{day_key}:{}", slug(&title)),
            "contentSnippet": crate::parsers::snippet(&html, 500),
            "contentText": crate::parsers::rich(&html),
            "isoDate": iso,
            "author": "Overwatch",
            "guid": link,
            "categories": categories,
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://overwatch.blizzard.com/en-us/news/patch-notes/live/2026/12/";

    fn body(html: &str) -> Body {
        Body {
            text: html.to_string(),
            json: None,
            xml: Default::default(),
        }
    }

    // The layout of the December 2026 page as read on 18.12.2026.
    fn page() -> String {
        let patch = |day: &str, anchor: &str, title: &str, notes: &str| {
            format!(
                "<div class=\"PatchNotes-patch\"><div class=\"PatchNotes-date\">{day}</div>\
                 <h3 class=\"PatchNotes-patchTitle\">{title}</h3>{notes}\
                 <a class=\"PatchNotes-top\" href=\"#patch-{anchor}\">Top of post<span><img src=\"/up.svg\"></span></a></div>"
            )
        };
        [
            "<html><body><header><h3>Overwatch</h3></header><main><h1>Patch Notes</h1>",
            "<div class=\"PatchNotes-live\"><h3>Live Patch Notes</h3><p>These patch notes represent general changes.</p></div>",
            &patch("December 17, 2026", "2026-12-17", "Technical Test Notes – December 17, 2026",
                "<div><h4>About this Technical Test</h4><p>Hello, Heroes! We'd like your help testing.</p></div>"),
            &patch("December 17, 2026", "2026-12-17", "Overwatch Retail Patch Notes – December 17, 2026",
                "<div><h4>Bug Fix Update</h4><p>This is a bug fix update.</p></div><div><h4>Bug Fixes</h4><ul><li>Fixed missing images.</li></ul></div>"),
            &patch("December 11, 2026", "2026-12-11", "Overwatch Retail Patch Notes – December 11, 2026",
                "<div><h4>Bug Fixes</h4><ul><li>Fixed Roughhouse.</li></ul></div>"),
            "</main><footer><h3>Blizzard</h3></footer></body></html>",
        ]
        .concat()
    }

    #[test]
    fn one_entry_per_patch_block() {
        let items = parse(PAGE, &body(&page()));
        assert_eq!(items.len(), 3, "{items:#?}");
        assert_eq!(
            items[0]["title"],
            "Technical Test Notes – December 17, 2026"
        );
        assert_eq!(
            items[0]["categories"],
            json!(["Patch notes", "Technical test"])
        );
        assert_eq!(
            items[1]["title"],
            "Overwatch Retail Patch Notes – December 17, 2026"
        );
        assert_eq!(items[1]["categories"], json!(["Patch notes", "Retail"]));
        assert_eq!(items[1]["isoDate"], "2026-12-17T00:00:00.000Z");
        assert_eq!(
            items[1]["link"],
            "https://overwatch.blizzard.com/en-us/news/patch-notes/live/2026/12/#patch-2026-12-17"
        );
        // Same day and anchor, different titles: different ids.
        assert_ne!(items[0]["identityKey"], items[1]["identityKey"]);
        assert_eq!(
            items[1]["identityKey"],
            "overwatch:2026-12-17:overwatch-retail-patch-notes-december-17-2026"
        );
        let text = items[1]["contentText"].as_str().unwrap();
        assert!(
            text.contains("Bug Fix Update") && text.contains("Fixed missing images"),
            "{text}"
        );
        assert!(!text.contains("Top of post"), "{text}");
        assert!(!text.contains("December 17, 2026\n"), "{text}");
        assert_eq!(items[2]["isoDate"], "2026-12-11T00:00:00.000Z");
    }

    // As read on 23.12.2026.
    #[test]
    fn the_button_to_the_top_is_no_note() {
        let html = "<div class=\"PatchNotes-patch PatchNotes-live\"><div class=\"anchor\" id=\"patch-2026-12-23\"></div><div class=\"PatchNotes-labels\"><div class=\"PatchNotes-date\">December 23, 2026</div></div><h3 class=\"PatchNotes-patchTitle\">Overwatch Retail Patch Notes – December 8, 2026 – Addendum</h3><div class=\"PatchNotes-section\"><h4>Illari</h4><ul><li>Minimum damage decreased from 25 to 15.</li></ul></div><div class=\"PatchNotesTop\"><blz-button class=\"PatchNotesTop-link\" href=\"#patch-2026-12-23\" size=\"large\">Top of post<blz-icon icon=\"arrow-up\"></blz-icon></blz-button></div></div>";
        let items = parse(PAGE, &body(html));
        assert_eq!(
            items[0]["contentText"],
            "**Illari**\n• Minimum damage decreased from 25 to 15."
        );
        assert_eq!(items[0]["link"], format!("{PAGE}#patch-2026-12-23"));
        assert_eq!(items[0]["isoDate"], "2026-12-23T00:00:00.000Z");
        assert_eq!(
            items[0]["identityKey"],
            "overwatch:2026-12-23:overwatch-retail-patch-notes-december-8-2026-addendum"
        );
    }

    // The Polish page of 25.12.2026.
    #[test]
    fn the_kind_is_said_once() {
        let html = "<div class=\"PatchNotes-patch\"><div class=\"anchor\" id=\"patch-2026-12-18\"></div><h3 class=\"PatchNotes-patchTitle\">Aktualizacja Overwatch – 18.12.2026</h3><p>Zmiany bohaterów.</p><a href=\"#patch-2026-12-18\">Na górę</a></div>";
        let page = PAGE.replace("en-us", "pl-pl");
        let items = parse(&page, &body(html));
        assert_eq!(items[0]["title"], "Aktualizacja Overwatch – 18.12.2026");
        assert_eq!(items[0]["isoDate"], "2026-12-18T00:00:00.000Z");
        assert_eq!(items[0]["categories"], json!(["Patch notes"]));
    }

    #[test]
    fn the_anchor_dates_a_block_without_a_day_and_other_pages_are_not_read() {
        let html = "<div><h3>Overwatch Retail Patch Notes – December 3, 2026</h3><p>Hotfix.</p><a href=\"#patch-2026-12-03\">Top of post</a></div>";
        let items = parse(PAGE, &body(html));
        assert_eq!(items[0]["isoDate"], "2026-12-03T00:00:00.000Z");
        assert!(is_page(
            "https://overwatch.blizzard.com/en-us/news/patch-notes/"
        ));
        assert!(!is_page("https://overwatch.blizzard.com/en-us/news/"));
        assert!(parse("https://example.com/news/patch-notes/", &body(&page())).is_empty());
    }
}
