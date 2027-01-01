//! `OgImage` (per channel, off by default): an entry without an image gets
//! the image its article page names for link previews (`og:image`,
//! `twitter:image`), as FeedCord's `ImageParserService` does.
//!
//! One request per article, public addresses only (the link comes from feed
//! content), the first 256 KB read (the `<head>` is at the start of a page),
//! 8 s at most. Answers are remembered for 6 hours, so an entry sent
//! to several channels, or retried, is fetched once.
//!
//! The same head has the name of a page that a sitemap only gives the address
//! of ([`with_page_title`]), and what a page without a feed does not say about
//! the articles it leads to (`page_links::from_its_page`).
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::http;
use crate::js;
use crate::tag::{find_ignore_case, tags};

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

/// What the head of a page names.
#[derive(Clone, Default)]
pub struct Head {
    pub image: Option<String>,
    pub title: Option<String>,
    /// Its description, as HTML, and the day of its article: only when they
    /// were asked for.
    pub about: Option<String>,
    pub published: Option<chrono::DateTime<chrono::Utc>>,
}

impl Head {
    pub fn of(html: &str, page: &str, all: bool) -> Head {
        Head {
            image: from_html(html, page),
            title: title(html),
            about: all.then(|| crate::about::page(html, page)).flatten(),
            published: all.then(|| published(html)).flatten(),
        }
    }
}

type Remembered = (Head, Instant);
static PAGES: LazyLock<Mutex<HashMap<String, Remembered>>> = LazyLock::new(Default::default);

/// Whether the channel asks for it (`OgImage: true`, also from
/// `ChannelDefaults`).
pub fn wanted(channel_raw: &Value) -> bool {
    js::get(channel_raw, "OgImage") == &Value::Bool(true)
}

/// What the `<meta>` tags of a page's head say under these names, in the
/// order of the names.
pub fn metas(html: &str, keys: &[&str]) -> Vec<String> {
    // Only the head: an article's own <meta> in the body is not the page's.
    let mut found = vec![None; keys.len()];
    for tag in tags(head_of(html), &["meta"]) {
        let (mut name, mut content) = (None, None);
        for (key, value) in tag.attributes() {
            match key.to_ascii_lowercase().as_str() {
                "property" | "name" => name = Some(value.trim().to_ascii_lowercase()),
                "content" => content = Some(value.trim()),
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
            found[at] = Some(content.to_string());
        }
    }
    found.into_iter().flatten().collect()
}

fn head_of(html: &str) -> &str {
    &html[..find_ignore_case(html, "</head>").unwrap_or(html.len())]
}

/// The address that a page gives for itself (`<link rel="canonical">`).
pub fn canonical(html: &str) -> Option<String> {
    let mut links = tags(head_of(html), &["link"]);
    let link = links.find(|link| link.get("rel").eq_ignore_ascii_case("canonical"))?;
    Some(link.get("href")).filter(|href| !href.is_empty())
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

/// What a page is called, without the name of its site after it.
fn title(html: &str) -> Option<String> {
    let line = |text: &str| js::collapse_ws(&crate::text::decode_entities(text));
    let named = metas(html, &["og:title", "twitter:title"]);
    let title = named.first().map(|title| line(title)).or_else(|| {
        let start = find_ignore_case(html, "<title")?;
        let (_, text) = html.get(start..)?.split_once('>')?;
        Some(line(text.get(..find_ignore_case(text, "</title")?)?))
    })?;
    let title = title.trim();
    let site = metas(html, &["og:site_name"]);
    let site = site.first().map(|site| line(site).trim().to_string());
    let own = site
        .as_deref()
        .filter(|site| !site.is_empty())
        .and_then(|site| {
            let at = title.len().checked_sub(site.len())?;
            let (own, end) = title.split_at_checked(at)?;
            end.eq_ignore_ascii_case(site).then(|| {
                let own = own.trim_end();
                let bare = own.trim_end_matches(['|', '-', '–', '—', '·', '•', ':', '»']);
                (bare.len() < own.len() || own.is_empty()).then(|| bare.trim_end())
            })?
        })
        .unwrap_or(title);
    (!own.is_empty() && own.chars().count() <= 300).then(|| own.to_string())
}

/// Whether a page's name is its own, seen from its address: it has a word of
/// that. Some sites are called the same on all pages.
fn is_of(title: &str, link: &str) -> bool {
    let address = url::Url::parse(link).ok();
    let last = address.as_ref().and_then(|address| {
        let mut parts = address.path_segments()?;
        parts.rfind(|part| !part.is_empty()).map(str::to_string)
    });
    let last: String = last
        .unwrap_or_default()
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let words = |text: &str| -> Vec<String> {
        text.split(|c: char| !c.is_ascii_alphabetic())
            .filter(|word| word.len() >= 3)
            .map(str::to_ascii_lowercase)
            .collect()
    };
    let named = words(title);
    // A number for an address, or a title in another script: nothing to
    // compare.
    words(&last).is_empty() || named.is_empty() || named.iter().any(|word| last.contains(word))
}

/// When the article of a page came out, as it says for programs.
fn published(html: &str) -> Option<chrono::DateTime<chrono::Utc>> {
    const DAYS: [&str; 7] = [
        "article:published_time",
        "og:article:published_time",
        "article:published",
        "datepublished",
        "parsely-pub-date",
        "dc.date.issued",
        "date",
    ];
    let named = metas(html, &DAYS);
    let named = named
        .iter()
        .find_map(|day| crate::text::parse_date_str(day));
    // (schema.org; the article is the first thing it has with a day.)
    let data = || {
        let mut found = html.match_indices("\"datePublished\"").take(5);
        found.find_map(|(at, name)| {
            let rest = html[at + name.len()..].trim_start().strip_prefix(':')?;
            let day = rest.trim_start().strip_prefix('"')?;
            crate::text::parse_date_str(&day[..day.find('"').filter(|end| *end < 50)?])
        })
    };
    // The only time on the page.
    let shown = || {
        let times = tags(html, &["time"]).map(|time| time.get("datetime"));
        let mut times = times.filter(|time| !time.is_empty());
        let first = times.next()?;
        let only = times.all(|time| time == first);
        crate::text::parse_date_str(&first).filter(|_| only)
    };
    named.or_else(data).or_else(shown)
}

/// What the head of a page says (fetched once per 6 hours).
/// `all`: also what it says about the article.
pub async fn lookup(link: &str, all: bool, cancel: &CancellationToken) -> Head {
    if !(link.starts_with("https://") || link.starts_with("http://")) {
        return Head::default();
    }
    if let Some((head, at)) = PAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(link)
        .cloned()
        && at.elapsed() < TTL
    {
        return head;
    }
    let response = http::public(http::get(http::Get {
        url: link,
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(8_000),
        first: Some(MAX_PAGE),
    }))
    .await;
    let (head, remember) = match &response {
        Ok(page) => {
            let html = page.header("content-type").is_none_or(|t| {
                let t = t.trim_start().to_ascii_lowercase();
                t.starts_with("text/html") || t.starts_with("application/xhtml")
            });
            let head = ((200..300).contains(&page.status) && html)
                .then(|| Head::of(&page.body, page.address(link), all));
            (head.unwrap_or_default(), true)
        }
        // A page that answers with an error has no image either; a network
        // failure is tried again next time.
        Err(error) => (Head::default(), error.status().is_some()),
    };
    crate::diag::expert(
        "delivery.ogimage",
        serde_json::json!({ "url": link, "image": head.image, "title": head.title }),
    );
    if remember {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if pages.len() >= MAX_REMEMBERED {
            pages.retain(|_, (_, at)| at.elapsed() < TTL);
            if pages.len() >= MAX_REMEMBERED {
                pages.clear();
            }
        }
        pages.insert(link.to_string(), (head.clone(), Instant::now()));
    }
    head
}

/// An entry under the name of its page, when all there was to call it is its
/// address (`"titleFrom": "address"`, a sitemap): "Partnernetworkannouncement"
/// is "Introducing the SpaceX Super Intelligence Partner Network". Its identity
/// is its link, so the name may change.
pub async fn with_page_title(entry: &Value, cancel: &CancellationToken) -> Option<Value> {
    if js::get(entry, "titleFrom") != "address" || !crate::text::tidy() {
        return None;
    }
    let link = js::trimmed_str(js::get(entry, "link"))?;
    if !crate::whole::may_ask(link) {
        return None;
    }
    let title = lookup(link, false, cancel).await.title?;
    if !is_of(&title, link) {
        return None;
    }
    let mut entry = entry.clone();
    entry["title"] = Value::String(title);
    entry["titleFrom"] = Value::from("page");
    Some(entry)
}

/// Whether two entries of the feed lead to the same page, or to places in it
/// (`…/changelog#december-21`): its picture is of the page then, and was the
/// same for each of them (developers.openai.com).
fn shares_its_page<'e>(link: &str, entries: impl Iterator<Item = &'e Value>) -> bool {
    let page = |link: &str| link.split('#').next().unwrap_or("").to_string();
    let this = page(link);
    let links = entries.filter_map(|entry| js::trimmed_str(js::get(entry, "link")));
    links.filter(|link| page(link) == this).take(2).count() == 2
}

/// Whether two other pages of the same site name this picture as well: it is
/// the sign of the site (the eye of seclists.org), not of the article.
fn is_of_the_site(link: &str, image: &str) -> bool {
    let host = |link: &str| {
        let url = url::Url::parse(link).ok()?;
        url.host_str().map(str::to_string)
    };
    let site = host(link);
    let pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
    let same = pages.iter().filter(|(other, (head, at))| {
        *other != link
            && head.image.as_deref() == Some(image)
            && at.elapsed() < TTL
            && host(other) == site
    });
    same.take(2).count() == 2
}

/// The entry with its image filled from the article page, when the channel
/// asks for it and the entry has none. `entries`: all of its feed.
pub async fn with_page_image<'e>(
    channel_raw: &Value,
    entry: &Value,
    entries: impl Iterator<Item = &'e Value>,
    cancel: &CancellationToken,
) -> Option<Value> {
    if !wanted(channel_raw) || js::trimmed_str(js::get(entry, "enclosure")).is_some() {
        return None;
    }
    let link = js::trimmed_str(js::get(entry, "link"))?;
    let tidy = crate::text::tidy();
    if !crate::whole::may_ask(link) || tidy && shares_its_page(link, entries) {
        return None;
    }
    let image = lookup(link, false, cancel).await.image?;
    if tidy && is_of_the_site(link, &image) {
        return None;
    }
    let mut entry = entry.clone();
    entry["enclosure"] = Value::String(image);
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_picture_that_is_of_the_site() {
        let entries = [
            json!({ "link": "https://a.example/changelog#december-21" }),
            json!({ "link": "https://a.example/changelog#december-20" }),
            json!({ "link": "https://a.example/news/1#top" }),
            json!({ "link": "https://b.example/log", "title": "One" }),
            json!({ "link": "https://b.example/log", "title": "Two" }),
        ];
        let shares = |link: &str| shares_its_page(link, entries.iter());
        assert!(shares("https://a.example/changelog#december-21"));
        assert!(shares("https://b.example/log"));
        assert!(!shares("https://a.example/news/1#top"));
        assert!(!shares("https://a.example/news/2"));
        let logo = "https://lists-test.example/logo.png";
        let seen = |page: &str, image: &str| {
            let head = Head {
                image: Some(image.to_string()),
                ..Head::default()
            };
            let mut pages = PAGES.lock().unwrap();
            pages.insert(page.to_string(), (head, Instant::now()));
        };
        seen("https://lists-test.example/1", logo);
        seen("https://other-test.example/1", logo);
        assert!(!is_of_the_site("https://lists-test.example/3", logo));
        seen("https://lists-test.example/2", logo);
        assert!(is_of_the_site("https://lists-test.example/3", logo));
        assert!(!is_of_the_site("https://lists-test.example/2", logo));
        assert!(!is_of_the_site(
            "https://lists-test.example/3",
            "https://lists-test.example/3.png"
        ));
    }

    /// bevy.org, pcsx2.net and shkspr.mobi write them without quotes, NVIDIA
    /// has a `>` in one: "https:" was read, and what follows was lost.
    #[test]
    fn values_without_quotes_and_with_a_sign_of_an_end() {
        let page = r#"<head><meta property=og:image content=https://a.example/x.png><meta name=description content="a > b"><meta property=og:title content='A name'>
            <link rel=canonical href=https://a.example/x/ /></head>"#;
        assert_eq!(
            metas(page, &["og:image", "description", "og:title"]),
            ["https://a.example/x.png", "a > b", "A name"]
        );
        assert_eq!(canonical(page).as_deref(), Some("https://a.example/x/"));
    }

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

    #[test]
    fn when_the_article_of_a_page_came_out() {
        let day = |html: &str| published(html).map(crate::text::iso);
        for (html, says) in [
            (
                r#"<head><meta property="article:published_time" content="2026-12-24T09:30:00+01:00"></head>"#,
                Some("2026-12-24T08:30:00.000Z"),
            ),
            (
                r#"<head><meta name="date" content="2026-12-24"></head>"#,
                Some("2026-12-24T00:00:00.000Z"),
            ),
            (
                r#"<head></head><script type="application/ld+json">{"@type":"NewsArticle", "datePublished" : "2025-05-05T10:00:00Z", "dateModified":"2026-12-24T10:00:00Z"}</script>"#,
                Some("2025-05-05T10:00:00.000Z"),
            ),
            (
                r#"<p><time datetime="2026-12-24T10:00:00Z">Dec 24</time> <time datetime="2026-12-24T10:00:00Z">2 days ago</time></p>"#,
                Some("2026-12-24T10:00:00.000Z"),
            ),
            (
                r#"<time datetime="2026-12-24">Dec 24</time><time datetime="2026-12-20">Another one</time>"#,
                None,
            ),
            (r#"<script>{"datePublished":null}{"datePublished":""#, None),
            (r#"<head><meta name="date" content="soon"></head>"#, None),
            ("", None),
        ] {
            assert_eq!(day(html).as_deref(), says, "{html}");
        }
    }

    #[test]
    fn what_a_page_is_called() {
        let page = |head: &str| title(&format!("<html><head>{head}</head><body></body></html>"));
        // spacexsi.com, 25.12.2026.
        let news = r#"<title>Introducing the SpaceX Super Intelligence Partner Network</title><meta property="og:title" content="Introducing the SpaceX Super Intelligence Partner Network"/><meta property="og:site_name" content="SpaceX Super Intelligence"/>"#;
        let name = "Introducing the SpaceX Super Intelligence Partner Network";
        assert_eq!(page(news).as_deref(), Some(name));
        for (head, name) in [
            (
                "<title>\n  Grok 4.7 &amp; more | Example News </title><meta property='og:site_name' content='Example news'>",
                Some("Grok 4.7 & more"),
            ),
            (
                "<title>Grok 4.7</title><meta name=\"twitter:title\" content=\"Grok 4.7 is here\">",
                Some("Grok 4.7 is here"),
            ),
            // The name belongs to the sentence.
            (
                "<title>What is new in Example</title><meta property='og:site_name' content='Example'>",
                Some("What is new in Example"),
            ),
            (
                "<title>Example</title><meta property='og:site_name' content='Example'>",
                None,
            ),
            ("<title></title>", None),
            ("<title>never closed", None),
            ("", None),
        ] {
            assert_eq!(page(head).as_deref(), name, "{head}");
        }
        for (title, link, own) in [
            (
                name,
                "https://a.example/news/partnernetworkannouncement",
                true,
            ),
            ("Grok 4.7", "https://a.example/news/grok-4-7/", true),
            (
                "Welcome to our site",
                "https://a.example/news/grok-4-7",
                false,
            ),
            ("Żółw w wodzie", "https://a.example/a/123", true),
            ("新しい記事", "https://a.example/news/new-article", true),
        ] {
            assert_eq!(is_of(title, link), own, "{title}");
        }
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
            with_page_image(
                &json!({ "OgImage": true }),
                &entry,
                std::iter::once(&entry),
                &cancel
            )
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
        assert!(
            with_page_image(&json!({}), &entry, std::iter::once(&entry), &cancel)
                .await
                .is_none()
        );
        // Asked for, but the entry has an image.
        let with_image = json!({ "link": "https://a/1", "enclosure": "https://a/1.jpg" });
        assert!(
            with_page_image(
                &json!({ "OgImage": true }),
                &with_image,
                std::iter::once(&with_image),
                &cancel
            )
            .await
            .is_none()
        );
        // Asked for, but the link is not http(s): never fetched.
        assert!(
            with_page_image(
                &json!({ "OgImage": true }),
                &entry,
                std::iter::once(&entry),
                &cancel
            )
            .await
            .is_none()
        );
    }
}
