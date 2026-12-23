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
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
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

/// The element that holds the article.
fn container<'a>(page: &'a Html, url: &Place) -> Option<ElementRef<'a>> {
    // A forum topic is its first post, not the longest answer.
    let forum = r#"meta[name="generator"][content^="Discourse"]"#;
    if page.select(&selector(forum)).next().is_some() {
        return page
            .select(&selector(r#"[itemprop="text"]"#))
            .next()
            .filter(|post| prose(*post) >= MIN_TEXT);
    }
    // The block whose paragraphs hold the most text; a quote's count for the
    // block that quotes.
    let mut scores = HashMap::new();
    for paragraph in page.select(&selector("p")) {
        let block = paragraph
            .ancestors()
            .filter_map(ElementRef::wrap)
            .find(|a| !matches!(a.value().name(), "blockquote" | "li" | "ul" | "ol"));
        if let Some(block) = block {
            *scores.entry(block.id()).or_insert(0usize) += chars(&paragraph);
        }
    }
    let block = scores.into_iter().max_by_key(|(_, score)| *score);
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
            if !inside {
                let length = prose(found);
                if length >= best.0 {
                    best = (length, Some(found));
                }
            }
        }
        if let Some(found) = best.1 {
            return Some(whole(found, url));
        }
    }
    block
        .and_then(|(id, _)| page.tree.get(id).and_then(ElementRef::wrap))
        .map(|block| whole(block, url))
        .filter(|block| prose(*block) >= MIN_TEXT)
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
            .select(&selector("h1 a[href], h2 a[href], h3 a[href], h4 a[href]"))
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
    let (site, path) = (host(&target).unwrap_or_default(), target.path());
    let path = path.trim_end_matches('/');
    let shares = matches!(target.scheme(), "mailto" | "whatsapp" | "tg" | "sms")
        || match site.as_str() {
            "twitter.com" | "x.com" | "bsky.app" | "threads.net" | "threads.com" => {
                path.starts_with("/intent/") || path == "/share" || path == "/intent"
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
            "line.me" | "social-plugins.line.me" => {
                path.contains("/share") || path.contains("/msg")
            }
            "wa.me"
            | "api.whatsapp.com"
            | "getpocket.com"
            | "mastodonshare.com"
            | "toot.kytta.dev"
            | "share.flipboard.com" => true,
            _ => false,
        };
    if shares {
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
    (chars(&element).saturating_sub(linked), targets)
}

/// Whose picture stands above the article.
const CREDITS: [&str; 12] = [
    "lead image:",
    "featured image:",
    "header image:",
    "cover image:",
    "image credit:",
    "photo credit:",
    "photo by ",
    "fot. ",
    "fot.:",
    "zdjęcie główne:",
    "zdjęcie otwierające:",
    "bildquelle:",
];

/// Whether a part belongs to the page, not to the article: a list of links
/// around the site (a menu, tags, "read also"), into the page itself (a table
/// of contents) or of share buttons; a paragraph of such links; the title as
/// a link to this page; a label of an advertisement; a request to subscribe;
/// the credits of a picture.
fn is_chrome(part: ElementRef, page: &Place) -> bool {
    /// What a list item or a "Read also:" may say besides its link.
    const LABEL: usize = 25;
    let around = |targets: &[Leads]| !targets.is_empty() && !targets.contains(&Leads::Out);
    match part.value().name() {
        // The title of this article (`deliver` shows it).
        "h2" | "h3" | "h4" => {
            let (rest, targets) = links(part, page);
            rest == 0 && !targets.is_empty() && targets.iter().all(|t| *t == Leads::Here)
        }
        "ul" | "ol" => {
            let items: Vec<_> = part
                .select(&selector("li"))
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
            let short = text.chars().count() <= 160;
            if short && CREDITS.iter().any(|label| text.starts_with(label)) {
                return true;
            }
            if targets.is_empty() {
                let label = text.trim_matches([':', '.', '-', '–', '—', ' ']);
                return [
                    "reklama",
                    "advertisement",
                    "anzeige",
                    "publicité",
                    "publicidad",
                ]
                .contains(&label);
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
    const COMMENTS: [&str; 5] = [
        "comments",
        "comments-area",
        "comment-list",
        "commentlist",
        "disqus_thread",
    ];
    let length = prose(root);
    let mut seen = HashSet::new();
    let (mut found, mut total) = (Vec::new(), 0);
    let hidden: HashSet<_> = root.select(&selector(HIDDEN)).map(|e| e.id()).collect();
    let blocks = selector(&format!(
        "div[class], section[class], p[class], ul[class], ol[class], span[class], div[id], \
         section[id], {HIDDEN}"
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
        let mut comments = false;
        let named = names.any(|name| {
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

/// The inner HTML of a kept part without the page chrome inside it (a lazy
/// picture's `<noscript>`, a "Copy" button).
fn inner_html(part: ElementRef) -> String {
    static INNER: LazyLock<Vec<Regex>> = LazyLock::new(|| {
        CHROME
            .split(',')
            .map(str::trim)
            .filter(|tag| !matches!(*tag, "header" | "footer"))
            .map(|tag| {
                Regex::new(&format!(r"(?is)<{tag}(?-u:\b)[^>]*>.*?</{tag}\s*>")).expect("static")
            })
            .collect()
    });
    let mut html = part.inner_html();
    for tag in INNER.iter() {
        if let std::borrow::Cow::Owned(without) = tag.replace_all(&html, "") {
            html = without;
        }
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
    let place = Place {
        page: url::Url::parse(page_url).ok()?,
        base: crate::find_feed::base_of(page_url, html)?,
    };
    let page = Html::parse_document(html);
    let Some(root) = container(&page, &place) else {
        return article_body(&page);
    };
    let parts = selector(PARTS);
    let mut skipped: HashSet<_> = root.select(&selector(CHROME)).map(|e| e.id()).collect();
    let tidy = crate::text::tidy();
    if tidy {
        skipped.extend(named_chrome(root).iter().map(|block| block.id()));
    }
    let mut kept = HashSet::new();
    let mut pieces: Vec<Piece> = Vec::new();
    // Whether what stood under the last headings was left out.
    let mut left_out = false;
    let mut looked_at = 0;
    for part in root.select(&parts) {
        // Inside a part already looked at (a <p> in an <li>).
        if part.ancestors().any(|a| kept.contains(&a.id())) || chars(&part) == 0 {
            continue;
        }
        kept.insert(part.id());
        let tag = part.value().name();
        let heading = tag.starts_with('h');
        // Looking at links costs a walk; no article has this many parts.
        looked_at += 1;
        let look = tidy && looked_at <= 2_000;
        if skipped.contains(&part.id())
            || part.ancestors().any(|a| skipped.contains(&a.id()))
            || (look && is_chrome(part, &place))
        {
            left_out |= tidy && !heading;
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
            // text was left out.
            while pieces
                .pop_if(|last| last.kind == Kind::Title || (left_out && last.kind == Kind::Heading))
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
        let html = format!("<{tag}{start}>{}</{tag}>", inner_html(part));
        pieces.push(Piece { kind, html });
    }
    if tidy {
        without_tail(&mut pieces);
    }
    let out: String = pieces.into_iter().map(|piece| piece.html).collect();
    // Pages that show the rest of the article with JavaScript.
    let length = chars_of(&out);
    if length < 1_000
        && let Some(body) = article_body(&page)
        && chars_of(&body) * 2 > length * 3
    {
        return Some(body);
    }
    if out.chars().count() < MIN_TEXT {
        return None;
    }
    Some(crate::text::absolute_hrefs(&out, &place.base).into_owned())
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
}

struct Piece {
    kind: Kind,
    html: String,
}

/// Leaves out what stands after an article: headings with nothing under
/// them, and a list of other articles (titles that link to them, each with a
/// short text or none).
fn without_tail(pieces: &mut Vec<Piece>) {
    let headings = |pieces: &mut Vec<Piece>| {
        while pieces
            .pop_if(|last| !matches!(last.kind, Kind::Text(_)))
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
        headers: Vec::new(),
        cancel,
        timeout_ms: Some(10_000),
        first: Some(MAX_PAGE),
    }))
    .await;
    let (text, remember) = match &response {
        Ok(page) => {
            let html = page.header("content-type").is_none_or(|t| {
                let t = t.trim_start().to_ascii_lowercase();
                t.starts_with("text/html") || t.starts_with("application/xhtml")
            });
            let text = ((200..300).contains(&page.status) && html)
                .then(|| extract(&page.body, page.address(link)))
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
        let styled = format!(
            r#"<html><body><article>{}</article></body></html>"#,
            format!(r#"<div class="article-meta"><p>{}</p></div>"#, long("w")).repeat(8)
        );
        assert!(extract(&styled, "https://example.com/post/1").is_some());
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
