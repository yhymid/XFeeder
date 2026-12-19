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
use std::collections::HashMap;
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
/// The kept parts of an article.
const PARTS: &str = "h2, h3, h4, p, li, blockquote, pre";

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
        if let Some(found) = page
            .select(&selector(css))
            .filter(|e| chars(e) >= MIN_TEXT)
            .max_by_key(|e| chars(e))
        {
            return Some(found);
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
    let page = Html::parse_document(html);
    let root = container(&page)?;
    let parts = selector(PARTS);
    let skip = selector("script, style, nav, aside, form, footer, header, figure, noscript");
    let skipped: Vec<_> = root.select(&skip).map(|e| e.id()).collect();
    let mut kept = Vec::new();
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
        kept.push(part.id());
        let name = part.value().name();
        let tag = match name {
            "li" => "p",
            other => other,
        };
        let prefix = if name == "li" { "• " } else { "" };
        out.push_str(&format!("<{tag}>{prefix}{}</{tag}>", part.inner_html()));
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
        headers: vec![("Range".into(), "bytes=0-1048575".into())],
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
             <ul><li><p>Fixed <a href=\"/bug/1\">crash</a></p></li><li>Faster loading</li></ul>\
             <aside><p>Related: other news</p></aside><script>var x = 1;</script>\
             <figure><figcaption>Caption</figcaption></figure></article><footer><p>{}</p></footer></body></html>",
            long("menu"),
            long("Body"),
            long("footer")
        );
        let article = extract(&html, "https://example.com/news/1").unwrap();
        assert!(article.starts_with("<h2>Patch 1.2</h2><p>Body Body"));
        assert!(
            article
                .contains("<p>• <p>Fixed <a href=\"https://example.com/bug/1\">crash</a></p></p>")
        );
        assert!(article.contains("<p>• Faster loading</p>"));
        for gone in ["menu", "footer", "Related", "var x", "Caption"] {
            assert!(!article.contains(gone), "{gone}");
        }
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
