//! `FullText` (per channel, off by default): an entry that comes with
//! little or no text (a title-only feed) gets the text of its article page,
//! as the post body (`contentText`) and the short text (`contentSnippet`).
//!
//! One request per article, public addresses only (the link comes from feed
//! content), the first 1 MB read, 10 s at most, only HTML. The text is
//! the page's `<article>` (or `main`, or the usual article-body classes), or
//! else the block that holds the most paragraph text, or else what the page
//! tells search engines (`articleBody`); from it, headings, paragraphs, list
//! items, quotes and code are kept, with their links, and menus, tags, share
//! buttons and links to other articles are left out.
//! Answers are remembered for an hour (at most 300 pages), so a retry or a
//! second channel does not fetch the page again.
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::byline::is_byline;
use crate::discussion;
use crate::http;
use crate::js;
use crate::whole;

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
const PARTS: &str = "h1, h2, h3, h4, h5, h6, p, ul, ol, blockquote, pre";
/// The videos among them, and as many as an article has at most.
const PLAYERS: &str = "iframe, lite-youtube, video, [data-video-url]";
const VIDEOS: usize = 20;

/// Elements inside a paragraph.
pub const INLINE: [&str; 17] = [
    "a", "abbr", "b", "br", "code", "em", "font", "i", "mark", "s", "small", "span", "strong",
    "sub", "sup", "time", "u",
];

/// What a page gave: its text, the beginning of it, and whether that is an
/// article or only what the page says about itself (`about.rs`).
#[derive(Clone, Default)]
struct Found {
    text: String,
    snippet: String,
    article: bool,
    /// The first picture in the text (only of a file, `details`).
    image: Option<String>,
    /// The page of a deal: it is the entry's own, and its `offer`.
    deal: Option<Value>,
}

type Remembered = (Option<Found>, Instant);
static PAGES: LazyLock<Mutex<HashMap<String, Remembered>>> = LazyLock::new(Default::default);

/// The last pages of a site and what their paragraphs say, all as hashes.
type Others = Vec<(u64, Vec<u64>)>;
/// By site, while the worker runs.
static SITES: LazyLock<Mutex<HashMap<String, Others>>> = LazyLock::new(Default::default);
const MAX_SITES: usize = 300;

/// The article of a page of the feed, without what the site's others say.
fn read(html: &str, address: &str, excerpt: Option<&str>) -> Option<String> {
    let site = url::Url::parse(address).ok()?.host_str()?.to_string();
    let known = |sites: &mut HashMap<String, Others>| {
        if sites.len() >= MAX_SITES && !sites.contains_key(&site) {
            sites.clear();
        }
        std::mem::take(sites.entry(site.clone()).or_default())
    };
    // Taken out while the page is read, which may take a while.
    let mut others = known(&mut SITES.lock().unwrap_or_else(|e| e.into_inner()));
    let found = article(html, address, &mut others, excerpt);
    let mut sites = SITES.lock().unwrap_or_else(|e| e.into_inner());
    sites.insert(site, others);
    found
}

/// Which entries of a channel get it (`FullText`, also from
/// `ChannelDefaults`).
#[derive(Clone, Copy, PartialEq)]
enum Wanted {
    /// None.
    No,
    /// `"short"`: those with little text.
    Short,
    /// `true`: also those whose text the feed itself cut off.
    Yes,
}

fn wanted(channel_raw: &Value) -> Wanted {
    match js::get(channel_raw, "FullText") {
        Value::Bool(true) => Wanted::Yes,
        Value::String(only) if only.eq_ignore_ascii_case("short") => Wanted::Short,
        _ => Wanted::No,
    }
}

/// How long the text of an entry is, without what an aggregator says about
/// the link ([`discussion`]).
fn text_len(entry: &Value) -> usize {
    let own = |text| match (discussion::score(text), discussion::lead(text)) {
        _ if !crate::text::tidy() => text,
        (Some(score), _) => score.text,
        (None, Some((_, rest))) => rest,
        (None, None) => text,
    };
    ["contentText", "contentSnippet"]
        .iter()
        .filter_map(|key| js::get(entry, key).as_str())
        .map(|text| own(text).trim().chars().count())
        .max()
        .unwrap_or(0)
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("static selector")
}

fn chars(element: &ElementRef) -> usize {
    element.text().map(|t| t.trim().chars().count()).sum()
}

fn has_little_text(entry: &Value) -> bool {
    text_len(entry) < SHORT
}

/// Whether `FullText` looks for more text than an entry of `source` has.
pub fn could_have_more<'l>(
    source: &str,
    entry: &Value,
    entries: impl Iterator<Item = &'l Value>,
) -> bool {
    match whole::of(source, entry, entries) {
        whole::Text::Whole => false,
        whole::Text::Summary | whole::Text::Lead | whole::Text::At(_) => true,
        whole::Text::AsLong => has_little_text(entry),
    }
}

/// What of a page is around an article, not in it.
const CHROME: &str = "script, style, nav, aside, form, footer, header, figure, noscript, button, \
                      svg, template, audio, video, canvas, dialog";

/// How much paragraphs, list items, quotes and code of `element` say,
/// without page chrome.
fn prose(element: ElementRef) -> usize {
    static CHROME_TAGS: LazyLock<HashSet<&str>> =
        LazyLock::new(|| CHROME.split(',').map(str::trim).collect());
    let mut length = 0;
    let mut open = vec![(*element, false)];
    while let Some((node, in_part)) = open.pop() {
        let in_part = match node.value() {
            Node::Text(text) => {
                length += if in_part {
                    text.trim().chars().count()
                } else {
                    0
                };
                continue;
            }
            Node::Element(tag) if CHROME_TAGS.contains(tag.name()) => continue,
            Node::Element(tag) => in_part || is_part(tag.name()),
            _ => in_part,
        };
        open.extend(node.children().map(|child| (child, in_part)));
    }
    length
}

fn is_part(tag: &str) -> bool {
    matches!(tag, "p" | "li" | "blockquote" | "pre")
}

/// Names of the place for comments.
const COMMENTS: [&str; 9] = [
    "comments",
    "comments-area",
    "comments-section",
    "comment-section",
    "comment-list",
    "commentlist",
    "comment-respond",
    "respond",
    "disqus_thread",
];

fn holds_comments(block: ElementRef) -> bool {
    let names = [block.value().attr("class"), block.value().attr("id")];
    let mut names = names.into_iter().flatten().flat_map(str::split_whitespace);
    names.any(|name| COMMENTS.iter().any(|c| c.eq_ignore_ascii_case(name)))
}

/// Whether a block is what a reader wrote under the article. (Not the word of
/// a program's comment: `<span class="comment">`.)
fn is_comment(block: ElementRef) -> bool {
    let value = block.value();
    let number = value.attr("id").and_then(|id| id.strip_prefix("comment-"));
    let is_number = |id: &str| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit());
    matches!(value.name(), "article" | "li" | "div" | "section")
        && (number.is_some_and(is_number)
            || value.attr("itemprop") == Some("comment")
            || value.classes().any(|name| name == "comment"))
}

fn is_of_a_reader(block: ElementRef) -> bool {
    let around = block.ancestors().filter_map(ElementRef::wrap);
    std::iter::once(block)
        .chain(around)
        .any(|block| holds_comments(block) || is_comment(block))
}

/// Whether a block is the foot of a page or a question about cookies. World
/// of Tanks has its news in many small blocks, and the longest paragraph of
/// the page says who owns the trademarks.
fn is_foot(block: ElementRef) -> bool {
    static FOOT: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^(?:[a-z0-9]+[_-]+)*(?:footer|copyrights?|disclaimer|cookies?|consent|gdpr)(?:[_-]+[a-z0-9]+)*$",
        )
        .expect("static")
    });
    let value = block.value();
    match value.name() {
        "footer" => return true,
        "html" | "body" => return false,
        _ => {}
    }
    let names = [value.attr("class"), value.attr("id")];
    let mut names = names.into_iter().flatten().flat_map(str::split_whitespace);
    // (Around the whole page such a name says how its foot looks.)
    names.any(|name| FOOT.is_match(name)) && block.select(&selector("h1, main")).next().is_none()
}

/// The element that holds the article.
fn container<'a>(page: &'a Html, url: &Place) -> Option<ElementRef<'a>> {
    let tidy = crate::text::tidy();
    // A forum topic is its first post, not the longest answer.
    let forum = r#"meta[name="generator"][content^="Discourse"]"#;
    if page.select(&selector(forum)).next().is_some() {
        return page
            .select(&selector(r#"[itemprop="text"]"#))
            .next()
            .filter(|post| prose(*post) >= MIN_TEXT);
    }
    let comments = selector("article, li, div, section");
    if !tidy || !page.select(&comments).any(is_comment) {
        return held(page, url, true).unwrap_or(None);
    }
    // Where everything is a comment, the first of them is the text (an issue
    // of Forgejo).
    held(page, url, false)
        .or_else(|| held(page, url, true))
        .flatten()
}

/// The element that holds the article; `Some(None)`: the page has it, but no
/// text worth reading. `readers`: also in what is called a comment.
fn held<'a>(page: &'a Html, url: &Place, readers: bool) -> Option<Option<ElementRef<'a>>> {
    let tidy = crate::text::tidy();
    // The block whose paragraphs hold the most text; a quote's count for the
    // block that quotes.
    let mut scores = HashMap::new();
    for paragraph in page.select(&selector("p")) {
        let block = paragraph
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|a| !matches!(a.value().name(), "blockquote" | "li" | "ul" | "ol"));
        if let Some(block) = block {
            *scores.entry(block.id()).or_insert(0usize) += prose(paragraph);
        }
    }
    let mut scores: Vec<_> = scores.into_iter().collect();
    scores.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    let block = scores.into_iter().find(|(id, _)| {
        let block = page.tree.get(*id).into_iter();
        let around = block.flat_map(|b| std::iter::once(b).chain(b.ancestors()));
        let mut around = around.filter_map(ElementRef::wrap);
        !around.any(|block| {
            holds_comments(block) || tidy && is_foot(block) || !readers && is_comment(block)
        })
    });
    // A note of a line or two, which the feed has, too: what stands around it
    // on the page is no text of it, however much (Schneier's Friday squids).
    let best = block.and_then(|(id, _)| page.tree.get(id).and_then(ElementRef::wrap));
    if tidy
        && let (Some(best), Some(note)) = (best, note(page))
        && (best == note || best.ancestors().any(|around| around.id() == note.id()))
    {
        return Some(None);
    }
    // Next to it an `<article>` with little text is a teaser of another one.
    let enough = MIN_TEXT.max(block.map_or(0, |(_, score)| score / 2));
    for css in CONTAINERS {
        // One inside another holds no more text than the outer one; leaving
        // it out keeps the count linear on a page that nests hundreds.
        let mut seen = HashSet::new();
        let mut best = (enough, None);
        for found in page.select(&selector(css)) {
            let inside = found.ancestors().any(|a| seen.contains(&a.id()));
            seen.insert(found.id());
            if !inside && (readers || !is_of_a_reader(found)) {
                let length = prose(found);
                if length >= best.0 {
                    best = (length, Some(found));
                }
            }
        }
        if let Some(found) = best.1 {
            return Some(Some(whole(found, url)));
        }
    }
    best.map(|block| whole(block, url))
        .filter(|block| prose(*block) >= MIN_TEXT)
        .map(Some)
}

/// The one `<article>` of a page, when it has little text under the title of
/// the page.
fn note(page: &Html) -> Option<ElementRef<'_>> {
    let articles = selector("article");
    let mut articles = page
        .select(&articles)
        .filter(|article| !is_comment(*article));
    let note = articles.next().filter(|_| articles.next().is_none())?;
    let heading = note.select(&selector("h1, h2, h3")).next()?;
    (prose(note) < MIN_TEXT && says_title(heading, &page_title(page))).then_some(note)
}

/// The text of an article without paragraphs: lines in a block, parted by
/// `<br>` (FINAL FANTASY XIV's Lodestone, DistroWatch). In the page's only
/// `<article>`, or else a long one outside of menus and forms; a question on
/// Hacker News.
fn lines_in_a_block(page: &Html, found: bool) -> Option<ElementRef<'_>> {
    let question = page.select(&selector("table.fatitem .toptext")).next();
    if question.is_some() {
        return question;
    }
    let tag = selector("article");
    let mut articles = page.select(&tag);
    let article = articles.next().filter(|_| articles.next().is_none());
    let (root, least) = match article.filter(|article| prose(*article) < MIN_TEXT) {
        // What was found stands elsewhere: the page's foot.
        Some(article) => (*article, MIN_TEXT),
        None if found => return None,
        None => (page.tree.root(), MIN_TEXT * 2),
    };
    let mut lengths = HashMap::new();
    for node in root.descendants() {
        let Node::Text(text) = node.value() else {
            continue;
        };
        let length = text.trim().chars().count();
        let mut around = node.ancestors().filter_map(ElementRef::wrap);
        let mut linked = false;
        let block = around.find(|e| {
            linked |= e.value().name() == "a";
            !INLINE.contains(&e.value().name())
        });
        if let Some(block) = block.filter(|_| length > 0 && !linked)
            && matches!(
                block.value().name(),
                "div" | "td" | "section" | "article" | "main" | "center"
            )
        {
            *lengths.entry(block.id()).or_insert(0usize) += length;
        }
    }
    let (id, _) = lengths
        .into_iter()
        .filter(|(_, length)| *length >= least)
        .max_by_key(|(_, length)| *length)?;
    let block = page.tree.get(id).and_then(ElementRef::wrap)?;
    let chrome = |e: ElementRef| CHROME.split(',').any(|tag| tag.trim() == e.value().name());
    let mut around = block.ancestors().filter_map(ElementRef::wrap);
    let readers = crate::text::tidy() && is_of_a_reader(block);
    (!around.any(chrome) && !readers).then_some(block)
}

/// Whether a block presents another article: it has a heading that links to
/// it, or begins with a link.
fn is_teaser(block: ElementRef, url: &Place) -> bool {
    let home = |a: ElementRef| leads(a.value().attr("href").unwrap_or(""), url) == Leads::Home;
    let first = block
        .descendants()
        .find(|node| node.value().as_text().is_some_and(|t| !t.trim().is_empty()));
    let first_link = first.and_then(|text| {
        text.ancestors()
            .filter_map(ElementRef::wrap)
            .find(|e| e.value().name() == "a")
    });
    first_link.is_some_and(home)
        || block
            .select(&selector(
                "h1 a[href], h2 a[href], h3 a[href], h4 a[href], h5 a[href], h6 a[href]",
            ))
            .take(20)
            .any(home)
}

/// An article cut into blocks that stand next to one another (a page
/// builder's sections): what holds them all.
fn whole<'a>(block: ElementRef<'a>, url: &Place) -> ElementRef<'a> {
    let kind = |e: &ElementRef| {
        let class = e.value().classes().next().map(str::to_string);
        (e.value().name().to_string(), class)
    };
    let (mut root, mut node, mut length) = (block, block, prose(block));
    for _ in 0..6 {
        let Some(parent) = node.parent().and_then(ElementRef::wrap) else {
            break;
        };
        if matches!(parent.value().name(), "body" | "html") {
            break;
        }
        let own = kind(&node);
        let next_to_it: Vec<_> = parent
            .children()
            .filter_map(ElementRef::wrap)
            .filter(|c| c.id() != node.id() && own.1.is_some() && kind(c) == own)
            .collect();
        let posts = next_to_it.iter().take(50).any(|c| is_teaser(*c, url));
        let text: usize = next_to_it.iter().map(|c| prose(*c)).sum();
        let all = prose(parent);
        if !posts && text * 2 >= MIN_TEXT {
            (root, length) = (parent, all);
        } else if all * 10 > length * 11 {
            break;
        }
        node = parent;
    }
    root
}

/// Where a link of an article leads.
#[derive(PartialEq)]
enum Leads {
    /// To another page of the same site.
    Home,
    /// To a share button's address, or nowhere (a menu, "Copy link").
    Share,
    /// To a part of this page (a table of contents, a heading's own link).
    Section,
    /// To this page.
    Here,
    Out,
}

/// Where a page is, and where its relative links start (`<base href>`).
struct Place {
    page: url::Url,
    base: url::Url,
}

fn leads(href: &str, at: &Place) -> Leads {
    let href = href.trim();
    if href.is_empty() || href == "#" || href.starts_with("javascript:") {
        return Leads::Share;
    }
    let Ok(target) = at.base.join(href) else {
        return Leads::Share;
    };
    let page = &at.page;
    let host = |u: &url::Url| {
        u.host_str()
            .map(|h| h.trim_start_matches("www.").to_string())
    };
    if shares(&target) {
        Leads::Share
    } else if host(&target) != host(page) {
        Leads::Out
    } else if target.path().trim_end_matches('/') == page.path().trim_end_matches('/') {
        if target.fragment().is_some_and(|f| !f.is_empty()) {
            Leads::Section
        } else {
            Leads::Here
        }
    } else {
        Leads::Home
    }
}

/// Whether an address is a share button's: a post, a mail or a bookmark
/// about the page it is on.
pub(crate) fn shares(target: &url::Url) -> bool {
    if matches!(target.scheme(), "mailto" | "whatsapp" | "tg" | "sms") {
        return true;
    }
    let site = target.host_str().unwrap_or("").trim_start_matches("www.");
    let path = target.path().trim_end_matches('/');
    match site {
        "twitter.com" | "x.com" | "bsky.app" | "threads.net" | "threads.com" => {
            path.starts_with("/intent/")
                || path == "/share"
                || path == "/intent"
                // (The address of 2009, still at Slashdot.)
                || path == "/home" && target.query().is_some_and(|q| q.starts_with("status="))
        }
        "facebook.com" => path.starts_with("/sharer") || path.starts_with("/dialog/"),
        "linkedin.com" => path.starts_with("/share"),
        "reddit.com" | "old.reddit.com" => path == "/submit",
        "pinterest.com" => path.starts_with("/pin/create"),
        "t.me" | "telegram.me" => path.starts_with("/share"),
        "news.ycombinator.com" => path == "/submitlink",
        "vk.com" => path == "/share.php",
        "tumblr.com" => path.starts_with("/widgets/share") || path == "/share",
        "wykop.pl" => path.starts_with("/dodaj"),
        "line.me" | "social-plugins.line.me" => path.contains("/share") || path.contains("/msg"),
        "wa.me"
        | "api.whatsapp.com"
        | "getpocket.com"
        | "mastodonshare.com"
        | "toot.kytta.dev"
        | "share.flipboard.com" => true,
        _ => false,
    }
}

/// How much `element` says besides its links, and where those lead (the
/// first hundreds: a page nested on purpose would cost seconds).
fn links(element: ElementRef, page: &Place) -> (usize, Vec<Leads>) {
    let anchors = selector("a[href]");
    let mut linked = 0;
    let mut targets = Vec::new();
    for anchor in element.select(&anchors).take(300) {
        linked += chars(&anchor);
        targets.push(leads(anchor.value().attr("href").unwrap_or(""), page));
    }
    // A heading in a link: a card of another article, a line of the contents.
    if targets.is_empty()
        && element.value().name().starts_with('h')
        && let Some((link, address)) = element
            .ancestors()
            .filter_map(ElementRef::wrap)
            .take(6)
            .find_map(|e| Some((e, e.value().attr("href")?)))
    {
        // (A heading may link to itself.)
        let own = |id: &str| {
            let mut parts = link.descendants().filter_map(ElementRef::wrap);
            parts.any(|e| e.value().id() == Some(id))
        };
        return match address.split_once('#') {
            Some((_, id)) if own(id) => (chars(&element), Vec::new()),
            _ => match leads(address, page) {
                Leads::Section => (0, vec![Leads::Here]),
                leads => (0, vec![leads]),
            },
        };
    }
    (chars(&element).saturating_sub(linked), targets)
}

/// Whose picture stands above the article.
const CREDITS: [&str; 20] = [
    "lead image:",
    "lead image by ",
    "featured image:",
    "featured image by ",
    "header image:",
    "header image by ",
    "header photo by ",
    "cover image:",
    "cover image by ",
    "cover photo by ",
    "image by ",
    "image credit:",
    "photo credit:",
    "photo by ",
    "fot. ",
    "fot.:",
    "zdjęcie główne:",
    "obrazek wyróżniający:",
    "zdjęcie otwierające:",
    "bildquelle:",
];

/// A paragraph that is only this: a label of an advertisement or a button.
const LABELS: [&str; 18] = [
    "reklama",
    "advertisement",
    "anzeige",
    "publicité",
    "publicidad",
    "share",
    "share this",
    "share this article",
    "udostępnij",
    "podziel się",
    "follow us",
    "obserwuj nas",
    "stay up to date",
    "bądź na bieżąco",
    "listen to this essay",
    "listen to this article",
    "listen to this story",
    "posłuchaj artykułu",
];

/// What a page says instead of an article that it does not show.
const WALL: [&str; 16] = [
    "log in with the form",
    "log in to read",
    "log in to continue",
    "sign in to read",
    "sign in to continue",
    "access to restricted content",
    "subscribe to read",
    "subscribe to continue",
    "subscribe to keep reading",
    "this post is for paid subscribers",
    "this content is for subscribers",
    "zaloguj się, aby",
    "zaloguj się aby",
    "wykup dostęp",
    "kup dostęp",
    "masz już subskrypcję",
];

/// Whether every link of `part` leads to an account on a social network or
/// to the site's place in Google News.
fn only_accounts(part: ElementRef) -> bool {
    const NETWORKS: [&str; 17] = [
        "facebook.com",
        "twitter.com",
        "x.com",
        "instagram.com",
        "threads.net",
        "threads.com",
        "bsky.app",
        "linkedin.com",
        "youtube.com",
        "tiktok.com",
        "reddit.com",
        "discord.gg",
        "discord.com",
        "t.me",
        "whatsapp.com",
        "news.google.com",
        "google.com",
    ];
    let anchors = selector("a[href]");
    let mut links = part.select(&anchors).take(30).peekable();
    links.peek().is_some()
        && links.all(|link| {
            let Ok(url) = url::Url::parse(link.value().attr("href").unwrap_or("").trim()) else {
                return false;
            };
            let host = url.host_str().unwrap_or("");
            let host = host.strip_prefix("www.").unwrap_or(host);
            match host {
                "youtube.com" => !url.path().starts_with("/watch"),
                "google.com" => url.path().starts_with("/preferences"),
                // Mastodon servers have any name.
                _ => NETWORKS.contains(&host) || url.path().starts_with("/@"),
            }
        })
}

/// Whether a part belongs to the page, not to the article: a list of links
/// around the site (a menu, tags, "read also"), into the page itself (a table
/// of contents) or of share buttons; a paragraph of such links; the title as
/// a link to this page; a label of an advertisement; a request to subscribe
/// or to follow; the credits of a picture; what stands in the place of an
/// article for subscribers.
fn is_chrome(part: ElementRef, page: &Place) -> bool {
    /// What a list item or a "Read also:" may say besides its link.
    const LABEL: usize = 25;
    let around = |targets: &[Leads]| !targets.is_empty() && !targets.contains(&Leads::Out);
    match part.value().name() {
        // The title of this article (`deliver` shows it).
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
            let (rest, targets) = links(part, page);
            rest == 0 && !targets.is_empty() && targets.iter().all(|t| *t == Leads::Here)
        }
        "ul" | "ol" => {
            // "Zobacz też" and an article of the publisher's other site.
            let li = selector("li");
            let mut others = part.select(&li).take(300).peekable();
            if others.peek().is_some()
                && others.all(|item| {
                    let (rest, targets) = links(item, page);
                    rest <= LABEL && !targets.is_empty() && names_others(item)
                })
            {
                return true;
            }
            let items: Vec<_> = part
                .select(&li)
                .take(300)
                .map(|item| links(item, page))
                .collect();
            let linked = items.iter().filter(|(_, targets)| around(targets)).count();
            linked * 2 > items.len()
                && items.iter().all(|(rest, targets)| {
                    *rest <= LABEL && (targets.is_empty() || around(targets))
                })
        }
        "p" => {
            let (rest, targets) = links(part, page);
            let text: String = part.text().collect();
            let text = text.trim().to_lowercase();
            let length = text.chars().count();
            let short = length <= 160;
            if short && CREDITS.iter().any(|label| text.starts_with(label))
                || length <= 320 && WALL.iter().any(|said| text.contains(said))
            {
                return true;
            }
            if targets.is_empty() {
                let label = text.trim_matches([':', '.', '-', '–', '—', '!', ' ']);
                // "[SALE-7785]": where the page of telepolis.pl puts an offer.
                let number = text
                    .strip_prefix("[sale-")
                    .and_then(|rest| rest.strip_suffix(']'));
                return LABELS.contains(&label)
                    || number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit()));
            }
            const FOLLOW: [&str; 7] = [
                "follow",
                "join our",
                "join us",
                "obserwuj",
                "polub",
                "dołącz do",
                "google news",
            ];
            // "Check out 9to5Mac on YouTube for more Apple news:"
            let channel = selector("a[href*=\"sub_confirmation=1\"]");
            let asks = FOLLOW.iter().any(|ask| text.contains(ask))
                || part.select(&channel).next().is_some();
            if length <= 320 && asks && only_accounts(part) {
                return true;
            }
            let asks = [
                "subscribe",
                "sign up",
                "zapisz się",
                "subskryb",
                "abonn",
                "suscr",
            ];
            let form =
                selector("a[href*=\"newsletter\"], a[href*=\"subscri\"], a[href*=\"signup\"]");
            short
                && asks.iter().any(|ask| text.contains(ask))
                && part.select(&form).next().is_some()
                || rest <= LABEL.max(6 * targets.len()) && around(&targets)
        }
        _ => false,
    }
}

/// Whether a part stands in a link to another page of the site: a card with
/// its picture, its title and a sentence (the films below one of aeon.co).
fn is_in_a_card(part: ElementRef, page: &Place) -> bool {
    const CARD: usize = 600;
    let mut around = part.ancestors().filter_map(ElementRef::wrap);
    around
        .find(|element| element.value().name() == "a")
        .is_some_and(|link| {
            let to = link.value().attr("href").unwrap_or("");
            leads(to, page) == Leads::Home && chars(&link) <= CARD
        })
}

/// Whether a part begins with "Zobacz też", "Read more" and the like.
fn names_others(part: ElementRef) -> bool {
    let text = part.text().map(str::trim).find(|text| !text.is_empty());
    let text = text.unwrap_or("").to_lowercase();
    OTHERS.contains(&text.trim_end_matches([':', ' ']))
}

/// Whether a heading only links to a page of the site: the title of another
/// article, unless text follows it.
fn is_title_link(heading: ElementRef, page: &Place) -> bool {
    let (rest, targets) = links(heading, page);
    rest == 0
        && !targets.is_empty()
        && targets
            .iter()
            .all(|t| matches!(t, Leads::Home | Leads::Share | Leads::Here))
}

/// Blocks that stand around the article by their class or id ("post-tags",
/// "related-posts", "author-box"), as readers of articles go by them, and
/// blocks that the page hides.
fn named_chrome<'a>(root: ElementRef<'a>) -> Vec<ElementRef<'a>> {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?x)^(?:[a-z0-9]+[_-]+)*(?:
                breadcrumbs? | comments | disqus | sharedaddy | addtoany | share | sharing
                | social | socials | shares | relatedposts | related | recommended | recirc
                | newsletter | sidebar | pagination | tags | byline | nav | navigation
                | footer | powered
                | content-part-video | metadata | multiaudio-warning
                | (?:top|promoted)[_-]comments? | disclaimer[_-]affiliate | affiliate[_-]disclaimer
                | ez-toc-container | toc_container | table-of-contents
                | adsbygoogle | advert | advertisement | copyrights?(?:text)?
                | (?:wp|image|img|photo|media)[_-]caption | caption-text
                | author[_-](?:bio|box|info|card|meta) | (?:about|post)[_-]author
                | (?:entry|post|article)[_-](?:meta|footer|nav)
            )(?:[_-]+[a-z0-9]+)*$
            | ^(?:[a-z0-9_-]+__)?captions?(?:(?:__|--)[a-z0-9_-]+)?$",
        )
        .expect("static")
    });
    const HIDDEN: &str = "[hidden], [aria-hidden=\"true\"], [role=\"tooltip\"], [role=\"dialog\"], \
                          [role=\"navigation\"], [role=\"complementary\"]";
    let length = prose(root);
    let mut seen = HashSet::new();
    let (mut found, mut total) = (Vec::new(), 0);
    let hidden: HashSet<_> = root.select(&selector(HIDDEN)).map(|e| e.id()).collect();
    let blocks = selector(&format!(
        "div[class], section[class], p[class], ul[class], ol[class], span[class], div[id], \
         section[id], p[id], article, li[class], {HIDDEN}"
    ));
    let blocks = root
        .select(&blocks)
        .filter(|block| block.id() != root.id())
        .take(20_000);
    for block in blocks {
        let value = block.value();
        let names = [value.attr("class"), value.attr("id")];
        let mut names = names.into_iter().flatten().flat_map(str::split_whitespace);
        // (`toc-visible:grid` and the like are styles, not names.)
        let mut comments = is_comment(block);
        // (WordPress names an article after its tags: `tag-share`.)
        let by_name = !matches!(value.name(), "article" | "li");
        let named = comments
            || by_name
                && names.any(|name| {
                    // `SocialSharing_items__wdJu8` (CSS modules) is "social-sharing_items…".
                    let mut words = String::with_capacity(name.len() + 8);
                    let mut small = false;
                    for c in name.chars() {
                        if small && c.is_ascii_uppercase() {
                            words.push('-');
                        }
                        small = c.is_ascii_lowercase();
                        words.push(c.to_ascii_lowercase());
                    }
                    let name = name.to_ascii_lowercase();
                    comments = COMMENTS.contains(&name.as_str());
                    comments || NAMES.is_match(&name) || NAMES.is_match(&words)
                });
        if !(named || hidden.contains(&block.id()))
            || block.ancestors().any(|a| seen.contains(&a.id()))
        {
            continue;
        }
        seen.insert(block.id());
        let own = prose(block);
        // (Nearly) the article itself is not around it.
        if comments && own + MIN_TEXT <= length {
            found.push(block);
        } else if own * 4 < length {
            total += own;
            found.push(block);
        }
        if found.len() == 200 {
            break;
        }
    }
    // Every block of the article has such a name: it means something else.
    if total * 2 > length {
        Vec::new()
    } else {
        found
    }
}

/// A video of the article as a link: a player of YouTube or Vimeo, a file
/// with controls (those without are moving pictures of the page).
fn player(part: ElementRef, base: &url::Url) -> Option<String> {
    let html = part.html();
    if part.value().name() == "video" {
        return video_file(&html, base).map(|link| format!("<p>{link}</p>"));
    }
    // A list of its own: the last videos of the site (9to5Toys).
    let list = html.split_once("playlist=").map_or("", |(_, list)| {
        list.split(['&', '"', '\'']).next().unwrap_or_default()
    });
    let video = crate::text::embedded_video(&html).filter(|_| !list.contains(','))?;
    Some(format!("<p>{video}</p>"))
}

/// "Polecane wideo" over a player (instalki.pl): one of the site's.
fn is_recommended(player: ElementRef) -> bool {
    let around = player.ancestors().skip(1).take(4);
    let said = around
        .filter_map(ElementRef::wrap)
        .map(|block| crate::once::words(&block.text().collect::<String>()))
        .find(|said| !said.is_empty());
    said.is_some_and(|said| {
        let (label, last) = said.rsplit_once(' ').unwrap_or_default();
        OTHERS.contains(&said.as_str())
            || OTHERS.contains(&label) && matches!(last, "video" | "videos" | "wideo" | "film")
    })
}

fn video_file(html: &str, base: &url::Url) -> Option<String> {
    let (tag, _) = html.split_once('>')?;
    let file = crate::text::media_file(html, Some(base)).filter(|_| tag.contains("controls"))?;
    let file = file.replace('&', "&amp;").replace('"', "%22");
    let video = crate::words::pick("Video", "Film");
    Some(format!("<a href=\"{file}\">{video}</a>"))
}

/// The inner HTML of a kept part without the page chrome inside it (a lazy
/// picture's `<noscript>`, a "Copy" button).
fn inner_html(part: ElementRef, base: &url::Url) -> String {
    static INNER: LazyLock<Vec<&str>> = LazyLock::new(|| {
        let tags = CHROME.split(',').map(str::trim);
        tags.filter(|tag| !matches!(*tag, "header" | "footer"))
            .collect()
    });
    let html = part.inner_html();
    let without = crate::text::replace_named(
        &html,
        &INNER,
        &[],
        |_, _| true,
        |name, element| {
            let whole = &html[element.whole.clone()];
            let link = (name == "video" && crate::text::tidy()).then(|| video_file(whole, base));
            Some(link.flatten().unwrap_or_default())
        },
    );
    if let std::borrow::Cow::Owned(without) = without {
        return without;
    }
    html
}

/// The text a page gives to search engines (schema.org `articleBody`), as
/// paragraphs: for pages whose HTML has no paragraphs in it (onet.pl). Not
/// where the page says that the article is not free to read.
fn article_body(page: &Html) -> Option<String> {
    fn find(value: &Value, depth: usize) -> Option<&str> {
        match value {
            Value::Object(map) => {
                if let Some(text) = map.get("articleBody").and_then(Value::as_str) {
                    let paid = match map.get("isAccessibleForFree") {
                        Some(Value::Bool(free)) => !free,
                        Some(Value::String(free)) => free.trim().eq_ignore_ascii_case("false"),
                        _ => false,
                    };
                    return (!paid && text.trim().chars().count() >= MIN_TEXT).then_some(text);
                }
                (depth < 8)
                    .then(|| map.values().find_map(|v| find(v, depth + 1)))
                    .flatten()
            }
            Value::Array(list) if depth < 8 => list.iter().find_map(|v| find(v, depth + 1)),
            _ => None,
        }
    }
    let scripts = selector(r#"script[type="application/ld+json"]"#);
    page.select(&scripts).find_map(|script| {
        let data: String = script.text().collect();
        let data: Value = serde_json::from_str(data.trim()).ok()?;
        let text = crate::text::strip_html(find(&data, 0)?);
        let escape = |line: &str| {
            line.replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
        };
        Some(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(|line| format!("<p>{}</p>", escape(line)))
                .collect(),
        )
    })
}

/// A part of a page that an address names: `…/release-notes#v2-1`.
#[derive(Clone, Copy)]
enum Part<'a> {
    /// What follows this heading, up to the next one that is as high.
    Under(ElementRef<'a>),
    /// All in this element.
    In(ElementRef<'a>),
}

fn level(element: ElementRef) -> Option<u8> {
    match element.value().name().as_bytes() {
        [b'h', level @ b'1'..=b'6'] => Some(level - b'0'),
        _ => None,
    }
}

/// The part with the id `name`, when it is a heading or has one. Other names
/// in addresses say nothing about what an entry is about: `#comments`,
/// `#more-12` in the middle of a text, `#atom-everything` that no element has.
fn part_of<'a>(page: &'a Html, name: &str) -> Option<Part<'a>> {
    let name = crate::text::percent_decode_lossy(name);
    if name.is_empty() || COMMENTS.contains(&name.as_str()) {
        return None;
    }
    let anchors = selector("[id], a[name]");
    let is = |element: &ElementRef| {
        let id = element.value().attr("id").unwrap_or("");
        // (GitHub's prefix for what comes from a file.)
        id.strip_prefix("user-content-").unwrap_or(id) == name
            || element.value().attr("name") == Some(name.as_str())
    };
    let named = page.select(&anchors).find(is)?;
    let around = |element: ElementRef<'a>| {
        let mut around = element.ancestors().take(3).filter_map(ElementRef::wrap);
        around.find(|a| level(*a).is_some())
    };
    let has_text = |element: ElementRef| element.text().any(|text| !text.trim().is_empty());
    if let Some(heading) = std::iter::once(named)
        .chain(around(named))
        .find(|element| level(*element).is_some())
    {
        return Some(Part::Under(heading));
    }
    let holds = |css: &str| named.select(&selector(css)).next().is_some();
    if holds("h1, main, article") || matches!(named.value().name(), "main" | "body") {
        return None;
    }
    if has_text(named) {
        let heading = heading_first(named).flatten();
        return match (heading, named.value().name()) {
            (Some(heading), _) if chars(&heading) >= chars(&named) => Some(Part::Under(heading)),
            (Some(_), "section" | "article" | "div" | "li" | "details") => Some(Part::In(named)),
            (None, "li") => Some(Part::In(named)),
            _ => None,
        };
    }
    // An empty anchor: next to its heading, or right before it.
    let mut before = named.prev_siblings().filter_map(ElementRef::wrap);
    let before = before.next().filter(|element| level(*element).is_some());
    if let Some(heading) = before {
        return Some(Part::Under(heading));
    }
    let outside = named.parent().into_iter();
    let outside = outside.flat_map(|parent| parent.next_siblings().take(2));
    for node in named.next_siblings().chain(outside) {
        if node.value().as_text().is_some_and(|t| !t.trim().is_empty()) {
            return None;
        }
        if let Some(found) = ElementRef::wrap(node).and_then(heading_first) {
            return found.map(Part::Under);
        }
    }
    None
}

/// The heading that the first text of an element is in, if it is in one;
/// `None` without any text.
fn heading_first(element: ElementRef) -> Option<Option<ElementRef>> {
    let mut nodes = element.descendants();
    let is_text = |text: &str| !text.trim().is_empty();
    let first = nodes.find(|node| node.value().as_text().is_some_and(|text| is_text(text)))?;
    let mut around = first.ancestors().take(4).filter_map(ElementRef::wrap);
    Some(around.find(|a| level(*a).is_some()))
}

/// The article of a page as simple HTML (headings, paragraphs, lists,
/// quotes, code with their links), or `None` when there is none. When its
/// address names a part of it, that part.
#[cfg(test)]
pub fn extract(html: &str, page_url: &str) -> Option<String> {
    article(html, page_url, &mut Vec::new(), None)
}

/// `extract`, without the paragraphs that another article of the site has,
/// too ("If you enjoyed this article, check out …"). This page's own are
/// added to those. With the first paragraph, which the feed's excerpt knows,
/// wherever the page has it.
pub fn article(
    html: &str,
    page_url: &str,
    others: &mut Others,
    excerpt: Option<&str>,
) -> Option<String> {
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
    let place = Place {
        page: url::Url::parse(page_url).ok()?,
        base: crate::find_feed::base_of(page_url, html)?,
    };
    let tidy = crate::text::tidy();
    // An item of the Internet Archive: buttons around its files.
    let host = place.page.host_str();
    if tidy && host == Some("archive.org") && place.page.path().starts_with("/details/") {
        return None;
    }
    if tidy && let Some(mail) = crate::mail::of_archive(html) {
        return Some(crate::text::absolute_hrefs(&mail, &place.base).into_owned());
    }
    let page = Html::parse_document(html);
    let name = place.page.fragment().filter(|_| tidy);
    let part = name.and_then(|name| part_of(&page, name));
    // A thread in the forum of Path of Exile is its first post, however short
    // that is; the site has its patch notes there.
    let post = selector("table.forumPostListTable .content");
    if tidy && let Some(post) = page.select(&post).next() {
        let html = format!("<div>{}</div>", inner_html(post, &place.base));
        let html = (chars_of(&html) > 0).then_some(html)?;
        return Some(crate::text::absolute_hrefs(&html, &place.base).into_owned());
    }
    let root = match part {
        Some(Part::Under(_)) => Some(page.root_element()),
        Some(Part::In(block)) => Some(block),
        None => container(&page, &place),
    };
    if part.is_none()
        && tidy
        && let Some(block) = lines_in_a_block(&page, root.is_some())
    {
        let html = format!("<p>{}</p>", inner_html(block, &place.base));
        return Some(crate::text::absolute_hrefs(&html, &place.base).into_owned());
    }
    let Some(root) = root else {
        return article_body(&page);
    };
    let parts = match tidy {
        true => selector(&format!("{PARTS}, {PLAYERS}")),
        false => selector(PARTS),
    };
    let mut skipped: HashSet<_> = root.select(&selector(CHROME)).map(|e| e.id()).collect();
    let title = page_title(&page);
    // How many pieces stand above the title, and the part that came last.
    let (mut above, mut last) = (0, None);
    if tidy {
        skipped.extend(named_chrome(root).iter().map(|block| block.id()));
    }
    let mut kept = HashSet::new();
    let mut pieces: Vec<Piece> = Vec::new();
    // Whether what stood under the last headings was left out.
    let mut left_out = false;
    let mut looked_at = 0;
    let mut videos = 0;
    // The heading of the part that is wanted, until it comes.
    let mut wanted = match part {
        Some(Part::Under(heading)) => Some(heading.id()),
        _ => None,
    };
    let ends = match part {
        Some(Part::Under(heading)) => level(heading),
        _ => None,
    };
    for part in root.select(&parts) {
        if let Some(heading) = wanted {
            wanted = (part.id() != heading).then_some(heading);
            continue;
        }
        if ends.is_some_and(|ends| level(part).is_some_and(|level| level <= ends)) {
            break;
        }
        // Inside a part already looked at (a <p> in an <li>).
        if part.ancestors().any(|a| kept.contains(&a.id())) {
            continue;
        }
        let tag = part.value().name();
        let waits = part.value().attr("data-video-url").is_some();
        if waits || matches!(tag, "iframe" | "lite-youtube" | "video") {
            let around = part.ancestors().any(|a| {
                let tag = a.value().as_element();
                let figure = tag.is_some_and(|tag| tag.name() == "figure");
                skipped.contains(&a.id()) && !figure
            });
            let video = player(part, &place.base);
            // (Its question about cookies is none of the article.)
            if waits && video.is_some() {
                kept.insert(part.id());
            }
            if videos < VIDEOS
                && !around
                && let Some(html) = video
                && pieces.iter().all(|before| before.html != html)
                && {
                    videos += 1;
                    !is_recommended(part)
                }
            {
                left_out = false;
                last = Some(part.id());
                pieces.push(Piece {
                    kind: Kind::Video,
                    html,
                });
            }
            continue;
        }
        if chars(&part) == 0 {
            continue;
        }
        let heading = tag.starts_with('h');
        if !tidy && matches!(tag, "h5" | "h6") {
            continue;
        }
        // The title, which the post has already. Another `<h1>` is a heading
        // of the text, when there is text before it.
        if tag == "h1" {
            let is_title = says_title(part, &title);
            if is_title && above == 0 {
                above = pieces.len();
            }
            if !tidy || is_title || pieces.iter().all(|piece| piece.kind == Kind::Heading) {
                continue;
            }
        }
        kept.insert(part.id());
        // Looking at links costs a walk; no article has this many parts.
        looked_at += 1;
        let look = tidy && looked_at <= 2_000;
        if skipped.contains(&part.id())
            || part.ancestors().any(|a| skipped.contains(&a.id()))
            || (look && (is_chrome(part, &place) || is_in_a_card(part, &place)))
        {
            left_out |= tidy && !heading;
            // "In this article:" above the contents, "Read more about:" above
            // the tags.
            let above = |last: &mut Piece| {
                let text = last.text();
                (heading || matches!(tag, "ul" | "ol"))
                    && last.kind == Kind::Text(true)
                    && text.trim_end().ends_with(':')
                    && text.chars().count() <= 40
            };
            if look {
                pieces.pop_if(above);
            }
            continue;
        }
        let kind = if !heading {
            Kind::Text(tag == "p" && chars(&part) <= TEASER)
        } else if look && is_title_link(part, &place) {
            Kind::Title
        } else {
            Kind::Heading
        };
        if heading {
            // Another article's title with no text under it; a heading whose
            // text was left out; a small one with none before the next part.
            while pieces
                .pop_if(|last| {
                    last.kind == Kind::Title
                        || last.kind == Kind::Heading
                            && (left_out || last.is_small() && last.html[1..3] > *tag)
                })
                .is_some()
            {}
        }
        left_out = false;
        let start = part
            .value()
            .attr("start")
            .filter(|s| tag == "ol" && s.trim().parse::<u32>().is_ok())
            .map(|s| format!(" start=\"{}\"", s.trim()))
            .unwrap_or_default();
        let tag = if tag == "h1" { "h2" } else { tag };
        let html = format!("<{tag}{start}>{}</{tag}>", inner_html(part, &place.base));
        // A list of buttons (the contents of Electronic Arts' news).
        let list = matches!(tag, "ul" | "ol");
        if look && list && crate::text::strip_html(&html).trim().is_empty() {
            left_out = true;
            continue;
        }
        // The same once more, for another width of the screen.
        if tidy && pieces.last().is_some_and(|before| before.html == html) {
            continue;
        }
        last = Some(part.id());
        pieces.push(Piece { kind, html });
    }
    if tidy {
        // A page longer than what is read ends within a sentence.
        if html.len() + 16 > MAX_PAGE && pieces.len() > 1 {
            let mut node = page.tree.root();
            while let Some(child) = node.last_child() {
                node = child;
            }
            if node.ancestors().any(|a| Some(a.id()) == last) {
                pieces.pop();
            }
        }
        let length = |pieces: &[Piece]| -> usize { pieces.iter().map(|p| p.html.len()).sum() };
        if length(&pieces[..above]) * 4 <= length(&pieces) {
            pieces.drain(..above);
        }
        without_head(&mut pieces);
        without_shop(&mut pieces, &title);
        without_tail(&mut pieces);
        if part.is_none() {
            without_the_sites(&mut pieces, page_url, others);
        }
    }
    let out: String = pieces.into_iter().map(|piece| piece.html).collect();
    if let Some(part) = part {
        let out = match part {
            // Without paragraphs or lists in it.
            Part::In(block) if out.is_empty() => {
                format!("<p>{}</p>", inner_html(block, &place.base))
            }
            _ => out,
        };
        let out = (chars_of(&out) > 0).then_some(out)?;
        return Some(crate::text::absolute_hrefs(&out, &place.base).into_owned());
    }
    // Pages that show the rest of the article with JavaScript.
    let length = chars_of(&out);
    if length < 1_000
        && let Some(body) = article_body(&page)
        && chars_of(&body) * 2 > length * 3
    {
        return Some(body);
    }
    if out.chars().count() < MIN_TEXT {
        // What was found is not the article. One in lines of a `<div>`
        // (MyAnimeList) has no paragraphs to be found by.
        let block = lines_in_a_block(&page, false).filter(|_| tidy)?;
        let html = format!("<p>{}</p>", inner_html(block, &place.base));
        return Some(crate::text::absolute_hrefs(&html, &place.base).into_owned());
    }
    let first = excerpt.and_then(|excerpt| {
        crate::excerpt::first_paragraph(&page, excerpt, &crate::text::strip_html(&out))
    });
    let out = first.unwrap_or_default() + &out;
    Some(crate::text::absolute_hrefs(&out, &place.base).into_owned())
}

/// The words of the page's title, as search engines and link previews get it.
fn page_title(page: &Html) -> Vec<String> {
    let (shown, named) = (
        selector("title"),
        selector(r#"meta[property="og:title"][content]"#),
    );
    let shown = page
        .select(&shown)
        .next()
        .map(|title| title.text().collect());
    let named = page.select(&named).next();
    let named = named.and_then(|meta| meta.attr("content").map(str::to_string));
    let titles = [shown, named].into_iter().flatten();
    titles
        .map(|title: String| crate::once::words(&title))
        .collect()
}

/// Whether a heading is the page's title, which often has the site's name
/// too.
fn says_title(heading: ElementRef, titles: &[String]) -> bool {
    let words = crate::once::words(&heading.text().collect::<String>());
    let holds = |a: &str, b: &str| !b.is_empty() && format!(" {a} ").contains(&format!(" {b} "));
    titles
        .iter()
        .any(|title| holds(title, &words) || holds(&words, title))
}

/// The longest text under the title of another article in a list of them.
const TEASER: usize = 300;

#[derive(PartialEq)]
enum Kind {
    Heading,
    /// A heading that only links to a page of the site.
    Title,
    /// Text; `true`: one short paragraph.
    Text(bool),
    Video,
}

struct Piece {
    kind: Kind,
    html: String,
}

impl Piece {
    fn text(&self) -> String {
        crate::text::strip_html(&self.html)
    }

    /// `<h5>` or `<h6>`.
    fn is_small(&self) -> bool {
        self.html.starts_with("<h5") || self.html.starts_with("<h6")
    }
}

/// Leaves out what stands between an article's title and its text: labels of
/// one to three words ("Hardware", "New", "Graphics by"), the date and the
/// author, which a post shows below.
fn without_head(pieces: &mut Vec<Piece>) {
    let texts: Vec<String> = pieces.iter().take(8).map(Piece::text).collect();
    // "December 22, 2026", "04:25 PM" and the number of comments as a list.
    static WITH_DATE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)^[•\s]*(?:[0-9]{1,5}|[0-9]{1,2}:[0-9]{2}(?:\s?[ap]\.?m\.?)?(?:\s[a-z]{2,5})?)$",
        )
        .expect("static")
    });
    let byline = |at: usize| {
        let mut lines = texts.get(at).into_iter().flat_map(|text| text.lines());
        lines.next().is_some_and(is_byline)
            && lines.all(|l| l.trim().is_empty() || is_byline(l) || WITH_DATE.is_match(l))
    };
    let label = |text: &str| {
        (2..=30).contains(&text.chars().count())
            && text.split_whitespace().count() <= 3
            && !text.ends_with(['.', '!', '?', ':', ',', ';', '…', '”', '"'])
            // Languages without spaces between words.
            && text.chars().all(|c| c < '\u{2E80}')
    };
    // One date is the article's; several are those of the versions in it.
    let is_date = |piece: &Piece| {
        let text = piece.text();
        text.len() <= 60 && crate::text::parse_date_str(text.trim()).is_some()
    };
    let one_date = || pieces.iter().take(60).filter(|p| is_date(p)).count() <= 1;
    let mut gone = Vec::with_capacity(texts.len());
    for (at, text) in texts.iter().enumerate() {
        let mut above = gone.iter().zip(pieces.iter());
        let first = above.all(|(gone, piece)| *gone || piece.kind == Kind::Video);
        gone.push(match pieces[at].kind {
            Kind::Video => false,
            // The date may stand under a first sentence.
            Kind::Text(short) => {
                byline(at) && (first || one_date()) || first && short && label(text.trim())
            }
            // Its author or its section, as a link.
            Kind::Title if first && at + 1 < texts.len() => true,
            // A date as a heading may be that of the first notes of a list.
            _ => {
                first
                    && byline(at)
                    && (byline(at + 1) || crate::text::parse_date_str(text.trim()).is_none())
            }
        });
    }
    if gone.iter().all(|gone| *gone) {
        return;
    }
    let mut gone = gone.into_iter();
    pieces.retain(|_| !gone.next().unwrap_or(false));
}

/// Paragraphs shorter than this may well come again in another article.
const SENTENCE: usize = 40;
/// Pages of a site that are remembered.
const LAST_PAGES: usize = 2;

fn without_the_sites(pieces: &mut Vec<Piece>, page: &str, others: &mut Others) {
    let hash = |parts: &[&str]| {
        let mut hash = DefaultHasher::new();
        parts.hash(&mut hash);
        hash.finish()
    };
    // With where its links lead, which may be another page every time.
    let paragraph = |piece: &Piece| {
        let text = piece.text();
        let links = piece.html.split("href=\"").skip(1);
        let links = links.filter_map(|rest| rest.split('"').next());
        let parts: Vec<&str> = std::iter::once(text.as_str()).chain(links).collect();
        let sentence = piece.html.starts_with("<p")
            && text.chars().count() >= SENTENCE
            && !crate::refrain::on_advertising(&text);
        (sentence || piece.kind == Kind::Video).then(|| hash(&parts))
    };
    let said: Vec<u64> = pieces.iter().filter_map(paragraph).collect();
    let page = hash(&[page]);
    others.retain(|(other, _)| *other != page);
    // With most of it in common it is this article at another address.
    let same = |theirs: &[u64]| said.iter().filter(|p| theirs.contains(p)).count() * 2 > said.len();
    let known: HashSet<u64> = others
        .iter()
        .filter(|(_, theirs)| !same(theirs))
        .flat_map(|(_, theirs)| theirs.iter().copied())
        .collect();
    if !known.is_empty() {
        pieces.retain(|piece| paragraph(piece).is_none_or(|hash| !known.contains(&hash)));
    }
    others.push((page, said));
    if others.len() > LAST_PAGES {
        others.remove(0);
    }
}

/// What stands over the lines about the author, as `once::words`.
const AUTHOR: [&str; 12] = [
    "about the author",
    "about the authors",
    "about the writer",
    "author",
    "authors",
    "meet the author",
    "o autorze",
    "o autorce",
    "o autorach",
    "autor",
    "über den autor",
    "über die autorin",
];
/// The same over a list of other articles.
const OTHERS: [&str; 54] = [
    "related",
    "related articles",
    "related content",
    "related posts",
    "related reading",
    "related stories",
    "read more",
    "read next",
    "more news",
    "more stories",
    "more to read",
    "recommended",
    "recommended reading",
    "you may also like",
    "you might also like",
    "latest articles",
    "latest news",
    "latest posts",
    "most popular",
    "most read",
    "popular articles",
    "trending",
    "czytaj także",
    "czytaj też",
    "czytaj również",
    "czytaj więcej",
    "przeczytaj także",
    "przeczytaj też",
    "przeczytaj również",
    "zobacz także",
    "zobacz też",
    "zobacz również",
    "podobne artykuły",
    "podobne wpisy",
    "polecamy",
    "polecane",
    "polecane artykuły",
    "powiązane",
    "powiązane artykuły",
    "powiązane wpisy",
    "najnowsze",
    "najnowsze artykuły",
    "najnowsze wpisy",
    "najpopularniejsze",
    "ostatnie wpisy",
    "ähnliche artikel",
    "das könnte dich auch interessieren",
    "das könnte sie auch interessieren",
    "lesen sie auch",
    "mehr zum thema",
    "articles similaires",
    "lire aussi",
    "à lire aussi",
    "artículos relacionados",
];

/// Whether a site earns on what is bought behind this address.
fn earns(address: &str) -> bool {
    const HOSTS: [&str; 10] = [
        "amzn.to",
        "anrdoezrs.net",
        "awin1.com",
        "dpbolvw.net",
        "geni.us",
        "jdoqocy.com",
        "kqzyfj.com",
        "linksynergy.com",
        "shareasale.com",
        "tkqlhce.com",
    ];
    let Ok(url) = url::Url::parse(&crate::text::decode_entities(address)) else {
        return false;
    };
    let host = url.host_str().unwrap_or_default();
    let host = host.strip_prefix("www.").unwrap_or(host);
    let known = |name: &&str| {
        host.strip_suffix(name)
            .is_some_and(|of| of.is_empty() || of.ends_with('.'))
    };
    HOSTS.iter().any(known)
        || host.starts_with("amazon.") && url.query_pairs().any(|(name, _)| name == "tag")
}

/// How many such links a piece has, when it has nothing else.
fn only_earns(piece: &Piece) -> Option<usize> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"(?s)<a\s[^>]*?href="([^"]*)"[^>]*>.*?</a>"#).expect("static")
    });
    let rest = crate::text::strip_html(&LINK.replace_all(&piece.html, ""));
    if rest.contains(char::is_alphanumeric) {
        return None;
    }
    let mut links = LINK.captures_iter(&piece.html);
    let all = links.all(|link| earns(&link[1]));
    let found = LINK.find_iter(&piece.html).count();
    (all && found > 0).then_some(found)
}

/// Leaves out the things to buy under an article on something else ("Worth
/// checking out on Amazon", 9to5Mac): at least two links that the site earns
/// on, and no other words, under a heading. In an article on what to buy they
/// are what it is about.
fn without_shop(pieces: &mut Vec<Piece>, titles: &[String]) {
    const BUYING: [&str; 28] = [
        "accessories",
        "best",
        "buy",
        "cheap",
        "cheaper",
        "cheapest",
        "deal",
        "deals",
        "discount",
        "discounts",
        "drops",
        "gift",
        "gifts",
        "guide",
        "lowest",
        "off",
        "pick",
        "picks",
        "price",
        "prices",
        "pricing",
        "sale",
        "sales",
        "save",
        "saves",
        "savings",
        "worth",
        "under",
    ];
    let buying = |title: &String| title.split(' ').any(|word| BUYING.contains(&word));
    if titles.iter().any(buying) {
        return;
    }
    let mut at = pieces.len();
    let mut links = 0;
    while let Some(found) = at.checked_sub(1).and_then(|last| only_earns(&pieces[last])) {
        links += found;
        at -= 1;
    }
    let (article, shop) = pieces.split_at(at);
    let length = |pieces: &[Piece]| -> usize { pieces.iter().map(|p| chars_of(&p.html)).sum() };
    let under = article.last().is_some_and(|above| {
        let text = above.text();
        let text = text.trim();
        let html = above.html.replace("<em>", "").replace("</em>", "");
        let bold = html.starts_with("<p><strong>") && html.ends_with("</strong></p>");
        above.kind == Kind::Heading
            || above.kind == Kind::Text(true)
                && text.chars().count() <= 60
                && (text.ends_with(':') || bold)
    });
    if links >= 2 && under && length(shop) * 2 <= length(article) {
        pieces.truncate(at - 1);
    }
}

/// Leaves out what stands after an article: headings with nothing under
/// them, and a list of other articles (titles that link to them, each with a
/// short text or none; whatever stands under "Related stories").
fn without_tail(pieces: &mut Vec<Piece>) {
    let length = |pieces: &[Piece]| -> usize { pieces.iter().map(|p| p.html.len()).sum() };
    let titled = |pieces: &[Piece], titles: &[&str]| {
        pieces.iter().rposition(|piece| {
            piece.kind != Kind::Text(false)
                && piece.html.len() <= 200
                && titles.contains(&crate::once::words(&piece.text()).as_str())
        })
    };
    if let Some(at) = titled(pieces, &OTHERS) {
        let (article, after) = pieces.split_at(at);
        if after.iter().all(|piece| piece.kind != Kind::Text(false))
            && length(after) * 2 <= length(article)
        {
            pieces.truncate(at);
        }
    }
    // The one who wrote it, in a few lines at the very end.
    if let Some(at) = titled(pieces, &AUTHOR) {
        let (article, after) = pieces.split_at(at);
        if after.len() <= 6
            && after[1..].iter().all(|piece| piece.kind != Kind::Heading)
            && length(after) * 3 <= length(article)
        {
            pieces.truncate(at);
        }
    }
    let headings = |pieces: &mut Vec<Piece>| {
        while pieces
            .pop_if(|last| matches!(last.kind, Kind::Heading | Kind::Title))
            .is_some()
        {}
    };
    headings(pieces);
    let mut end = pieces.len();
    while end >= 2
        && pieces[end - 2].kind == Kind::Title
        && pieces[end - 1].kind == Kind::Text(true)
    {
        end -= 2;
    }
    if pieces.len() - end >= 4 {
        pieces.truncate(end);
        headings(pieces);
    }
}

/// The text of a piece of HTML, counted.
fn chars_of(html: &str) -> usize {
    crate::text::strip_html(html).chars().count()
}

/// A text without its table of contents (`<div class="fr-toc">`), of which a
/// post has the first part only.
fn without_contents(html: &str) -> String {
    let mut text = Html::parse_fragment(html);
    let is_contents = |block: &ElementRef| {
        let class = block.value().attr("class").unwrap_or("");
        let mut words = class.split(|c: char| !c.is_ascii_alphanumeric());
        let links = selector("a[href]");
        let mut links = block.select(&links).peekable();
        words.any(|word| word.eq_ignore_ascii_case("toc"))
            && links.peek().is_some()
            && links.all(|a| a.value().attr("href").is_some_and(|to| to.starts_with('#')))
    };
    let block = text.select(&selector("[class*=\"toc\"]")).find(is_contents);
    let Some(id) = block.map(|block| block.id()) else {
        return html.to_string();
    };
    if let Some(mut block) = text.tree.get_mut(id) {
        block.detach();
    }
    text.root_element().inner_html()
}

/// The text in a JSON file, at `a/b/c` of it. Its links are seen from `page`.
fn details(json: &str, field: &str, page: &str) -> Option<Found> {
    let json: Value = serde_json::from_str(json).ok()?;
    let html = field.split('/').try_fold(&json, |value, key| {
        let value = js::get(value, key);
        (!value.is_null()).then_some(value)
    })?;
    let html = html
        .as_str()
        .filter(|html| !crate::parsers::html_too_deep(html))?;
    let html = without_contents(html);
    let html = match url::Url::parse(page) {
        Ok(page) => crate::text::absolute_hrefs(&html, &page).into_owned(),
        Err(_) => html,
    };
    Some(Found {
        snippet: crate::parsers::snippet(&html, 500),
        text: crate::parsers::rich(&html),
        article: true,
        image: crate::text::first_image_in_html(&html),
        deal: None,
    })
}

/// What the page at `link` has for an entry with this `excerpt`.
fn of_page(answer: &http::Response, link: &str, excerpt: Option<&str>) -> Option<Found> {
    let html = answer.header("content-type").is_none_or(|t| {
        let t = t.trim_start().to_ascii_lowercase();
        t.starts_with("text/html") || t.starts_with("application/xhtml")
    });
    // (Its words were the text of a post: "something about your browser made us
    // think you were a bot", isap.sejm.gov.pl.)
    if !html || crate::parsers::is_blocked_page(&answer.body, answer.status, &answer.headers) {
        return None;
    }
    let tidy = crate::text::tidy();
    // (A redirect leads to the same part of the page.)
    let mut address = answer.address(link).to_string();
    if let Some((_, part)) = link.split_once('#')
        && !address.contains('#')
    {
        address = format!("{address}#{part}");
    }
    let deal = tidy.then(|| crate::deal::of(&answer.body, &address));
    let (article, deal) = match deal.flatten() {
        Some(deal) => (Some(deal.html), Some(deal.offer.unwrap_or(Value::Null))),
        None => {
            let paper = tidy.then(|| paper(&answer.body)).flatten();
            let article = paper.or_else(|| read(&answer.body, &address, excerpt));
            (article, None)
        }
    };
    let is_article = article.is_some();
    let text = article.or_else(|| crate::about::page(&answer.body, &address))?;
    Some(Found {
        snippet: crate::parsers::snippet(&text, 500),
        text: crate::parsers::rich(&text),
        article: is_article,
        image: None,
        deal,
    })
}

/// The abstract of a scientific paper, as its page has it for the search
/// engines of scholars. What stands around it are the tools of the site
/// ("Bibliographic and Citation Tools", "Current browse context": arXiv).
fn paper(html: &str) -> Option<String> {
    const SHORTEST: usize = 200;
    let said = crate::og_image::metas(html, &["citation_abstract"]).pop()?;
    if said.chars().count() < SHORTEST {
        return None;
    }
    // (Some publishers write its HTML there.)
    let decoded = crate::text::decode_entities(&said);
    Some(match decoded.contains("</") {
        true => decoded,
        false => format!("<p>{said}</p>"),
    })
}

/// What `read` makes of the answer to `address`; remembered for an hour.
async fn lookup(
    address: &str,
    cancel: &CancellationToken,
    read: impl FnOnce(&http::Response) -> Option<Found>,
) -> Option<Found> {
    if let Some((text, at)) = PAGES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(address)
        .cloned()
        && at.elapsed() < TTL
    {
        return text;
    }
    let response = http::public(http::get(http::Get {
        url: address,
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(10_000),
        first: Some(MAX_PAGE),
    }))
    .await;
    let (text, remember) = match &response {
        Ok(answer) => {
            let good = (200..300).contains(&answer.status);
            (good.then(|| read(answer)).flatten(), true)
        }
        // A network failure is tried again next time.
        Err(error) => (None, error.status().is_some()),
    };
    crate::diag::expert(
        "delivery.fulltext",
        serde_json::json!({
            "url": address,
            "found": text.as_ref().is_some_and(|found| found.article),
            "about": text.as_ref().is_some_and(|found| !found.article),
        }),
    );
    if remember {
        let mut pages = PAGES.lock().unwrap_or_else(|e| e.into_inner());
        if pages.len() >= MAX_REMEMBERED {
            pages.retain(|_, (_, at)| at.elapsed() < TTL);
            if pages.len() >= MAX_REMEMBERED {
                pages.clear();
            }
        }
        pages.insert(address.to_string(), (text.clone(), Instant::now()));
    }
    text
}

/// The entry with its article's text, when the channel wants it and the
/// entry, one of the `entries` of `source`, has little text of its own.
pub async fn with_text(
    channel_raw: &Value,
    source: &str,
    entry: &Value,
    entries: impl Iterator<Item = &Value>,
    cancel: &CancellationToken,
) -> Option<Value> {
    let wanted = wanted(channel_raw);
    if wanted == Wanted::No {
        return None;
    }
    let all = wanted == Wanted::Yes;
    let little = has_little_text(entry);
    let excerpt = all.then(|| crate::excerpt::of(entry)).flatten();
    let own = match crate::text::tidy() {
        true => whole::of(source, entry, entries),
        false => whole::Text::AsLong,
    };
    let more = match own {
        whole::Text::Whole => false,
        whole::Text::Summary | whole::Text::Lead | whole::Text::At(_) => all || little,
        whole::Text::AsLong => excerpt.is_some() || little,
    };
    if !more {
        return None;
    }
    let link = js::trimmed_str(js::get(entry, "link"))
        .filter(|l| l.starts_with("https://") || l.starts_with("http://"));
    let longer = |text: &str| text.chars().count() > text_len(entry);
    if let whole::Text::At(place) = own {
        let (_, field) = whole::place(place)?;
        let found = lookup(place, cancel, |answer| {
            details(&answer.body, field, link.unwrap_or(place))
        });
        let found = found.await.filter(|found| longer(&found.text))?;
        // The beginning that the list has stays the short text of the post.
        let said = js::get(entry, "contentSnippet").as_str().unwrap_or("");
        let snippet = match said.is_empty() {
            true => found.snippet,
            false => said.to_string(),
        };
        let mut entry = filled(entry, found.text, snippet);
        if let Some(image) = found.image
            && js::trimmed_str(js::get(&entry, "enclosure")).is_none()
        {
            entry["enclosure"] = Value::String(image);
        }
        return Some(entry);
    }
    let link = link?;
    let found = lookup(link, cancel, |answer| of_page(answer, link, excerpt)).await?;
    let (mut text, mut snippet) = (found.text, found.snippet);
    if crate::text::tidy()
        && let Some(notes) = whole::without_warranty(&text)
    {
        text = notes.to_string();
        let said = js::get(entry, "contentSnippet").as_str();
        snippet = said.unwrap_or("").to_string();
    }
    if !found.article {
        let title = js::get(entry, "title").as_str().unwrap_or("");
        let bare = all && text_len(entry) < crate::about::LEAST;
        if !bare || !crate::about::fits(title, &text, link) {
            return None;
        }
    }
    if let Some(offer) = found.deal {
        let text = crate::typed::smileys(&text).unwrap_or(text);
        let mut entry = filled(entry, text, snippet);
        if offer.is_object() && js::get(&entry, "offer").is_null() {
            entry["offer"] = offer;
        }
        return Some(entry);
    }
    let Some(excerpt) = excerpt else {
        if own == whole::Text::Lead && !little {
            let more = longer(&text) && goes_on(&text, entry);
            return more.then(|| under_lead(entry, text));
        }
        let more = !crate::text::tidy() || longer(&text) && tells(&text, entry);
        return more.then(|| filled(entry, text, snippet));
    };
    // The feed's own beginning stays the short text of the post.
    let snippet = js::get(entry, "contentSnippet").as_str().unwrap_or(excerpt);
    let text = crate::excerpt::continued(excerpt, &text)?;
    Some(filled(entry, text, snippet.to_string()))
}

/// Whether the text of a page is about its entry: it says what the entry's
/// summary says, or much more. A page made of many small blocks (World of
/// Tanks) gives one of them.
fn tells(text: &str, entry: &Value) -> bool {
    let said = js::get(entry, "contentSnippet").as_str().unwrap_or("");
    let said = long_words(said, usize::MAX);
    let same = said.intersection(&long_words(text, usize::MAX)).count();
    same * 3 >= said.len() || text.chars().count() > text_len(entry) * 4
}

/// The words of a text with four letters and more, up to `letters` of each.
fn long_words(text: &str, letters: usize) -> HashSet<String> {
    let words = text.split(|c: char| !c.is_alphanumeric());
    let long = words.filter(|word| word.chars().count() >= 4);
    long.map(|word| {
        word.chars()
            .take(letters)
            .flat_map(char::to_lowercase)
            .collect()
    })
    .collect()
}

/// Whether the text of a page goes on with the few sentences that the feed
/// has on it. Many sites write those for their lists and do not say them again
/// in the article, so they share only the words of their subject, in Polish
/// with other endings ("Astronauci", "astronautów"): a sixth of them. Two
/// articles on different things share a tenth.
fn goes_on(text: &str, entry: &Value) -> bool {
    const LETTERS: usize = 5;
    let field = |key: &str| js::get(entry, key).as_str().unwrap_or("");
    let mut said = long_words(field("contentText"), LETTERS);
    said.extend(long_words(field("title"), LETTERS));
    let same = said.intersection(&long_words(text, LETTERS)).count();
    same * 6 >= said.len()
}

/// An entry with the article of its page under the few sentences that the feed
/// has on it, unless the article begins with them or has them, too.
fn under_lead(entry: &Value, text: String) -> Value {
    let field = |key: &str| js::get(entry, key).as_str().unwrap_or("").trim();
    let text = crate::excerpt::under(field("contentText"), text);
    filled(entry, text, field("contentSnippet").to_string())
}

fn filled(entry: &Value, text: String, snippet: String) -> Value {
    let mut entry = entry.clone();
    let (text, snippet) = match entry.as_object() {
        Some(fields) if crate::text::tidy() => {
            let text = crate::parsers::without_edges(&text, fields);
            // The way to the comments stays, before the article.
            let said = fields.get("contentText").and_then(Value::as_str);
            match said.and_then(discussion::lead) {
                Some((line, _)) => (
                    format!("{line}\n{text}"),
                    format!("{}\n{snippet}", discussion::plain(line)),
                ),
                None => (text, snippet),
            }
        }
        _ => (text, snippet),
    };
    entry["contentText"] = Value::String(text);
    entry["contentSnippet"] = Value::String(snippet);
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    fn long(word: &str) -> String {
        format!("{word} ").repeat(60)
    }

    #[test]
    fn what_goes_on_with_a_summary() {
        let entry = serde_json::json!({
            "title": "Awaria na ISS. Astronauci musieli dokonać naprawy",
            "contentText": "Kanadyjski astronauta Joshua Kutryk i amerykański astronauta z NASA Anil Menon prowadzili w czwartek naprawę klimatyzacji na Międzynarodowej Stacji Kosmicznej.",
        });
        let article = "NASA precyzowała, że w naprawie chodziło o obwód chłodzący. Kontrolerzy w Houston musieli wyłączyć niektóre systemy stacji, a trzej Amerykanie i Kanadyjczyk są bezpieczni.";
        assert!(goes_on(article, &entry));
        let other = "Używamy plików cookies, aby zapamiętać ustawienia i mierzyć ruch w serwisie. Zgodę można wycofać w każdej chwili w ustawieniach przeglądarki.";
        assert!(!goes_on(other, &entry));
    }

    #[test]
    fn a_list_that_begins_with_read_also_is_not_the_article() {
        // cyberdefence24.pl and its publisher's other site.
        let block = |label: &str| {
            format!(
                r#"<section><ul><li><header><span>{label}</span></header><a href="https://other.example/a">Another article of the same publisher</a></li></ul></section>"#
            )
        };
        let text = |label: &str| {
            let words = "The strategy names three aims and tells how the army reaches them. ";
            let page = format!(
                "<article><p>{}</p>{}<p>{}</p></article>",
                words.repeat(9),
                block(label),
                words.repeat(9)
            );
            article(
                &page,
                "https://news.example/strategy",
                &mut Vec::new(),
                None,
            )
            .unwrap()
        };
        assert!(!text("Zobacz też").contains("Another article"));
        assert!(!text("Read more:").contains("Another article"));
        assert!(text("Sources").contains("Another article"));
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

    /// What stands around an article inside its own container.
    #[test]
    fn menus_buttons_and_other_articles_are_left_out() {
        let html = format!(
            r##"<html><body><article>
              <ul><li><a href="/news">News</a></li><li><a href="/news/linux">Linux</a></li></ul>
              <h2><a href="https://example.com/post/1">The title again</a></h2>
              <ul><li><a href="https://twitter.com/intent/tweet?text=T">Tweet</a></li>
                  <li><a href="#">Copy link</a></li></ul>
              <p><a href="#one">First part</a> | <a href="#two">Second part</a></p>
              <div class="post-meta"><p>By Somebody, 3 min read</p></div>
              <div hidden><p>The same in fewer words.</p></div>
              <p>{one}</p>
              <p>Read also: <a href="/post/2">Another article of ours</a></p>
              <p>Advertisement</p>
              <p><em>Enjoying</em> <a href="/">Example</a>? Subscribe to our free
                 <a href="https://example.com/newsletter/?_sp=1">newsletter</a>.</p>
              <p><em>Lead image: <em>NASA</em></em></p>
              <p>Header image by <a href="https://ann.example/">Ann Driggers</a></p>
              <div class="ArticleShareFooter_metaFooter__PfCD7"><p>Tell your friends</p></div>
              <ul><li><a href="https://www.facebook.com/sharer.php?u=1">Share on Facebook</a></li>
                  <li><a href="http://www.reddit.com/submit/?url=1">Share on Reddit</a></li>
                  <li><a href="https://bsky.app/intent/compose?text=1">Share on Bluesky</a></li></ul>
              <h3><a href="/champions/annie">Annie</a></h3>
              <ul><li>Q damage: 80 to 90</li><li>See <a href="/w">W</a></li></ul>
              <p><noscript><img src="/a.jpg" alt="A"></noscript>{two} <a href="/deep">deep link</a></p>
              <h2>Related</h2>
              <ul><li><a href="/post/3">Third</a></li><li><a href="/post/4">Fourth</a></li></ul>
              <h2>More from us</h2>
              <h3><a href="/post/5">Fifth</a></h3><p>About the fifth.</p>
              <h3><a href="/post/6">Sixth</a></h3><p>About the sixth.</p>
              <div id="comments"><p>{one}</p><p>{one}</p><p>{one}</p></div>
            </article></body></html>"##,
            one = long("one"),
            two = long("two"),
        );
        let article = extract(&html, "https://example.com/post/1").unwrap();
        let text = crate::parsers::rich(&article);
        assert_eq!(
            text.replace(long("one").trim(), "ONE")
                .replace(long("two").trim(), "TWO"),
            "ONE\n\n**[Annie](https://example.com/champions/annie)**\n• Q damage: 80 to 90\n\
             • See [W](https://example.com/w)\nTWO [deep link](https://example.com/deep)"
        );
        // A page whose every block has such a name: the names mean nothing.
        let blocks: String = (0..8)
            .map(|n| {
                format!(
                    r#"<div class="article-meta"><p>{n} {}</p></div>"#,
                    long("w")
                )
            })
            .collect();
        let styled = format!("<html><body><article>{blocks}</article></body></html>");
        assert!(extract(&styled, "https://example.com/post/1").is_some());
    }

    /// The article of `body` on a page with this title, as text.
    fn text_of(title: &str, body: &str) -> String {
        let html = format!(
            "<html><head><title>{title} - Example</title></head><body>{body}</body></html>"
        );
        let article = extract(&html, "https://example.com/post/1").unwrap_or_default();
        crate::parsers::rich(&article).replace(long("one").trim(), "ONE")
    }

    #[test]
    fn what_stands_above_the_text() {
        let one = long("one").repeat(3);
        let text = |above: &str| {
            let body = format!("<article>{above}<p>{one}</p></article>");
            text_of("A new sail", &body).replace(" ONE", "")
        };
        for above in [
            // Labels above the title and under it.
            "<p>Hardware</p><p>New</p><h1>A new sail</h1>",
            "<h1>A new sail</h1><p>Author</p><p>Graphics by</p><p>Udostępnij</p>",
            // When and by whom, in words, lists and headings.
            "<p>Published on 2026-12-21, 5320 words, 20 minutes to read</p>",
            "<p>22 December 2026 · 2 min</p>",
            "<p>9:00 AM CST on December 23, 2026</p>",
            "<p>Tuesday, 22 December 2026 | <a href='/a'>Eike Hein</a></p>",
            "<p>Release date: Dec. 8, 2026</p>",
            "<ul><li>przez <a href='/r'>Radek Kosarzycki</a></li>\
             <li><time>23 grudnia 2026</time><time>23 grudnia 2026</time></li></ul>",
            "<h2>Posted on November 2, 2026 by Bevy Contributors</h2>",
            "<h2>November 16, 2026</h2><p>By Parth Sareen and Zain Hasan (Together AI)</p>",
            // BleepingComputer: the author, the date, the time and the comments.
            "<h1>A new sail</h1><h6><a href='/author/bill/' rel='author'>Bill T.</a></h6>\
             <ul><li>December 22, 2026</li><li>04:25 PM</li><li><a href='#c'>0</a></li></ul>",
            // Accounts, credits and a wall.
            "<p>If you haven't yet, follow us on <a href='https://x.com/a'>X</a> or \
             <a href='https://mastodon.world/@a'>Mastodon</a> to know when we post.</p>",
            "<p>Obrazek wyróżniający: <a href='https://commons.example/1'>Rob Simmons</a></p>",
            "<p>If you are a subscriber, please log in with the form below to read this.</p>",
        ] {
            assert_eq!(text(above), "ONE", "{above}");
        }
        for (above, shown) in [
            ("<p>Hello,</p>", "Hello,\nONE"),
            (
                "<p>By 2030 it will be over.</p>",
                "By 2030 it will be over.\nONE",
            ),
            (
                "<p>A first sentence.</p><p>Posted 2026-12-11</p>",
                "A first sentence.\nONE",
            ),
            // The dates of the versions in a list of them.
            (
                "<h2>0.8.3</h2><p>Dec 17, 2026</p><p>New.</p><h2>0.8.2</h2><p>Dec 14, 2026</p>",
                "**0.8.3**\nDec 17, 2026\nNew.\n\n**0.8.2**\nDec 14, 2026\nONE",
            ),
            (
                "<h2>December 18, 2026</h2><ul><li>Fixed</li></ul>",
                "**December 18, 2026**\n• Fixed\nONE",
            ),
            // A paragraph made twice, for two widths of the screen.
            (
                "<p class='a'>It sails.</p><p class='b'>It sails.</p>",
                "It sails.\nONE",
            ),
            // Small headings have their text under them (Overwatch, Hytale), or
            // go (GamerPower's offers of others above "About this giveaway").
            (
                "<h2>Tank</h2><h5>D.Va</h5><ul><li>Health</li></ul><h6>Domina</h6><p>Shield</p>",
                "**Tank**\n**D.Va**\n• Health\n\n**Domina**\nShield\nONE",
            ),
            (
                "<h5>Cheap keys here</h5><h3>About</h3><p>It sails.</p>",
                "**About**\nIt sails.\nONE",
            ),
            // The contents as headings in links (Semafor) or as buttons
            // (Electronic Arts); a heading that links to itself.
            (
                "<p>In this article:</p><a href='#scoop'><div><h3>The Scoop</h3></div></a>\
                 <a href='#view'><h3>The View</h3></a><h3 id='scoop'>The Scoop</h3><p>It sails.</p>",
                "**The Scoop**\nIt sails.\nONE",
            ),
            (
                "<h4>Contents</h4><ul><li><button>Event</button></li></ul><h3>Event</h3><p>Now.</p>",
                "**Event**\nNow.\nONE",
            ),
            (
                "<p>It sails.</p><a href='#speed'><h3 id='speed'>Speed</h3></a>",
                "It sails.\n\n**Speed**\nONE",
            ),
            // What is in a list that goes ("Read more about:" and the tags).
            (
                "<p>It sails.</p><p>Read more about:</p><ul><li><a href='/tag/sail'>Sail</a></li></ul>",
                "It sails.\nONE",
            ),
            // Where telepolis.pl shows an offer.
            ("<p>It sails.</p><p>[SALE-7785]</p>", "It sails.\nONE"),
            // Another h1 is a heading of the text.
            (
                "<h1>A new sail</h1><p>It sails.</p><h1>Speed</h1>",
                "It sails.\n\n**Speed**\nONE",
            ),
        ] {
            assert_eq!(text(above), shown, "{above}");
        }
    }

    #[test]
    fn what_stands_after_the_text() {
        let one = long("one").repeat(3);
        let body = format!(
            "<article><p>{one}</p><h2>Related Stories</h2><h3>Why lizards bask</h3><p>It is warm.</p>\
             <h3>What snails eat</h3><p>Leaves.</p></article>"
        );
        assert_eq!(text_of("T", &body).replace(" ONE", ""), "ONE");
        // The same words over a part of the article.
        let body = format!("<article><p>{one}</p><h2>Recommended</h2><p>{one}</p></article>");
        assert!(text_of("T", &body).contains("**Recommended**"));
        // Its author in a few lines (gamedeveloper.com), and an article about
        // authors.
        let who = "Imran Khan has been in the games industry in various forms. ".repeat(2);
        let about = |rest: &str| {
            let body = format!("<article><p>{one}</p><h2>About the Author</h2>{rest}</article>");
            text_of("T", &body).replace(" ONE", "")
        };
        assert_eq!(about(&format!("<p>Imran Khan</p><p>{who}</p>")), "ONE");
        let more = about(&format!("<p>{who}</p><h2>His book</h2><p>{who}</p>"));
        assert!(more.contains("**About the Author**"), "{more}");
        // A page longer than what is read, cut within a sentence.
        let body = format!(
            "<style>{}</style><article><p>{one}</p><p>Steam used to feel vibrant. Now</p></article>",
            "x".repeat(MAX_PAGE - one.len() - 134)
        );
        assert_eq!(text_of("T", &body).replace(" ONE", ""), "ONE");
    }

    #[test]
    fn a_card_in_a_link_is_another_article() {
        // aeon.co, below a film.
        let one = long("one").repeat(3);
        let card = |to: &str, text: &str| {
            format!(
                "<a href=\"{to}\"><div><img src=\"a.jpg\"><p><span>video</span><span>Ageing</span></p><p>{text}</p><p>10 minutes</p></div></a>"
            )
        };
        let text = |to: &str, text: &str| {
            let body = format!("<main><p>{one}</p>{}</main>", card(to, text));
            text_of("T", &body).replace(" ONE", "")
        };
        assert_eq!(text("/videos/2", "Sage advice from Leisure World"), "ONE");
        // A link around a long part of the text, and one to a source.
        let around = text("/videos/2", &one);
        assert!(around.contains("Ageing"), "{around}");
        let source = text("https://other.example/2", "What the study says");
        assert!(source.contains("What the study says"), "{source}");
    }

    #[test]
    fn a_page_without_paragraphs() {
        let line = "A line of the news that is long enough to be read as one. ".repeat(6);
        let foot = "<div><p>All trademarks are the property of their owners.</p></div>".repeat(9);
        let block = format!("<div class='wrapper'>{line}<br><br>See <a href='/x'>x</a>.</div>");
        let text = text_of("T", &format!("<article>{block}{block}</article>{foot}"));
        assert!(
            text.starts_with("A line") && !text.contains("trademarks"),
            "{text}"
        );
        assert!(text.contains("See [x](https://example.com/x)."), "{text}");
        // Without an `<article>` only a long one, and none in a menu.
        assert_eq!(text_of("T", &block), "");
        let long = format!("<div>{}</div>", line.repeat(2));
        assert!(text_of("T", &long).starts_with("A line"));
        assert_eq!(text_of("T", &format!("<footer>{long}</footer>")), "");
        // The comments are not the article.
        let comments = format!("<div id='comment-section'><div><p>{line}{line}</p></div></div>");
        assert_eq!(
            text_of("T", &format!("<div><p>Short.</p></div>{comments}")),
            ""
        );
        let question = "<table class='fatitem'><tr><td><div class='toptext'>Why?<p>Tell me.</p></div></td></tr></table>";
        assert_eq!(text_of("T", question), "Why?\nTell me.");
    }

    #[test]
    fn what_every_article_of_a_site_says() {
        let page = |own: &str, link: &str| {
            format!(
                "<article><p>{}</p><p>If you enjoyed this article, check out <a href='/all'>the rest</a> of them!</p>\
                 <p>As always, the whole list is <a href='{link}'>in the release</a> of this version.</p>\
                 <p>Artykuł zawiera linki afiliacyjne, za które możemy dostać prowizję.</p></article>",
                long(own).repeat(3)
            )
        };
        let mut others = Vec::new();
        let first = article(
            &page("one", "/v1"),
            "https://example.com/1",
            &mut others,
            None,
        )
        .unwrap();
        assert!(first.contains("enjoyed"), "nothing is known yet");
        let second = article(
            &page("two", "/v2"),
            "https://example.com/2",
            &mut others,
            None,
        )
        .unwrap();
        assert!(!second.contains("enjoyed"));
        assert!(second.contains("/v2") && second.contains("afiliacyjne"));
        // The same article at another address, and once more.
        for url in [
            "https://example.com/2?utm_source=x",
            "https://example.com/2",
        ] {
            let again = article(&page("two", "/v2"), url, &mut others, None).unwrap();
            assert!(again.contains("two two") && again.contains("/v2"), "{url}");
        }
        assert_eq!(others.len(), LAST_PAGES);
    }

    /// A talk at media.ccc.de.
    #[test]
    fn the_facts_about_a_page_are_not_its_text() {
        let long = "The chip was an accelerator for machine learning, and this talk is about what it gets right. ".repeat(4);
        let page = format!(
            "<html><head><title>A talk</title></head><body><main><h1>A talk</h1>\
             <ul class=\"metadata\"><li class=\"duration digits\">40 min</li><li class=\"date digits\">2026-12-28</li><li>550</li></ul>\
             <div class=\"description\"><p>{long}</p><p>And some words on the people who made it.</p></div>\
             <div class=\"row multiaudio-warning\"><h4>These files contain multiple languages.</h4><p>Your player can choose.</p></div></main></body></html>"
        );
        let text = crate::parsers::rich(&extract(&page, "https://media.example/v/1").unwrap());
        assert_eq!(
            text,
            format!("{}\nAnd some words on the people who made it.", long.trim())
        );
    }

    /// MyAnimeList: lines in a `<div>`, and a list of other news beside them
    /// that has the page's only paragraphs.
    #[test]
    fn an_article_in_lines_beside_something_with_paragraphs() {
        let line = "Lynn announced her <a href=\"/news/2\">marriage</a> on her official account on Friday, in a message. ".repeat(5);
        let others: String = (3..12)
            .map(|n| format!("<li><a href=\"/news/{n}\">Another piece of news with a long title, number {n}</a></li>"))
            .collect();
        let page = format!(
            "<html><head><title>Voice Actress Announces Marriage - Site</title></head><body>\
             <div class=\"news-container\"><h2><span>Voice Actress Announces Marriage</span></h2>\
             <div class=\"content clearfix\"><img src=\"/a.jpg\">{line}<br><br>{line}</div></div>\
             <div class=\"related\"><p>Interview with another one</p><p>Ten seasons</p><ul>{others}</ul></div></body></html>"
        );
        let text = extract(&page, "https://anime.example/news/75120016").unwrap();
        let text = crate::parsers::rich(&text);
        assert!(
            text.starts_with("Lynn announced her [marriage](https://anime.example/news/2) on"),
            "{text}"
        );
        assert_eq!(text.lines().count(), 2, "{text}");
        assert!(!text.contains("Interview"), "{text}");
    }

    /// The page that isap.sejm.gov.pl answered with on 1 January 2027, with 200.
    #[test]
    fn a_page_that_takes_the_reader_for_a_bot_is_no_article() {
        let said = "As you were browsing something about your browser made us think you were a bot. There are a few reasons this might happen: You're a power user moving through this website with super-human speed. ".repeat(3);
        let answer = |title: &str| http::Response {
            status: 200,
            headers: Default::default(),
            body: format!(
                "<!DOCTYPE html><html><head><title>{title}</title></head><body><div><h1>{title}</h1><p>{said}</p><p>{said}</p></div></body></html>"
            ),
            redirect: None,
        };
        let link = "https://isap.example/isap.nsf/DocDetails.xsp?id=1";
        assert!(of_page(&answer("Pardon Our Interruption"), link, None).is_none());
        assert!(of_page(&answer("Ustawa"), link, None).is_some());
    }

    /// arXiv, and a publisher with markup in it.
    #[test]
    fn the_abstract_of_a_paper() {
        let about = "Posits are a promising alternative to IEEE 754 &amp; others, where x &lt; y. "
            .repeat(4);
        let page = |said: &str| {
            format!(
                "<html><head><title>[1] T</title><meta name=\"citation_abstract\" content=\"{said}\"/></head>\
                 <body><blockquote class=\"abstract\"><span>Abstract:</span>{said}</blockquote><h3>Bibliographic Tools</h3></body></html>"
            )
        };
        let text = crate::parsers::rich(&paper(&page(about.trim())).unwrap());
        assert!(
            text.starts_with(
                "Posits are a promising alternative to IEEE 754 & others, where x < y."
            )
        );
        assert!(!text.contains('\n'), "{text}");
        let marked = format!("&lt;p&gt;One.&lt;/p&gt;&lt;p&gt;{about}&lt;/p&gt;");
        let text = crate::parsers::rich(&paper(&page(&marked)).unwrap());
        assert!(text.starts_with("One.\nPosits are"), "{text}");
        assert!(paper(&page("Too short.")).is_none());
        assert!(paper("<html><head></head><body></body></html>").is_none());
    }

    /// 9to5Mac, 9to5Google, Electrek.
    #[test]
    fn the_shop_under_an_article() {
        let page = |title: &str, end: &str| {
            let (one, two) = (long("first"), long("second"));
            let html = format!(
                "<html><head><title>{title} - 9to5Mac</title></head><body><article><h1>{title}</h1>\
                 <p>{one}</p><p>{two}</p>{end}\
                 <div class=\"ad-disclaimer-container\"><p class=\"disclaimer-affiliate\"><em>FTC: We use \
                 income earning auto affiliate links.</em> <a href=\"https://a.example/about/#affiliate\">More.\
                 </a></p></div><p><a href=\"https://www.youtube.com/c/9to5mac?sub_confirmation=1\">Check out \
                 9to5Mac on YouTube for more Apple news:</a></p></article></body></html>"
            );
            let text = crate::parsers::rich(&extract(&html, "https://a.example/x/1").unwrap());
            let lines = text.lines().filter(|line| !line.is_empty());
            lines.skip(2).collect::<Vec<_>>().join(" / ")
        };
        let list = "<ul><li><a href=\"https://amzn.to/4s5\">Apple TV 4K</a></li>\
                    <li><strong><a href=\"https://www.amazon.com/x/dp/B0F?tag=m-20&#038;th=1\">AirPods \
                    Pro 3</a></strong></li><li><a href=\"https://amzn.to/1\">AirTag 2</a> \
                    (<a href=\"https://amzn.to/2\">1-pack</a>)</li></ul>";
        let news = "Every MacBook Pro with a Touch Bar is now obsolete";
        for heading in [
            "<h2>Worth checking out on Amazon</h2>",
            "<p><em><strong>Do more with your Apple products</strong></em></p>",
            "<p>Our favorites:</p>",
        ] {
            assert_eq!(page(news, &format!("{heading}{list}")), "", "{heading}");
        }
        // As paragraphs; and a heading over other articles of the site.
        let parts = "<h2>Do more</h2><p><a href=\"https://amzn.to/1\">AirPods 5</a></p>\
                     <p><a href=\"https://click.linksynergy.com/d?id=1\">A case</a></p>";
        assert_eq!(page(news, parts), "");
        let others = "<h3>More on Macs:</h3><ul><li><a href=\"/x/2\">One more that is obsolete</a></li>\
                      <li><a href=\"/x/3\">And another one</a></li></ul>";
        assert_eq!(page(news, others), "");
        // An article on what to buy, links with words of their own, one link,
        // other links, and a list that the text goes on to without a heading.
        let heading = "<h2>At Amazon</h2>";
        for (title, end) in [
            ("AirPods Pro 3 are $50 off", format!("{heading}{list}")),
            ("The best gifts for a runner", format!("{heading}{list}")),
            (
                news,
                format!(
                    "{heading}<ul><li>Scooter: <a href=\"https://amzn.to/1\">$520</a></li><li><a href=\"https://amzn.to/2\">B</a></li></ul>"
                ),
            ),
            (
                news,
                format!("{heading}<ul><li><a href=\"https://amzn.to/2\">B</a></li></ul>"),
            ),
            (
                news,
                format!(
                    "{heading}<ul><li><a href=\"https://b.example/1\">A</a></li><li><a href=\"https://amzn.to/2\">B</a></li></ul>"
                ),
            ),
            (news, list.to_string()),
        ] {
            assert_ne!(page(title, &end), "", "{title} {end}");
        }
    }

    /// Electrek has one in the middle of its articles.
    #[test]
    fn a_comment_that_a_site_shows_in_its_article() {
        let html = format!(
            "<html><head><title>T</title></head><body><article><h1>T</h1><p>{}</p>\
             <div class=\"top-comment\"><h2 class=\"h4 top-comment__heading\">Top comment by <a \
             href=\"#comments\">Richard</a></h2><div class=\"top-comment__body\"><p>Two wind farms.</p>\
             <p>New turbines.</p></div><a href=\"#comments\">View all comments</a></div><p>{}</p>\
             </article></body></html>",
            long("first"),
            long("second"),
        );
        let text = crate::parsers::rich(&extract(&html, "https://a.example/x/1").unwrap());
        assert!(
            !text.contains("comment") && !text.contains("turbines"),
            "{text}"
        );
        assert!(text.contains("first") && text.contains("second"));
    }

    #[test]
    fn the_videos_of_an_article_are_links_in_its_text() {
        let youtube = |id: &str, src: &str| {
            format!(
                "<iframe title=\"V\" {src}=\"https://www.youtube.com/embed/{id}?feature=oembed\" allowfullscreen></iframe>"
            )
        };
        let page = |body: &str| {
            format!(
                "<html><head><title>T</title></head><body><article><h1>T</h1>{body}</article></body></html>"
            )
        };
        // WordPress, a lazy one, a light one; a file, one in a paragraph.
        let body = format!(
            "<p>{}</p><p><strong>Watch the trailer:</strong></p>\
             <figure class=\"wp-block-embed\"><div>{}</div></figure><h2>How to get it</h2><p>{}</p>\
             {}<p><lite-youtube videoid=\"i9mnL6QGebs\"></lite-youtube></p>\
             <figure><video controls><source src=\"/a.webm\"><source src=\"/a.mp4?b=1&amp;c=2\"></video><figcaption>C</figcaption></figure>\
             <p><video src=\"b.mp4\" controls>Your browser does not support it.</video></p>",
            long("first"),
            youtube("8jkeh6O1Rz-", "src"),
            long("second"),
            youtube("BpLc4s3tt0Y", "data-src"),
        );
        let links = |html: &str| -> Vec<String> {
            let text = crate::parsers::rich(&extract(html, "https://a.example/x/1").unwrap());
            let links = text.lines().filter(|line| line.contains("]("));
            links.map(str::to_string).collect()
        };
        assert_eq!(
            links(&page(&body)),
            [
                "[YouTube video](https://youtu.be/8jkeh6O1Rz-)",
                "[YouTube video](https://youtu.be/BpLc4s3tt0Y) · [2](https://youtu.be/i9mnL6QGebs)",
                "[Video](https://a.example/a.mp4?b=1&c=2) · [2](https://a.example/x/b.mp4)",
            ]
        );
        let text = crate::parsers::rich(&extract(&page(&body), "https://a.example/x/1").unwrap());
        assert!(
            text.contains(
                "**Watch the trailer:**\n[YouTube video](https://youtu.be/8jkeh6O1Rz-)\n"
            ),
            "{text}"
        );
        // One that asks about cookies first (GamingOnLinux), and the videos
        // that the portals of Wirtualna Polska put between the paragraphs.
        let body = format!(
            "<p>{}</p><p>See the trailer below:</p>\
             <div class=\"hidden_video\" data-video-id=\"w8eCaNFeBrY\" data-video-url=\"https://www.youtube-nocookie.com/embed/w8eCaNFeBrY\">\
             <div class=\"hidden_video_content\"><strong>Load this video from YouTube?</strong><p>YouTube will connect and may use cookies when you accept.</p></div></div>\
             <div class=\"wp-content-part contents\"><div class=\"wp-content-part-video-container\"><div class=\"wp-content-text-raw\"><h2 class=\"wp-content-title\"><div><span>WIDEO</span></div><span>Another thing </span></h2></div></div></div>\
             <p>{}</p>",
            long("first"),
            long("second"),
        );
        let text = crate::parsers::rich(&extract(&page(&body), "https://a.example/x/1").unwrap());
        assert!(
            text.contains(
                "See the trailer below:\n[YouTube video](https://youtu.be/w8eCaNFeBrY)\n"
            ),
            "{text}"
        );
        for no in ["cookies", "WIDEO", "Another"] {
            assert!(!text.contains(no), "{text}");
        }
        // Not: beside the article, moving pictures, the site's last videos,
        // other frames, the same once more.
        let video = youtube("8jkeh6O1Rzs", "src");
        let body = format!(
            "<p>{}</p>{video}<aside>{}</aside><div class=\"related-posts\">{}</div>{video}\
             <video autoplay loop muted src=\"/a.mp4\"></video>\
             <iframe data-src=\"https://www.youtube.com/embed/O1ZOpV-dE9Y?playlist=fUxMCVat8-U,Cs37FY0X60M\"></iframe>\
             <iframe src=\"https://www.facebook.com/plugins/like.php\"></iframe>\
             <div><center><span>polecane wideo<br>{}<br></span></center></div>",
            long("first"),
            youtube("8jkeh6O1Rzt", "src"),
            youtube("8jkeh6O1Rzu", "src"),
            youtube("8jkeh6O1Rzv", "src"),
        );
        assert_eq!(
            links(&page(&body)),
            ["[YouTube video](https://youtu.be/8jkeh6O1Rzs)"]
        );
        // One that every article of the site has.
        let mut others = Vec::new();
        for (at, words, shown) in [(1, "first", 1), (2, "second", 0), (3, "third", 0)] {
            let html = page(&format!("<p>{}</p>{video}", long(words)));
            let url = format!("https://a.example/{at}");
            let article = article(&html, &url, &mut others, None).unwrap();
            assert_eq!(article.matches("youtu.be").count(), shown, "{at}");
        }
    }

    #[test]
    fn an_article_in_blocks_a_quote_and_teasers() {
        let url = "https://example.com/post/1";
        let page = |body: String| format!("<html><body>{body}</body></html>");
        // Sections next to one another are one article.
        let section = |word: &str| {
            format!(r#"<article class="rich">{}</article>"#, {
                format!("<h2>{word}</h2><p>{}</p>", long(word))
            })
        };
        let html = page(format!(
            "<div class=\"layout\"><p>Menu</p><div>{}{}{}</div></div>",
            section("a"),
            section("bb"),
            section("ccc")
        ));
        let article = extract(&html, url).unwrap();
        for word in ["a a", "bb bb", "ccc ccc"] {
            assert!(article.contains(word), "{word}");
        }
        // Relative links start from the page's own base.
        let linked = format!("<p>{} <a href=\"x/y\">more</a></p>", long("linked"));
        for (head, link) in [
            ("", "https://example.com/post/x/y"),
            ("<base href=\"/z/\">", "https://example.com/z/x/y"),
        ] {
            let html = format!("<html><head>{head}</head><body>{linked}</body></html>");
            assert!(extract(&html, url).unwrap().contains(link), "{link}");
        }
        // Posts next to one another are not.
        let post = |n: u32, text: String| {
            format!(
                r#"<article class="post"><h2><a href="/post/{n}">Post</a></h2><p>{text}</p></article>"#
            )
        };
        let html = page(
            post(2, long("two")) + &post(1, long("wanted").repeat(3)) + &post(3, long("three")),
        );
        let article = extract(&html, url).unwrap();
        assert!(
            article.contains("wanted") && !article.contains("two") && !article.contains("three")
        );
        // The quote belongs to the post that quotes it.
        let html = page(format!(
            "<div class=\"post\"><p>Before the quote.</p><blockquote><p>{}</p></blockquote><p>After.</p></div>",
            long("quoted")
        ));
        let article = extract(&html, url).unwrap();
        assert!(
            article.contains("Before") && article.contains("quoted") && article.contains("After")
        );
        // Teasers in `<article>`, the text elsewhere.
        let html = page(format!(
            "<div class=\"text\"><p>{}</p><p>{}</p></div><article><p>{}</p></article>",
            long("story"),
            long("story"),
            long("t")
        ));
        assert!(extract(&html, url).unwrap().contains("story"));
    }

    #[test]
    fn the_first_post_of_a_topic_and_the_text_for_search_engines() {
        let url = "https://example.com/t/1";
        let html = format!(
            r#"<html><head><meta name="generator" content="Discourse 2026.7.4"></head><body>
               <div itemprop="text"><p>{}</p></div>
               <div itemprop="text"><article><p>{}</p></article></div></body></html>"#,
            long("first"),
            long("answer").repeat(4)
        );
        let article = extract(&html, url).unwrap();
        assert!(article.contains("first") && !article.contains("answer"));
        // The page shows the beginning and has the rest for search engines.
        let page = |free: &str| {
            format!(
                r#"<html><head><script type="application/ld+json">{{"@graph":[{{"@type":"NewsArticle",
                   {free}"articleBody":"{}\n\nA < B &amp; C"}}]}}</script></head>
                   <body><article><p>The beginning.</p></article></body></html>"#,
                long("body")
            )
        };
        let article = extract(&page(""), url).unwrap();
        assert!(article.contains("body body") && article.ends_with("<p>A &lt; B &amp; C</p>"));
        // Not what the page sells.
        assert_eq!(extract(&page(r#""isAccessibleForFree":false,"#), url), None);
        assert_eq!(
            extract(&page(r#""isAccessibleForFree":"False","#), url),
            None
        );
    }

    /// www.schneier.com, 26.12.2026: a note of a sentence, and around it what
    /// every page of the site has.
    #[test]
    fn a_note_without_what_stands_around_it() {
        let page = |note: &str| {
            let old: String = (1..=9)
                .map(|n| format!("<li>An older note, number {n} of the year</li>"))
                .collect();
            format!(
                r#"<html><head><title>Squid of the week</title></head><body><div id="content">
                   <p id="breadcrumbs"><a href="/">Home</a></p>
                   <article><h2>Squid of the week</h2><p>{note}</p></article>
                   <ul>{old}</ul><p id="powered">Sidebar photo by somebody else.</p>
                   <p id="footer-credits"><a href="https://b.example/">Powered by B</a></p>
                   </div></body></html>"#
            )
        };
        let url = "https://a.example/blog/squid";
        let note = "Scientists are warning that this season will bring more squid to the coast.";
        assert_eq!(extract(&page(note), url), None);
        let article = extract(&page(&long("squid")), url).unwrap();
        assert!(article.contains("squid squid") && !article.contains("older note"));
        // What readers wrote under it is no article, however long.
        let reader = format!(
            "<h3 id=\"comments\">Comments</h3><article class=\"comment even\" id=\"comment-12\">\
             <div class=\"comment by-notch\"><p>{}</p></div></article>",
            long("reader")
        );
        let read = page(note).replacen("</article>", &format!("</article>{reader}"), 1);
        assert_eq!(extract(&read, url), None);
        let read = page(&long("squid")).replacen("</article>", &format!("</article>{reader}"), 1);
        let read = extract(&read, url).unwrap();
        assert!(
            read.contains("squid squid") && !read.contains("reader reader"),
            "{read}"
        );
        // An issue of Forgejo: the text itself is called a comment.
        let issue = format!(
            "<html><head><title>It breaks</title></head><body><div class=\"comment first\"><p>{}</p>\
             </div><div class=\"comment\"><p>Me too.</p></div></body></html>",
            long("breaks")
        );
        assert!(extract(&issue, url).unwrap().contains("breaks breaks"));
        // Without an `<article>`: not the foot of the page.
        let plain = page(&long("squid")).replace("article>", "div>");
        let plain = extract(&plain, url).unwrap();
        assert!(
            plain.contains("squid squid") && !plain.contains("Powered by B"),
            "{plain}"
        );
        assert!(!plain.contains("Sidebar photo"), "{plain}");
    }

    #[test]
    fn hostile_pages_cost_little() {
        let text = long("Body") + &long("text");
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
        // Lists in lists full of links; blocks named as page chrome.
        let lists = format!(
            "<article><p>{text}</p>{}{}</article>",
            "<ul><li>".repeat(240),
            "<a href=\"/x\">y</a>".repeat(20_000)
        );
        assert!(extract(&lists, "https://example.com/").is_some());
        let named = format!(
            "<article><p>{text}</p>{}{}</article>",
            "<div class=\"related tags\"><p>a</p>".repeat(400),
            "<div class=\"share\"><p><a href=\"/x\">y</a></p></div>".repeat(15_000)
        );
        assert!(extract(&named, "https://example.com/").is_some());
        // Past what is read: left out, cut between characters.
        let long_page = format!(
            "<article><p>{text}</p>{}<p>tail</p></article>",
            "ż".repeat(600_000)
        );
        let article = extract(&long_page, "https://example.com/").unwrap();
        assert!(!article.contains("tail"));
        // (1 s in a release build, 8 s here, 20 s beside other work.)
        let limit = if cfg!(debug_assertions) { 60 } else { 10 };
        let took = started.elapsed();
        assert!(took < Duration::from_secs(limit), "{took:?}");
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
    fn the_part_of_a_page_that_an_address_names() {
        let whole = long("whole");
        let page = |parts: &str| {
            format!(
                "<html><head><title>Releases</title></head><body><nav><a href=\"#v2\">2</a></nav>\
                 <main><h1 id=\"top\">Releases</h1><p>{whole}</p>{parts}\
                 <h2>Older</h2><p>None.</p></main></body></html>"
            )
        };
        let part = |parts: &str, name: &str| {
            let text = extract(&page(parts), &format!("https://a.example/log#{name}"));
            text.unwrap_or_default()
        };
        let two = "<p>Two is out.</p><h3>Fixed</h3><ul><li>A crash</li></ul>";
        // The id is on the heading, in it, or next to it.
        for heading in [
            "<h2 id=\"v2\">2</h2>",
            "<h2><a id=\"v2\"></a>2</h2>",
            "<h2>2 <a href=\"#v2\" name=\"v2\">#</a></h2>",
            "<a id=\"v2\"></a><h2>2</h2>",
            "<div class=\"heading\"><h2>2</h2><a id=\"user-content-v2\" href=\"#v2\"></a></div>",
            "<div id=\"v2\"><h2>2</h2></div>",
        ] {
            let html = format!("{heading}{two}<h2 id=\"v1\">1</h2><p>One is out.</p>");
            assert_eq!(part(&html, "v2"), two, "{heading}");
        }
        let one = "<h2 id=\"v2\">2</h2><p>Two.</p><h2 id=\"v1.0\">1</h2><p>One is out.</p>";
        assert_eq!(part(one, "v1.0"), "<p>One is out.</p>");
        // Or it is on all that belongs to it.
        let html = format!("<section id=\"v2\"><h2>2</h2>{two}</section><h2>1</h2><p>One.</p>");
        assert_eq!(part(&html, "v2"), format!("<h2>2</h2>{two}"));
        let list = "<ul><li id=\"v2\"><b>2</b> is out</li><li id=\"v1\">1 is out</li></ul>";
        assert_eq!(part(list, "v2"), "<p><b>2</b> is out</p>");
        // Names that say nothing about the entry: all of the page.
        let html = "<h2 id=\"v2\">2</h2><p>Two<span id=\"more-1\"></span> is out.</p>\
                    <div id=\"comments\"><h3>Comments</h3><p>First!</p></div>";
        for name in ["", "atom-everything", "more-1", "comments", "top"] {
            assert!(part(html, name).contains(whole.trim()), "{name}");
        }
    }

    #[test]
    fn the_foot_of_a_page_is_no_article() {
        let block = format!("<div class=\"a\"><p>{}</p></div>", "News. ".repeat(20));
        for foot in [
            "<div class=\"footer_copyright\"><p>{}</p></div>",
            "<footer><div><p>{}</p></div></footer>",
            "<div id=\"cookie-consent\"><div><p>{}</p></div></div>",
        ] {
            let foot = foot.replace("{}", &long("trademarks"));
            let page = format!("<html><body><h1>T</h1>{block}{foot}</body></html>");
            assert_eq!(extract(&page, "https://a.example/1"), None, "{foot}");
        }
        // A name for the look of the whole page.
        let page = format!(
            "<html><body><div class=\"footer-dark\"><h1>T</h1><p>{}</p></div></body></html>",
            long("article")
        );
        assert!(extract(&page, "https://a.example/1").is_some());
    }

    /// www.pathofexile.com/forum/view-thread/…, shortened.
    #[test]
    fn a_thread_is_its_first_post() {
        let page = format!(
            "<html><body><h1 class=\"topBar\">3.30.0f Hotfix</h1><table class=\"forumTable \
             forumPostListTable\"><tr class=\"staff\"><td class=\"content-container\"><div class=\"content\">\
             <h3>3.30.0f Hotfix</h3><br><ul><li>Fixed a crash.</li></ul></div><div class=\"signature\">\
             Exile</div></td></tr><tr><td class=\"content-container\"><div class=\"content\">{}</div></td></tr>\
             </table></body></html>",
            long("thanks")
        );
        assert_eq!(
            extract(&page, "https://www.pathofexile.com/forum/view-thread/1").unwrap(),
            "<div><h3>3.30.0f Hotfix</h3><br><ul><li>Fixed a crash.</li></ul></div>"
        );
    }

    #[test]
    fn the_text_in_a_file() {
        let html = "<div class=\"fr-toc fr-disabled\"><ol><li><a href=\"#a\">[Fixes]</a></li></ol></div>\
                    <h2 id=\"a\">[Fixes]</h2><ul><li>A <a href=\"/bug/1\">crash</a></li></ul>\
                    <img src=\"https://a.example/i.jpg\">";
        let file = serde_json::json!({ "article": { "body": html, "id": 5 } }).to_string();
        let page = "https://a.example/news/1";
        let found = details(&file, "article/body", page).unwrap();
        assert_eq!(
            found.text,
            "**[Fixes]**\n• A [crash](https://a.example/bug/1)"
        );
        assert_eq!(found.image.as_deref(), Some("https://a.example/i.jpg"));
        assert!(found.article);
        for field in ["article/id", "article", "body", "article/body/x"] {
            assert!(details(&file, field, page).is_none(), "{field}");
        }
        assert!(details("<html>", "article/body", page).is_none());
        let deep = serde_json::json!({ "body": "<div>".repeat(100_000) }).to_string();
        assert!(details(&deep, "body", page).is_none());
    }

    #[test]
    fn the_text_of_a_page_is_about_its_entry() {
        let entry = serde_json::json!({ "contentSnippet": "The festivities are not over yet! Explore \
            a fresh selection of special offers and enjoy extra discounts on useful items." });
        // One of the blocks of the page, and an article that begins as its
        // summary does.
        let block = "Two crew members from last year are making a return, each with a collection of \
                     themed customization items for your vehicles and your garage.";
        assert!(!tells(block, &entry));
        let article =
            "Explore our fresh selection of special offers: extra discounts on many items.";
        assert!(tells(article, &entry));
        assert!(tells(&block.repeat(5), &entry));
        assert!(tells(block, &serde_json::json!({})));
    }

    #[test]
    fn only_entries_with_little_text_and_only_when_asked() {
        let entry = serde_json::json!({ "title": "T", "link": "https://example.com/1", "contentSnippet": "" });
        for (value, expected) in [
            (serde_json::json!(true), Wanted::Yes),
            (serde_json::json!("short"), Wanted::Short),
            (serde_json::json!("true"), Wanted::No),
            (serde_json::json!(false), Wanted::No),
            (Value::Null, Wanted::No),
        ] {
            let channel = serde_json::json!({ "FullText": value });
            assert!(wanted(&channel) == expected, "{channel}");
        }
        assert_eq!(text_len(&entry), 0);
        let long_entry = serde_json::json!({ "contentSnippet": "x".repeat(SHORT) });
        assert_eq!(text_len(&long_entry), SHORT);
        // What hnrss.org says about a link is no text.
        let score = serde_json::json!({
            "contentText": "▲ 205 · [💬 125](https://news.ycombinator.com/item?id=51013474)",
            "contentSnippet": format!("Article URL: https://example.com/{}\nComments URL: \
                https://news.ycombinator.com/item?id=51013474\nPoints: 205\n# Comments: 125", "x".repeat(200)),
        });
        assert_eq!(text_len(&score), 0);
        let post = filled(&score, "An article.\nMore.".into(), "An article.".into());
        let page = "https://news.ycombinator.com/item?id=51013474";
        assert_eq!(
            post["contentText"],
            format!("▲ 205 · [💬 125]({page})\nAn article.\nMore.")
        );
        assert_eq!(
            post["contentSnippet"],
            format!("▲ 205 · 💬 125 {page}\nAn article.")
        );
        let short =
            serde_json::json!({ "contentText": "Two words.", "contentSnippet": "Two words." });
        let post = filled(&short, "An article.".into(), "An article.".into());
        assert_eq!(post["contentText"], "An article.");
    }
}
