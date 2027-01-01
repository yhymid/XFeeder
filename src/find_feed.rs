//! The feed of a web page (`Settings.FindFeeds`).
//!
//! People give a site's address where its feed's belongs. A page that names
//! its feed in its head (`<link rel="alternate">`) is followed at once
//! (`parsers::discover_feed`); one that names none there and shows no
//! entries is searched, in this order:
//!
//! 1. feeds it names farther down (Eurogamer: 100 KB into the page);
//! 2. links that look like a feed's address or are called "RSS";
//! 3. its blog or news page, when it is a site's front page;
//! 4. the addresses programs give their feeds (`/feed/` of WordPress, …).
//!
//! What is found has to be a feed with entries. This module only reads the
//! page; `feed::Pipeline::search` asks for the addresses.
use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use url::Url;

use crate::js;
use crate::tag::tags;

/// `Settings.FindFeeds`: on unless `false`. With `false` a page is read at
/// every check and only a feed named in its head is followed.
pub fn enabled(root: &Value) -> bool {
    js::get(js::get(root, "Settings"), "FindFeeds") != &json!(false)
}

/// Where the feed of a page may be, the likeliest first in each list.
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    /// Named by the page (`<link rel="alternate">`), wherever that stands.
    pub named: Vec<String>,
    /// Links that look like a feed's address or are called "RSS".
    pub linked: Vec<String>,
    /// The blog or news page a front page links to.
    pub blog: Option<String>,
    /// Addresses programs give the feed of such a page.
    pub usual: Vec<String>,
    /// The page is made by WordPress: `usual` is almost certain.
    pub wordpress: bool,
    /// Feeds of the site that are not this page's, or one of many: named in
    /// the log, not read.
    pub others: Vec<String>,
}

const LINKS_MAX: usize = 4;

static HIDDEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<!--.*?-->|<(?:script|style|template|svg)(?-u:\b).*?</(?:script|style|template|svg)\s*>",
    )
    .expect("static regex")
});
/// The address relative links of the page start from: `<base href>`, or
/// the page's own (after its redirects).
pub fn base_of(page: &str, html: &str) -> Option<Url> {
    let page = Url::parse(page).ok()?;
    // Only a page's head holds it, long before any limit here.
    let mut end = html.len().min(64 * 1024);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let named = tags(&html[..end], &["base"])
        .next()
        .map(|base| base.get("href"))
        .filter(|href| !href.is_empty())
        .and_then(|href| page.join(&href).ok())
        .filter(|base| matches!(base.scheme(), "http" | "https"));
    Some(named.unwrap_or(page))
}

/// The host without `www.`.
fn host(url: &Url) -> String {
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    host.strip_prefix("www.").map_or(host.clone(), String::from)
}

/// The same site: the same host, a part of it, or the same name under
/// another part (`blog.example.com`, `www.example.com`).
fn same_site(a: &Url, b: &Url) -> bool {
    let (a, b) = (host(a), host(b));
    if a == b || a.ends_with(&format!(".{b}")) || b.ends_with(&format!(".{a}")) {
        return true;
    }
    // `example.com`; not `com.pl` or `co.uk`, which many sites share.
    let name = |host: &str| {
        let mut labels = host.rsplit('.');
        let (top, second) = (labels.next()?, labels.next()?);
        (second.len() > 3 && labels.next().is_some()).then(|| format!("{second}.{top}"))
    };
    name(&a).is_some_and(|name| b == name || b.ends_with(&format!(".{name}")))
}

/// Hosts that keep feeds for other sites.
fn feed_host(url: &Url) -> bool {
    let host = host(url);
    ["feeds.", "feed.", "rss."]
        .iter()
        .any(|start| host.starts_with(start))
        || host.contains("feedburner.")
}

fn segments(url: &Url) -> Vec<String> {
    url.path_segments()
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_lowercase)
        .collect()
}

/// Whether the feed at `feed` is that of the page at `page`, by its address:
/// `/category/news/feed/`, `/c/news/6.rss` and `/rss/tag/news` for the pages
/// `/category/news/`, `/c/news/6` and `/tag/news`.
pub fn is_feed_of(page: &Url, feed: &Url) -> bool {
    const ENDINGS: [&str; 10] = [
        "rss", "atom", "rdf", "xml", "json", "html", "htm", "php", "asp", "aspx",
    ];
    let bare = |url: &Url| {
        let mut parts = segments(url);
        if let [.., page, number] = parts.as_slice()
            && page == "page"
            && number.bytes().all(|b| b.is_ascii_digit())
        {
            parts.truncate(parts.len() - 2);
        }
        if let Some(last) = parts.last_mut()
            && let Some((name, ending)) = last.rsplit_once('.')
            && ENDINGS.contains(&ending)
        {
            *last = name.to_string();
        }
        parts
    };
    let (page, feed) = (bare(page), bare(feed));
    !page.is_empty() && feed.windows(page.len()).any(|part| part == page)
}

/// Whether the page is one post of a WordPress site: it names the feed of the
/// post's comments as a category names its own.
pub fn is_single_post(head: &str) -> bool {
    let number = |text: &str, before: &str| {
        let mut places = text.match_indices(before).map(|(at, _)| at + before.len());
        places.any(|at| text.as_bytes().get(at).is_some_and(u8::is_ascii_digit))
    };
    let short = tags(head, &["link"]).any(|link| {
        link.get("rel").eq_ignore_ascii_case("shortlink") && {
            let address = link.get("href");
            number(&address, "?p=") || number(&address, "?page_id=")
        }
    });
    short || number(head, "/wp/v2/posts/") || number(head, "/wp/v2/pages/")
}

/// Whether a feed's title says that it is of comments.
pub fn says_comments(title: &str) -> bool {
    let title = title.to_lowercase();
    [
        "comment",
        "koment",
        "komment",
        "coment",
        "reacties",
        "коммент",
        "комент",
        "评论",
        "評論",
        "コメント",
        "댓글",
    ]
    .iter()
    .any(|word| title.contains(word))
}

/// How much a link looks like a feed's (0 = most), or `None`. `label`: its
/// text, title and class.
fn looks_like_feed(address: &Url, label: &str) -> Option<u8> {
    const NAMES: [&str; 14] = [
        "feed",
        "rss",
        "atom",
        "_rss",
        "rss2",
        "feed.xml",
        "rss.xml",
        "atom.xml",
        "feeds.xml",
        "feed.json",
        "rss.php",
        "feed.php",
        "rss.html",
        "rss_all.xml",
    ];
    static WORD: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)(?:^|[^a-z])(?:rss|atom)(?:[^a-z]|$)").expect("regex"));
    let segments = segments(address);
    let last = segments.last().map_or("", String::as_str);
    let within = segments.iter().rev().skip(1).take(1).any(|s| {
        matches!(
            s.as_str(),
            "feed" | "feeds" | "rss" | "_rss" | "atom" | "syndication"
        )
    });
    let query = address.query().unwrap_or("").to_ascii_lowercase();
    let asked = query.split('&').any(|pair| {
        matches!(
            pair,
            "feed=rss2" | "feed=rss" | "feed=atom" | "format=rss" | "format=atom" | "rss=1"
        )
    });
    let ending = [".rss", ".atom", ".rdf"].iter().any(|e| last.ends_with(e));
    let named = WORD.is_match(label);
    let rank =
        if NAMES.contains(&last) || ending || asked || (feed_host(address) && !last.is_empty()) {
            0
        } else if within {
            1
        } else if named && !last.is_empty() {
            2
        } else {
            return None;
        };
    // A feed of comments is never the page's; one of a podcast, an author or
    // a tag only when there is no other.
    let whole = format!("{}?{query} {label}", address.path()).to_ascii_lowercase();
    if whole.contains("comment") || whole.contains("komentarz") {
        return None;
    }
    let part = ["podcast", "/tag/", "/category/", "/author/", "/user/"]
        .iter()
        .any(|word| whole.contains(word));
    Some(rank + if part { 3 } else { 0 })
}

/// Whether an address says that a feed is meant, so that a page there is a
/// feed that is gone.
pub fn is_feed_address(address: &str) -> bool {
    Url::parse(address).is_ok_and(|url| {
        let path = url.path().to_ascii_lowercase();
        looks_like_feed(&url, "").is_some() || path.ends_with(".xml") || path.ends_with(".json")
    })
}

/// A site's front page, also one per language (`/pl/`, `/en-us/`).
pub fn is_front(page: &Url) -> bool {
    let segments = segments(page);
    match segments.as_slice() {
        [] => true,
        [one] => {
            (one.len() == 2 && one.bytes().all(|b| b.is_ascii_alphabetic()))
                || (one.len() == 5 && one.as_bytes()[2] == b'-')
        }
        _ => false,
    }
}

const BLOGS: [&str; 10] = [
    "blog",
    "news",
    "posts",
    "articles",
    "journal",
    "devlog",
    "aktualnosci",
    "wiadomosci",
    "artykuly",
    "wpisy",
];

/// The page where a site keeps its posts (`/blog/`, `/pl/aktualnosci`): the
/// site's feed is its feed.
fn is_blog(page: &Url) -> bool {
    let segments = segments(page);
    segments.len() <= 2
        && segments
            .last()
            .is_some_and(|last| BLOGS.contains(&last.as_str()))
}

/// A site's front page or its blog, by the address alone. `/rss.xml` and
/// `/?feed=rss2` are feeds, even when the site refuses them.
pub fn is_site(page: &str) -> bool {
    const PAGES: [&str; 6] = ["html", "htm", "php", "aspx", "asp", "jsp"];
    Url::parse(page).is_ok_and(|page| {
        let feed = segments(&page)
            .last()
            .and_then(|file| file.rsplit_once('.'))
            .is_some_and(|(_, kind)| !PAGES.contains(&kind))
            || page.query().is_some_and(|query| {
                let query = query.to_lowercase();
                ["feed", "rss", "atom"].iter().any(|k| query.contains(k))
            });
        if feed {
            return false;
        }
        let folder = folder(&page);
        is_front(&folder) || is_blog(&folder)
    })
}

/// The same without the pages that have a name or a question of their own
/// next to the front page (`/search.html?flats`).
pub fn is_front_page(page: &str) -> bool {
    is_site(page)
        && Url::parse(page).is_ok_and(|page| {
            let segments = segments(&page);
            let name = segments.last().and_then(|file| file.rsplit_once('.'));
            page.query().is_none()
                && name.is_none_or(|(name, _)| ["index", "default", "home"].contains(&name))
        })
}

/// The page's address as a folder: without the query, a file name's place.
fn folder(page: &Url) -> Url {
    let mut folder = page.clone();
    folder.set_query(None);
    folder.set_fragment(None);
    let path = folder.path().to_string();
    if !path.ends_with('/') {
        let last = path.rsplit('/').next().unwrap_or("");
        let path = if last.contains('.') {
            path[..path.len() - last.len()].to_string()
        } else {
            format!("{path}/")
        };
        folder.set_path(&path);
    }
    folder
}

/// Whether a page names a feed for itself.
pub fn names_one(page: &str, html: &str) -> bool {
    let kinds = [
        "application/rss+xml",
        "application/atom+xml",
        "application/feed+json",
    ];
    kinds.iter().any(|kind| html.contains(kind)) && !plan(page, html).named.is_empty()
}

/// Reads `html`, the page at `page`; empty when the site refused it.
pub fn plan(page: &str, html: &str) -> Plan {
    let (Ok(own), Some(base)) = (Url::parse(page), base_of(page, html)) else {
        return Plan::default();
    };
    let wordpress = ["/wp-content/", "/wp-json/", "/wp-includes/"]
        .iter()
        .any(|mark| html.contains(mark));
    let ghost = html.contains("content=\"Ghost ");
    let unseen = html.is_empty();
    let html: Cow<str> = HIDDEN.replace_all(html, " ");
    let folder = folder(&own);
    let front = is_front(&folder);
    let whole_site = front || is_blog(&folder);
    let is_own = |feed: &Url| {
        whole_site || (host(feed) == host(&own) && feed.path().starts_with(folder.path()))
    };
    let address = |href: &str| -> Option<Url> {
        if href.is_empty() || href.starts_with('#') || href.contains('\\') {
            return None;
        }
        let mut found = base.join(href).ok()?;
        found.set_fragment(None);
        (matches!(found.scheme(), "http" | "https") && found.as_str() != own.as_str())
            .then_some(found)
    };
    let mut plan = Plan {
        wordpress,
        ..Plan::default()
    };
    let mut linked: Vec<(u8, Url)> = Vec::new();
    let mut blogs: Vec<(usize, Url)> = Vec::new();
    for tag in tags(&html, &["link", "a"]) {
        if tag.name.eq_ignore_ascii_case("link") {
            let relation = tag.get("rel").to_ascii_lowercase();
            let kind = tag.get("type").to_ascii_lowercase();
            if relation.split_whitespace().any(|r| r == "alternate")
                && matches!(
                    kind.as_str(),
                    "application/rss+xml" | "application/atom+xml" | "application/feed+json"
                )
                && let Some(found) = address(&tag.get("href"))
                && !found.path().contains("comments")
            {
                push(&mut plan.named, &found);
            }
            continue;
        }
        let Some(found) = address(&tag.get("href")) else {
            continue;
        };
        let near = same_site(&found, &own);
        if near && front {
            let parts = segments(&found);
            let place = match parts.as_slice() {
                [] if host(&found).starts_with("blog.") => Some(0),
                [name] => BLOGS.iter().position(|blog| blog == name),
                [language, name] if language.len() == 2 || language.len() == 5 => {
                    BLOGS.iter().position(|blog| blog == name)
                }
                _ => None,
            };
            if let Some(place) = place {
                blogs.push((place, found.clone()));
            }
        }
        if !near && !feed_host(&found) {
            continue;
        }
        let end = tag.end;
        let mut stop = html[end..].find("</a").map_or(end, |at| end + at.min(300));
        while !html.is_char_boundary(stop) {
            stop -= 1;
        }
        let label = format!(
            "{} {} {} {}",
            &html[end..stop],
            tag.get("title"),
            tag.get("aria-label"),
            tag.get("class"),
        );
        if let Some(rank) = looks_like_feed(&found, &label) {
            if is_own(&found) {
                linked.push((rank, found));
            } else {
                push(&mut plan.others, &found);
            }
        }
    }
    linked.sort_by_key(|(rank, _)| *rank);
    for (_, found) in &linked {
        push(&mut plan.linked, found);
    }
    plan.linked.retain(|url| !plan.named.contains(url));
    // A list of feeds (one per mailing list, one per section): which of them
    // is wanted only the reader knows. One at the top (`/feed`) is the site's.
    let top = |url: &String| Url::parse(url).is_ok_and(|url| segments(&url).len() <= 1);
    if plan.linked.len() >= 3 && !plan.linked.first().is_some_and(top) {
        plan.others = std::mem::take(&mut plan.linked);
    }
    plan.linked.truncate(LINKS_MAX);
    plan.named.truncate(LINKS_MAX);
    plan.others.truncate(LINKS_MAX);
    blogs.sort_by_key(|(place, _)| *place);
    plan.blog = blogs.into_iter().next().map(|(_, url)| url.to_string());
    let usual: &[&str] = if wordpress {
        &["feed/"]
    } else if ghost {
        &["rss/"]
    } else if whole_site && unseen {
        // WordPress leads `/feed` to `/feed/`; a firewall may let only the
        // second through (BleepingComputer, Undark).
        &[
            "feed/",
            "feed",
            "rss.xml",
            "rss",
            "feed.xml",
            "index.xml",
            "atom.xml",
        ]
    } else if whole_site {
        // By how often each was a feed's address among 252 sites.
        &[
            "feed",
            "rss.xml",
            "rss",
            "feed.xml",
            "index.xml",
            "atom.xml",
        ]
    } else {
        &["feed", "rss"]
    };
    plan.usual = usual
        .iter()
        .filter_map(|name| folder.join(name).ok())
        .map(String::from)
        .filter(|url| {
            let same = |other: &String| other.trim_end_matches('/') == url.trim_end_matches('/');
            !plan.named.iter().any(same) && !plan.linked.iter().any(same)
        })
        .collect();
    plan
}

/// The calendar of a page that shows one: the events of a club or a museum,
/// not its blog, whose feed the page names as well. Such a page
///
/// - is made by The Events Calendar for WordPress and names its calendar in
///   the head,
/// - offers one to subscribe (`webcal://`, `text/calendar`) whose address
///   lies under its own, or
/// - shows one of Google's in a frame.
///
/// A front page has all of that only beside its news. Several calendars are
/// a list: which of them is wanted only the reader knows.
pub fn calendar_of(page: &str, html: &str) -> Option<String> {
    if !["text/calendar", "webcal", "calendar.google.com"]
        .iter()
        .any(|word| html.contains(word))
    {
        return None;
    }
    let (own, base) = (Url::parse(page).ok()?, base_of(page, html)?);
    let folder = folder(&own);
    if is_front(&folder) {
        return None;
    }
    let html = HIDDEN.replace_all(html, " ");
    let (mut named, mut offered, mut framed) = (Vec::new(), Vec::new(), Vec::new());
    let mut of_events = false;
    for tag in tags(&html, &["a", "body", "iframe", "link"]) {
        match tag.name.to_ascii_lowercase().as_str() {
            "body" => of_events = tag.get("class").contains("post-type-archive-tribe_events"),
            "iframe" => {
                let shown = base.join(&tag.get("src")).ok();
                let shown = shown.filter(|url| url.path().starts_with("/calendar/embed"));
                let file = shown.and_then(|url| crate::calendar::address(url.as_str()));
                framed.extend(file.and_then(|file| Url::parse(&file).ok()));
            }
            "link" => {
                let is = |name: &str, value: &str| tag.get(name).eq_ignore_ascii_case(value);
                if is("rel", "alternate") && is("type", "text/calendar") {
                    named.extend(base.join(&tag.get("href")).ok());
                }
            }
            _ => {
                let over_https = crate::calendar::over_https(&tag.get("href"));
                offered.extend(over_https.and_then(|url| Url::parse(&url).ok()));
            }
        }
    }
    let one = |mut all: Vec<Url>| {
        all.retain(|url| matches!(url.scheme(), "http" | "https") && *url != own);
        all.sort();
        all.dedup();
        (all.len() == 1).then(|| all.remove(0))
    };
    let below = |url: &Url| host(url) == host(&own) && url.path().starts_with(folder.path());
    let named = one(named);
    let found = named
        .clone()
        .filter(|_| of_events)
        .or_else(|| named.filter(below))
        .or_else(|| one(offered).filter(below))
        .or_else(|| one(framed));
    found.map(String::from)
}

fn push(list: &mut Vec<String>, url: &Url) {
    if !list.iter().any(|other| other == url.as_str()) {
        list.push(url.to_string());
    }
}

/// `body` is a feed (RSS, Atom, RDF or JSON Feed) with at least one entry.
pub fn holds_entries(address: &str, body: &crate::parsers::Body) -> bool {
    if let Some(json) = &body.json {
        return js::to_string_or_empty(&json["version"]).contains("jsonfeed.org")
            && json["items"].as_array().is_some_and(|i| !i.is_empty());
    }
    crate::parsers::is_feed_document(body)
        && (!crate::parsers::parse_atom(address, body).is_empty()
            || !crate::parsers::parse_xml(address, body).is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_calendar_of_a_page_of_events() {
        let of = |page: &str, html: &str| calendar_of(page, html);
        // The Events Calendar for WordPress, in the site's own language.
        let head = r#"<html><head>
            <link rel="alternate" type="application/rss+xml" href="https://a.example/pl/feed/">
            <link rel="alternate" type="text/calendar" href="https://a.example/pl/events/?ical=1">
            </head><body class="BODY"><a href="webcal://a.example/pl/?post_type=tribe_events&#038;ical=1">iCalendar</a>"#;
        let events = head.replace("BODY", "archive post-type-archive-tribe_events tribe-no-js");
        let calendar = Some("https://a.example/pl/events/?ical=1".to_string());
        assert_eq!(of("https://a.example/pl/wydarzenia/", &events), calendar);
        // The same link stands on all pages of the site.
        let article = head.replace("BODY", "single");
        assert_eq!(of("https://a.example/pl/wydarzenia/", &article), None);
        assert_eq!(of("https://a.example/pl/events/", &article), calendar);
        assert_eq!(of("https://a.example/pl/", &events), None);

        // One to subscribe, below the page (GNOME); not one of another site.
        let page = r#"<a href="webcal://release.example/calendar/schedule.ics">Subscribe</a>
            <a href="/calendar/schedule.ics">Download</a>"#;
        let calendar = Some("https://release.example/calendar/schedule.ics".to_string());
        for (at, found) in [
            ("https://release.example/calendar/", &calendar),
            ("https://release.example/calendar", &calendar),
            ("https://release.example/calendar/index.html", &calendar),
            ("https://release.example/", &None),
            ("https://release.example/news/", &None),
            ("https://other.example/calendar/", &None),
        ] {
            assert_eq!(&of(at, page), found, "{at}");
        }
        // A list of calendars.
        let more = format!("{page}<a href=\"webcal://release.example/calendar/team.ics\">Team</a>");
        assert_eq!(of("https://release.example/calendar/", &more), None);

        // One of Google's in a frame.
        let frame = r#"<iframe src="https://calendar.google.com/calendar/embed?src=club%40group.calendar.google.com&amp;ctz=Europe%2FWarsaw"></iframe>"#;
        let file = "https://calendar.google.com/calendar/ical/club%40group.calendar.google.com/public/basic.ics";
        assert_eq!(
            of("https://club.example/kalendarz", frame).as_deref(),
            Some(file)
        );
        assert_eq!(of("https://club.example/", frame), None);
        // (Nor one that is only written about.)
        let hidden = format!("<!-- {page} -->");
        assert_eq!(of("https://release.example/calendar/", &hidden), None);
    }

    /// A theme of Ghost: the address is filled in by a script (selfh.st).
    #[test]
    fn an_address_for_a_script_is_none() {
        let page = r#"<a :href="socials.rss" aria-label="RSS">RSS</a><a href="/feed.xml">RSS</a>"#;
        let plan = plan("https://a.example/", page);
        assert_eq!(plan.linked, ["https://a.example/feed.xml"]);
    }

    #[test]
    fn links_start_from_the_page_or_its_own_base() {
        let base = |page: &str, html: &str| base_of(page, html).unwrap().to_string();
        let page = "https://example.com/blog/post";
        assert_eq!(base(page, "<head><title>T</title></head>"), page);
        assert_eq!(
            base(page, r#"<head><base href="/7/"/></head>"#),
            "https://example.com/7/"
        );
        assert_eq!(
            base(
                page,
                "<BASE target=_blank href='https://cdn.example.com/x/'>"
            ),
            "https://cdn.example.com/x/"
        );
        for nothing in [
            r#"<base href="">"#,
            r#"<base href="javascript:x">"#,
            "<base>",
        ] {
            assert_eq!(base(page, nothing), page, "{nothing}");
        }
    }

    const FRONT: &str = "https://www.example.com/";

    #[test]
    fn a_feed_is_known_by_its_address_or_its_name() {
        let linked = |html: &str| plan(FRONT, html).linked;
        for (html, feed) in [
            // CyberDefence24, PPE.pl, Nauka w Polsce, Kapitan Hack, a FeedBurner.
            (r#"<a href="/_rss">RSS</a>"#, "https://www.example.com/_rss"),
            (
                r#"<a href='/rss.html' title="x">x</a>"#,
                "https://www.example.com/rss.html",
            ),
            (
                r#"<A HREF=/rss><svg><path d="M0"/></svg></A>"#,
                "https://www.example.com/rss",
            ),
            (
                r#"<a href="https://example.com/feed/#top"></a>"#,
                "https://example.com/feed/",
            ),
            (
                r#"<a href="http://feeds.feedburner.com/example">Subscribe</a>"#,
                "http://feeds.feedburner.com/example",
            ),
            (
                r#"<a class="icon-rss" href="/blog.xml"></a>"#,
                "https://www.example.com/blog.xml",
            ),
            (
                r#"<a href="/feeds/latest">Feed</a>"#,
                "https://www.example.com/feeds/latest",
            ),
            (
                r#"<a href="?rss=1&amp;mode=front">x</a>"#,
                "https://www.example.com/?rss=1&mode=front",
            ),
            (
                r#"<a href="https://blog.example.com/atom.xml">x</a>"#,
                "https://blog.example.com/atom.xml",
            ),
        ] {
            assert_eq!(linked(html), [feed], "{html}");
        }
        for html in [
            r#"<a href="/comments/feed/">Comments RSS</a>"#,
            r#"<a href="https://www.linkedin.com/feed/">Feed</a>"#,
            r#"<a href="/feedback">Feedback</a>"#,
            r#"<a href="/press">Press</a>"#,
            r#"<a href="mailto:rss@example.com">RSS</a>"#,
            r##"<a href="#rss">RSS</a>"##,
            r#"<!-- <a href="/feed/">RSS</a> -->"#,
            r#"<script>x = '<a href="/feed/">RSS</a>'</script>"#,
            "<a href=\"/feed/", // cut
        ] {
            assert!(linked(html).is_empty(), "{html}");
        }
        // The likeliest first; a podcast's feed last.
        assert_eq!(
            linked(
                r#"<a href="/podcast/feed/">Podcast</a><a href="/blog.xml">RSS</a><a href="/feed">f</a><a href="/feed">again</a>"#
            ),
            [
                "https://www.example.com/feed",
                "https://www.example.com/blog.xml",
                "https://www.example.com/podcast/feed/"
            ]
        );
        // Many feeds of equal rank: a list, not the site's feed (seclists.org).
        let list: String = ["dev", "announce", "bugtraq", "fulldisclosure", "cert"]
            .map(|name| format!(r#"<a href="/rss/{name}.rss">RSS Feed</a>"#))
            .concat();
        let plan = plan(FRONT, &list);
        assert!(plan.linked.is_empty());
        assert_eq!(plan.others.len(), 4);
        assert_eq!(plan.others[0], "https://www.example.com/rss/dev.rss");
    }

    #[test]
    fn a_section_takes_only_its_own_feeds() {
        let html = r#"<a href="/feed/">RSS</a><a href="/games/fps/feed/">RSS</a>"#;
        let section = plan("https://example.com/games/fps/?page=2", html);
        assert_eq!(section.linked, ["https://example.com/games/fps/feed/"]);
        assert_eq!(section.others, ["https://example.com/feed/"]);
        assert_eq!(section.blog, None);
        assert_eq!(section.usual, ["https://example.com/games/fps/rss"]);
        // A blog's page and a front page in a language are the site's.
        for page in [
            "https://example.com/blog",
            "https://example.com/pl/",
            "https://example.com/pl/aktualnosci/",
            "https://example.com/index.php",
        ] {
            assert_eq!(
                plan(page, r#"<a href="/feed/">RSS</a>"#).linked,
                ["https://example.com/feed/"],
                "{page}"
            );
        }
    }

    #[test]
    fn usual_addresses_depend_on_the_program() {
        let usual = |page: &str, html: &str| plan(page, html).usual;
        let wordpress = r#"<img src="/wp-content/uploads/a.jpg">"#;
        assert_eq!(usual(FRONT, wordpress), ["https://www.example.com/feed/"]);
        assert_eq!(
            usual("https://example.com/category/news", wordpress),
            ["https://example.com/category/news/feed/"]
        );
        assert!(is_site(FRONT) && is_site("https://example.com/pl/blog/?x=1"));
        assert!(!is_site("https://example.com/feed.xml/a") && !is_site("https://example.com/feed"));
        assert!(is_site("https://example.com/index.php?lang=pl"));
        for front in ["", "pl/", "blog", "index.html"] {
            assert!(
                is_front_page(&format!("https://example.com/{front}")),
                "{front}"
            );
        }
        for page in ["search.html?3,flat", "?q=deck", "events.html", "ads/deck"] {
            assert!(
                !is_front_page(&format!("https://example.com/{page}")),
                "{page}"
            );
        }
        for feed in [
            "rss.xml",
            "user.atom",
            "news.data?lang=en",
            "?feed=rss2",
            "index.php?format=RSS",
        ] {
            assert!(!is_site(&format!("https://example.com/{feed}")), "{feed}");
        }
        // Not twice.
        assert!(usual(FRONT, &format!(r#"{wordpress}<a href="/feed">RSS</a>"#)).is_empty());
        let ghost = r#"<meta name="generator" content="Ghost 5.8">"#;
        assert_eq!(usual(FRONT, ghost), ["https://www.example.com/rss/"]);
        let page = "<html></html>";
        assert_eq!(usual("https://example.com/blog/index.html", page).len(), 6);
        assert_eq!(
            usual("https://example.com/blog/index.html", page)[1],
            "https://example.com/blog/rss.xml"
        );
        assert_eq!(
            usual(FRONT, "")[..2].concat(),
            "https://www.example.com/feed/https://www.example.com/feed"
        );
    }

    #[test]
    fn named_feeds_count_wherever_they_stand() {
        let far = format!(
            r#"<html><head></head><body>{}<link href="/feed" type="application/rss+xml" rel="alternate"><link rel="alternate" type="application/rss+xml" href="/comments/feed"><link rel="alternate" type="application/json+oembed" href="/oembed"></body></html>"#,
            "<p>Text</p>".repeat(30_000)
        );
        assert_eq!(plan(FRONT, &far).named, ["https://www.example.com/feed"]);
    }

    #[test]
    fn a_front_page_has_a_blog() {
        let blog = |html: &str| plan(FRONT, html).blog;
        let links = r#"<a href="/about">About</a><a href="/news">News</a><a href="/blog/">Blog</a><a href="/blog/first">First</a>"#;
        assert_eq!(
            blog(links).as_deref(),
            Some("https://www.example.com/blog/")
        );
        assert_eq!(
            blog(r#"<a href="/pl/aktualnosci">A</a>"#).as_deref(),
            Some("https://www.example.com/pl/aktualnosci")
        );
        assert_eq!(
            blog(r#"<a href="https://blog.example.com/">B</a>"#).as_deref(),
            Some("https://blog.example.com/")
        );
        assert_eq!(blog(r#"<a href="https://blog.other.com/">B</a>"#), None);
        assert_eq!(plan("https://example.com/shop/", links).blog, None);
    }

    #[test]
    fn a_site_shares_its_name_not_its_country() {
        let same = |a: &str, b: &str| {
            let url = |host: &str| Url::parse(&format!("https://{host}/")).unwrap();
            same_site(&url(a), &url(b))
        };
        assert!(same("www.example.com", "example.com"));
        assert!(same("blog.example.com", "www.example.com"));
        assert!(same("science.nasa.gov", "www.nasa.gov"));
        assert!(!same("sklep.com.pl", "inny.com.pl"));
        assert!(!same("a.co.uk", "b.co.uk"));
        assert!(!same("example.com", "badexample.com"));
    }

    #[test]
    fn a_feed_holds_entries() {
        let holds = |body: &str| {
            holds_entries(
                "https://example.com/feed",
                &crate::parsers::Body::new(body.into()),
            )
        };
        assert!(holds(
            r#"<rss version="2.0"><channel><title>T</title><item><title>One</title><link>https://example.com/1</link></item></channel></rss>"#
        ));
        assert!(holds(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>T</title><entry><title>One</title><id>1</id><link href="https://example.com/1"/></entry></feed>"#
        ));
        assert!(holds(
            r#"{"version":"https://jsonfeed.org/version/1.1","items":[{"id":"1","title":"One"}]}"#
        ));
        for body in [
            r#"<rss version="2.0"><channel><title>T</title></channel></rss>"#,
            r#"<?xml version="1.0"?><urlset><url><loc>https://example.com/1</loc></url></urlset>"#,
            r#"{"items":[{"title":"One"}]}"#,
            r#"[{"title":"One","link":"https://example.com/1"}]"#,
            "<!doctype html><html></html>",
        ] {
            assert!(!holds(body), "{body}");
        }
    }
}
