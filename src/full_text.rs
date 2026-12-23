//! `FullText` (per channel, off by default): an entry that comes with
//! little or no text (a title-only feed) gets the text of its article page,
//! as the post body (`contentText`) and the short text (`contentSnippet`).
//!
//! One request per article, public addresses only (the link comes from feed
//! content), the first 1 MB asked for, 10 s at most, only HTML. The text is
//! the page's `<article>` (or `main`, or the usual article-body classes), or
//! else the block that holds the most paragraph text; from it, headings,
//! paragraphs, list items, quotes and code are kept, with their links.
//! Answers are remembered for an hour (at most 300 pages), so a retry or a
//! second channel does not fetch the page again.
use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use scraper::{ElementRef, Html, Selector};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::http;
use crate::js;

const TTL: Duration = Duration::from_secs(3600);
const MAX_REMEMBERED: usize = 300;
/// An entry with less text than this gets the page's text.
const SHORT: usize = 200;
/// A page text shorter than this is not an article (a cookie wall, a stub).
const MIN_TEXT: usize = 300;
/// How much of a page is asked for, and read when the server sends it all.
const MAX_PAGE: usize = 1 << 20;
/// Containers that usually hold an article, best first.
const CONTAINERS: [&str; 8] = [
    "article",
    "[itemprop=\"articleBody\"]",
    "main",
    ".entry-content",
    ".post-content",
    ".article-body",
    ".article-content",
    "#content",
];
/// The kept parts of an article. Lists are kept whole: the post text reads
/// their numbers and nesting (`text::html_to_rich`).
const PARTS: &str = "h2, h3, h4, p, ul, ol, blockquote, pre";

type Remembered = (Option<(String, String)>, Instant);
static PAGES: LazyLock<Mutex<HashMap<String, Remembered>>> = LazyLock::new(Default::default);

/// Whether the channel asks for it (`FullText: true`, also from
/// `ChannelDefaults`).
pub fn wanted(channel_raw: &Value) -> bool {
    js::get(channel_raw, "FullText") == &Value::Bool(true)
}

fn text_len(entry: &Value) -> usize {
    ["contentText", "contentSnippet"]
        .iter()
        .filter_map(|key| js::get(entry, key).as_str())
        .map(|text| text.trim().chars().count())
        .max()
        .unwrap_or(0)
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("static selector")
}

fn chars(element: &ElementRef) -> usize {
    element.text().map(|t| t.trim().chars().count()).sum()
}

/// The element that holds the article.
fn container<'a>(page: &'a Html) -> Option<ElementRef<'a>> {
    for css in CONTAINERS {
        // One inside another holds no more text than the outer one; leaving
        // it out keeps the count linear on a page that nests hundreds.
        let mut seen = HashSet::new();
        let mut best = (MIN_TEXT, None);
        for found in page.select(&selector(css)) {
            let inside = found.ancestors().any(|a| seen.contains(&a.id()));
            seen.insert(found.id());
            if !inside {
                let length = chars(&found);
                if length >= best.0 {
                    best = (length, Some(found));
                }
            }
        }
        if best.1.is_some() {
            return best.1;
        }
    }
    // The block whose paragraphs hold the most text.
    let mut scores = HashMap::new();
    for paragraph in page.select(&selector("p")) {
        if let Some(parent) = paragraph.parent().and_then(ElementRef::wrap) {
            *scores.entry(parent.id()).or_insert(0usize) += chars(&paragraph);
        }
    }
    let (best, score) = scores.into_iter().max_by_key(|(_, score)| *score)?;
    (score >= MIN_TEXT)
        .then(|| page.tree.get(best).and_then(ElementRef::wrap))
        .flatten()
}

/// The article of a page as simple HTML (headings, paragraphs, lists,
/// quotes, code with their links), or `None` when there is none.
pub fn extract(html: &str, page_url: &str) -> Option<String> {
    let mut end = html.len().min(MAX_PAGE);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let html = &html[..end];
    // The page comes from feed content: a tree nested without end would keep
    // a worker thread busy for minutes.
    if crate::parsers::html_too_deep(html) {
        return None;
    }
    let page = Html::parse_document(html);
    let root = container(&page)?;
    let parts = selector(PARTS);
    let skip = selector("script, style, nav, aside, form, footer, header, figure, noscript");
    let skipped: HashSet<_> = root.select(&skip).map(|e| e.id()).collect();
    let mut kept = HashSet::new();
    let mut out = String::new();
    for part in root.select(&parts) {
        // Inside a part already kept (a <p> in an <li>), or in page chrome.
        if part
            .ancestors()
            .any(|a| kept.contains(&a.id()) || skipped.contains(&a.id()))
        {
            continue;
        }
        if chars(&part) == 0 {
            continue;
        }
        kept.insert(part.id());
        let tag = part.value().name();
        let start = part
            .value()
            .attr("start")
            .filter(|s| tag == "ol" && s.trim().parse::<u32>().is_ok())
            .map(|s| format!(" start=\"{}\"", s.trim()))
            .unwrap_or_default();
        out.push_str(&format!("<{tag}{start}>{}</{tag}>", part.inner_html()));
    }
    if out.chars().count() < MIN_TEXT {
        return None;
    }
    let base = url::Url::parse(page_url).ok()?;
    Some(crate::text::absolute_hrefs(&out, &base).into_owned())
}

async fn lookup(link: &str, cancel: &CancellationToken) -> Option<(String, String)> {
    if let Some((text, at)) = PAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(link)
        .cloned()
        && at.elapsed() < TTL
    {
        return text;
    }
    let response = http::public(http::get(http::Get {
        url: link,
        headers: vec![("Range".into(), format!("bytes=0-{}", MAX_PAGE - 1))],
        cancel,
        timeout_ms: Some(10_000),
    }))
    .await;
    let (text, remember) = match &response {
        Ok(page) => {
            let html = page.header("content-type").is_none_or(|t| {
                let t = t.trim_start().to_ascii_lowercase();
                t.starts_with("text/html") || t.starts_with("application/xhtml")
            });
            let text = ((200..300).contains(&page.status) && html)
                .then(|| extract(&page.body, link))
                .flatten()
                .map(|article| {
                    (
                        crate::parsers::rich(&article),
                        crate::parsers::snippet(&article, 500),
                    )
                });
            (text, true)
        }
        // A network failure is tried again next time.
        Err(error) => (None, error.status().is_some()),
    };
    crate::diag::expert(
        "delivery.fulltext",
        serde_json::json!({ "url": link, "found": text.is_some() }),
    );
    if remember {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if pages.len() >= MAX_REMEMBERED {
            pages.retain(|_, (_, at)| at.elapsed() < TTL);
            if pages.len() >= MAX_REMEMBERED {
                pages.clear();
            }
        }
        pages.insert(link.to_string(), (text.clone(), Instant::now()));
    }
    text
}

/// The entry with its article's text, when the channel wants it and the
/// entry has little text of its own.
pub async fn with_text(
    channel_raw: &Value,
    entry: &Value,
    cancel: &CancellationToken,
) -> Option<Value> {
    if !wanted(channel_raw) || text_len(entry) >= SHORT {
        return None;
    }
    let link = js::trimmed_str(js::get(entry, "link"))
        .filter(|l| l.starts_with("https://") || l.starts_with("http://"))?;
    let (text, snippet) = lookup(link, cancel).await?;
    let mut entry = entry.clone();
    let text = match entry.as_object() {
        Some(fields) if crate::text::tidy() => crate::parsers::without_edges(&text, fields),
        _ => text,
    };
    entry["contentText"] = Value::String(text);
    entry["contentSnippet"] = Value::String(snippet);
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(word: &str) -> String {
        format!("{word} ").repeat(60)
    }

    #[test]
    fn the_article_without_the_page_around_it() {
        let html = format!(
            "<html><body><nav><p>{}</p></nav><article><h2>Patch 1.2</h2><p>{}</p>\
             <ul><li><p>Fixed <a href=\"/bug/1\">crash</a></p></li><li>Faster loading\
             <ul><li>on Linux</li></ul></li></ul><ol start=\"3\"><li>Third</li></ol>\
             <aside><p>Related: other news</p></aside><script>var x = 1;</script>\
             <figure><figcaption>Caption</figcaption></figure></article><footer><p>{}</p></footer></body></html>",
            long("menu"),
            long("Body"),
            long("footer")
        );
        let article = extract(&html, "https://example.com/news/1").unwrap();
        assert!(article.starts_with("<h2>Patch 1.2</h2><p>Body Body"));
        let text = crate::parsers::rich(&article);
        assert!(
            text.contains(
                "• Fixed [crash](https://example.com/bug/1)\n• Faster loading\n\u{2003}◦ on Linux"
            ),
            "{text}"
        );
        assert!(text.contains("\n3\\. Third"), "{text}");
        for gone in ["menu", "footer", "Related", "var x", "Caption"] {
            assert!(!article.contains(gone), "{gone}");
        }
    }

    #[test]
    fn hostile_pages_cost_little() {
        let text = long("Body");
        let started = Instant::now();
        // Nested without end, with an article at the bottom.
        let deep = format!(
            "{}<article><p>{text}</p></article>",
            "<div>".repeat(200_000)
        );
        assert_eq!(extract(&deep, "https://example.com/"), None);
        // As many parts as fit in what is read: each looked up once.
        let parts = format!(
            "<article><p>{text}</p>{}</article>",
            "<p>a</p>".repeat(120_000)
        );
        assert!(extract(&parts, "https://example.com/").is_some());
        // Hundreds of articles, one inside another.
        let nested = format!(
            "{}<p>{text}</p>{}",
            "<article>".repeat(500),
            "x ".repeat(400_000)
        );
        assert!(extract(&nested, "https://example.com/").is_some());
        // Past what is read: left out, cut between characters.
        let long_page = format!(
            "<article><p>{text}</p>{}<p>tail</p></article>",
            "ż".repeat(600_000)
        );
        let article = extract(&long_page, "https://example.com/").unwrap();
        assert!(!article.contains("tail"));
        assert!(
            started.elapsed() < Duration::from_secs(20),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn the_block_with_most_paragraph_text_without_an_article_tag() {
        let html = format!(
            "<html><body><div class=\"side\"><p>{}</p></div><div class=\"story\"><p>{}</p><p>{}</p></div></body></html>",
            long("side"),
            long("one"),
            long("two")
        );
        let article = extract(&html, "https://example.com/").unwrap();
        assert!(article.contains("one one") && article.contains("two two"));
        assert!(!article.contains("side"));
        // A stub page is not an article.
        assert!(
            extract(
                "<html><body><article><p>Short.</p></article></body></html>",
                "https://example.com/"
            )
            .is_none()
        );
    }

    #[test]
    fn only_entries_with_little_text_and_only_when_asked() {
        let entry = serde_json::json!({ "title": "T", "link": "https://example.com/1", "contentSnippet": "" });
        assert!(wanted(&serde_json::json!({ "FullText": true })));
        assert!(!wanted(&serde_json::json!({})));
        assert_eq!(text_len(&entry), 0);
        let long_entry = serde_json::json!({ "contentSnippet": "x".repeat(SHORT) });
        assert_eq!(text_len(&long_entry), SHORT);
    }
}
