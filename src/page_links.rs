//! Pages without a feed that say nothing about themselves (`page_list.rs`):
//! the list that a page of news consists of, found by its form
//! (`Settings.PageLists`).
//!
//! What such pages have in common: many links in blocks of the same kind,
//! each to a page of its own, with a text as long as a title. A menu has
//! such blocks too, but short names. So the links are put in groups by the
//! tags around them, and the group that says the most is the list. From the
//! block around each link come the day, the picture and the first lines.
//!
//! The address of a link is the entry's identity: a new design changes the
//! groups, not the addresses. Every address that the page ever had is kept,
//! so what comes back ("most read") is no news, and neither is what is old
//! by its day, or comes in at the end of a long page.
//!
//! What the list does not say of a new article (the day, a picture, the first
//! lines) its own page does, in the head: it is asked once, right before the
//! post. An old one that the site shows again is known by it.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use chrono::{DateTime, Datelike, TimeDelta, Utc};
use regex::Regex;
use scraper::{ElementRef, Html, Node, Selector};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use url::Url;

use crate::js;

/// How such entries were read (`page_list::way`).
pub const WAY: &str = "links";

/// Fewer links are no list, unless all look like articles.
const LEAST: usize = 4;
/// At most this many entries from one page.
const MAX_ITEMS: usize = 60;
/// Links that are looked at: the longest index pages have hundreds.
const MAX_LINKS: usize = 3000;
/// A text longer than this is a card, not a title.
const TITLE: usize = 220;
/// Addresses that the page had once.
const GONE: usize = 200;
/// A list this long goes on on another page.
const PAGE: usize = 15;
/// What is new on the page but this old is no news.
const OLD_DAYS: i64 = 7;

/// A link of the page, with where it stands and what it says.
struct Link<'a> {
    element: ElementRef<'a>,
    to: String,
    /// Of the tags from the root to it.
    path: u64,
    title: String,
    /// How much that looks like the title of an article: 0 to 2.
    worth: f32,
    /// It stays on the site.
    home: bool,
}

/// What a link has to be worth to count as an article.
const ARTICLE: f32 = 0.9;

/// Parts of a page that are no news: around them, beside them, above them.
fn is_beside(element: ElementRef, in_main: bool) -> bool {
    let value = element.value();
    match value.name() {
        "nav" | "footer" | "aside" | "script" | "style" | "noscript" | "template" | "form"
        | "dialog" | "svg" | "select" | "iframe" | "head" => return true,
        "header" if !in_main => return true,
        "body" | "html" | "main" | "article" => return false,
        _ => {}
    }
    // (React sends the parts of a page that come late as `<div hidden id="S:1">`,
    // and a script puts them in their places.)
    let late = value.id().is_some_and(|id| id.starts_with("S:"));
    let hidden = value.attr("hidden").is_some() || value.attr("aria-hidden") == Some("true");
    if hidden && !late {
        return true;
    }
    const ROLES: [&str; 7] = [
        "navigation",
        "complementary",
        "contentinfo",
        "banner",
        "search",
        "menu",
        "dialog",
    ];
    const NAMES: [&str; 34] = [
        "breadcrumb",
        "breadcrumbs",
        "comments",
        "cookie",
        "cookies",
        "footer",
        "menu",
        "modal",
        "most-popular",
        "most-read",
        "mostread",
        "nav",
        "navbar",
        "navigation",
        "newsletter",
        "pager",
        "pagination",
        "popular",
        "popular-posts",
        "popup",
        "recommended",
        "related",
        "related-posts",
        "share",
        "side-bar",
        "sidebar",
        "site-footer",
        "site-header",
        "social",
        "submenu",
        "tag-cloud",
        "tagcloud",
        "trending",
        "widget-area",
    ];
    let names = value.attr("class").into_iter().chain(value.attr("id"));
    let mut names = names.flat_map(str::split_whitespace);
    value.attr("role").is_some_and(|role| ROLES.contains(&role))
        || names.any(|name| {
            let name = name.to_ascii_lowercase().replace('_', "-");
            NAMES.contains(&name.as_str())
        })
}

fn is_heading(element: ElementRef) -> bool {
    matches!(
        element.value().name(),
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
    )
}

/// The texts of an element, one for each of its blocks, without what its
/// styles and drawings say. (Styles make blocks of `span`, too.)
fn blocks(element: ElementRef) -> Vec<String> {
    const INLINE: [&str; 15] = [
        "b", "strong", "i", "em", "u", "mark", "code", "sup", "sub", "wbr", "font", "abbr",
        "small", "q", "a",
    ];
    const SILENT: [&str; 6] = ["svg", "style", "script", "noscript", "button", "template"];
    let mut out: Vec<String> = Vec::new();
    let (mut last, mut long) = (None, 0);
    for node in element.descendants() {
        let Node::Text(text) = node.value() else {
            continue;
        };
        // (`<span>for enterprise <span>control</span></span>` is one text.)
        let goes_on = |e: &ElementRef| {
            let next_to_it = e.parent().into_iter().flat_map(|parent| parent.children());
            let mut next_to_it = next_to_it.take(50);
            e.value().name() == "span"
                && next_to_it
                    .any(|n| matches!(n.value(), Node::Text(text) if !text.trim().is_empty()))
        };
        let mut around = node.ancestors().filter_map(ElementRef::wrap);
        let block = around.find(|e| !INLINE.contains(&e.value().name()) && !goes_on(e));
        let Some(block) = block else {
            continue;
        };
        let inside = node.ancestors().take_while(|n| n.id() != element.id());
        let mut inside = inside.filter_map(ElementRef::wrap);
        if inside.any(|e| SILENT.contains(&e.value().name())) {
            continue;
        }
        let same = last == Some(block.id());
        if text.trim().is_empty() {
            if same && let Some(line) = out.last_mut() {
                line.push(' ');
            }
            continue;
        }
        if !same {
            out.push(String::new());
            last = Some(block.id());
        }
        let line = out.last_mut().expect("one was just added");
        line.push_str(text);
        long += text.len();
        if long > 16 * TITLE {
            break;
        }
    }
    for line in &mut out {
        *line = line.split_whitespace().collect::<Vec<_>>().join(" ");
    }
    out.retain(|line| !line.is_empty());
    out
}

fn said(element: ElementRef) -> String {
    blocks(element).join(" ")
}

fn selector(css: &str) -> Selector {
    Selector::parse(css).expect("static selector")
}

/// "4 min read", "19 min.", "3 godz.": how long it takes, or ago.
static LASTS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^[<~]?\s*[0-9]+\s*(?:min|sek|sec|godz|h(?-u:\b)|hours?|days?|dni|tyg|m(?-u:\b))",
    )
    .expect("static")
});

/// What a link calls the page it leads to, whether that is a heading, and
/// whether readers see it.
fn title(link: ElementRef) -> (String, bool, bool) {
    static NAMED: LazyLock<Selector> =
        LazyLock::new(|| selector("[class*=title i], [class*=headline i], [class*=heading i]"));
    let mut inside = link.descendants().filter_map(ElementRef::wrap);
    if let Some(heading) = inside.find(|e| is_heading(*e)) {
        return (said(heading), true, true);
    }
    let around = link.ancestors().filter_map(ElementRef::wrap);
    let in_heading = around.take(6).any(is_heading);
    let long = |text: &str| text.chars().count() >= 15 && text.split_whitespace().count() >= 3;
    let all = blocks(link);
    if !in_heading && all.len() > 1 {
        let named = link.select(&NAMED).map(said).find(|text| long(text));
        let own = |text: &&String| {
            long(text) && !LASTS.is_match(text) && crate::text::parse_date_str(text).is_none()
        };
        if let Some(own) = named.or_else(|| all.iter().find(own).cloned()) {
            return (own, false, true);
        }
    }
    let text = all.join(" ");
    if !text.is_empty() {
        return (text, in_heading, true);
    }
    static PICTURE: LazyLock<Selector> = LazyLock::new(|| selector("img[alt]"));
    let named = ["aria-label", "title"]
        .iter()
        .find_map(|name| link.attr(name));
    let named = named.or_else(|| link.select(&PICTURE).next()?.attr("alt"));
    let named = js::trimmed_str(&json!(named)).unwrap_or("").to_string();
    (named, in_heading, false)
}

/// The address of a link that leads to another page.
fn target(to: &str, base: &Url, at: &Url) -> Option<Url> {
    let to = to.trim();
    if to.is_empty() || to.starts_with('#') {
        return None;
    }
    let mut to = base.join(to).ok()?;
    if !matches!(to.scheme(), "http" | "https") {
        return None;
    }
    to.set_fragment(None);
    let path = |url: &Url| url.path().trim_end_matches('/').to_ascii_lowercase();
    let here = to.host_str() == at.host_str() && path(&to) == path(at);
    (!here && !crate::full_text::shares(&to)).then_some(to)
}

/// Whether an address is of the same site, "www." or not, or a part of it.
fn is_home(to: &Url, at: &Url) -> bool {
    let host = |url: &Url| {
        url.host_str()
            .unwrap_or("")
            .trim_start_matches("www.")
            .to_string()
    };
    let (to, at) = (host(to), host(at));
    to == at || to.ends_with(&format!(".{at}")) || at.ends_with(&format!(".{to}"))
}

/// How much a link looks like the title of something.
fn worth(to: &Url, title: &str, heading: bool) -> f32 {
    // Of a person, a word, an account; not of an article.
    const OTHERS: [&str; 17] = [
        "author",
        "authors",
        "autor",
        "autorzy",
        "category",
        "categories",
        "kategoria",
        "kategorie",
        "login",
        "profile",
        "profil",
        "register",
        "tag",
        "tagi",
        "tags",
        "user",
        "users",
    ];
    let parts: Vec<&str> = to
        .path()
        .split('/')
        .filter(|part| !part.is_empty())
        .collect();
    let Some((last, above)) = parts.split_last() else {
        return 0.0;
    };
    if above
        .iter()
        .any(|part| OTHERS.contains(&part.to_ascii_lowercase().as_str()))
    {
        return 0.0;
    }
    let long = title.chars().count();
    let mut worth: f32 = match long {
        0..=7 => 0.0,
        8..=14 => 0.3,
        15..=24 => 0.7,
        25..=TITLE => 1.0,
        _ => 0.4,
    };
    if title.split_whitespace().count() < 3 {
        worth = worth.min(0.4);
    }
    if heading && long > 2 {
        worth += 0.5;
    }
    // ("wwdc-2026-how-to-watch", "123456")
    let digits = last.bytes().filter(u8::is_ascii_digit).count();
    if digits >= 4 || last.matches(['-', '_']).count() >= 2 {
        worth += 0.5;
    }
    worth
}

/// All links of the page that may be news, in its order.
fn links<'a>(page: &'a Html, base: &Url, at: &Url) -> Vec<Link<'a>> {
    const SEED: u64 = 0xcbf2_9ce4_8422_2325;
    const PRIME: u64 = 0x0100_0000_01b3;
    let mut found = Vec::new();
    // (An element, the tags above it, whether it is in the main part.)
    let mut stack = vec![(page.root_element(), SEED, false)];
    while let Some((element, above, in_main)) = stack.pop() {
        if is_beside(element, in_main) {
            continue;
        }
        let name = element.value().name();
        // (`div` and `span` mean nothing: some stand around the first card
        // of a list only.)
        let path = match name {
            "div" | "span" => above,
            _ => name.bytes().fold(above.wrapping_mul(PRIME), |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(PRIME)
            }),
        };
        let in_main = in_main || matches!(name, "main" | "article" | "section" | "li");
        if found.len() == MAX_LINKS {
            break;
        }
        if name == "a" {
            let to = element.attr("href").and_then(|to| target(to, base, at));
            if let Some(to) = to {
                let (title, heading, seen) = title(element);
                let worth = worth(&to, &title, heading) - if seen { 0.0 } else { 0.35 };
                let home = is_home(&to, at);
                let to = to.into();
                found.push(Link {
                    element,
                    to,
                    path,
                    title,
                    worth,
                    home,
                });
            }
            continue;
        }
        let children: Vec<ElementRef> = element.children().filter_map(ElementRef::wrap).collect();
        stack.extend(
            children
                .into_iter()
                .rev()
                .map(|child| (child, path, in_main)),
        );
    }
    found
}

/// "Read more" below a heading that is no link: the heading is the title.
fn by_headings(links: &mut [Link]) {
    static HEADINGS: LazyLock<Selector> = LazyLock::new(|| selector("h1, h2, h3, h4, h5, h6"));
    const MOST: usize = 300;
    let poor = links.iter_mut().filter(|link| link.worth < ARTICLE);
    for link in poor.take(MOST) {
        let around = link.element.ancestors().filter_map(ElementRef::wrap);
        for block in around.take(6) {
            let mut headings = block.select(&HEADINGS);
            let Some(heading) = headings.next() else {
                continue;
            };
            if headings.next().is_none()
                && let Ok(to) = Url::parse(&link.to)
            {
                let title = said(heading);
                let worth = worth(&to, &title, true);
                if worth >= ARTICLE {
                    (link.title, link.worth) = (title, worth);
                }
            }
            break;
        }
    }
    // (The heading of the page is that of none of its links.)
    let mut named: HashMap<String, Option<String>> = HashMap::new();
    for link in links.iter().filter(|link| link.worth >= ARTICLE) {
        let one = named
            .entry(link.title.clone())
            .or_insert_with(|| Some(link.to.clone()));
        if one.as_ref() != Some(&link.to) {
            *one = None;
        }
    }
    for link in links.iter_mut() {
        if named.get(&link.title).is_some_and(Option::is_none) {
            link.worth = 0.0;
        }
    }
}

/// The links of the list, in the order of the page: for each address the one
/// that has its title.
fn list(links: &[Link], at: &Url) -> Vec<usize> {
    let mut best: HashMap<&str, usize> = HashMap::new();
    for (index, link) in links.iter().enumerate() {
        let had = best.entry(&link.to).or_insert(index);
        if link.worth > links[*had].worth {
            *had = index;
        }
    }
    // The addresses of each kind of place, as far as they look like articles.
    let mut groups: Vec<(u64, Vec<usize>)> = Vec::new();
    for link in links {
        let index = best[link.to.as_str()];
        if links[index].worth < ARTICLE {
            continue;
        }
        match groups.iter_mut().find(|(path, _)| *path == link.path) {
            Some((_, group)) if group.contains(&index) => {}
            Some((_, group)) => group.push(index),
            None => groups.push((link.path, vec![index])),
        }
    }
    let sum = |group: &[usize]| -> f32 { group.iter().take(40).map(|&i| links[i].worth).sum() };
    let mut chosen: &[usize] = &[];
    for (_, group) in &groups {
        let enough = match group.len() {
            LEAST.. => true,
            3 => sum(group) >= 5.0,
            _ => false,
        };
        if enough && sum(group) > sum(chosen) {
            chosen = group;
        }
    }
    let mut chosen = chosen.to_vec();
    chosen.sort_unstable();
    if crate::find_feed::is_front(at) {
        // A front page has a list for each part of the site, all of them news.
        // (Elsewhere the others are what is read most, or new on the site.)
        for (_, group) in &groups {
            if group.len() >= 3 && sum(group) >= 1.4 * group.len().min(40) as f32 {
                chosen.extend(
                    group
                        .iter()
                        .filter(|i| !chosen.contains(i))
                        .copied()
                        .collect::<Vec<_>>(),
                );
            }
        }
        chosen.sort_unstable();
    }
    // The newest one often stands above the others, larger.
    if let Some(&first) = chosen.first() {
        let above = best
            .values()
            .filter(|&&i| i < first && links[i].worth >= 1.5);
        let above: Vec<usize> = above.copied().filter(|i| !chosen.contains(i)).collect();
        chosen.extend(above);
        chosen.sort_unstable();
    }
    // (Shops of a game next to its news.)
    let home = chosen.iter().filter(|&&i| links[i].home).count();
    if home * 10 >= chosen.len() * 7 {
        chosen.retain(|&i| links[i].home);
    }
    chosen
}

/// The day in an address: `/2026/12/25/…`, `/20261225/…`.
fn day_of(link: &str) -> Option<DateTime<Utc>> {
    static DAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"/(20[0-9][0-9])(?:([/-])([0-9][0-9]?)([/-])([0-9][0-9]?)|([0-9][0-9])([0-9][0-9]))(?:[/-]|$)")
            .expect("static")
    });
    let day = DAY.captures(link)?;
    let part = |one: usize, other: usize| day.get(one).or(day.get(other)).map(|part| part.as_str());
    let (month, day_of_month) = (part(3, 6)?, part(5, 7)?);
    crate::text::parse_date_str(&format!("{}-{month:0>2}-{day_of_month:0>2}", &day[1]))
}

/// "Yesterday, 22:12", "4 dni temu", "2 hours ago". (Where a page is, nobody
/// says: its hours are taken for those of UTC, but never for ones to come.)
fn ago(text: &str, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    static AGO: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?xi)^(?:vor\s+|il\s+y\s+a\s+|hace\s+)?([0-9]{1,3}|an?|ein(?:e[rmn]?)?|une?)?\s*
              (?:(m|min|mins|minutes?|minut[ęay]?|minuten?|minutos?)
               |(h|hrs?|hours?|godz\.?|godzin[ęay]?|stunden?|heures?|horas?)
               |(d|days?|dni|dzień|tage?n?|jours?|días?)
               |(w|wks?|weeks?|tygodni[ea]?|tydzień|wochen?|semaines?|semanas?))
              \.?\s*(ago|temu)?$",
        )
        .expect("static")
    });
    static DAY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?xi)^(?:(today|dziś|dzisiaj|heute|aujourd['’]hui|hoy)|yesterday|wczoraj|gestern|hier|ayer)
              (?:[\s,|]*(?:at|o|um|à)?\s*([0-9][0-9]?):([0-9][0-9])(?::[0-9][0-9])?\s*(am|pm)?)?$",
        )
        .expect("static")
    });
    let text = text.trim();
    if let Some(day) = DAY.captures(text) {
        let back = i64::from(day.get(1).is_none());
        let date = (now - TimeDelta::days(back)).date_naive();
        let Some(hour) = day.get(2) else {
            return Some(date.and_time(chrono::NaiveTime::MIN).and_utc());
        };
        let hour: u32 = hour.as_str().parse().ok()?;
        let hour = match day.get(4).map(|half| half.as_str().to_ascii_lowercase()) {
            Some(half) => hour % 12 + if half == "pm" { 12 } else { 0 },
            None => hour,
        };
        let at = date.and_hms_opt(hour, day[3].parse().ok()?, 0)?.and_utc();
        return Some(at.min(now));
    }
    let ago = AGO.captures(text)?;
    let lead = text.to_lowercase();
    let says = ago.get(6).is_some()
        || ["vor ", "il y a ", "hace "]
            .iter()
            .any(|word| lead.starts_with(word));
    // ("3 min" alone is how long it takes to read, "5h" how long ago it was.)
    let short = ago
        .get(3)
        .or(ago.get(4))
        .is_some_and(|unit| unit.as_str().len() == 1);
    if !(says || short && ago.get(1).is_some()) {
        return None;
    }
    let many: i64 = ago
        .get(1)
        .map_or(1, |many| many.as_str().parse().unwrap_or(1));
    let one = [2, 3, 4, 5]
        .iter()
        .position(|&unit| ago.get(unit).is_some())?;
    Some(now - TimeDelta::minutes(many * [1, 60, 24 * 60, 7 * 24 * 60][one]))
}

/// What is known of the days on a page.
#[derive(Clone, Copy)]
struct Days {
    now: DateTime<Utc>,
    /// `11 / 12 / 2026` is in December.
    day_first: Option<bool>,
}

impl Days {
    /// Of `11 / 12 / 2026` nobody can tell which is the month, but next to it
    /// on the page stands `20 / 12 / 2026`; else the language of the page.
    fn of(page: &Html, cards: &[ElementRef], now: DateTime<Utc>) -> Days {
        let texts = cards.iter().flat_map(|card| card.descendants());
        let texts = texts.filter_map(|node| node.value().as_text());
        let numbers: Vec<_> = texts.filter_map(|text| numbers(text.trim())).collect();
        let day = numbers.iter().any(|(first, _, _)| *first > 12);
        let month = numbers.iter().any(|(_, second, _)| *second > 12);
        let language = page
            .root_element()
            .attr("lang")
            .unwrap_or("")
            .to_ascii_lowercase();
        let day_first = match (day, month) {
            (true, false) => Some(true),
            (false, true) => Some(false),
            _ => match language.split(['-', '_']).next().unwrap_or("") {
                "" | "en" if language != "en-gb" => None,
                _ => Some(true),
            },
        };
        Days { now, day_first }
    }

    /// `11 / 12 / 2026` and "Dec 21", which are half of a date.
    fn half(self, text: &str) -> Option<DateTime<Utc>> {
        // By hand: 24 letters of any language as a pattern take 2.3 MB.
        let no_year = || {
            let mut parts = text.split_whitespace();
            let (first, second) = (parts.next()?, parts.next()?);
            let bare = |part: &str| part.strip_suffix('.').unwrap_or(part).to_string();
            let month = |part: &str| {
                let part = bare(part);
                (3..=12).contains(&part.chars().count()) && part.chars().all(char::is_alphabetic)
            };
            let day = |part: &str| part.len() <= 2 && part.bytes().all(|b| b.is_ascii_digit());
            let fits = month(first) && day(second) || day(&bare(first)) && month(second);
            (fits && parts.next().is_none()).then_some(())
        };
        if let (Some((first, second, year)), Some(day_first)) = (numbers(text), self.day_first) {
            let (day, month) = if day_first {
                (first, second)
            } else {
                (second, first)
            };
            return crate::text::parse_date_str(&format!("{year}-{month:0>2}-{day:0>2}"));
        }
        no_year()?;
        // The last one that has been: sites leave out the year of these days.
        let years = [self.now.year(), self.now.year() - 1];
        let mut days = years
            .iter()
            .filter_map(|year| crate::text::parse_date_str(&format!("{text} {year}")));
        days.find(|day| *day <= self.now + TimeDelta::days(1))
    }

    /// A day in a short text of a card: "16 grudnia 2026, 13:52 |", "Published
    /// on Dec 3, 2026 • 4 min read", "22 Dec 2026 at 12:07 pm UTC".
    fn in_text(self, text: &str) -> Option<DateTime<Utc>> {
        static WORDS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"(?xi)^(?:(?:last\s+)?(?:published|posted|updated|added|date|opublikowano|opublikowany|dodano|dodany|data(?:\s+publikacji)?|aktualizacja|veröffentlicht|publié|le|am|on|z\ dnia|dnia)\b[:\s]*)+",
            )
            .expect("static")
        });
        static AT: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(r"(?i),?\s+(?:at|o(?:\s+godz\.?)?|um|à|-|–|\|)\s+([0-9][0-9]?:[0-9][0-9])")
                .expect("static")
        });
        if text.len() > 120 || !text.bytes().any(|b| b.is_ascii_digit()) && text.len() > 12 {
            return None;
        }
        let text = AT.replace_all(text, " $1");
        text.split(['|', '•', '·', '—', '–']).find_map(|part| {
            let part = WORDS.replace(part.trim(), "");
            let part = part.trim().trim_end_matches([',', '.', ':', ';', '-']);
            if part.len() < 2 || part.len() > 40 {
                return None;
            }
            crate::text::parse_date_str(part)
                .or_else(|| ago(part, self.now))
                .or_else(|| self.half(part))
        })
    }
}

/// `11 / 12 / 2026` as its three numbers.
fn numbers(text: &str) -> Option<(u32, u32, u32)> {
    static NUMBERS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^([0-9][0-9]?)\s*/\s*([0-9][0-9]?)\s*/\s*(20[0-9][0-9])$").expect("static")
    });
    if !text.contains('/') {
        return None;
    }
    let found = NUMBERS.captures(text)?;
    let number = |at: usize| found[at].parse().ok();
    Some((number(1)?, number(2)?, number(3)?))
}

/// The day of a card: what a program can read, else a text that is a date.
fn date(card: ElementRef, link: &str, days: Days) -> Option<DateTime<Utc>> {
    static TIME: LazyLock<Selector> =
        LazyLock::new(|| selector("time, [datetime], [data-date], [data-time]"));
    let read = |element: ElementRef| {
        let attrs = ["datetime", "data-date", "data-time", "title"];
        let attrs = attrs.iter().filter_map(|name| element.attr(name));
        let mut attrs = attrs.filter_map(crate::text::parse_date_str);
        attrs.next().or_else(|| days.in_text(&said(element)))
    };
    let texts = card.descendants().filter_map(|node| node.value().as_text());
    card.select(&TIME)
        .find_map(read)
        .or_else(|| {
            texts
                .map(|text| text.trim())
                .find_map(|text| days.in_text(text))
        })
        .or_else(|| blocks(card).iter().find_map(|text| days.in_text(text)))
        .or_else(|| day_of(link))
}

/// The picture of a card, as large as it says.
fn picture(card: ElementRef, base: &Url) -> Option<String> {
    static PICTURES: LazyLock<Selector> = LazyLock::new(|| selector("img"));
    const LATER: [&str; 4] = ["data-src", "data-lazy-src", "data-original", "data-srcset"];
    card.select(&PICTURES).find_map(|img| {
        let small = |name: &str| {
            let size = img
                .attr(name)
                .and_then(|size| size.trim_end_matches("px").parse::<u32>().ok());
            size.is_some_and(|size| size <= 80)
        };
        let class = img.attr("class").unwrap_or("").to_ascii_lowercase();
        let icon = ["avatar", "icon", "logo", "author"]
            .iter()
            .any(|word| class.contains(word));
        if small("width") || small("height") || icon {
            return None;
        }
        let first = |set: &str| set.split_whitespace().next().unwrap_or("").to_string();
        let later = LATER.iter().find_map(|name| img.attr(name)).map(first);
        let source = later.or_else(|| crate::html_list::image(&img))?;
        let source = base.join(source.trim()).ok()?;
        let path = source.path().to_ascii_lowercase();
        let nothing = ["placeholder", "blank.", "spacer", "/1x1", ".svg"];
        (matches!(source.scheme(), "http" | "https")
            && !nothing.iter().any(|word| path.contains(word)))
        .then(|| source.to_string())
    })
}

/// The first lines of an article, when the card has some.
fn about(card: ElementRef, title: &str) -> Option<String> {
    let mut texts = blocks(card).into_iter().filter(|text| {
        text.chars().count() >= 50
            && text.contains(' ')
            && !title.contains(text.as_str())
            && !text.starts_with(title)
    });
    texts.next()
}

/// The entries of a page without a feed, or `None` when it has no list.
pub fn parse(at: &str, source: &str, now: DateTime<Utc>) -> Option<Vec<Value>> {
    if crate::parsers::is_blocked_page(source, 200, &serde_json::Map::new())
        || crate::parsers::html_too_deep(source)
    {
        return None;
    }
    let at = Url::parse(at).ok()?;
    let page = Html::parse_document(source);
    let base = crate::find_feed::base_of(at.as_str(), source).unwrap_or_else(|| at.clone());
    let mut links = links(&page, &base, &at);
    let mut chosen = list(&links, &at);
    if chosen.is_empty() {
        by_headings(&mut links);
        chosen = list(&links, &at);
    }
    if chosen.is_empty() {
        return None;
    }
    // How many of the articles stand in each block: a card has one.
    let mut around = HashMap::new();
    for (number, &index) in chosen.iter().enumerate() {
        for block in links[index].element.ancestors() {
            around
                .entry(block.id())
                .and_modify(|one| {
                    if *one != Some(number) {
                        *one = None;
                    }
                })
                .or_insert(Some(number));
        }
    }
    let cards = chosen
        .iter()
        .enumerate()
        .take(MAX_ITEMS)
        .map(|(number, &index)| {
            let link = links[index].element;
            let blocks = link.ancestors().filter_map(ElementRef::wrap);
            let own = blocks.take_while(|block| around[&block.id()] == Some(number));
            own.last().unwrap_or(link)
        });
    let cards: Vec<ElementRef> = cards.collect();
    let days = Days::of(&page, &cards, now);
    let entries = chosen.iter().zip(cards).map(|(&index, card)| {
        let link = &links[index];
        // ("Read full article: …", for those who hear the page.)
        let mut headings = card.descendants().filter_map(ElementRef::wrap);
        let heading = headings.find(|e| is_heading(*e)).map(said);
        let heading = heading.map(|heading| heading.trim_start_matches([':', ' ']).to_string());
        let title = match heading {
            Some(heading) if heading.len() >= 8 && link.title.ends_with(&heading) => heading,
            _ => link.title.clone(),
        };
        let about = about(card, &title).unwrap_or_default();
        let mut entry = json!({
            "title": crate::text::headline(&title, TITLE).unwrap_or_default(),
            "link": link.to,
            "guid": link.to,
            "isoDate": date(card, &link.to, days).map(|day| crate::text::iso(not_ahead(day, now))),
            "enclosure": picture(card, &base),
            "contentSnippet": crate::parsers::snippet(&crate::parsers::as_markup(about.clone()), 500),
            "categories": [],
            "way": WAY,
        });
        if !about.is_empty() {
            entry["contentText"] = json!(crate::parsers::rich(&crate::parsers::as_markup(about)));
        }
        entry
    });
    Some(entries.collect())
}

/// Some sites write what their clock says and call it UTC: focus.pl's article
/// of 10:02 in Warsaw (09:02 UTC) says 10:02 UTC. What can be read is not from
/// the future, so whole hours go, for as many as there are zones.
fn not_ahead(day: DateTime<Utc>, now: DateTime<Utc>) -> DateTime<Utc> {
    let ahead = (day - now).num_seconds();
    match ahead {
        60..=50_400 => day - TimeDelta::hours((ahead + 3_599) / 3_600),
        _ => day,
    }
}

/// Whether these entries were read from the links of a page.
pub fn are(entries: &[Value]) -> bool {
    entries.iter().any(|entry| entry["way"] == WAY)
}

/// The list of now with what the last ones say about it: which entries are
/// no news, and when the others came. The addresses that are gone stay
/// behind it, or they would be new when they are back.
pub fn since(before: &[Value], mut items: Vec<Value>, now: &str) -> Vec<Value> {
    let link = |entry: &Value| crate::text::normalize_link(entry["link"].as_str().unwrap_or(""));
    let had: HashMap<String, &Value> = before.iter().map(|entry| (link(entry), entry)).collect();
    if had.is_empty() {
        return items;
    }
    let known: Vec<bool> = items
        .iter()
        .map(|item| had.contains_key(&link(item)))
        .collect();
    // Read in another way before, another design, a page for once in between:
    // what it has now is no news.
    let another = !are(before) || !known.contains(&true);
    // (Others are gone, and these moved up from the next page.)
    let last = known.iter().rposition(|known| *known);
    let last = last.filter(|_| items.len() >= PAGE);
    let week = crate::text::parse_date_str(now).map(|now| now - TimeDelta::days(OLD_DAYS));
    let is_old = |item: &Value| {
        let date = item["isoDate"]
            .as_str()
            .and_then(crate::text::parse_date_str);
        date.zip(week).is_some_and(|(date, week)| date < week)
    };
    for (at, item) in items.iter_mut().enumerate() {
        if let Some(last) = had.get(&link(item)) {
            if item["isoDate"].is_null() {
                item["isoDate"] = last["isoDate"].clone();
                if is_undated(last) {
                    item[DAY] = json!(SEEN);
                }
            }
            if crate::moved::is_old(last) {
                item["oldEntry"] = json!(true);
            }
            continue;
        }
        if another || last.is_some_and(|last| at > last) || is_old(item) {
            item["oldEntry"] = json!(true);
        }
        if item["isoDate"].is_null() {
            item["isoDate"] = json!(now);
            item[DAY] = json!(SEEN);
        }
    }
    let listed: HashSet<String> = items.iter().map(link).collect();
    let gone = before
        .iter()
        .filter(|entry| are(std::slice::from_ref(entry)) && !listed.contains(&link(entry)));
    let gone = gone.take(GONE).map(|entry| {
        // (Kept small: only a channel that has not looked yet still posts it.)
        let mut entry = entry.clone();
        entry["contentSnippet"] = json!("");
        if let Some(entry) = entry.as_object_mut() {
            entry.remove("contentText");
        }
        entry
    });
    items.extend(gone.collect::<Vec<Value>>());
    items
}

/// Pages that a check of a channel asks for the day of their article.
pub const ASKED: usize = 10;

/// How the day of an entry is known: from the time when it was first seen.
const DAY: &str = "dayFrom";
const SEEN: &str = "seen";

/// Whether the page did not say when an article came out.
pub fn is_undated(entry: &Value) -> bool {
    entry[DAY] == SEEN
}

/// Whether an article without a day is an old one that the site shows again:
/// its own page says when it came out.
pub async fn is_old(entry: &Value, cancel: &CancellationToken) -> bool {
    let link = js::trimmed_str(&entry["link"]).filter(|link| crate::whole::may_ask(link));
    let Some(link) = link.filter(|_| is_undated(entry)) else {
        return false;
    };
    let published = crate::og_image::lookup(link, true, cancel).await.published;
    published.is_some_and(|day| day < Utc::now() - TimeDelta::days(OLD_DAYS))
}

/// An article with what its own page says and the list did not: when it came
/// out, a picture, the first lines, a title that was cut.
pub async fn from_its_page(entry: &Value, cancel: &CancellationToken) -> Option<Value> {
    if entry["way"] != WAY {
        return None;
    }
    let has = |field: &str| js::trimmed_str(&entry[field]).is_some();
    if !is_undated(entry) && has("enclosure") && has("contentSnippet") {
        return None;
    }
    let link = js::trimmed_str(&entry["link"]).filter(|link| crate::whole::may_ask(link))?;
    let head = crate::og_image::lookup(link, true, cancel).await;
    Some(with_head(entry, head, Utc::now()))
}

fn with_head(entry: &Value, head: crate::og_image::Head, now: DateTime<Utc>) -> Value {
    let mut entry = entry.clone();
    let title = js::to_string_or_empty(&entry["title"]);
    let link = js::to_string_or_empty(&entry["link"]);
    let has = |entry: &Value, field: &str| js::trimmed_str(&entry[field]).is_some();
    if is_undated(&entry)
        && let Some(day) = head.published.filter(|day| *day <= now)
    {
        entry["isoDate"] = json!(crate::text::iso(day));
    }
    if let Some(image) = head.image.filter(|_| !has(&entry, "enclosure")) {
        entry["enclosure"] = json!(image);
    }
    if let Some(about) = head.about.filter(|_| !has(&entry, "contentSnippet"))
        && crate::about::fits(&title, &about, &link)
    {
        entry["contentSnippet"] = json!(crate::parsers::snippet(&about, 500));
        entry["contentText"] = json!(crate::parsers::rich(&about));
    }
    let cut = title.trim_end_matches(['…', '.', ' ']);
    if (title.ends_with('…') || title.ends_with("..."))
        && let Some(whole) = head.title.filter(|whole| whole.starts_with(cut))
    {
        entry["title"] = json!(whole);
    }
    entry
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: &str = "https://studio.example/en/news";

    fn now() -> DateTime<Utc> {
        crate::text::parse_date_str("2026-12-25T12:00:00Z").unwrap()
    }

    fn read(body: &str) -> Vec<Value> {
        parse(AT, &format!("<html><body>{body}</body></html>"), now()).unwrap_or_default()
    }

    fn titles(entries: &[Value]) -> Vec<&str> {
        let titles = entries.iter().map(|entry| entry["title"].as_str().unwrap());
        titles.collect()
    }

    #[test]
    fn nothing_is_from_the_future() {
        let at = |text: &str| crate::text::parse_date_str(text).unwrap();
        for (written, is) in [
            ("2026-12-25T12:54:00Z", "2026-12-25T11:54:00Z"),
            ("2026-12-25T20:59:30Z", "2026-12-25T11:59:30Z"),
            // A clock that is a little ahead, and an announced day.
            ("2026-12-25T12:00:30Z", "2026-12-25T12:00:30Z"),
            ("2026-12-27T10:00:00Z", "2026-12-27T10:00:00Z"),
            ("2026-12-25T09:00:00Z", "2026-12-25T09:00:00Z"),
        ] {
            assert_eq!(not_ahead(at(written), now()), at(is), "{written}");
        }
    }

    #[test]
    fn what_the_page_of_an_article_adds() {
        let entry = |more: &[(&str, Value)]| {
            let mut entry = json!({ "title": "Patch 21.0 is out now…", "link": format!("{AT}/21-patch"),
                "isoDate": "2026-12-25T12:00:00.000Z", "enclosure": null, "contentSnippet": "",
                "way": WAY, DAY: SEEN });
            for (field, value) in more {
                entry[*field] = value.clone();
            }
            entry
        };
        let head = || crate::og_image::Head {
            image: Some("https://studio.example/21.jpg".into()),
            title: Some("Patch 21.0 is out now, with a new world".into()),
            about: Some("<p>The patch 21.0 adds three maps &amp; two guns to the game.</p>".into()),
            published: crate::text::parse_date_str("2026-12-25T07:00:00Z"),
        };
        let told = with_head(&entry(&[]), head(), now());
        assert_eq!(told["title"], "Patch 21.0 is out now, with a new world");
        assert_eq!(told["isoDate"], "2026-12-25T07:00:00.000Z");
        assert_eq!(told["enclosure"], "https://studio.example/21.jpg");
        let text = "The patch 21.0 adds three maps & two guns to the game.";
        assert_eq!(
            (&told["contentSnippet"], &told["contentText"]),
            (&json!(text), &json!(text))
        );
        // The identity is the link, and what the list says stays.
        assert_eq!(told["link"], entry(&[])["link"]);
        let own = [
            ("title", json!("Patch 21.0 is out")),
            ("enclosure", json!("https://studio.example/card.jpg")),
            ("contentSnippet", json!("From the card.")),
            (DAY, Value::Null),
        ];
        assert_eq!(with_head(&entry(&own), head(), now()), entry(&own));
        // A description of the whole site, a day to come, nothing at all.
        let site = crate::og_image::Head {
            about: Some("<p>Studio makes games for people who like them a lot.</p>".into()),
            published: crate::text::parse_date_str("2027-03-01"),
            ..Default::default()
        };
        assert_eq!(with_head(&entry(&[]), site, now()), entry(&[]));
    }

    #[test]
    fn an_article_without_a_day_is_known_as_one() {
        let items = |links: &[u32]| -> Vec<Value> {
            let item = |n: &u32| json!({ "title": "x", "link": format!("{AT}/{n}"), "isoDate": null, "way": WAY });
            links.iter().map(item).collect()
        };
        let first = since(&[], items(&[1, 2, 3]), "2026-12-25T12:00:00.000Z");
        assert!(!first.iter().any(is_undated));
        let next = since(&first, items(&[4, 1, 2, 3]), "2026-12-25T13:00:00.000Z");
        assert!(is_undated(&next[0]) && !is_undated(&next[1]));
        // Also on the next visit, with the time of the first one.
        let later = since(&next, items(&[4, 1, 2, 3]), "2026-12-25T14:00:00.000Z");
        assert_eq!(later[0], next[0]);
    }

    /// Around the news of a site: a menu, what is read most, a footer.
    fn site(news: &str) -> String {
        let menu: String = ["Games", "News", "Careers", "About us", "Support", "Store"]
            .iter()
            .map(|name| format!("<li><a href=\"/{}\">{name}</a></li>", name.to_lowercase()))
            .collect();
        let beside: String = (1..9)
            .map(|n| format!("<li><h3><a href=\"/news/old-one-{n}-of-years-ago\">Everybody still reads this one, number {n}</a></h3></li>"))
            .collect();
        format!(
            "<header><a href=\"/\">Studio</a><ul>{menu}</ul></header><ul class=\"submenu\">{menu}</ul>\
             <main>{news}</main><div class=\"side_bar\"><ul>{beside}</ul></div>\
             <footer><ul>{beside}{menu}</ul></footer>"
        )
    }

    /// supercell.com, arcraiders.com, cyberpunk.net: a card is one link.
    #[test]
    fn cards_that_are_links() {
        let card = |n: usize| {
            format!(
                "<div class=\"grid{n}\"><a href=\"/en/news/{n}/update-{n}-is-out-now?utm_source=list#top\">\
                 <img src=\"data:image/gif;base64,x\" data-src=\"/img/{n}.jpg\"><span>Dec {n}, 2026</span>\
                 <span>Patch notes</span><p>Update {n}.0 is out <b>now</b> on all platforms</p>\
                 <div>It brings four maps, two weapons, and a mode for those who play alone at night.</div>\
                 <span>4 min read</span></a></div>"
            )
        };
        let news: String = (1..=5).rev().map(card).collect();
        let read = read(&site(&news));
        assert_eq!(read.len(), 5);
        assert_eq!(
            read[0],
            json!({
                "title": "Update 5.0 is out now on all platforms",
                "link": "https://studio.example/en/news/5/update-5-is-out-now?utm_source=list",
                "guid": "https://studio.example/en/news/5/update-5-is-out-now?utm_source=list",
                "isoDate": "2026-12-05T00:00:00.000Z",
                "enclosure": "https://studio.example/img/5.jpg",
                "contentSnippet": "It brings four maps, two weapons, and a mode for those who play alone at night.",
                "contentText": "It brings four maps, two weapons, and a mode for those who play alone at night.",
                "categories": [],
                "way": "links",
            })
        );
    }

    /// A blog: a heading with a link, the day beside it, "Read more" below; and
    /// one where only "Read more" is a link.
    #[test]
    fn headings_with_links_and_without() {
        let post = |n: usize, linked: bool| {
            let title = format!("How we made part {n} of the game");
            let title = match linked {
                true => format!("<a href=\"/blog/part-{n}-of-it/\">{title}</a>"),
                false => title,
            };
            format!(
                "<article><h2>{title}</h2><p>{n} grudnia 2026, 13:52 | <a href=\"/author/jan-kowalski\">Jan Kowalski</a> \
                 | <a href=\"/tag/devlog\">devlog</a></p><p>Short.</p><a href=\"/blog/part-{n}-of-it/\">Read more</a></article>"
            )
        };
        for linked in [true, false] {
            let news: String = (1..=4).rev().map(|n| post(n, linked)).collect();
            let read = read(&site(&news));
            assert_eq!(read.len(), 4, "{linked}");
            assert_eq!(read[1]["title"], "How we made part 3 of the game");
            assert_eq!(read[1]["link"], "https://studio.example/blog/part-3-of-it/");
            assert_eq!(read[1]["isoDate"], "2026-12-03T13:52:00.000Z");
        }
    }

    #[test]
    fn pages_without_a_list() {
        // Menus alone; three links in a text; the shops of a game.
        assert_eq!(read(&site("<p>Coming soon.</p>")), [] as [Value; 0]);
        let three = "<p><a href=\"/a-b-c\">See the notes of the last patch</a>, <a href=\"/d-e-f\">the list of all \
                     known problems</a> and <a href=\"/g-h-i\">what comes next year for us</a>.</p>";
        assert_eq!(read(&site(three)), [] as [Value; 0]);
        // (One larger card above, and links that lead out of the site.)
        let item = |n: usize| {
            format!("<li><a href=\"/news/{n}23456\">The news of the day with number {n}</a></li>")
        };
        let news = format!(
            "<section><h1><a href=\"/news/the-one-of-today\">The largest one stands alone above them</a></h1></section>\
             <ul>{}<li><a href=\"https://store.example/app/123456\">Buy the game in the store of others</a></li></ul>",
            (1..=6).map(item).collect::<String>()
        );
        let read = read(&site(&news));
        assert_eq!(read.len(), 7);
        assert_eq!(read[0]["title"], "The largest one stands alone above them");
        assert!(titles(&read).iter().all(|title| !title.starts_with("Buy")));
    }

    #[test]
    fn days_as_cards_write_them() {
        let days = |day_first| Days {
            now: now(),
            day_first,
        };
        for (text, day) in [
            ("16 grudnia 2026, 13:52 |", "2026-12-16T13:52"),
            ("Published on Dec 3, 2026 • 4 min read", "2026-12-03T00:00"),
            ("22 Dec 2026 at 12:07 pm UTC", "2026-12-22T12:07"),
            ("09.05.2026 | Wyrazy: 657, znaki: 4011", "2026-05-09T00:00"),
            ("23 Nov. 2026 — weic2624", "2026-11-23T00:00"),
            ("Wczoraj, 22:12", "2026-12-24T22:12"),
            ("Today 2:06 AM", "2026-12-25T02:06"),
            ("dziś o 23:00", "2026-12-25T12:00"),
            ("4 dni temu", "2026-12-21T12:00"),
            ("an hour ago", "2026-12-25T11:00"),
            ("vor 3 Stunden", "2026-12-25T09:00"),
            ("il y a 2 jours", "2026-12-23T12:00"),
            ("5h", "2026-12-25T07:00"),
            // Without a year: the last one that has been.
            ("Dec 21", "2026-12-21T00:00"),
            ("30 gru", "2025-12-30T00:00"),
            ("20 / 12 / 2026", "2026-12-20T00:00"),
        ] {
            let read = days(None).in_text(text).map(crate::text::iso);
            assert_eq!(read.as_deref().map(|day| &day[..16]), Some(day), "{text}");
        }
        for none in [
            "3 min read",
            "3 min",
            "12.08.26",
            "Episode 695",
            "Update 4 days",
            "30 days",
            "1920",
        ] {
            assert_eq!(days(None).in_text(none), None, "{none}");
        }
        for (day_first, day) in [
            (None, None),
            (Some(true), Some("12-11")),
            (Some(false), Some("11-12")),
        ] {
            let read = days(day_first)
                .in_text("11 / 12 / 2026")
                .map(crate::text::iso);
            assert_eq!(read.as_deref().map(|read| &read[5..10]), day);
        }
        let day = |link: &str| day_of(link).map(|day| crate::text::iso(day)[..10].to_string());
        assert_eq!(
            day("https://a.example/2026/12/5/x").as_deref(),
            Some("2026-12-05")
        );
        assert_eq!(
            day("https://a.example/gameupdate/20261223/4.html").as_deref(),
            Some("2026-12-23")
        );
        assert_eq!(day("https://a.example/2026/12/patch"), None);
        assert_eq!(day("https://a.example/20269999/x"), None);
    }

    /// thewitcher.com: the day stands before the month, as one card shows.
    #[test]
    fn the_days_of_a_page_tell_their_order() {
        let card = |n: usize, day: &str| {
            format!(
                "<li><a href=\"/news/{n}/what-is-new-now\"><div>Update {n} is out for everybody</div><div>{day}</div></a></li>"
            )
        };
        for (first, months) in [
            ("20 / 12 / 2026", ["12-20", "12-11"]),
            ("12/20/2026", ["12-20", "11-12"]),
        ] {
            let cards = [
                card(4, first),
                card(3, "11/12/2026"),
                card(2, "11/12/2026"),
                card(1, "11/12/2026"),
            ];
            let read = read(&format!("<ul>{}</ul>", cards.concat()));
            let days: Vec<&str> = read
                .iter()
                .map(|e| &e["isoDate"].as_str().unwrap()[5..10])
                .collect();
            assert_eq!(days[..2], months);
        }
    }

    /// What is news of a page that was seen before.
    #[test]
    fn what_the_last_lists_say() {
        let entry = |n: usize| json!({ "title": format!("T{n}"), "link": format!("https://a.example/{n}"), "isoDate": null, "contentText": "x", "way": WAY });
        let dated = |n: usize, day: &str| {
            let mut entry = entry(n);
            entry["isoDate"] = json!(day);
            entry
        };
        let step = |before: &[Value], items: Vec<Value>, hour: u32| {
            let list = since(before, items, &format!("2026-12-25T{hour:02}:00:00.000Z"));
            let new = list.iter().filter(|e| !crate::moved::is_old(e));
            let known: HashSet<&str> = before.iter().filter_map(|e| e["title"].as_str()).collect();
            let new = new.map(|e| e["title"].as_str().unwrap().to_string());
            let new: Vec<String> = new
                .filter(|title| !known.contains(title.as_str()))
                .collect();
            (list, new)
        };
        // The first look keeps what it finds without a day.
        let first: Vec<Value> = (1..=20).map(entry).collect();
        let (list, _) = step(&[], first.clone(), 1);
        assert_eq!(list, first);
        // One comes in above, the last one goes to the next page.
        let mut second = vec![entry(21)];
        second.extend_from_slice(&first[..19]);
        let (list, new) = step(&list, second, 2);
        assert_eq!(new, ["T21"]);
        assert_eq!(list[0]["isoDate"], "2026-12-25T02:00:00.000Z");
        assert_eq!((list.len(), &list[20]["title"]), (21, &json!("T20")));
        assert_eq!(list[1]["isoDate"], Value::Null);
        // It is deleted: the last one is back, and one more comes up below. An
        // old one in between, and one of these days.
        let mut third = first.clone();
        third.insert(3, dated(30, "2026-11-02T00:00:00.000Z"));
        third.insert(7, dated(31, "2026-12-24T00:00:00.000Z"));
        third.push(entry(99));
        let (list, new) = step(&list, third, 3);
        assert_eq!(new, ["T31"]);
        assert_eq!(list.last().unwrap()["title"], "T21");
        // A page of something else for once, and the page again.
        let (list, new) = step(&list, (50..56).map(entry).collect(), 4);
        assert_eq!(new, [] as [&str; 0]);
        let mut again = vec![entry(32)];
        again.extend_from_slice(&first);
        let (_, new) = step(&list, again, 5);
        assert_eq!(new, ["T32"]);
        // It had a feed before.
        let mut feed = first[..5].to_vec();
        for entry in &mut feed {
            entry.as_object_mut().unwrap().remove("way");
        }
        let (list, new) = step(&feed, (3..9).map(entry).collect(), 6);
        assert_eq!(new, [] as [&str; 0]);
        assert_eq!(list.len(), 6);
    }

    #[test]
    fn hostile_pages_cost_little() {
        let started = std::time::Instant::now();
        let pages = [
            "<div>".repeat(200_000),
            "<a href=\"/x-y-z\">A title that is long enough for one</a>".repeat(60_000),
            (0..60_000)
                .map(|n| format!("<a href=\"/a-b-{n}\">A title that is long enough, {n}</a>"))
                .collect(),
            (0..20_000)
                .map(|n| format!("<h{}><a href=\"/{n}\">x</a></h2><p>", n % 6))
                .collect(),
            format!(
                "<div>{}</div>",
                "<span><span>a</span></span>".repeat(100_000)
            ),
            format!(
                "{}{}",
                "<li>".repeat(400),
                (0..9_000)
                    .map(|n| format!("<a href=\"/a-b-{n}\"><i></i></a>"))
                    .collect::<String>()
            ),
            format!(
                "<a href=\"/one\">{}</a>",
                "<b>some words here</b> ".repeat(80_000)
            ),
        ];
        for page in pages {
            parse(AT, &page, now());
        }
        let limit = if cfg!(debug_assertions) { 60 } else { 10 };
        let took = started.elapsed();
        assert!(took < std::time::Duration::from_secs(limit), "{took:?}");
    }
}
