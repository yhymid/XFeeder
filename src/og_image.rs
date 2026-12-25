//! `OgImage` (per channel, off by default): an entry without an image gets
//! the image its article page names for link previews (`og:image`,
//! `twitter:image`), as FeedCord's `ImageParserService` does.
//!
//! One request per article, public addresses only (the link comes from feed
//! content), the first 256 KB read (the `<head>` is at the start of a page),
//! 8 s at most. Answers are remembered for 6 hours, so an entry sent
//! to several channels, or retried, is fetched once.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::http;
use crate::js;

const TTL: Duration = Duration::from_secs(6 * 3600);
const MAX_REMEMBERED: usize = 5_000;
/// The head of a page is at its start.
const MAX_PAGE: usize = 256 << 10;
/// The tags a page can name its preview image with, best first.
const KEYS: [&str; 5] = [
    "og:image:secure_url",
    "og:image",
    "og:image:url",
    "twitter:image",
    "twitter:image:src",
];

type Remembered = (Option<String>, Instant);
static PAGES: LazyLock<Mutex<HashMap<String, Remembered>>> = LazyLock::new(Default::default);

/// Whether the channel asks for it (`OgImage: true`, also from
/// `ChannelDefaults`).
pub fn wanted(channel_raw: &Value) -> bool {
    js::get(channel_raw, "OgImage") == &Value::Bool(true)
}

/// What the `<meta>` tags of a page's head say under these names, in the
/// order of the names.
pub fn metas(html: &str, keys: &[&str]) -> Vec<String> {
    static META: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<meta\b[^>]*>").expect("static regex"));
    static ATTR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?is)([a-z:_-]+)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>/]+))"#)
            .expect("static regex")
    });
    // Only the head: an article's own <meta> in the body is not the page's.
    let end = find_ignore_case(html, "</head>").unwrap_or(html.len());
    let head = &html[..end];
    let mut found = vec![None; keys.len()];
    for tag in META.find_iter(head) {
        let (mut name, mut content) = (None, None);
        for attr in ATTR.captures_iter(tag.as_str()) {
            let value = attr
                .get(2)
                .or_else(|| attr.get(3))
                .or_else(|| attr.get(4))
                .map_or("", |m| m.as_str());
            match attr[1].to_ascii_lowercase().as_str() {
                "property" | "name" => name = Some(value.trim().to_ascii_lowercase()),
                "content" => content = Some(value.trim().to_string()),
                _ => {}
            }
        }
        let (Some(name), Some(content)) = (name, content) else {
            continue;
        };
        if let Some(at) = keys.iter().position(|k| *k == name)
            && found[at].is_none()
            && !content.is_empty()
        {
            found[at] = Some(content);
        }
    }
    found.into_iter().flatten().collect()
}

/// The preview image a page names in its `<meta>` tags, as an absolute
/// http(s) URL.
pub fn from_html(html: &str, page: &str) -> Option<String> {
    let base = url::Url::parse(page).ok()?;
    metas(html, &KEYS).into_iter().find_map(|content| {
        let decoded = crate::text::decode_entities(&content);
        let url = base.join(&decoded).ok()?;
        (matches!(url.scheme(), "http" | "https") && crate::text::is_shown_format(url.path()))
            .then(|| url.to_string())
    })
}

fn find_ignore_case(text: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    text.as_bytes()
        .windows(needle.len())
        .position(|w| w.eq_ignore_ascii_case(needle))
}

/// The preview image of an article page (fetched once per 6 hours).
pub async fn lookup(link: &str, cancel: &CancellationToken) -> Option<String> {
    if !(link.starts_with("https://") || link.starts_with("http://")) {
        return None;
    }
    if let Some((image, at)) = PAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(link)
        .cloned()
        && at.elapsed() < TTL
    {
        return image;
    }
    let response = http::public(http::get(http::Get {
        url: link,
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(8_000),
        first: Some(MAX_PAGE),
    }))
    .await;
    let (image, remember) = match &response {
        Ok(page) => {
            let html = page.header("content-type").is_none_or(|t| {
                let t = t.trim_start().to_ascii_lowercase();
                t.starts_with("text/html") || t.starts_with("application/xhtml")
            });
            let image = ((200..300).contains(&page.status) && html)
                .then(|| from_html(&page.body, page.address(link)))
                .flatten();
            (image, true)
        }
        // A page that answers with an error has no image either; a network
        // failure is tried again next time.
        Err(error) => (None, error.status().is_some()),
    };
    crate::diag::expert(
        "delivery.ogimage",
        serde_json::json!({ "url": link, "image": image }),
    );
    if remember {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if pages.len() >= MAX_REMEMBERED {
            pages.retain(|_, (_, at)| at.elapsed() < TTL);
            if pages.len() >= MAX_REMEMBERED {
                pages.clear();
            }
        }
        pages.insert(link.to_string(), (image.clone(), Instant::now()));
    }
    image
}

/// The entry with its image filled from the article page, when the channel
/// asks for it and the entry has none.
pub async fn with_page_image(
    channel_raw: &Value,
    entry: &Value,
    cancel: &CancellationToken,
) -> Option<Value> {
    if !wanted(channel_raw) || js::trimmed_str(js::get(entry, "enclosure")).is_some() {
        return None;
    }
    let link = js::trimmed_str(js::get(entry, "link"))?;
    if !crate::whole::may_ask(link) {
        return None;
    }
    let image = lookup(link, cancel).await?;
    let mut entry = entry.clone();
    entry["enclosure"] = Value::String(image);
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_the_preview_image_from_the_head() {
        let page = r#"<!doctype html><html><head>
            <meta charset="utf-8">
            <meta name="twitter:image" content="https://cdn.example.com/twitter.jpg">
            <META content='/images/og.jpg?w=1200&amp;h=630' PROPERTY='og:image' />
            <meta property=og:image:alt content="An image">
            </head><body><meta property="og:image:secure_url" content="https://example.com/body.jpg"></body></html>"#;
        assert_eq!(
            from_html(page, "https://news.example.com/a/1").as_deref(),
            Some("https://news.example.com/images/og.jpg?w=1200&h=630")
        );
        // twitter:image when there is no og:image; secure_url first.
        assert_eq!(
            from_html(
                r#"<head><meta name="twitter:image:src" content="//cdn.example.com/t.png"></head>"#,
                "https://example.com/x"
            )
            .as_deref(),
            Some("https://cdn.example.com/t.png")
        );
        assert_eq!(
            from_html(
                r#"<meta property="og:image" content="http://a/1.jpg"><meta property="og:image:secure_url" content="https://a/1.jpg">"#,
                "https://a/"
            )
            .as_deref(),
            Some("https://a/1.jpg")
        );
        assert_eq!(
            from_html(
                r#"<meta property="og:image" content="/logo.svg"><meta name="twitter:image" content="/1.png">"#,
                "https://a.example/"
            )
            .as_deref(),
            Some("https://a.example/1.png")
        );
        // No tag, an empty one, or a non-http image: nothing.
        assert_eq!(
            from_html("<head><title>x</title></head>", "https://a/"),
            None
        );
        assert_eq!(
            from_html(r#"<meta property="og:image" content="">"#, "https://a/"),
            None
        );
        assert_eq!(
            from_html(
                r#"<meta property="og:image" content="javascript:alert(1)">"#,
                "https://a/"
            ),
            None
        );
    }

    #[tokio::test]
    async fn a_page_on_a_private_address_is_never_asked() {
        // The link comes from feed content: a local service must not be read.
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let link = format!("http://{}/article", listener.local_addr().unwrap());
        let cancel = CancellationToken::new();
        let entry = json!({ "link": link, "enclosure": "" });
        assert!(
            with_page_image(&json!({ "OgImage": true }), &entry, &cancel)
                .await
                .is_none()
        );
        assert!(listener.accept().is_err(), "no connection was made");
    }

    #[tokio::test]
    async fn only_entries_without_an_image_of_channels_that_ask() {
        let cancel = CancellationToken::new();
        let entry = json!({ "link": "file:///etc/passwd", "enclosure": null });
        // Not asked for: untouched, nothing fetched.
        assert!(with_page_image(&json!({}), &entry, &cancel).await.is_none());
        // Asked for, but the entry has an image.
        let with_image = json!({ "link": "https://a/1", "enclosure": "https://a/1.jpg" });
        assert!(
            with_page_image(&json!({ "OgImage": true }), &with_image, &cancel)
                .await
                .is_none()
        );
        // Asked for, but the link is not http(s): never fetched.
        assert!(
            with_page_image(&json!({ "OgImage": true }), &entry, &cancel)
                .await
                .is_none()
        );
    }
}
