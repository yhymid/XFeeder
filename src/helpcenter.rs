//! Release notes kept as one long help-center article (OpenAI's Intercom
//! help center): ChatGPT release notes and model release notes.
//!
//! ```text
//! https://help.openai.com/en/articles/6825453-chatgpt-release-notes
//! https://help.openai.com/en/articles/9624314-model-release-notes
//! ```
//!
//! The article has no feed (its `.rss` is the same HTML) and no link per
//! note. Its body is a run of blocks: an `<h1>` with a day ("December 14,
//! 2026", sometimes in `<b>`), then one `<h2>` title per note of that day,
//! each followed by its paragraphs and lists. Each `<h2>` becomes an entry
//! (a day without one is one entry), dated by its day, with an id made from
//! the article, the day and the title. The page lists the newest first; the
//! newest 30 notes are read. (Claude's release notes moved to
//! `claude.com/changelog`, which has an RSS feed of its own.)
use std::sync::LazyLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};

use crate::parsers::Body;

const KEEP: usize = 30;

static ARTICLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^/[a-z-]+/articles/([0-9]+)-[^/]*release-notes").unwrap());

/// The article id of a release-notes article on help.openai.com.
fn article(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    if u.host_str() != Some("help.openai.com") {
        return None;
    }
    ARTICLE.captures(u.path()).map(|c| c[1].to_string())
}

pub fn is_page(url: &str) -> bool {
    article(url).is_some()
}

/// Blocks of the body, in order: headings and the top-level text blocks.
fn blocks(doc: &Html) -> Vec<ElementRef<'_>> {
    static BLOCKS: LazyLock<Selector> =
        LazyLock::new(|| Selector::parse("h1, h2, h3, p, ul, ol, pre, table, blockquote").unwrap());
    doc.select(&BLOCKS)
        .filter(|el| {
            // A paragraph inside a list item is part of the list.
            !el.ancestors().filter_map(ElementRef::wrap).any(|a| {
                matches!(
                    a.value().name(),
                    "p" | "ul" | "ol" | "li" | "pre" | "table" | "blockquote" | "h1" | "h2" | "h3"
                )
            })
        })
        .collect()
}

fn text(el: &ElementRef<'_>) -> String {
    el.text()
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn slug(text: &str, words: usize) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(words)
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

struct Note {
    day: chrono::DateTime<chrono::Utc>,
    title: Option<String>,
    anchor: Option<String>,
    html: String,
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(id) = article(url) else {
        return Vec::new();
    };
    if crate::parsers::html_too_deep(&body.text) {
        return Vec::new();
    }
    let doc = Html::parse_document(&body.text);
    let mut notes: Vec<Note> = Vec::new();
    let mut day = None;
    for block in blocks(&doc) {
        match block.value().name() {
            "h1" => {
                // A day starts a group; another h1 (the article's title, a
                // closing section) ends it.
                day = crate::text::parse_date_str(&text(&block));
            }
            "h2" => {
                if let Some(day) = day {
                    notes.push(Note {
                        day,
                        title: Some(text(&block)).filter(|t| !t.is_empty()),
                        anchor: block.value().attr("id").map(str::to_string),
                        html: String::new(),
                    });
                }
            }
            _ => {
                let Some(day) = day else { continue };
                // A day without a title of its own: one note for its text.
                if notes.last().is_none_or(|n| n.day != day) {
                    notes.push(Note {
                        day,
                        title: None,
                        anchor: None,
                        html: String::new(),
                    });
                }
                if let Some(note) = notes.last_mut() {
                    note.html.push_str(&block.html());
                }
            }
        }
        if notes.len() > KEEP {
            break;
        }
    }
    notes.truncate(KEEP);
    let page = url.split(['?', '#']).next().unwrap_or(url);
    let base = url::Url::parse(page).ok();
    notes
        .into_iter()
        .filter_map(|note| {
            let plain = crate::parsers::snippet(&note.html, 300);
            let title = note.title.clone().or_else(|| {
                let first = plain.split(". ").next().unwrap_or(&plain).trim();
                (!first.is_empty()).then(|| first.trim_end_matches('…').to_string())
            })?;
            let html = match &base {
                Some(base) => crate::text::absolute_hrefs(&note.html, base),
                None => note.html.as_str().into(),
            };
            let day = crate::text::iso(note.day);
            let link = match &note.anchor {
                Some(anchor) => format!("{page}#{anchor}"),
                None => page.to_string(),
            };
            Some(json!({
                "title": title,
                "link": link,
                "identityKey": format!("help.openai.com:{id}:{}:{}", &day[..10], slug(&title, 10)),
                "contentSnippet": crate::parsers::snippet(&note.html, 500),
                "contentText": crate::parsers::rich(&html),
                "isoDate": day,
                "author": "OpenAI",
                "guid": link,
                "categories": [],
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CHATGPT: &str = "https://help.openai.com/en/articles/6825453-chatgpt-release-notes";

    fn body(html: &str) -> Body {
        Body {
            text: html.to_string(),
            json: None,
            xml: Default::default(),
        }
    }

    // Intercom's article layout, as the page reads on 18.12.2026
    // (h1 days, h2 titles, blocks wrapped in divs).
    fn page() -> String {
        let block =
            |inner: &str| format!("<div class=\"intercom-interblocks-paragraph\">{inner}</div>");
        [
            "<html><head><title>ChatGPT release notes | OpenAI Help Center</title></head><body>",
            "<header><h1>ChatGPT release notes</h1><p>Review the latest updates and release notes for ChatGPT.</p><p>Updated: 7 hours ago</p></header>",
            "<article><div class=\"article_body\">",
            "<div class=\"intercom-interblocks-heading\"><h1 id=\"h_a1\">December 14, 2026</h1></div>",
            "<div class=\"intercom-interblocks-heading\"><h2 id=\"h_b1\"><b>Chat and Work are now in one place</b></h2></div>",
            &block("<p>Switch between Chat and Work from the sidebar.</p>"),
            "<div class=\"intercom-interblocks-unordered-nested-list\"><ul><li><p>Available on web</p></li><li><p>Coming to mobile</p></li></ul></div>",
            "<div class=\"intercom-interblocks-heading\"><h2 id=\"h_b2\">Skydive in ChatGPT for Mac</h2></div>",
            &block("<p>A new <a href=\"/x\">shortcut</a> for Mac.</p>"),
            "<div class=\"intercom-interblocks-heading\"><h1 id=\"h_a2\"><b>November 4, 2026</b></h1></div>",
            &block("<p>We improved memory for everyone. More details soon.</p>"),
            "<div class=\"intercom-interblocks-heading\"><h1>Earlier updates</h1></div>",
            &block("<p>See the archive.</p>"),
            "</div></article><footer><p>Did this answer your question?</p></footer></body></html>",
        ]
        .concat()
    }

    #[test]
    fn one_entry_per_titled_note() {
        let items = parse(CHATGPT, &body(&page()));
        assert_eq!(items.len(), 3, "{items:#?}");
        assert_eq!(items[0]["title"], "Chat and Work are now in one place");
        assert_eq!(items[0]["isoDate"], "2026-12-14T00:00:00.000Z");
        assert_eq!(
            items[0]["link"],
            "https://help.openai.com/en/articles/6825453-chatgpt-release-notes#h_b1"
        );
        assert_eq!(
            items[0]["identityKey"],
            "help.openai.com:6825453:2026-12-14:chat-and-work-are-now-in-one-place"
        );
        let text = items[0]["contentText"].as_str().unwrap();
        assert!(text.contains("Switch between Chat and Work"), "{text}");
        assert!(text.contains("Available on web"), "{text}");
        assert!(!text.contains("Skydive"), "{text}");
        assert_eq!(items[1]["title"], "Skydive in ChatGPT for Mac");
        assert!(
            items[1]["contentText"]
                .as_str()
                .unwrap()
                .contains("[shortcut](https://help.openai.com/x)")
        );
        // A day without a title: titled by its first sentence.
        assert_eq!(items[2]["title"], "We improved memory for everyone");
        assert_eq!(items[2]["isoDate"], "2026-11-04T00:00:00.000Z");
        // The text after a non-date h1 is not a note.
        assert!(
            items
                .iter()
                .all(|i| !i["contentText"].as_str().unwrap().contains("archive"))
        );
    }

    #[test]
    fn only_release_notes_articles() {
        assert!(is_page(CHATGPT));
        assert!(is_page(
            "https://help.openai.com/en/articles/9624314-model-release-notes"
        ));
        assert!(!is_page(
            "https://help.openai.com/en/articles/8555545-file-uploads-faq"
        ));
        assert!(!is_page(
            "https://example.com/en/articles/6825453-chatgpt-release-notes"
        ));
        assert!(
            parse(
                CHATGPT,
                &body("<html><body><h1>Release notes</h1><p>Soon.</p></body></html>")
            )
            .is_empty()
        );
    }
}
