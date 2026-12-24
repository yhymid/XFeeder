//! Changelogs published as Markdown files: the OpenAI API, the Gemini API
//! and the xAI (Grok) API.
//!
//! These docs sites serve every page as Markdown when `.md` is added, and
//! the Markdown has a regular shape that the HTML pages hide behind scripts:
//!
//! ```text
//! https://developers.openai.com/api/docs/changelog.md     ### December, 2026 / #### Dec 15 / label line / text
//! https://aistudio.google.com/docs/changelog.md           ## October 6, 2026 {#10-06-2026} / * **Title**: text
//! https://docs.x.ai/developers/release-notes.md           ## December / ### Ramp limits / text   (now on docs.grok.com)
//! ```
//!
//! None of them has a feed or ids per item, so each item gets an
//! `identityKey` from its date and its first words (OpenAI), the section id
//! and its bold title (Gemini), or its title (xAI, whose months have no
//! year until the year is over, and no days). The files list the newest
//! first; the newest 30 items are read.
//!
//! The shape changes: between 18 and 22.12.2026 OpenAI put cards without a
//! date before the changelog ("What's new", the same news in other words,
//! reworded every few days) and every heading one level deeper, and Google
//! writes its ids as `{#id}` instead of `{% id="id" %}`. So the headings are
//! read by what they say, not by their level.
use std::sync::LazyLock;

use chrono::{Datelike, NaiveDate, TimeZone, Utc};
use regex::Regex;
use serde_json::{Value, json};

use crate::parsers::Body;

const KEEP: usize = 30;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Source {
    OpenAi,
    Gemini,
    Xai,
}

fn source(url: &str) -> Option<Source> {
    let u = url::Url::parse(url).ok()?;
    match (u.host_str()?, u.path()) {
        ("developers.openai.com", "/api/docs/changelog.md") => Some(Source::OpenAi),
        ("aistudio.google.com", "/docs/changelog.md") => Some(Source::Gemini),
        ("docs.x.ai" | "docs.grok.com", "/developers/release-notes.md") => Some(Source::Xai),
        _ => None,
    }
}

pub fn is_doc(url: &str) -> bool {
    source(url).is_some()
}

/// A heading and the lines under it, up to the next heading of any level.
struct Section<'a> {
    level: usize,
    heading: &'a str,
    lines: Vec<&'a str>,
}

/// Splits Markdown at its headings (`#` lines outside code fences).
fn sections(text: &str) -> Vec<Section<'_>> {
    let mut out: Vec<Section<'_>> = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        let trimmed = line.trim_start();
        if trimmed.starts_with("```") || trimmed.starts_with("~~~") {
            fenced = !fenced;
        }
        let level = line.chars().take_while(|c| *c == '#').count();
        if !fenced && (1..=6).contains(&level) && line[level..].starts_with(' ') {
            out.push(Section {
                level,
                heading: line[level..].trim(),
                lines: Vec::new(),
            });
        } else if let Some(section) = out.last_mut() {
            section.lines.push(line);
        }
    }
    out
}

static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\(([^)\s]+)\)").unwrap());
static RELATIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\]\((/[^)\s]*)\)").unwrap());
static TEMPLATE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{%.*?%\}").unwrap());
/// The id of a heading: `{% id="10-06-2026" %}` or `{#10-06-2026}`.
static HEADING_ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\{%\s*id="([^"]+)"\s*%\}|\{#([^\s}]+)\}"#).unwrap());
static BOLD_LEAD: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(?:[*+-]\s+)?\*\*([^*]+?)\*\*:?").unwrap());

/// Markdown for the post: template tags dropped, relative links absolute.
pub fn markdown(lines: &[&str], base: &str) -> String {
    let text = lines.join("\n");
    let text = TEMPLATE.replace_all(&text, "");
    let text = RELATIVE.replace_all(&text, |c: &regex::Captures| format!("]({base}{})", &c[1]));
    // Lists written "*     text": one space is enough.
    let text = text
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            match trimmed.strip_prefix("* ") {
                Some(rest) if line.len() - trimmed.len() < 2 => format!("- {}", rest.trim_start()),
                _ => line.trim_end().to_string(),
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    text.trim().to_string()
}

/// Plain text of Markdown, for titles, snippets and ids.
pub fn plain(markdown: &str) -> String {
    let text = LINK.replace_all(markdown, "$1");
    let text = text.replace("**", "").replace('`', "").replace("\\_", "_");
    text.lines()
        .map(|l| l.trim().trim_start_matches(['*', '-', '+']).trim())
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// The first sentence, at most `max` characters (cut at a word).
fn first_sentence(text: &str, max: usize) -> String {
    let end = text
        .char_indices()
        .find(|(i, c)| {
            matches!(c, '.' | '!' | '?')
                && text[i + c.len_utf8()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
        })
        .map_or(text.len(), |(i, c)| i + c.len_utf8());
    let sentence = text[..end].trim();
    if sentence.chars().count() <= max {
        return sentence.trim_end_matches('.').to_string();
    }
    let cut: String = sentence.chars().take(max).collect();
    let cut = cut.rfind(' ').map_or(cut.as_str(), |i| &cut[..i]);
    format!("{}…", cut.trim_end_matches([',', ';', ':']))
}

fn slug(text: &str, words: usize) -> String {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .take(words)
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

fn midnight(date: NaiveDate) -> Option<String> {
    Some(crate::text::iso(
        Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?),
    ))
}

/// The text of a list item without its marker and its indentation.
fn item_text(body: &str) -> String {
    let Some((first, rest)) = body
        .strip_prefix("- ")
        .map(|item| item.split_once('\n').unwrap_or((item, "")))
    else {
        return body.to_string();
    };
    let margin = rest
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.len() - line.trim_start_matches(' ').len())
        .min()
        .unwrap_or(0);
    let mut text = first.to_string();
    for line in rest.lines() {
        text.push('\n');
        text.push_str(line.get(margin..).unwrap_or(""));
    }
    text
}

struct Item {
    key: String,
    /// Keys that the item was known by before.
    former: Vec<String>,
    title: String,
    date: Option<String>,
    body: String,
    link: String,
    categories: Vec<String>,
}

/// OpenAI's labels: "Feature · API: v1/responses · Model: gpt-6.1-sol".
const KINDS: [&str; 8] = [
    "Feature",
    "Update",
    "Deprecation",
    "Fix",
    "Announcement",
    "Release",
    "Removal",
    "Change",
];

fn openai(text: &str) -> Vec<Item> {
    const BASE: &str = "https://developers.openai.com";
    let mut month: Option<(usize, i32)> = None;
    let mut items = Vec::new();
    for section in sections(text) {
        let heading = section.heading;
        if let Ok(first) = NaiveDate::parse_from_str(&format!("{heading} 1"), "%B, %Y %d") {
            month = Some((section.level, first.year()));
            continue;
        }
        // Only what stands under a month and has a day.
        month = month.filter(|(level, _)| section.level > *level);
        let day = month.and_then(|(_, year)| {
            NaiveDate::parse_from_str(&format!("{heading} {year}"), "%b %d %Y").ok()
        });
        let Some(date) = day else {
            continue;
        };
        let mut lines: Vec<&str> = section.lines;
        let mut categories = Vec::new();
        if let Some(at) = lines.iter().position(|l| !l.trim().is_empty())
            && let Some(kind) = KINDS
                .iter()
                .find(|k| lines[at].trim().split(" · ").next() == Some(**k))
        {
            categories.push(kind.to_string());
            for part in lines[at].trim().split(" · ").skip(1) {
                let value = part.split_once(": ").map_or(part, |(_, v)| v).trim();
                if !value.is_empty() && !categories.iter().any(|c| c == value) {
                    categories.push(value.to_string());
                }
            }
            lines.remove(at);
        }
        let body = markdown(&lines, BASE);
        let text = plain(&body);
        if text.is_empty() {
            continue;
        }
        items.push(Item {
            key: format!("openai-api:{date}:{}", slug(&text, 8)),
            former: Vec::new(),
            title: first_sentence(&text, 120),
            date: midnight(date),
            body,
            link: format!("{BASE}/api/docs/changelog"),
            categories,
        });
    }
    items
}

fn gemini(text: &str) -> Vec<Item> {
    const BASE: &str = "https://aistudio.google.com";
    let mut items = Vec::new();
    for section in sections(text) {
        if section.level != 2 {
            continue;
        }
        let id = HEADING_ID.captures(section.heading);
        let id = id.and_then(|c| c.get(1).or(c.get(2)).map(|id| id.as_str().to_string()));
        let shown = HEADING_ID.replace_all(section.heading, "");
        let shown = TEMPLATE.replace_all(&shown, "").trim().to_string();
        let date = crate::text::parse_date_str(&shown).map(crate::text::iso);
        let anchor = id.unwrap_or_else(|| slug(&shown, 4));
        // What a heading with `{#…}` was taken for until 24.12.2026.
        let wrong = section
            .heading
            .contains("{#")
            .then(|| slug(section.heading, 4));
        // One item per top-level bullet; a section of plain text is one item.
        let mut bullets: Vec<Vec<&str>> = Vec::new();
        for line in &section.lines {
            let top = line.starts_with("* ") || line.starts_with("- ");
            if top || bullets.is_empty() {
                bullets.push(vec![line]);
            } else if let Some(last) = bullets.last_mut() {
                last.push(line);
            }
        }
        for bullet in bullets {
            let body = markdown(&bullet, BASE);
            let text = plain(&body);
            if text.is_empty() {
                continue;
            }
            let title = BOLD_LEAD
                .captures(&body)
                .map(|c| plain(&c[1]))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| first_sentence(&text, 120));
            let page = format!("{BASE}/docs/changelog");
            items.push(Item {
                key: format!("gemini-api:{anchor}:{}", slug(&title, 8)),
                former: wrong.as_ref().map_or_else(Vec::new, |wrong| {
                    vec![
                        format!("gemini-api:{wrong}:{}", slug(&title, 8)),
                        format!("{page}#{page}#{wrong}"),
                    ]
                }),
                title,
                date: date.clone(),
                body,
                link: format!("{page}#{anchor}"),
                categories: vec![shown.clone()],
            });
        }
    }
    items
}

fn xai(text: &str) -> Vec<Item> {
    const BASE: &str = "https://docs.grok.com";
    let mut month = String::new();
    let mut items = Vec::new();
    for section in sections(text) {
        match section.level {
            2 => month = section.heading.to_string(),
            3 => {
                let body = markdown(&section.lines, BASE);
                items.push(Item {
                    key: format!("xai-api:{}", slug(section.heading, 12)),
                    former: Vec::new(),
                    title: plain(section.heading),
                    // The months have no year and the items no day.
                    date: None,
                    body,
                    link: format!("{BASE}/developers/release-notes"),
                    categories: if month.is_empty() {
                        Vec::new()
                    } else {
                        vec![month.clone()]
                    },
                });
            }
            _ => {}
        }
    }
    items
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(source) = source(url) else {
        return Vec::new();
    };
    let (mut items, author) = match source {
        Source::OpenAi => (openai(&body.text), "OpenAI"),
        Source::Gemini => (gemini(&body.text), "Google"),
        Source::Xai => (xai(&body.text), "xAI"),
    };
    items.truncate(KEEP);
    items
        .into_iter()
        .map(|item| {
            // `snippet` reads HTML: the plain text is escaped for it.
            let snippet = plain(&item.body)
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let text = match crate::text::tidy() {
                true => {
                    let html = crate::markdown::document(&item_text(&item.body), &item.link);
                    crate::parsers::rich(&html)
                }
                false => crate::text::cut_text(&item.body, 4000),
            };
            let mut entry = json!({
                "title": item.title,
                "link": item.link,
                "identityKey": item.key,
                "contentSnippet": crate::parsers::snippet(&snippet, 500),
                "contentText": text,
                "isoDate": item.date,
                "author": author,
                "guid": item.link,
                "categories": item.categories,
            });
            if !item.former.is_empty() {
                entry["formerIdentity"] = json!(item.former);
            }
            entry
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(text: &str) -> Body {
        Body {
            text: text.to_string(),
            json: None,
            xml: Default::default(),
        }
    }

    fn text(entry: &Value) -> &str {
        entry["contentText"].as_str().unwrap()
    }

    // The shapes of 17-18.12.2026 (texts shortened).
    const OPENAI: &str = "# Changelog\n\nUpcoming deprecations can be found on the [deprecations page](/api/docs/deprecations).\n\n## December, 2026\n\n### Dec 15\n\nFeature · API: v1/organization/webhook_endpoints · API: v1/organization/webhook_event_types\n\nUse an Admin API key to create and manage [webhook endpoints](/api/docs/guides/webhooks) for your organization. Events are signed.\n\n### Dec 15\n\nUpdate · Model: gpt-live-1.1\n\nGPT-Live 1.1 is now available in the API.\n\n## November, 2026\n\n### Nov 19\n\nFeature\n\nReleased Healthcare model configurations for the Responses API.\n";

    #[test]
    fn openai_items_by_day_with_labels() {
        let items = parse(
            "https://developers.openai.com/api/docs/changelog.md",
            &body(OPENAI),
        );
        assert_eq!(items.len(), 3, "{items:#?}");
        assert_eq!(
            items[0]["title"],
            "Use an Admin API key to create and manage webhook endpoints for your organization"
        );
        assert_eq!(items[0]["isoDate"], "2026-12-15T00:00:00.000Z");
        assert_eq!(
            items[0]["identityKey"],
            "openai-api:2026-12-15:use-an-admin-api-key-to-create-and"
        );
        assert_eq!(
            items[0]["categories"],
            json!([
                "Feature",
                "v1/organization/webhook_endpoints",
                "v1/organization/webhook_event_types"
            ])
        );
        let text = items[0]["contentText"].as_str().unwrap();
        assert!(
            text.contains(
                "[webhook endpoints](https://developers.openai.com/api/docs/guides/webhooks)"
            ),
            "{text}"
        );
        assert!(!text.contains("Feature ·"), "{text}");
        // Two items on one day are two entries.
        assert_eq!(items[1]["categories"], json!(["Update", "gpt-live-1.1"]));
        assert_ne!(items[0]["identityKey"], items[1]["identityKey"]);
        // The year comes from the month above.
        assert_eq!(items[2]["isoDate"], "2026-11-19T00:00:00.000Z");
        assert_eq!(items[2]["categories"], json!(["Feature"]));
        assert_eq!(
            items[2]["link"],
            "https://developers.openai.com/api/docs/changelog"
        );
    }

    // The shape of 24.12.2026: cards without a date before the changelog,
    // whose headings are one level deeper.
    const OPENAI_CARDS: &str = "# Updates\n\n> For the index, see [llms.txt](/llms.txt).\n\n## What's new\n\n\n### Test an organization webhook\n\nUse an Admin API key to [send a test event](https://developers.openai.com/x).\n\n<details>\n<summary>Try it</summary>\n\n1. Copy.\n\n</details>\n\n## Changelog\n\nUpcoming deprecations are listed on the [deprecations page](/api/docs/deprecations).\n\n### December, 2026\n\n#### Dec 15\n\nFeature · API: v1/organization/webhook_endpoints · API: v1/organization/webhook_event_types\n\nUse an Admin API key to create and manage [webhook endpoints](/api/docs/guides/webhooks) for your organization. Events are signed.\n\n- `a_b` for one\n- two\n\n#### Dec 2\n\nUpdate\n\nReleased [OpenAI Go SDK 4.0](https://github.com/openai/openai-go/releases/tag/v4.0.0).\n\n### November, 2026\n\n#### Nov 19\n\nFeature\n\nReleased Healthcare model configurations for the Responses API.\n\n## More\n\n### Dec 1\n\nNot a part of it.\n";

    #[test]
    fn openai_reads_the_changelog_and_not_the_cards() {
        let url = "https://developers.openai.com/api/docs/changelog.md";
        let items = parse(url, &body(OPENAI_CARDS));
        assert_eq!(items.len(), 3, "{items:#?}");
        // Known by the same keys as in the other shape.
        let before = parse(url, &body(OPENAI));
        for (now, then) in [(0, 0), (2, 2)] {
            for name in ["identityKey", "title", "isoDate"] {
                assert_eq!(items[now][name], before[then][name]);
            }
        }
        assert_eq!(
            text(&items[0]),
            "Use an Admin API key to create and manage [webhook endpoints](https://developers.openai.com/api/docs/guides/webhooks) for your organization. Events are signed.\n• `a_b` for one\n• two"
        );
        assert_eq!(items[1]["title"], "Released OpenAI Go SDK 4.0");
        assert_eq!(items[1]["isoDate"], "2026-12-02T00:00:00.000Z");
        // Nothing but cards is no changelog.
        let cards = OPENAI_CARDS.split("## Changelog").next().unwrap();
        assert!(parse(url, &body(cards)).is_empty());
    }

    const GEMINI: &str = "# Release notes\n\n## October 6, 2026  {% id=\"10-06-2026\" %}\n\n*     **Gemini Nano Banana 2.1 generally available**: Released\n      [Gemini Nano Banana 2.1](/docs/models/gemini-nano-banana-2.1)\n      (`gemini-nano-banana-2.1`), the latest image generation model.\n\n      See the [Image generation guide](/docs/image-generation) to get started.\n\n*     **Deprecation announcement**: The `gemini-3.1-flash-image` model is\n      deprecated. Migrate to\n      [`gemini-nano-banana-2.1`](/docs/models/gemini-nano-banana-2.1).\n\n\n## September 22, 2026  {% id=\"09-22-2026\" %}\n\nReleased the Voices endpoint.\n";

    #[test]
    fn gemini_items_per_bullet_with_the_section_id() {
        let items = parse(
            "https://aistudio.google.com/docs/changelog.md",
            &body(GEMINI),
        );
        assert_eq!(items.len(), 3, "{items:#?}");
        assert_eq!(
            items[0]["title"],
            "Gemini Nano Banana 2.1 generally available"
        );
        assert_eq!(
            items[0]["identityKey"],
            "gemini-api:10-06-2026:gemini-nano-banana-2-1-generally-available"
        );
        assert_eq!(items[0]["isoDate"], "2026-10-06T00:00:00.000Z");
        assert_eq!(
            items[0]["link"],
            "https://aistudio.google.com/docs/changelog#10-06-2026"
        );
        assert_eq!(items[0]["categories"], json!(["October 6, 2026"]));
        assert_eq!(
            text(&items[0]),
            "Gemini Nano Banana 2.1 generally available: Released [Gemini Nano Banana 2.1](https://aistudio.google.com/docs/models/gemini-nano-banana-2.1) (`gemini-nano-banana-2.1`), the latest image generation model.\nSee the [Image generation guide](https://aistudio.google.com/docs/image-generation) to get started."
        );
        assert_eq!(items[1]["title"], "Deprecation announcement");
        // A section without bullets is one item.
        assert_eq!(items[2]["title"], "Released the Voices endpoint");
        assert_eq!(items[2]["isoDate"], "2026-09-22T00:00:00.000Z");
        assert!(items[0].get("formerIdentity").is_none());
    }

    /// Since about 20.12.2026 the ids are written in another way. The items
    /// are the same, also those that a day had alone.
    #[test]
    fn gemini_ids_in_both_ways() {
        let url = "https://aistudio.google.com/docs/changelog.md";
        let finished = |text: &str| crate::parsers::finish(url, parse(url, &body(text)));
        let now = GEMINI
            .replace("{% id=\"", "{#")
            .replace("\" %}", "}")
            .replace("  {#", " {#");
        assert!(now.contains("## October 6, 2026 {#10-06-2026}\n"), "{now}");
        let (before, now) = (finished(GEMINI), finished(&now));
        for (before, now) in before.iter().zip(&now) {
            for name in ["identityKey", "title", "link", "isoDate", "categories"] {
                assert_eq!(before[name], now[name]);
            }
        }
        assert_eq!(
            now[2]["identityKey"],
            "gemini-api:09-22-2026:released-the-voices-endpoint"
        );
        // And known by what XFeeder took them for in between.
        assert_eq!(
            now[2]["formerIdentity"],
            json!([
                "gemini-api:september-22-2026-09:released-the-voices-endpoint",
                "https://aistudio.google.com/docs/changelog#https://aistudio.google.com/docs/changelog#september-22-2026-09",
                "https://aistudio.google.com/docs/changelog#https://aistudio.google.com/docs/changelog#09-22-2026",
            ])
        );
        // The heading of the post says the title.
        assert!(text(&now[0]).starts_with("Released [Gemini Nano Banana 2.1]("));
    }

    const XAI: &str = "#### Release notes\n\n# Release notes\n\n## December\n\n### Ramp limits\n\nSudden sharp increases in usage may return `429` with `slow_down`. See [ramp limits](/developers/rate-limits#ramp-limits).\n\n## November\n\n### grok-build-0.1 end of life\n\nThe model is retired.\n\n### grok-imagine-image-quality retired\n\nUse the new model.\n\n## December 2025\n\n### Older item\n\nText.\n";

    #[test]
    fn xai_items_by_title_without_dates() {
        let url = "https://docs.x.ai/developers/release-notes.md";
        let items = parse(url, &body(XAI));
        assert_eq!(items.len(), 4, "{items:#?}");
        assert_eq!(items[0]["title"], "Ramp limits");
        assert_eq!(items[0]["identityKey"], "xai-api:ramp-limits");
        assert_eq!(items[0]["isoDate"], Value::Null);
        assert_eq!(items[0]["categories"], json!(["December"]));
        assert!(
            items[0]["contentText"]
                .as_str()
                .unwrap()
                .contains("(https://docs.grok.com/developers/rate-limits#ramp-limits)")
        );
        assert_eq!(items[3]["categories"], json!(["December 2025"]));
        // The new host is read the same way.
        assert_eq!(
            parse(
                "https://docs.grok.com/developers/release-notes.md",
                &body(XAI)
            )
            .len(),
            4
        );
    }

    #[test]
    fn headings_in_code_and_other_urls() {
        let text = "## December, 2026\n\n### Dec 1\n\nFeature\n\nRun this:\n\n```sh\n# not a heading\n```\n";
        let items = parse(
            "https://developers.openai.com/api/docs/changelog.md",
            &body(text),
        );
        assert_eq!(items.len(), 1);
        assert!(
            items[0]["contentText"]
                .as_str()
                .unwrap()
                .contains("# not a heading")
        );
        assert!(!is_doc("https://developers.openai.com/api/docs/changelog"));
        assert!(parse("https://example.com/changelog.md", &body(OPENAI)).is_empty());
        assert_eq!(first_sentence("Short one. Second.", 120), "Short one");
        assert_eq!(
            first_sentence("Version 2.1 is out", 120),
            "Version 2.1 is out"
        );
    }
}
