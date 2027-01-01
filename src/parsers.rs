//! Feed parsers, tried in the original priority order on one downloaded body.
//! Every parser returns standardized entries:
//! `{title, link, contentSnippet, isoDate, enclosure, author, guid, categories}`.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};

use regex::Regex;
use scraper::{Html, Selector};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::beginning;
use crate::js::{self, get, or, path, prefix16, truthy};
use crate::text::{
    first_image_in_html, first_video_still, html_to_text, node_text, now_iso, parse_date,
    resolve_url, strip_html, upgrade_image,
};
use crate::xmltree::{self, as_list};

pub struct Body {
    pub text: String,
    /// Axios parsed any JSON-looking body automatically; parsers rely on it.
    pub json: Option<Value>,
    /// XML tree, built once and shared by every parser that asks for it.
    pub xml: OnceLock<Option<Value>>,
}

impl Body {
    pub fn new(text: String) -> Self {
        let trimmed = text.trim_start();
        let json = if trimmed.starts_with('{') || trimmed.starts_with('[') {
            // As many values as commas, or fewer: some are in texts.
            let commas = || trimmed.bytes().filter(|byte| *byte == b',').count();
            match most_parts() {
                Some(most) if trimmed.len() > most && commas() > most => {
                    crate::warn!(
                        "JSON Parser",
                        "More than {most} values in one answer: it is not read (network.maxFeedEntries)"
                    );
                    None
                }
                _ => serde_json::from_str(trimmed).ok(),
            }
        } else {
            None
        };
        Self {
            text,
            json,
            xml: OnceLock::new(),
        }
    }
}

pub type Parser = fn(&str, &Body) -> Vec<Value>;

/// So many entries of a feed are read (`network.maxFeedEntries`, 0: all).
pub const MOST_ENTRIES: usize = 10_000;
static MOST: AtomicUsize = AtomicUsize::new(MOST_ENTRIES);

pub fn set_most_entries(most: usize) {
    MOST.store(most, Ordering::Relaxed);
}

/// So many elements, attributes and values an answer may have: what the
/// entries that are read could have, and more.
pub fn most_parts() -> Option<usize> {
    let most = MOST.load(Ordering::Relaxed);
    (most > 0).then(|| most.saturating_mul(100))
}

/// The entries of a feed that are read. The new ones are at one end, at which
/// one is for the feed to say: what is over the limit is left out in the middle.
fn both_ends<T>(url: &str, mut entries: Vec<T>) -> Vec<T> {
    let most = MOST.load(Ordering::Relaxed);
    let over = entries.len().saturating_sub(most);
    if most > 0 && over > 0 {
        crate::warn!(
            "Feed pipeline",
            "{} has {} entries: the first and the last {} are read (network.maxFeedEntries)",
            crate::diag::sanitize_url(url),
            entries.len(),
            most / 2
        );
        entries.drain(most.div_ceil(2)..most.div_ceil(2) + over);
    }
    entries
}

/// Parsers that read only their own source's URLs (each checks its URL
/// first and gives nothing for any other). The feed pipeline routes those
/// URLs to them by name and skips them for every other feed.
pub const OWN_ONLY: [&str; 30] = [
    "parseFreeGames",
    "parseRiot",
    "parseBlizzard",
    "parseNvidia",
    "parseAmd",
    "parseHoYoverse",
    "parseUnity",
    "parseOsu",
    "parseKuro",
    "parseMarkdownChangelog",
    "parseHelpCenter",
    "parseOverwatch",
    "parseRockstar",
    "parseEpicNews",
    "parseBluesky",
    "parseRuneterra",
    "parseEaNews",
    "parseUbisoftNews",
    "parseWordPress",
    "parsePlayNC",
    "parseTelegramChannel",
    "parseRegistry",
    "parseWorkshop",
    "parsePathOfExile2",
    "parseSteamCalendar",
    "parseTwitch",
    "parseSteamLists",
    "parseSteamNew",
    "parseServiceStatus",
    "parseCalendar",
];

pub const PARSERS: [(&str, Parser); 42] = [
    ("parseYouTube", parse_youtube),
    ("parseGitHubAPI", crate::github_api::parse),
    ("parseSteamEvents", crate::steam_events::parse),
    ("parseMojang", crate::mojang::parse),
    ("parseFreeGames", crate::free_games::parse),
    ("parseRiot", crate::riot::parse),
    ("parseBlizzard", crate::blizzard::parse),
    ("parseNvidia", crate::nvidia::parse),
    ("parseAmd", crate::amd::parse),
    ("parseHoYoverse", crate::hoyoverse::parse),
    ("parseUnity", crate::unity::parse),
    ("parseOsu", crate::osu::parse),
    ("parseKuro", crate::kuro::parse),
    ("parseMarkdownChangelog", crate::md_changelog::parse),
    ("parseHelpCenter", crate::helpcenter::parse),
    ("parseOverwatch", crate::overwatch::parse),
    ("parseRockstar", crate::rockstar::parse),
    ("parseEpicNews", crate::epic_news::parse),
    ("parseBluesky", crate::bluesky::parse),
    ("parseRuneterra", crate::runeterra::parse),
    ("parseEaNews", crate::ea_news::parse),
    ("parseUbisoftNews", crate::ubisoft_news::parse),
    ("parseWordPress", crate::wordpress::parse),
    ("parsePlayNC", crate::plaync::parse),
    ("parseTelegramChannel", crate::telegram_channel::parse),
    ("parseRegistry", crate::registries::parse),
    ("parseWorkshop", crate::workshop::parse),
    ("parseSteamCalendar", crate::steam_calendar::parse),
    ("parseTwitch", crate::twitch::parse),
    ("parsePathOfExile2", crate::poe2::parse),
    ("parseSteamLists", crate::steam_lists::parse),
    ("parseSteamNew", crate::steam_new::parse),
    ("parseServiceStatus", crate::service_status::parse),
    ("parseWarnings", crate::alarms::parse),
    ("parseCalendar", crate::calendar::parse),
    ("parseAtom", parse_atom),
    ("parseXML", parse_xml),
    ("parseJSON", parse_json),
    ("parseApiX", parse_api_x),
    ("parseRSS", parse_rss),
    ("parseSitemap", parse_sitemap),
    ("parseFallback", parse_fallback),
];

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

pub(crate) fn snippet(raw: &str, max: usize) -> String {
    let text = beginning::text_of(raw, max, beginning::For::Summary, html_to_text);
    let cut = prefix16(&text, max);
    if cut.len() == text.len() {
        return js::trim(cut).to_string();
    }
    // Cut at the last word boundary and show that the text goes on.
    let cut = cut
        .rfind(char::is_whitespace)
        .filter(|&i| i > cut.len() / 2)
        .map_or(cut, |i| &cut[..i]);
    format!("{}…", js::trim_end(cut))
}

/// The longer Discord text of an entry (`contentText`, see
/// [`crate::text::html_to_rich`]); `contentSnippet` stays as it was, because
/// entries without a link or guid are identified by it.
pub(crate) fn rich(raw: &str) -> String {
    rich_by(raw, crate::text::html_to_rich)
}

/// [`rich`] with a step before it: `make` gets as much of the HTML as the
/// text needs.
fn rich_by(raw: &str, make: impl Fn(&str) -> String) -> String {
    const MOST: usize = 4000;
    // Long @mention lists are shortened before the cut, or the cut keeps
    // a page of links and the shortening never applies (OpenClaw).
    let text = beginning::text_of(raw, MOST, beginning::For::Post, |html| {
        let text: Vec<String> = make(html).lines().map(short_mentions).collect();
        text.join("\n")
    });
    let text = match crate::text::tidy() && text.contains('\u{fffd}') {
        // A letter that the feed cut in half with its text.
        true => text
            .replace("\u{fffd}...", "...")
            .replace("\u{fffd}…", "…")
            .trim_end_matches('\u{fffd}')
            .to_string(),
        false => text,
    };
    crate::text::cut_text(&text, MOST)
}

pub(crate) fn with_text(mut entry: Value, raw: &str, feed_url: &str) -> Value {
    // Relative links in the text point from the entry's page (Gitea
    // `/owner/repo/…`, Godot, Roblox devforum: 139 links were lost).
    let base = url::Url::parse(feed_url)
        .ok()
        .map(|feed| match get(&entry, "link").as_str() {
            Some(link) => feed.join(link.trim()).unwrap_or(feed),
            None => feed,
        });
    let whole = match crate::text::tidy() {
        true => crate::text::media_escaped_twice(raw),
        false => std::borrow::Cow::Borrowed(raw),
    };
    if let std::borrow::Cow::Owned(html) = &whole
        && !truthy(&entry["enclosure"])
    {
        entry["enclosure"] = json!(first_image_in_html(html));
    }
    let raw = whole.as_ref();
    let media = match &base {
        Some(base) => crate::text::absolute_media(raw, base),
        None => std::borrow::Cow::Borrowed(raw),
    };
    crate::video::attach(&mut entry, &media);
    let raw = match crate::text::tidy() {
        true => crate::steam_events::bracket_lists(&media),
        false => std::borrow::Cow::Borrowed(media.as_ref()),
    };
    let mut text = rich_by(&raw, |html| match &base {
        Some(base) => crate::text::html_to_rich(&crate::text::absolute_hrefs(html, base)),
        None => crate::text::html_to_rich(html),
    });
    if text.is_empty() && crate::text::tidy() {
        text = crate::text::picture_title(&raw).unwrap_or_default();
    }
    if !text.is_empty() {
        entry["contentText"] = json!(text);
    }
    entry
}

/// Post text clean-up that does not touch `contentSnippet`: drop a first line
/// that only repeats the title (Mesa, GitHub), make wrapped lines paragraphs
/// ([`crate::wrapped`]), and for GitHub join a sentence over two lines ("…,
/// gated\nby GPU generation").
fn tidy_text(text: &str, title: &str, rejoin: bool) -> String {
    let short: Vec<String> = text.lines().map(short_mentions).collect();
    let mut text = without_heading(&short.join("\n"), title);
    if crate::text::tidy()
        && let Some(flowing) = crate::wrapped::flowing(&text)
    {
        text = flowing;
    }
    if !rejoin {
        return text;
    }
    let mut out: Vec<String> = Vec::new();
    let mut fenced = false;
    for line in text.lines() {
        // Code lines are never joined.
        if line.trim() == "```" {
            fenced = !fenced;
            out.push(line.to_string());
            continue;
        }
        let continues = !fenced
            && line.starts_with(|c: char| c.is_lowercase())
            && out.last().is_some_and(|prev| {
                !prev.is_empty()
                    && !prev.ends_with(['.', ':', '!', '?', '*'])
                    && !prev.starts_with("**")
            });
        match out.last_mut() {
            Some(prev) if continues => {
                prev.push(' ');
                prev.push_str(line.trim());
            }
            _ => out.push(line.to_string()),
        }
    }
    out.join("\n")
}

/// A line that is only a long list of `[@name](url)` links (GitHub release
/// thanks: OpenClaw lists 80+) becomes a few plain names and a count, so it
/// does not use up the post text.
fn short_mentions(line: &str) -> String {
    const SHOWN: usize = 12;
    // Most lines have no mention link at all.
    if !line.contains("[@") {
        return line.to_string();
    }
    // `\[(@(?:[\w.-]|\\_)+)\]\([^)\s]+\)` compiled to 397 KB (Unicode `\w`
    // in an unanchored search); links are found with any text and the name
    // checked on its own (75 KB together). A link whose name does not pass
    // is no match at its start, as before (see `bounded_matches`).
    static MENTION: OnceLock<Regex> = OnceLock::new();
    static NAME: OnceLock<Regex> = OnceLock::new();
    let mention = re(&MENTION, r"\[@[^\]]+\]\([^)\s]+\)");
    let name = re(&NAME, r"^@(?:[\w.-]|\\_)+$");
    let name_of = |link: &str| link[1..link.find(']').unwrap_or(link.len())].to_string();
    let found: Vec<regex::Match> =
        crate::text::bounded_matches(mention, line, |link| name.is_match(&name_of(link))).collect();
    if found.len() <= SHOWN {
        return line.to_string();
    }
    let mut last = 0;
    let mut only = true;
    for link in found
        .iter()
        .map(|m| (m.start(), m.end()))
        .chain([(line.len(), line.len())])
    {
        only &= line[last..link.0]
            .chars()
            .all(|c| c.is_whitespace() || matches!(c, ',' | '·' | '•' | '-' | '&'));
        last = link.1;
    }
    if !only {
        return line.to_string();
    }
    let names: Vec<String> = found[..SHOWN].iter().map(|m| name_of(m.as_str())).collect();
    format!("{} … and {} more", names.join(" "), found.len() - SHOWN)
}

/// Commit trailers are noise in a message card (and `Claude-Session` links
/// should not be published).
fn without_trailers(text: &str) -> String {
    static TRAILER: OnceLock<Regex> = OnceLock::new();
    let trailer = re(
        &TRAILER,
        r"(?i)^(co-authored-by|signed-off-by|reviewed-by|acked-by|tested-by|reported-by|helped-by|change-id|claude-session):\s",
    );
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| !trailer.is_match(l.trim().trim_start_matches(['*', '_', '>', ' '])))
        .collect();
    js::trim(&kept.join("\n")).to_string()
}

/// "The post <title> appeared first on <site>." as WordPress ends a post:
/// a title and a site of 1 to 400 characters each, then an optional `.`
/// and `*` (the line was found with unbounded `.+`).
fn wordpress_trailer(line: &str) -> bool {
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static SEP: OnceLock<Regex> = OnceLock::new();
    let Some(head) = re(&HEAD, r"(?i)^\*?The post ").find(line) else {
        return false;
    };
    let rest = &line[head.end()..];
    let fits = |text: &str, cut: usize| {
        let n = text.chars().count();
        n > cut && n - cut <= 400
    };
    re(&SEP, r"(?i) appeared first on ")
        .find_iter(rest)
        .any(|sep| {
            let (title, site) = (&rest[..sep.start()], &rest[sep.end()..]);
            fits(title, 0)
                && (fits(site, 0)
                    || (site.ends_with(['.', '*']) && fits(site, 1))
                    || (site.ends_with(".*") && fits(site, 2)))
        })
}

/// Links back to the article ("Czytaj więcej »", "Read more", "The post …
/// appeared first on …") are already the "Open" button.
fn without_read_more(text: &str) -> String {
    static TAIL: OnceLock<Regex> = OnceLock::new();
    static POST: OnceLock<Regex> = OnceLock::new();
    // `(?im)^\*?The post .{1,400} appeared first on .{1,400}\.?\*?$` cost
    // 836 KB and 2.6 ms to compile: lines are found unbounded and the
    // lengths checked in `wordpress_trailer`.
    let post = re(&POST, r"(?im)^\*?The post .+ appeared first on .+$");
    let text =
        crate::text::replace_matches(post, text, |line| wordpress_trailer(line).then(String::new));
    let text = re(
        &TAIL,
        r"(?i)\s*(?:czytaj (?:więcej|dalej|całość)|read more|continue reading|read the full (?:article|story))\s*(?:[»›→…]|\.\.\.|&raquo;)?\s*$",
    )
    .replace(text.trim_end(), "");
    js::trim(&text).to_string()
}

/// Lower-case letters and digits with single spaces, to compare texts that
/// differ in marks and escapes.
fn letters(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut gap = false;
    for c in text.chars() {
        if c.is_alphanumeric() {
            if std::mem::take(&mut gap) && !out.is_empty() {
                out.push(' ');
            }
            out.extend(c.to_lowercase());
        } else {
            gap = true;
        }
    }
    out
}

/// How a line leads back: its links go to the post itself or to the front
/// page of its site, and to nothing else.
struct HomeLine {
    /// A link to the post itself.
    own: bool,
    /// The text of its links ("" for a bare address).
    names: Vec<String>,
    /// What the line says besides.
    rest: String,
}

fn home_line(line: &str, pages: &[url::Url]) -> Option<HomeLine> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    if !line.contains("http") {
        return None;
    }
    let link = re(
        &LINK,
        r"\[([^\[\]]*)\]\((https?://[^()\s]+)\)|https?://[^\s()<>\[\]]+",
    );
    let host = |u: &url::Url| {
        u.host_str()
            .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
    };
    let path = |u: &url::Url| u.path().trim_end_matches('/').to_string();
    let mut found = HomeLine {
        own: false,
        names: Vec::new(),
        rest: String::with_capacity(line.len()),
    };
    let mut last = 0;
    for c in link.captures_iter(line) {
        let whole = c.get(0).expect("match");
        let address = c.get(2).map_or_else(
            || whole.as_str().trim_end_matches(['.', ',', ':']),
            |m| m.as_str(),
        );
        let target = url::Url::parse(address).ok()?;
        let page = pages.iter().find(|p| host(p) == host(&target))?;
        // `https://site/?p=12` is a post, `https://site/?utm_…` the site.
        let query = |u: &url::Url| crate::text::normalize_link(u.as_str()).contains('?');
        let same_page = pages.iter().any(|p| {
            host(p) == host(&target)
                && path(p) == path(&target)
                && (!path(p).is_empty()
                    || crate::text::normalize_link(p.as_str())
                        == crate::text::normalize_link(target.as_str()))
        });
        if same_page {
            found.own = true;
        } else {
            let front = path(&target);
            if query(&target)
                || !(front.is_empty()
                    || path(page)
                        .strip_prefix(&front)
                        .is_some_and(|rest| rest.starts_with('/')))
            {
                return None;
            }
        }
        found
            .names
            .push(c.get(1).map_or("", |m| m.as_str()).to_string());
        found.rest.push_str(&line[last..whole.start()]);
        last = whole.end();
    }
    if found.names.is_empty() {
        return None;
    }
    found.rest.push_str(&line[last..]);
    Some(found)
}

/// First and last lines that only lead back to the post or to its site are
/// what the title and the "Open" button say already. WordPress ends a post
/// so in every language ("Artykuł [X](…) pochodzi z serwisu [Y](…).", "The
/// post [X](…) first appeared on [Y](…)."), other feeds end with "[Read full
/// story](…)" or "[Comments](…)", or start with the post's own address. Lists
/// stay (a table of contents), and so does an only line that says more.
fn without_home_lines(text: &str, link: &str, guid: &str, title: &str) -> String {
    /// How much a last line may say besides its links.
    const REST: usize = 100;
    let pages: Vec<url::Url> = [link, guid]
        .iter()
        .filter_map(|page| url::Url::parse(page).ok())
        .filter(|page| matches!(page.scheme(), "http" | "https"))
        .collect();
    if pages.is_empty() || !text.contains("http") {
        return text.to_string();
    }
    let title = letters(title);
    let mut lines: Vec<&str> = text.lines().collect();
    let drop = |line: &str, first: bool, only: bool| {
        let line = line.trim();
        if line.starts_with(['•', '◦', '▪', '>', '\u{2003}']) {
            return false;
        }
        let Some(home) = home_line(line, &pages) else {
            return false;
        };
        let rest = letters(&home.rest);
        // A link around a whole teaser is the teaser.
        let short = if only { 25 } else { 60 };
        let named = home.names.iter().all(|name| {
            let name = letters(name);
            name.chars().count() <= short
                || (!title.is_empty() && (title.contains(&name) || name.contains(&title)))
        });
        if !named {
            return false;
        }
        if first || only {
            return rest.is_empty();
        }
        if home.own {
            return rest.chars().count() <= REST;
        }
        // Only the site: "Wpis pochodzi ze strony [Webinsider.pl](…)".
        let site = home.names.iter().all(|name| {
            let name = letters(name).replace(' ', "");
            pages.iter().any(|page| {
                let host = page.host_str().unwrap_or("").trim_start_matches("www.");
                let label = letters(host.split('.').next().unwrap_or("")).replace(' ', "");
                name.is_empty() || (label.len() > 2 && name.contains(&label))
            })
        });
        rest.is_empty() || (site && rest.chars().count() <= 30)
    };
    for first in [false, true] {
        for _ in 0..4 {
            let at = if first {
                lines.iter().position(|l| !l.trim().is_empty())
            } else {
                lines.iter().rposition(|l| !l.trim().is_empty())
            };
            let Some(at) = at else { break };
            let only = lines
                .iter()
                .filter(|l| !l.trim().is_empty())
                .nth(1)
                .is_none();
            if !drop(lines[at], first, only) {
                // "… for $7 per month. The article [X](…) appeared first on
                // [Colossal](…)."
                let tail = (!first)
                    .then(|| last_sentence(lines[at], &title))
                    .flatten()
                    .filter(|tail| drop(&lines[at][*tail..], false, false));
                if let Some(tail) = tail {
                    lines[at] = lines[at][..tail].trim_end();
                }
                break;
            }
            lines.remove(at);
        }
    }
    js::trim(&lines.join("\n")).to_string()
}

/// Where the sentence begins, not the first of a line, in which a link has the
/// title for its words.
fn last_sentence(line: &str, title: &str) -> Option<usize> {
    let end = line.rfind("](").filter(|_| !title.is_empty())?;
    let mut links = line[..end + 2].match_indices("](").map(|(at, _)| at);
    let start = links.find_map(|at| {
        let start = line[..at].rfind('[')?;
        (letters(&line[start + 1..at]) == title).then_some(start)
    })?;
    let ends = [". ", "! ", "? ", "… "];
    let ends = ends.iter().filter_map(|end| {
        let at = line[..start].rfind(end)?;
        Some(at + end.len())
    });
    ends.max()
}

/// First lines that are only the date of the post ("Oct 7, 2026", "22 grudnia
/// 2026, 14:30") or, after one, a time: posts show both in their last line.
fn without_dateline(text: &str, iso: &str) -> String {
    static TIME: OnceLock<Regex> = OnceLock::new();
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(iso) else {
        return text.to_string();
    };
    let time = re(
        &TIME,
        r"(?i)^[0-9]{1,2}[:.][0-9]{2}(?:[:.][0-9]{2})?(?:\s*[ap]\.?m\.?)?(?:\s+[a-z]{2,4})?$",
    );
    let mut rest = text;
    let mut dated = false;
    for _ in 0..3 {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        let said = line.trim_matches(|c: char| {
            c.is_whitespace() || matches!(c, '•' | '*' | '|' | '·' | '-' | '–' | '—')
        });
        let near = || {
            said.len() <= 40
                && said.contains(|c: char| c.is_ascii_digit())
                && crate::text::parse_date_str(said)
                    .is_some_and(|d| (d.timestamp() - date.timestamp()).abs() <= 36 * 3600)
        };
        // An empty line, or one of these; never the only line.
        if after.trim().is_empty() || !(said.is_empty() || (dated && time.is_match(said)) || near())
        {
            break;
        }
        dated |= !said.is_empty();
        rest = after;
    }
    if dated {
        js::trim(rest).to_string()
    } else {
        text.to_string()
    }
}

/// The end of a shortened text: "first words […] [Read on »](the post)" and
/// "first words […]" say "first words…".
fn without_cut_mark(text: &str, link: &str) -> String {
    static LAST: OnceLock<Regex> = OnceLock::new();
    static CUT: OnceLock<Regex> = OnceLock::new();
    let cut = re(
        &CUT,
        r"[ \t]*(?:\\?\[ *(?:…|\.\.\.) *\\?\]|\.\.\.)$|[ \t]*…$",
    );
    let last = re(
        &LAST,
        r"[ \t]*(?:→|»)?[ \t]*\[([^\[\]]{1,60})\]\((https?://[^()\s]+)\)[ \t]*[→».]?$",
    );
    let mut text = text.trim_end();
    if let Some(found) = last.captures(text) {
        let same = |a: &str| crate::text::normalize_link(a);
        let before = &text[..found.get(0).expect("match").start()];
        if !before.trim().is_empty()
            && !before.ends_with('\n')
            && same(&found[2]) == same(link)
            && (cut.is_match(before) || before.ends_with(['.', '!', '?']))
        {
            text = before;
        }
    }
    let Some(mark) = cut
        .find(text)
        .filter(|m| !m.as_str().trim_start().starts_with('…'))
    else {
        return text.to_string();
    };
    let said = &text[..mark.start()];
    match said.chars().next_back() {
        // (A line of its own is where a long text was cut.)
        None | Some('\n') => text.to_string(),
        Some('.' | '!' | '?' | ':') => format!("{said} …"),
        _ => format!("{said}…"),
    }
}

/// Whether a last line only names the post's tags or categories: links to
/// such pages of its site, and a word or two.
fn is_tag_line(line: &str, link: &str) -> bool {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    let line = line.trim();
    if !line.contains("](http") || line.starts_with(['•', '◦', '▪', '>', '\u{2003}']) {
        return false;
    }
    let tags = re(
        &TAGS,
        r"(?i)/(?:tags?|tagi|tagged|topics?|temat(?:y)?|categor(?:y|ies)|kategori[ae]|labels?|keywords?)(?:/|\?|$)",
    );
    let host = |address: &str| {
        url::Url::parse(address).ok().and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_ascii_lowercase())
        })
    };
    let site = host(link);
    let mut rest = String::new();
    let (mut last, mut links) = (0, 0);
    for found in re(&LINK, r"\[([^\[\]]*)\]\((https?://[^()\s]+)\)").captures_iter(line) {
        let whole = found.get(0).expect("match");
        if site.is_none() || host(&found[2]) != site || !tags.is_match(&found[2]) {
            return false;
        }
        links += 1;
        rest.push_str(&line[last..whole.start()]);
        last = whole.end();
    }
    rest.push_str(&line[last..]);
    links > 0 && letters(&rest).chars().count() <= 25
}

/// A text without its first lines that say what a post shows below: the
/// author, the date, how long it takes to read ("3 min read"). Not a name
/// that the entry does not have, or another day.
fn without_byline(text: &str, entry: &serde_json::Map<String, Value>) -> String {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = re(&LINK, r"\[([^\[\]]*)\]\(https?://[^()\s]*\)");
    let known = |found: &crate::byline::Byline| {
        let day = entry.get("isoDate").and_then(Value::as_str).unwrap_or("");
        let day = crate::text::parse_date_str(day);
        let near = |date: &chrono::DateTime<chrono::Utc>| {
            day.is_some_and(|day| (*date - day).num_hours().abs() <= 36)
        };
        let author = entry.get("author").unwrap_or(&Value::Null);
        let author = letters(&crate::deliver::author_name(author));
        let shown = |word: &str| {
            matches!(word, "and" | "i" | "oraz") || author.split(' ').any(|name| name == word)
        };
        let named = |name: &String| letters(name).split(' ').all(shown);
        found.dates.iter().all(near) && found.names.iter().all(named)
    };
    let mut rest = text;
    for _ in 0..3 {
        let (line, after) = rest.split_once('\n').unwrap_or((rest, ""));
        // Too long for one, as most first lines are.
        if line.len() > 500 || line.len() > 240 && !line.contains("](") {
            break;
        }
        let plain = link.replace_all(line, "$1").replace(['*', '\\'], "");
        if !plain.trim().is_empty()
            && !crate::byline::read(&plain).is_some_and(|found| known(&found))
        {
            break;
        }
        rest = after;
    }
    js::trim(rest).to_string()
}

/// A post text without the lines that only lead back to the post
/// ([`without_home_lines`]), around its site ([`is_tag_line`]) or say when
/// it is from and by whom ([`without_dateline`], [`without_byline`]). What
/// hnrss.org says of a post is one line before it ([`crate::discussion`]).
pub(crate) fn without_edges(text: &str, entry: &serde_json::Map<String, Value>) -> String {
    use crate::discussion;
    let link = entry.get("link").and_then(Value::as_str).unwrap_or("");
    let (score, text) = match (discussion::score(text), discussion::lead(text)) {
        (Some(score), _) => (score.markdown(link), score.text),
        // Made one line before.
        (None, Some((line, rest))) if line.starts_with('▲') => (line.to_string(), rest),
        _ => return without_own_edges(text, entry),
    };
    let text = without_own_edges(text, entry);
    format!("{score}\n{text}").trim_end().to_string()
}

/// What NASA's sites have below every text, and in their feeds, too: the day,
/// the editor, the subjects, other articles, and whom a journalist can call.
fn without_page_end(text: &str) -> &str {
    if !text.contains("Last Updated") && !text.contains("-end-") {
        return text;
    }
    let page = text.find("\n**Details**\nLast Updated\n");
    let text = page.map_or(text, |at| text[..at].trim_end());
    let text = match page {
        Some(_) => text.strip_suffix("**Share**").unwrap_or(text).trim_end(),
        None => text,
    };
    match text.rsplit_once("\n-end-\n") {
        Some((said, contacts)) if contacts.contains('@') && contacts.len() < 1_000 => {
            said.trim_end()
        }
        _ => text,
    }
}

/// What NASA has above every Astronomy Picture of the Day, in its feeds, too:
/// the name of the page twice, and what it is.
fn without_page_head(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("APOD\nAstronomy Picture of the Day\n") else {
        return text;
    };
    match rest.split_once('\n') {
        Some((line, rest)) if line.contains("Discover the cosmos!") => rest.trim_start(),
        _ => rest,
    }
}

/// A text without a first line that is only the beginning of the next one, cut
/// off: NVIDIA's blog for developers has its excerpt above the first paragraph
/// in all posts.
fn without_cut_copy(text: &str) -> &str {
    const SAME: usize = 40;
    let Some((line, rest)) = text.split_once('\n') else {
        return text;
    };
    let line = line.trim_end();
    if !line.ends_with('…') && !line.ends_with("...") {
        return text;
    }
    let rest = rest.trim_start();
    let begins = |line: &str| -> String {
        let shown = crate::text::without_addresses(line);
        let small = shown.chars().filter(|c| c.is_alphanumeric());
        small.flat_map(char::to_lowercase).take(SAME).collect()
    };
    let same = begins(line);
    match same.chars().count() == SAME && begins(rest.lines().next().unwrap_or("")) == same {
        true => rest,
        false => text,
    }
}

/// A text without a first line that only says whose the picture above it is:
/// "Obrazek wyróżniający: [ESA](…)" in all posts of AstroNET. (Captions go as
/// well.)
fn without_picture_credit(text: &str) -> &str {
    const NAMES: [&str; 14] = [
        "obrazek wyróżniający:",
        "obraz wyróżniający:",
        "zdjęcie wyróżniające:",
        "zdjęcie otwierające:",
        "zdjęcie tytułowe:",
        "zdjęcie główne:",
        "grafika tytułowa:",
        "featured image:",
        "header image:",
        "cover image:",
        "lead image:",
        "title image:",
        "image credit:",
        "photo credit:",
    ];
    let Some((line, rest)) = text.split_once('\n') else {
        return text;
    };
    let line = line.trim_start_matches(['*', '\\']);
    let colon = line.bytes().take(40).position(|b| b == b':');
    let name = colon.map(|at| line[..=at].to_lowercase());
    match name.is_some_and(|name| NAMES.contains(&name.as_str())) && line.len() < 500 {
        true => rest.trim_start(),
        false => text,
    }
}

/// Where a text ends before "23 posts - 16 participants", which a Discourse
/// forum writes below every topic in its feeds; of a new one it says "1 post -
/// 1 participant".
fn without_attendance(text: &str) -> Option<usize> {
    let end = text.trim_end();
    let line = end.rfind('\n').map_or(0, |at| at + 1);
    let words: Vec<&str> = end[line..].split(' ').take(6).collect();
    let number = |word: &str| !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    let name = |word: &str| !word.is_empty() && word.chars().all(char::is_alphabetic);
    match words[..] {
        [posts, of, "-", people, who]
            if number(posts) && name(of) && number(people) && name(who) =>
        {
            Some(text[..line].trim_end().len())
        }
        _ => None,
    }
}

fn without_own_edges(text: &str, entry: &serde_json::Map<String, Value>) -> String {
    let field = |key: &str| entry.get(key).and_then(Value::as_str).unwrap_or("").trim();
    let link = field("link");
    let text = without_page_head(without_page_end(text));
    let text = without_cut_copy(without_picture_credit(text));
    let mut text = without_home_lines(text, link, field("guid"), field("title"));
    while let Some((before, last)) = text.trim_end().rsplit_once('\n')
        && is_tag_line(last, link)
    {
        text = without_home_lines(before, link, field("guid"), field("title"));
    }
    if link.contains("/t/")
        && let Some(before) = without_attendance(&text)
    {
        text.truncate(before);
    }
    // Before and after the date and the author.
    let untitled = |text: String| match own_title(&text, field("title")) {
        // (A link in it leads somewhere: the heading takes it over.)
        Some((head, rest)) if !head.contains("](") => rest.to_string(),
        _ => match without_title_part(&text, field("title")) {
            Some(rest) => rest.to_string(),
            None => text,
        },
    };
    let text = untitled(text);
    let text = without_dateline(&without_cut_mark(&text, link), field("isoDate"));
    without_signature(untitled(without_byline(&text, entry)), entry)
}

/// A text without a last line that is only the name of its author, which a
/// post shows below (staff in the forum of Roblox).
fn without_signature(mut text: String, entry: &serde_json::Map<String, Value>) -> String {
    let Some((before, last)) = text.trim_end().rsplit_once('\n') else {
        return text;
    };
    if last.len() > 80 || before.trim().is_empty() {
        return text;
    }
    let author = crate::deliver::author_name(entry.get("author").unwrap_or(&Value::Null));
    if !author.is_empty() && letters(last) == letters(&author) {
        text.truncate(before.trim_end().len());
    }
    text
}

/// A text that begins with its title, as a line or a sentence of its own
/// ("Mesa 26.3.3 is released. This is a bug fix release."), in two: the title
/// as the text has it, and what comes after it.
pub(crate) fn own_title<'t>(text: &'t str, title: &str) -> Option<(&'t str, &'t str)> {
    const SHORTEST: usize = 8;
    let small = |c: char| c.to_lowercase();
    let letters: Vec<char> = title
        .chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(small)
        .collect();
    if letters.len() < SHORTEST || text.starts_with(['>', '`']) {
        return None;
    }
    let line = text.lines().next()?;
    // Past the address of a link.
    let address = |at: usize| {
        let rest = line[at..].strip_prefix("](")?;
        Some(at + 2 + rest.find(')')? + 1)
    };
    let (mut at, mut read) = (0, 0);
    while read < letters.len() {
        if let Some(end) = address(at) {
            at = end;
            continue;
        }
        let c = line[at..].chars().next()?;
        at += c.len_utf8();
        if c.is_alphanumeric() {
            for c in small(c) {
                if letters.get(read) != Some(&c) {
                    return None;
                }
                read += 1;
            }
        }
    }
    // What ends the sentence, and the marks around it.
    let mut closing = String::new();
    while let Some(c) = line[at..].chars().next().filter(|c| !c.is_whitespace()) {
        at = match address(at) {
            Some(end) => end,
            None if c.is_alphanumeric() => return None,
            None => {
                closing.push(c);
                at + c.len_utf8()
            }
        };
    }
    let (head, rest) = (&text[..at], text[at..].trim_start());
    // "Introducing ChatGPT agent: it thinks and acts" is one sentence.
    let goes_on = rest.starts_with(char::is_lowercase);
    let ends = at == line.len() && !closing.contains(',')
        || closing.contains(['.', '!', '?', '…'])
        || closing.contains(':') && !goes_on;
    let whole = |mark: &str| head.matches(mark).count() % 2 == 0;
    (ends && whole("**") && whole("`") && whole("~~") && whole("||")).then_some((head, rest))
}

/// A text without a heading that only says a part of the title again: all up
/// to one of its marks or after it ("**RUSTSEC-2026-0709**" under
/// "RUSTSEC-2026-0709: Unsoundness in tao"), or three words of it and more.
/// Not the first of the two hotfixes in "Hotfix S6.01 & S6.02".
fn without_title_part<'t>(text: &'t str, title: &str) -> Option<&'t str> {
    const SHORTEST: usize = 8;
    let (line, rest) = text.split_once('\n')?;
    let heading = line.trim().strip_prefix("**")?.strip_suffix("**")?;
    if heading.contains("**") || heading.contains("](") || heading.len() > title.len() + 8 {
        return None;
    }
    let (said, whole) = (letters(heading), letters(title));
    let rest = rest.trim_start();
    if said.chars().count() < SHORTEST || rest.is_empty() {
        return None;
    }
    let words = heading.split_whitespace().filter(|word| {
        let mut letters = word.chars();
        letters.any(char::is_alphanumeric)
    });
    let in_title = words.count() >= 3
        && whole.match_indices(said.as_str()).any(|(at, _)| {
            (at == 0 || whole.as_bytes()[at - 1] == b' ')
                && matches!(whole.as_bytes().get(at + said.len()), None | Some(b' '))
        });
    let part = || {
        title.char_indices().any(|(at, c)| {
            let mark = match c {
                ':' | '–' | '—' | '|' | '·' | '•' | ']' | '!' => true,
                '-' => title[..at].ends_with(' '),
                _ => false,
            };
            mark && [&title[..at], &title[at..]]
                .into_iter()
                .any(|part| letters(part) == said)
        })
    };
    (in_title || part()).then_some(rest)
}

/// Whether the last line of a plain text only names the post again, as
/// WordPress ends it ("Artykuł X pochodzi z serwisu Y."): a word or a few,
/// the title (or the start of it, where the text was cut), a few words more.
/// A short title is a name that any sentence may hold ("Bevy 0.5").
pub(crate) fn ends_with_title(line: &str, title: &str) -> bool {
    const LONG: usize = 20;
    if line
        .trim_start()
        .starts_with(['•', '◦', '▪', '-', '–', '—', '>'])
    {
        return false;
    }
    let cut = line.trim_end().ends_with('…');
    let (said, title) = (letters(line), letters(title));
    let long = |text: &str| text.chars().count() >= LONG;
    if said == title {
        return title.chars().count() >= 8;
    }
    long(&title)
        && said
            .match_indices(' ')
            .map(|(space, _)| space + 1)
            // "Przeczytaj pełny artykuł tutaj: X"
            .take(4)
            .take_while(|&at| at <= 40)
            .any(|at| {
                let rest = &said[at..];
                rest.strip_prefix(title.as_str())
                    .is_some_and(|more| more.chars().count() <= 80)
                    || (cut && long(rest) && title.starts_with(rest))
            })
}

/// Name for a commit whose e-mail is not linked to a GitHub account
/// (`86289848+login@users.noreply.github.com` → `login`, `me@x.pl` → `me`).
fn name_from_email(email: &str) -> Option<String> {
    let local = email.trim().split('@').next()?.trim();
    let local = local.split_once('+').map_or(local, |(_, login)| login);
    (!local.is_empty()).then(|| local.to_string())
}

fn xml_doc(body: &Body) -> Option<&Value> {
    if body.json.is_some() {
        return None;
    }
    body.xml
        .get_or_init(|| xmltree::parse(&body.text).ok())
        .as_ref()
}

fn text_or(value: &Value, fallback: &str) -> String {
    let text = node_text(value);
    if text.is_empty() {
        fallback.to_string()
    } else {
        text
    }
}

/// The entry's date, or `now` for an undated one. `now` is taken once per
/// parse: every undated entry of a feed gets the same time, so which of
/// them counts as older (`mark_same_link_and_guid`, `oldest_first`) is the
/// feed's order, not which millisecond each was read in.
fn date_or_now(value: &Value, now: &std::cell::OnceCell<String>) -> Value {
    let value = if truthy(value) {
        value.clone()
    } else {
        Value::String(now.get_or_init(now_iso).clone())
    };
    parse_date(&value).map_or(Value::Null, Value::String)
}

fn opt_date(value: &Value) -> Value {
    parse_date(value).map_or(Value::Null, Value::String)
}

#[allow(clippy::too_many_arguments)]
fn entry(
    title: String,
    link: Value,
    content: String,
    iso: Value,
    enclosure: Value,
    author: Value,
    guid: Value,
    categories: Value,
) -> Value {
    json!({
        "title": title, "link": link, "contentSnippet": content, "isoDate": iso,
        "enclosure": enclosure, "author": author, "guid": guid, "categories": categories,
    })
}

fn string_value(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::String(_) => value.clone(),
        Value::Object(_) => match node_text(value) {
            text if text.is_empty() => value.clone(),
            text => Value::String(text),
        },
        other => Value::String(js::to_string(other)),
    }
}

/// Categories as plain strings. XML gives objects for categories with
/// attributes: Atom `<category term="AI" label="…"/>`, RSS
/// `<category domain="…">Improvement</category>`; filters need the text.
fn category_list(value: &Value) -> Value {
    let mut out: Vec<String> = Vec::new();
    for item in as_list(value) {
        let label = js::to_string_or_empty(or(&[
            path(item, &["ATTR", "label"]),
            path(item, &["ATTR", "term"]),
        ]));
        let text = if label.trim().is_empty() {
            node_text(item)
        } else {
            label
        };
        let text = text.trim();
        if !text.is_empty() && !out.iter().any(|t| t == text) {
            out.push(text.to_string());
        }
    }
    json!(out)
}

/// `<dc:subject>` once per subject (Slashdot, Hatena) or a list in one
/// (GIGAZINE: "Hardware, Science,").
fn subject_list(value: &Value) -> Value {
    let mut out: Vec<String> = Vec::new();
    for item in as_list(value) {
        for subject in node_text(item).split(',').map(str::trim) {
            if !subject.is_empty() && !out.iter().any(|known| known == subject) {
                out.push(subject.to_string());
            }
        }
    }
    json!(out)
}

/// Whether a media element points at an image: by `type`/`medium`, or by
/// the file extension when neither is given. Podcast enclosures are audio.
fn is_image_media(node: &Value, url: &str) -> bool {
    if !crate::text::is_shown_format(url) {
        return false;
    }
    let kind = js::to_string_or_empty(path(node, &["ATTR", "type"])).to_lowercase();
    let medium = js::to_string_or_empty(path(node, &["ATTR", "medium"])).to_lowercase();
    if !kind.is_empty() || !medium.is_empty() {
        return kind.starts_with("image/") || medium == "image";
    }
    let bare = url.split(['?', '#']).next().unwrap_or("").to_lowercase();
    ![
        ".mp3", ".m4a", ".aac", ".mp4", ".m4v", ".ogg", ".oga", ".opus", ".wav", ".webm", ".mov",
        ".pdf", ".zip",
    ]
    .iter()
    .any(|ext| bare.ends_with(ext))
}

/// The item's image: enclosure, `media:content`, `media:thumbnail` (also in
/// `media:group`), `itunes:image`, in that order. Only real images count,
/// and an avatar only when there is nothing else: a blog on wordpress.com
/// has its author's first.
fn item_image(e: &Value) -> Option<String> {
    let group = get(e, "media:group");
    let candidates = [
        (get(e, "enclosure"), "url"),
        (get(e, "media:content"), "url"),
        (get(e, "media:thumbnail"), "url"),
        (get(group, "media:content"), "url"),
        (get(group, "media:thumbnail"), "url"),
        (get(e, "itunes:image"), "href"),
    ];
    let mut images = candidates.into_iter().flat_map(|(value, attr)| {
        as_list(value).into_iter().filter_map(move |node| {
            let url = js::to_string_or_empty(path(node, &["ATTR", attr]));
            let url = url.trim();
            (!url.is_empty() && is_image_media(node, url)).then(|| url.to_string())
        })
    });
    let first = images.next()?;
    if is_picture(&first) {
        return Some(first);
    }
    images.find(is_picture).or(Some(first))
}

fn is_picture(url: &String) -> bool {
    !crate::text::is_avatar(&json!(url))
}

// ---------------------------------------------------------------- Finish --

/// Fixes applied to the entries of every feed after parsing (not to Discord
/// channel messages):
/// - relative links and images become absolute (Gitea writes `/owner/repo/…`);
///   the original link stays in `sourceLink`, the delivery identity;
/// - small images are swapped for larger versions (`imageFallback` keeps the
///   original in case the larger one does not exist);
/// - Steam store news without a picture get the game's header image;
/// - a new version has the package's name in its title (PyPI, crates.io);
/// - the text does not repeat the title (WordPress "Site\nTitle\nText…"),
///   nor what the site says in all its posts (`refrain.rs`).
///
/// Running it twice gives the same result.
pub fn finish(url: &str, mut items: Vec<Value>) -> Vec<Value> {
    static STEAM_APP: OnceLock<Regex> = OnceLock::new();
    let steam_app = re(
        &STEAM_APP,
        r"^https?://store\.steampowered\.com/feeds/news/app/([0-9]+)",
    )
    .captures(url)
    .map(|c| c[1].to_string())
    .or_else(|| crate::steam_events::appid(url));
    let github = url::Url::parse(url)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .is_some_and(|h| h == "github.com" || h == "api.github.com");
    let pepper = crate::text::tidy() && crate::pages::is_pepper(url);
    for item in &mut items {
        let Some(map) = item.as_object_mut() else {
            continue;
        };
        // `<link>⏎  https://…⏎</link>`: the same address, and the same entry
        // (`normalize_link` reads it so), written as the others.
        if let Some(Value::String(link)) = map.get_mut("link")
            && link.len() > link.trim().len()
            && link.trim_start().starts_with("http")
        {
            *link = link.trim().to_string();
        }
        if crate::text::tidy() {
            whole_commit_title(map);
        }
        let title = map
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        // The Discord text gets the same clean-up as the snippet: commit
        // trailers (Co-Authored-By, Signed-off-by, session links) and
        // "The post … appeared first on …" tails are not post content.
        if let Some(Value::String(text)) = map.get_mut("contentText") {
            *text = without_read_more(&tidy_text(&without_trailers(text), &title, github));
            if pepper && let Some(shown) = crate::typed::smileys(text) {
                *text = shown;
            }
        }
        if crate::text::tidy()
            && let Some(named) = version_title(map.get("link"), &title)
        {
            map.insert("title".into(), json!(named));
        }
        if let Some(link) = map.get("link").and_then(Value::as_str)
            && let Some(absolute) = resolve_url(url, link)
        {
            map.insert("sourceLink".into(), json!(link));
            map.insert("link".into(), json!(absolute));
        }
        if crate::text::tidy() {
            tidy_edges(map);
        }
        // A TIFF or an SVG would be a broken picture in the post. GitLab has
        // one picture for all who have none.
        let nobody = |image: &str| crate::text::tidy() && image.contains("/assets/no_avatar-");
        let shown = |image: &Value| {
            let image = image.as_str();
            image.is_none_or(|image| crate::text::is_shown_format(image) && !nobody(image))
        };
        if !map.get("enclosure").is_none_or(shown) {
            map.insert("enclosure".into(), Value::Null);
        }
        if let Some(image) = map
            .get("enclosure")
            .and_then(Value::as_str)
            .map(str::to_string)
        {
            // A relative picture is on the post's site, seen from its page;
            // the feed may come from another host (feeds.kottke.org, a
            // blog that moved). Some feeds mean their own address: both
            // are guesses then, checked before sending.
            let page = map.get("link").and_then(Value::as_str).unwrap_or("");
            let by_page = resolve_url(page, &image);
            let by_feed = resolve_url(url, &image);
            let guess = by_page.is_some() && by_feed.is_some() && by_page != by_feed;
            if guess {
                map.insert("enclosure".into(), json!(by_page));
                map.insert("imageFallback".into(), json!(by_feed));
                map.insert("imageFallbackCheck".into(), json!(true));
            } else {
                let image = by_page.or(by_feed).unwrap_or(image);
                if let Some(better) = upgrade_image(&image) {
                    map.insert("imageFallback".into(), json!(image));
                    map.insert("enclosure".into(), json!(better));
                } else {
                    map.insert("enclosure".into(), json!(image));
                }
            }
        } else if let Some(app) = &steam_app
            && !map.get("enclosure").is_some_and(truthy)
        {
            // Both are guesses: newer apps keep their header under a hashed
            // path (header.jpg answers 404), some have no library hero
            // either. Delivery checks both and sends no image if neither
            // exists (`imageFallbackCheck`).
            let base =
                format!("https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app}");
            map.insert("enclosure".into(), json!(format!("{base}/header.jpg")));
            map.insert(
                "imageFallback".into(),
                json!(format!("{base}/library_hero.jpg")),
            );
            map.insert("imageFallbackCheck".into(), json!(true));
        }
        // YouTube Shorts are vertical: use the vertical thumbnail (checked
        // before sending like every upgrade; regular videos keep 16:9).
        if let (Some(link), Some(image)) = (
            map.get("link").and_then(Value::as_str),
            map.get("enclosure").and_then(Value::as_str),
        ) && let Some(id) = link
            .split_once("youtube.com/shorts/")
            .map(|(_, rest)| rest.split(['?', '/', '#']).next().unwrap_or(""))
            && id.len() == 11
            && image.contains("ytimg.com/vi/")
            && !image.ends_with("/oardefault.jpg")
        {
            let shorts = format!("https://i.ytimg.com/vi/{id}/oardefault.jpg");
            if !map.contains_key("imageFallback") {
                map.insert("imageFallback".into(), json!(image));
            }
            map.insert("enclosure".into(), json!(shorts));
        }
        let title = map.get("title").map(js::to_string).unwrap_or_default();
        if let Some(text) = map.get("contentSnippet").and_then(Value::as_str) {
            let trimmed = without_read_more(&without_title(&without_trailers(text), &title));
            if trimmed != text {
                map.insert("contentSnippet".into(), json!(trimmed));
            }
        }
    }
    if crate::text::tidy() {
        crate::run_on::apart(&mut items);
        for index in crate::refrain::leave_out(&mut items) {
            if let Some(map) = items[index].as_object_mut() {
                tidy_edges(map);
            }
        }
    }
    mark_shared_links(&mut items);
    mark_same_link_and_guid(&mut items);
    if crate::text::tidy() {
        for item in &mut items {
            if item.get("author").is_some_and(Value::is_null)
                && let Some(account) =
                    js::trimmed_str(get(item, "link")).and_then(fediverse_account)
            {
                item["author"] = json!(account);
            }
            name_untitled(item);
        }
    }
    items
}

/// Whose post an address on Mastodon and its like is, which their feeds do
/// not say: `https://mastodon.social/@Mastodon/115…`.
fn fediverse_account(link: &str) -> Option<String> {
    let url = url::Url::parse(link).ok()?;
    let parts: Vec<&str> = url.path_segments()?.collect();
    let [name, id] = parts.as_slice() else {
        return None;
    };
    (name.len() > 1 && name.starts_with('@') && !name[1..].contains('@'))
        .then_some(id)
        .filter(|id| id.len() >= 15 && id.bytes().all(|b| b.is_ascii_digit()))?;
    Some(format!("{name}@{}", url.host_str()?))
}

/// A post without a title (Mastodon, micro.blog) is called by its first
/// line, which its text then does not repeat. Not one that is known by its
/// title and text alone.
fn name_untitled(item: &mut Value) {
    let known = truthy(get(item, "link")) || truthy(get(item, "guid"));
    if !known || get(item, "title") != "No title" {
        return;
    }
    let said = js::to_string_or_empty(get(item, "contentSnippet"));
    let title = crate::text::headline(&said, 120).unwrap_or_else(|| {
        let what = match (item.get("video"), truthy(get(item, "enclosure"))) {
            (Some(_), _) => crate::words::pick("video", "film"),
            (None, true) => crate::words::pick("picture", "zdjęcie"),
            (None, false) => "post",
        };
        let site = js::trimmed_str(get(item, "link"))
            .and_then(|link| url::Url::parse(link).ok())
            .and_then(|link| link.host_str().map(str::to_string));
        let who = js::trimmed_str(get(item, "author")).map(str::to_string);
        match who.or(site) {
            Some(who) => format!("{}: {what}", who.trim_start_matches("www.")),
            None => what.to_string(),
        }
    });
    let text = js::to_string_or_empty(get(item, "contentText"));
    item["contentSnippet"] = json!(without_title(&said, &title));
    if !text.is_empty() {
        item["contentText"] = json!(without_heading(&text, &title));
    }
    item["title"] = json!(title);
}

/// A text without its first line, when that is the title.
fn without_heading(text: &str, title: &str) -> String {
    let plain = |s: &str| {
        s.trim()
            .trim_matches('*')
            .trim()
            .replace(['\\', '`'], "")
            .to_lowercase()
    };
    match text.split_once('\n') {
        Some((first, rest)) if !title.is_empty() && plain(first) == plain(title) => {
            rest.trim_start_matches(['\n', ' ']).to_string()
        }
        None if !title.is_empty() && plain(text) == plain(title) => String::new(),
        _ => text.to_string(),
    }
}

fn tidy_edges(map: &mut serde_json::Map<String, Value>) {
    let text = map.get("contentText").and_then(Value::as_str);
    if let Some(text) = text.filter(|text| !text.is_empty()) {
        let kept = without_edges(text, map);
        if kept.len() != text.len() {
            map.insert("contentText".into(), json!(kept));
        }
    }
}

/// GitHub cuts a commit's title at 70 characters. The whole one is the first
/// line of the message, which then ran on into its text ("… and the log says
/// so Two sites changed their files …"), as the lines are wrapped there.
fn whole_commit_title(map: &mut serde_json::Map<String, Value>) {
    const LONGEST: usize = 250;
    let field = |name: &str| map.get(name).and_then(Value::as_str).unwrap_or("");
    let start = field("title").trim_end().trim_end_matches(['…', '.']);
    let line = field("contentSnippet").lines().next().unwrap_or("").trim();
    let cut = start.len() < field("title").trim_end().len() && !start.is_empty();
    if !(cut && field("link").contains("/commit/"))
        || !line.starts_with(start)
        || line.chars().count() > LONGEST
    {
        return;
    }
    // (The post's text has a `\` before what would be a mark.)
    let (first, rest) = field("contentText").split_once('\n').unwrap_or_default();
    let plain = |text: &str| text.replace('\\', "");
    if plain(first).trim() != plain(line) {
        return;
    }
    let (title, text) = (json!(line), json!(rest.trim_start()));
    map.insert("title".into(), title);
    map.insert("contentText".into(), text);
}

/// PyPI's titles are only the version, those of crates.io say more than the
/// name and the version.
fn version_title(link: Option<&Value>, title: &str) -> Option<String> {
    let link = link?.as_str()?;
    if link.starts_with("https://crates.io/crates/") {
        let short = title.strip_prefix("New crate version published: ")?;
        return Some(short.to_string());
    }
    let project = link.strip_prefix("https://pypi.org/project/")?;
    let (name, version) = project.trim_end_matches('/').split_once('/')?;
    (version == title.trim()).then(|| format!("{name} {version}"))
}

/// Eight digits for a text (FNV-1a: stable across Rust versions, unlike the
/// hasher of the standard library).
pub(crate) fn fnv(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", hash >> 32)
}

/// Different posts that share both link and guid (OpenAI listed two
/// "retell-ai" posts, 2025 and 2026, under one address) would share one
/// identity, so the newer one could never be sent. The oldest keeps the
/// plain identity (it is the one history knows); the others get
/// `link#c:<fingerprint of title and snippet>`. Exact duplicates stay one
/// entry. At worst one post goes out twice; none is lost.
fn mark_same_link_and_guid(items: &mut [Value]) {
    let key = |item: &Value| {
        let link = crate::text::normalize_link(&js::to_string_or_empty(or(&[
            get(item, "sourceLink"),
            get(item, "link"),
        ])));
        let guid = js::to_string_or_empty(get(item, "guid")).trim().to_string();
        (!link.is_empty() && !truthy(get(item, "identityKey"))).then_some((link, guid))
    };
    let fingerprint = |item: &Value| {
        fnv(&format!(
            "{}\n{}",
            js::to_string_or_empty(get(item, "title")).trim(),
            js::to_string_or_empty(get(item, "contentSnippet")).trim()
        ))
    };
    let mut groups: std::collections::HashMap<(String, String), Vec<usize>> = Default::default();
    for (i, item) in items.iter().enumerate() {
        if let Some(k) = key(item) {
            groups.entry(k).or_default().push(i);
        }
    }
    for ((link, _), members) in groups {
        if members.len() < 2 {
            continue;
        }
        let prints: Vec<String> = members.iter().map(|&i| fingerprint(&items[i])).collect();
        if prints.iter().all(|p| *p == prints[0]) {
            continue;
        }
        // The oldest by date; undated or equal: the last in the feed.
        let date = |i: usize| {
            get(&items[i], "isoDate")
                .as_str()
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                .map(|d| d.timestamp_millis())
                .unwrap_or(i64::MAX)
        };
        let holder = *members
            .iter()
            .rev()
            .min_by_key(|&&i| date(i))
            .expect("two members");
        for (&i, print) in members.iter().zip(&prints) {
            if i != holder
                && *print != prints[members.iter().position(|&m| m == holder).unwrap_or(0)]
                && let Some(map) = items[i].as_object_mut()
            {
                map.insert("identityKey".into(), json!(format!("{link}#c:{print}")));
            }
        }
    }
}

/// Entries that share one link but have different guids (kernel.org lists
/// every release with `https://www.kernel.org/`) would all get the same
/// identity, so only the first one would ever be sent. Give those entries
/// `identityKey` = `link#guid`. Entries with a unique link keep their
/// identity, so the history of every other feed stays valid.
///
/// A key that the parser made stays as well: with the rule above the first
/// note of a day (its address is the day's) had another key, and went out
/// again, as soon as a second one was added below it. Until 24.12.2026 the
/// rule was for them, too.
fn mark_shared_links(items: &mut [Value]) {
    let link_of = |item: &Value| {
        crate::text::normalize_link(&js::to_string_or_empty(or(&[
            get(item, "sourceLink"),
            get(item, "link"),
        ])))
    };
    let mut counts: std::collections::HashMap<String, Vec<String>> =
        std::collections::HashMap::new();
    for item in items.iter() {
        let link = link_of(item);
        if !link.is_empty() {
            counts
                .entry(link)
                .or_default()
                .push(js::to_string_or_empty(get(item, "guid")));
        }
    }
    for item in items.iter_mut() {
        let link = link_of(item);
        let guid = js::to_string_or_empty(get(item, "guid"));
        let Some(guids) = counts.get(&link) else {
            continue;
        };
        let distinct = guids.iter().filter(|g| **g == guid).count() == 1;
        if guids.len() > 1
            && distinct
            && !guid.trim().is_empty()
            && guid.trim() != link
            && let Some(map) = item.as_object_mut()
        {
            let key = json!(format!("{link}#{}", guid.trim()));
            match map.get("identityKey").filter(|own| truthy(own)) {
                None => {
                    map.insert("identityKey".into(), key);
                }
                Some(own) if *own == key => {}
                Some(_) => {
                    let former = map.entry("formerIdentity").or_insert_with(|| json!([]));
                    if let Some(former) = former.as_array_mut().filter(|f| !f.contains(&key)) {
                        former.push(key);
                    }
                }
            }
        }
    }
}

/// Drop the title (and a site-name line before it) from the start of the text.
fn without_title(text: &str, title: &str) -> String {
    let title = js::collapse_ws(title);
    let title = title.trim();
    if title.chars().count() < 8 {
        return text.to_string();
    }
    if text.trim().eq_ignore_ascii_case(title) {
        return String::new();
    }
    let lines: Vec<&str> = text.lines().collect();
    for (index, line) in lines.iter().take(3).enumerate() {
        if line.trim().eq_ignore_ascii_case(title) {
            let rest = lines[index + 1..].join("\n");
            return if rest.trim().is_empty() {
                text.to_string()
            } else {
                rest
            };
        }
    }
    text.to_string()
}

// --------------------------------------------------------------- YouTube --

/// Whether an Atom document is YouTube's: by its address, or it comes from a
/// relay whose address names YouTube and has videos. The name alone says
/// little: theverge.com/rss/youtube/index.xml lists articles.
fn is_youtube(url: &str, doc: &Value) -> bool {
    url.contains("youtu")
        && (on_youtube(url)
            || as_list(path(doc, &["feed", "entry"]))
                .into_iter()
                .any(|e| truthy(get(e, "yt:videoId"))))
}

/// Whether an address is on YouTube, and not one that only mentions it.
pub(crate) fn on_youtube(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|url| {
        matches!(url.host_str(), Some(host) if host == "youtube.com"
            || host.ends_with(".youtube.com")
            || host == "youtu.be")
    })
}

pub fn parse_youtube(url: &str, body: &Body) -> Vec<Value> {
    let now = std::cell::OnceCell::new();
    if !url.contains("youtu") {
        return Vec::new();
    }
    let Some(doc) = xml_doc(body) else {
        if on_youtube(url) {
            crate::warn!(
                "YouTube Parser",
                "Error fetching {}: invalid XML",
                crate::diag::sanitize_url(url)
            );
        }
        return Vec::new();
    };
    if !is_youtube(url, doc) {
        return Vec::new();
    }
    let entries = both_ends(url, as_list(path(doc, &["feed", "entry"])));
    let items: Vec<Value> = entries
        .into_iter()
        .map(|e| {
            let title = strip_html(&text_or(get(e, "title"), "No title"));
            let iso = date_or_now(or(&[get(e, "published"), get(e, "updated")]), &now);
            let author = or(&[path(e, &["author", "name"]), path(e, &["author", "VALUE"])]);
            let author = if truthy(author) {
                string_value(author)
            } else {
                json!("Unknown author")
            };
            let video_id = get(e, "yt:videoId");
            let video = if truthy(video_id) {
                Some(js::to_string(video_id))
            } else {
                None
            };
            let link = match path(e, &["link", "ATTR", "href"]) {
                v if truthy(v) => v.clone(),
                _ => json!(video.as_ref().map_or_else(
                    || url.to_string(),
                    |id| format!("https://www.youtube.com/watch?v={id}")
                )),
            };
            let group = get(e, "media:group");
            let description = node_text(or(&[
                get(group, "media:description"),
                path(e, &["summary", "VALUE"]),
                get(e, "summary"),
            ]));
            let thumbs = as_list(get(group, "media:thumbnail"));
            let mut image = thumbs
                .last()
                .map(|t| path(t, &["ATTR", "url"]).clone())
                .filter(truthy);
            if image.is_none() && thumbs.len() > 1 {
                image = Some(path(thumbs[0], &["ATTR", "url"]).clone()).filter(truthy);
            }
            let image = image
                .or_else(|| {
                    video
                        .as_ref()
                        .map(|id| json!(format!("https://i.ytimg.com/vi/{id}/maxresdefault.jpg")))
                })
                .unwrap_or(Value::Null);
            let guid = or(&[get(e, "id"), video_id, &link]).clone();
            // The feed links a Short as `/shorts/<id>`: a category, so
            // `Filters` can leave Shorts out.
            let shorts = link
                .as_str()
                .and_then(|l| url::Url::parse(l).ok())
                .is_some_and(|u| u.path().starts_with("/shorts/"));
            entry(
                title,
                link,
                snippet(&description, 500),
                iso,
                image,
                author,
                string_value(&guid),
                if shorts { json!(["Shorts"]) } else { json!([]) },
            )
        })
        .collect();
    if !items.is_empty() {
        crate::info!(
            "YouTube Parser",
            "Success ({}) → {}",
            items.len(),
            crate::diag::sanitize_url(url)
        );
    }
    items
}

// ------------------------------------------------------------------ Atom --

/// Names of one or more author objects (`{name}` or `[{name}, …]`),
/// joined: an entry may have several authors (RFC 4287 §4.2.1, JSON Feed
/// 1.1 `authors`).
fn author_names(value: &Value) -> Value {
    let names: Vec<String> = as_list(value)
        .into_iter()
        .filter_map(|a| {
            let name = node_text(if a.is_object() && a.get("VALUE").is_none() {
                get(a, "name")
            } else {
                a
            });
            let name = name.trim();
            (!name.is_empty()).then(|| name.to_string())
        })
        .collect();
    if names.is_empty() {
        Value::Null
    } else {
        json!(names.join(", "))
    }
}

/// Whether an Atom text construct is markup (`type="html"`/`"xhtml"`);
/// `text`, the default, is plain text (RFC 4287 §3.1.1.1).
fn atom_is_html(node: &Value) -> bool {
    matches!(
        path(node, &["ATTR", "type"])
            .as_str()
            .map(str::to_ascii_lowercase)
            .as_deref(),
        Some("html" | "xhtml" | "text/html")
    )
}

/// The text of an Atom text construct, ready for the HTML helpers: plain
/// text is escaped first, so `Vec<String>` or `5 < 6` survive.
///
/// Some feeds call their HTML plain text (Our World in Data: `…this year.
/// <br><br><a href="…"><img src="…"/></a>`): two tags that no prose has are
/// taken as markup.
fn atom_body(node: &Value) -> String {
    let text = node_text(node);
    match atom_is_html(node) {
        true => text,
        false => as_markup(text),
    }
}

/// A text that may be HTML or not, as HTML. One tag alone may be what the text
/// is about, unless it stands between two sentences ("movie<p>Have fun").
pub(crate) fn as_markup(text: String) -> String {
    static MARKUP: OnceLock<Regex> = OnceLock::new();
    static BETWEEN: OnceLock<Regex> = OnceLock::new();
    let is_markup = text.contains('<')
        && re(
            &MARKUP,
            r#"(?i)<br\s*/?>|</?p>|</(?:a|li|ul|div|strong|em)>|<a\s[^<>]*href=["'][^<>]*>|<img\s[^<>]*src=["'][^<>]*>"#,
        )
        .find_iter(&text)
        .nth(1)
        .is_some()
        || text.contains('<') && re(&BETWEEN, r"(?i)[^\s<>]<p>[^\s<>]").is_match(&text);
    // "https:&#x2F;&#x2F;a.example" on Hacker News: HTML that has no tag.
    let has_entities = || crate::text::tidy() && crate::text::is_escaped(&text);
    match text.is_empty() || is_markup || has_entities() {
        true => text,
        false => escaped(&text),
    }
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// An Atom title as plain text. HTML titles lose their tags; plain ones
/// keep `<T>`-like text and lose only common HTML tags (Unreal writes
/// `<p>` in titles without `type="html"`).
fn atom_title(node: &Value) -> String {
    let text = node_text(node);
    if atom_is_html(node) {
        return strip_html(&text);
    }
    static TAGS: OnceLock<Regex> = OnceLock::new();
    let tags = re(
        &TAGS,
        r"(?i)</?(?:p|br|b|i|u|em|strong|span|div|a|h[1-6]|small|sup|sub)(?:\s[^>]*)?/?>",
    );
    js::trim(&tags.replace_all(&text, "")).to_string()
}

/// The post link of an Atom entry (RFC 4287 §4.2.7): a link without `rel`
/// is `alternate`; `text/html` alternates first; never `self`, `edit` or
/// `enclosure`; else an `id` that is a web address.
fn atom_link(links: &Value, id: &Value) -> Value {
    let rel = |l: &Value| {
        let r = path(l, &["ATTR", "rel"])
            .as_str()
            .unwrap_or("alternate")
            .trim()
            .to_ascii_lowercase();
        r.strip_prefix("http://www.iana.org/assignments/relation/")
            .map_or(r.clone(), str::to_string)
    };
    let href = |l: &Value| {
        path(l, &["ATTR", "href"])
            .as_str()
            .map(str::trim)
            .filter(|h| !h.is_empty())
            .map(str::to_string)
    };
    let list = as_list(links);
    let alternates: Vec<&Value> = list
        .iter()
        .copied()
        .filter(|l| rel(l) == "alternate")
        .collect();
    let html = |l: &Value| {
        path(l, &["ATTR", "type"])
            .as_str()
            .is_none_or(|t| t.eq_ignore_ascii_case("text/html"))
    };
    let preferred = alternates.iter().find(|l| html(l)).or(alternates.first());
    if let Some(found) = preferred.and_then(|l| href(l)) {
        return json!(found);
    }
    let id = node_text(id);
    if id.starts_with("https://") || id.starts_with("http://") {
        return json!(id);
    }
    Value::Null
}

pub fn parse_atom(url: &str, body: &Body) -> Vec<Value> {
    let Some(doc) = xml_doc(body) else {
        return Vec::new();
    };
    if is_youtube(url, doc) {
        return Vec::new();
    }
    let feed = get(doc, "feed");
    both_ends(url, as_list(get(feed, "entry")))
        .into_iter()
        .map(|e| {
            let title = Some(atom_title(get(e, "title")))
                .filter(|t| !t.is_empty())
                .unwrap_or_else(|| "No title".to_string());
            // When it was published, not when it was last edited (§4.2.9).
            let iso = opt_date(or(&[get(e, "published"), get(e, "updated")]));
            let author = or(&[
                &author_names(get(e, "author")),
                &author_names(get(feed, "author")),
            ])
            .clone();
            let author = if truthy(&author) {
                author
            } else {
                name_from_email(&node_text(path(e, &["author", "email"])))
                    .map_or(Value::Null, Value::String)
            };
            let links = get(e, "link");
            let link = atom_link(links, get(e, "id"));
            let (summary, content_node) = (get(e, "summary"), get(e, "content"));
            // A summary that only repeats the title (FFXIV Lodestone) is no
            // text: the content is used instead.
            let text_of = |first: &Value, second: &Value, skip_title: bool| {
                let a = atom_body(first);
                if a.trim().is_empty()
                    || (skip_title && js::trim(&strip_html(&a)) == title.as_str())
                {
                    atom_body(second)
                } else {
                    a
                }
            };
            let description = text_of(summary, content_node, true);
            let content = snippet(&description, 500);
            // The full content when there is one; summaries are often a teaser.
            let full = text_of(content_node, summary, false);
            // A thumbnail first (GitHub), then any media node (lists and
            // media:group too, videos skipped), an image enclosure link
            // (FFXIV), and last the first real picture in the HTML.
            let is_html_image = |l: &&&Value| {
                path(l, &["ATTR", "rel"]) == "enclosure"
                    && path(l, &["ATTR", "type"])
                        .as_str()
                        .is_some_and(|t| t.starts_with("image/"))
            };
            let image = as_list(get(e, "media:thumbnail"))
                .into_iter()
                .find_map(|n| js::trimmed_str(path(n, &["ATTR", "url"])).map(str::to_string))
                .or_else(|| item_image(e))
                .or_else(|| {
                    as_list(links).iter().find(is_html_image).and_then(|l| {
                        js::trimmed_str(path(l, &["ATTR", "href"])).map(str::to_string)
                    })
                })
                .or_else(|| first_image_in_html(&full))
                .or_else(|| first_image_in_html(&description))
                .or_else(|| first_video_still(&full))
                .map_or(Value::Null, Value::String);
            let guid = or(&[get(e, "id"), &link, &json!(title.clone())]).clone();
            let categories = category_list(get(e, "category"));
            // Until 3.1 any address with "youtu" in it was read as YouTube's,
            // and an entry with several links had the feed's (`is_youtube`).
            let former = (url.contains("youtu") && links.is_array())
                .then(|| js::to_string_or_empty(&guid))
                .map(|guid| format!("{}#{}", crate::text::normalize_link(url), guid.trim()));
            let mut item = with_text(
                entry(
                    title,
                    link,
                    content,
                    iso,
                    if truthy(&image) { image } else { Value::Null },
                    author,
                    string_value(&guid),
                    categories,
                ),
                &full,
                url,
            );
            if let Some(former) = former {
                item["formerIdentity"] = json!(former);
            }
            crate::video::attach_elements(&mut item, e);
            crate::adult::attach_elements(&mut item, e);
            item
        })
        .filter(|item| truthy(&item["link"]) || truthy(&item["title"]))
        .collect()
}

// ------------------------------------------------------------------- XML --

pub fn parse_xml(url: &str, body: &Body) -> Vec<Value> {
    let now = std::cell::OnceCell::new();
    let Some(doc) = xml_doc(body) else {
        crate::info!(
            "XML Parser",
            "{}: not an XML document, trying the next parser",
            crate::diag::sanitize_url(url)
        );
        return Vec::new();
    };
    let (kind, entries) = if truthy(path(doc, &["rss", "channel", "item"])) {
        ("RSS", as_list(path(doc, &["rss", "channel", "item"])))
    } else if truthy(path(doc, &["feed", "entry"])) {
        ("Atom", as_list(path(doc, &["feed", "entry"])))
    } else if truthy(path(doc, &["channel", "item"])) {
        ("RSS (no-root)", as_list(path(doc, &["channel", "item"])))
    } else if truthy(path(doc, &["rdf:RDF", "item"])) {
        // RSS 1.0: items are siblings of <channel>, under <rdf:RDF>.
        ("RDF", as_list(path(doc, &["rdf:RDF", "item"])))
    } else if truthy(path(doc, &["RDF", "item"])) {
        ("RDF", as_list(path(doc, &["RDF", "item"])))
    } else {
        crate::info!(
            "XML Parser",
            "No elements detected in {}",
            crate::diag::sanitize_url(url)
        );
        return Vec::new();
    };
    let steam = url.starts_with("https://store.steampowered.com/feeds/");
    let items: Vec<Value> = both_ends(url, entries)
        .into_iter()
        .map(|e| {
            let title = strip_html(&text_or(
                or(&[path(e, &["title", "VALUE"]), get(e, "title")]),
                "No title",
            ));
            let link = or(&[
                path(e, &["link", "ATTR", "href"]),
                path(e, &["link", "VALUE"]),
                get(e, "link"),
                path(e, &["ATTR", "rdf:about"]),
            ]);
            let link = if truthy(link) {
                string_value(link)
            } else {
                json!(url)
            };
            let author = or(&[
                path(e, &["author", "name"]),
                path(e, &["author", "VALUE"]),
                path(e, &["atom:author", "atom:name"]),
                get(e, "dc:creator"),
                get(e, "creator"),
                get(e, "author"),
            ]);
            let author = match author {
                // Several of them with a name inside (blog.google).
                Value::Array(list) if list.iter().any(Value::is_object) => author_names(author),
                author => string_value(author),
            };
            let pub_date = or(&[
                get(e, "pubDate"),
                get(e, "published"),
                get(e, "updated"),
                get(e, "created"),
                get(e, "dc:date"),
            ]);
            let raw = node_text(or(&[
                path(e, &["content:encoded", "VALUE"]),
                get(e, "content:encoded"),
                path(e, &["content", "VALUE"]),
                get(e, "content"),
            ]));
            // An RSS item with both: the longer one is the post, the other a
            // teaser (Godot: a one-line <summary>, full HTML <description>).
            let raw = if raw.is_empty() {
                let summary = node_text(or(&[path(e, &["summary", "VALUE"]), get(e, "summary")]));
                let description = node_text(or(&[
                    path(e, &["description", "VALUE"]),
                    get(e, "description"),
                ]));
                if description.len() > summary.len() {
                    description
                } else {
                    summary
                }
            } else {
                raw
            };
            let raw = without_drupal_byline(raw);
            let raw = if steam {
                crate::steam_events::leftover_bbcode(raw)
            } else {
                raw
            };
            // `<image>URL</image>` in an item (Bungie, Godot): not standard,
            // but the cover picture.
            let plain_image = || {
                get(e, "image")
                    .as_str()
                    .map(str::trim)
                    .filter(|u| u.starts_with("http"))
                    .map(str::to_string)
            };
            let media = item_image(e);
            let image = media
                .clone()
                .filter(is_picture)
                .or_else(plain_image)
                .or_else(|| first_image_in_html(&raw))
                .or_else(|| first_video_still(&raw))
                .or_else(|| crate::video::still_of_elements(e))
                .or(media)
                .map_or(Value::Null, Value::String);
            // RSS 1.0 has the Dublin Core's subjects.
            let categories = match get(e, "category") {
                Value::Null => subject_list(get(e, "dc:subject")),
                categories => category_list(categories),
            };
            let guid = or(&[path(e, &["guid", "VALUE"]), get(e, "guid"), &link]).clone();
            let mut item = with_text(
                entry(
                    title,
                    link,
                    snippet(&raw, 500),
                    date_or_now(pub_date, &now),
                    image,
                    author,
                    string_value(&guid),
                    categories,
                ),
                &raw,
                url,
            );
            crate::video::attach_elements(&mut item, e);
            crate::adult::attach_elements(&mut item, e);
            item
        })
        .collect();
    crate::info!(
        "XML Parser",
        "Success ({}) [{kind}] → {}",
        items.len(),
        crate::diag::sanitize_url(url)
    );
    items
}

/// Drupal puts the title, the author and the date of a post into its text
/// ("Title jimmy_thang December 15, 2026 …"): they have their own places.
fn without_drupal_byline(raw: String) -> String {
    static FIELD: OnceLock<Regex> = OnceLock::new();
    if !raw.contains("field--name-") {
        return raw;
    }
    re(
        &FIELD,
        r"(?is)<span\s[^>]*field--name-(?:title|uid|created)\s[^>]*>(?:[^<]|<(?:span|a|time)(?-u:\b)[^>]*>[^<]*</(?:span|a|time)\s*>)*</span\s*>",
    )
    .replace_all(&raw, "")
    .into_owned()
}

// ------------------------------------------------------------------ JSON --

fn fallback_guid(url: &str, parts: &[&Value]) -> String {
    let joined: Vec<String> = parts
        .iter()
        .filter(|v| truthy(v))
        .map(|v| js::to_string(v))
        .collect();
    let fingerprint = js::trim(&joined.join("\n")).to_string();
    if fingerprint.is_empty() {
        return format!("{url}#unknown");
    }
    format!(
        "{url}#{}",
        &hex::encode(Sha1::digest(fingerprint.as_bytes()))[..16]
    )
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other if !truthy(other) => String::new(),
        other => js::to_string(other),
    }
}

/// The files of a JSON Feed's item, as those of an RSS item are.
fn attachments(item: &Value) -> Value {
    let files = get(item, "attachments").as_array().into_iter().flatten();
    let files = files.map(|file| {
        json!({ "ATTR": {
            "url": get(file, "url"),
            "type": get(file, "mime_type"),
            "length": js::to_string_or_empty(get(file, "size_in_bytes")),
        } })
    });
    json!({ "enclosure": files.collect::<Vec<_>>() })
}

pub fn parse_json(url: &str, body: &Body) -> Vec<Value> {
    let Some(data) = &body.json else {
        return Vec::new();
    };
    if truthy(get(data, "version")) && get(data, "items").is_array() {
        let items: Vec<Value> = both_ends(url, as_list(get(data, "items")))
            .into_iter()
            .map(|item| {
                let title = js::or_else(&[get(item, "title")], json!("No title"));
                let link = js::or_else(&[get(item, "url"), get(item, "external_url")], Value::Null);
                let iso = opt_date(or(&[
                    get(item, "date_published"),
                    get(item, "date_modified"),
                ]));
                let full = match truthy(get(item, "content_html")) {
                    true => plain(get(item, "content_html")),
                    false if truthy(get(item, "content_text")) => {
                        escaped(&plain(get(item, "content_text")))
                    }
                    false => as_markup(plain(get(item, "summary"))),
                };
                let files = attachments(item);
                let image = js::or_else(
                    &[get(item, "image"), get(item, "banner_image")],
                    item_image(&files)
                        .or_else(|| first_image_in_html(&full))
                        .or_else(|| first_video_still(&full))
                        .map_or(Value::Null, Value::String),
                );
                // 1.1 `authors`, then 1.0 `author`; item, then feed.
                let author = or(&[
                    &author_names(get(item, "authors")),
                    &author_names(get(item, "author")),
                    &author_names(get(data, "authors")),
                    &author_names(get(data, "author")),
                ])
                .clone();
                let raw = if truthy(get(item, "content_text")) || truthy(get(item, "summary")) {
                    plain(or(&[get(item, "content_text"), get(item, "summary")]))
                } else if truthy(get(item, "content_html")) {
                    strip_html(&plain(get(item, "content_html")))
                } else {
                    String::new()
                };
                let description = js::trim(&js::collapse_ws(&raw)).to_string();
                let guid = js::or_else(&[get(item, "id"), &link], Value::Null);
                let guid = if truthy(&guid) {
                    guid
                } else {
                    json!(fallback_guid(
                        url,
                        &[&title, &iso, &author, &json!(description)]
                    ))
                };
                let entry = entry(
                    js::to_string(&title),
                    link,
                    prefix16(&description, 500).to_string(),
                    iso,
                    image,
                    author,
                    guid,
                    js::or_else(&[get(item, "tags")], json!([])),
                );
                let mut entry = with_text(entry, &full, url);
                crate::video::attach_elements(&mut entry, &files);
                entry
            })
            .collect();
        crate::info!(
            "JSONFeed",
            "Success ({}) → {}",
            items.len(),
            crate::diag::sanitize_url(url)
        );
        return items;
    }
    let list = js::or_else(
        &[
            get(data, "items"),
            get(data, "entries"),
            get(data, "posts"),
            get(data, "articles"),
            get(data, "data"),
        ],
        json!([]),
    );
    let Some(list) = list.as_array().filter(|l| !l.is_empty()) else {
        crate::info!(
            "JSON Parser",
            "Unrecognized JSON structure for {}",
            crate::diag::sanitize_url(url)
        );
        return Vec::new();
    };
    let items: Vec<Value> = both_ends(url, list.iter().collect())
        .into_iter()
        .map(|e| {
            let title = js::or_else(&[get(e, "title"), get(e, "name")], json!("No title"));
            let link = js::or_else(&[get(e, "link"), get(e, "url")], Value::Null);
            let iso = opt_date(or(&[
                get(e, "pubDate"),
                get(e, "published"),
                get(e, "updated"),
            ]));
            let image = js::or_else(
                &[
                    path(e, &["enclosure", "link"]),
                    get(e, "thumbnail"),
                    get(e, "image_url"),
                    get(e, "image"),
                ],
                Value::Null,
            );
            let author = js::or_else(
                &[get(e, "author"), get(e, "creator"), get(e, "user")],
                Value::Null,
            );
            let raw = strip_html(&plain(or(&[
                get(e, "description"),
                get(e, "summary"),
                get(e, "content"),
                get(e, "snippet"),
            ])));
            let description = js::trim(&js::collapse_ws(&raw)).to_string();
            let full = as_markup(plain(or(&[
                get(e, "content"),
                get(e, "description"),
                get(e, "summary"),
                get(e, "snippet"),
            ])));
            let guid = js::or_else(&[get(e, "guid"), &link], Value::Null);
            let guid = if truthy(&guid) {
                guid
            } else {
                json!(fallback_guid(
                    url,
                    &[&title, &iso, &author, &json!(description)]
                ))
            };
            let entry = entry(
                js::to_string(&title),
                link,
                prefix16(&description, 500).to_string(),
                iso,
                image,
                author,
                guid,
                js::or_else(&[get(e, "categories"), get(e, "tags")], json!([])),
            );
            with_text(entry, &full, url)
        })
        .collect();
    crate::info!(
        "JSON API",
        "Success ({}) → {}",
        items.len(),
        crate::diag::sanitize_url(url)
    );
    items
}

// ------------------------------------------------------------------ ApiX --

fn standardize(raw: &Value, now: &std::cell::OnceCell<String>) -> Option<Value> {
    if !raw.is_object() {
        return None;
    }
    let title = js::or_else(
        &[
            get(raw, "title"),
            get(raw, "name"),
            get(raw, "headline"),
            get(raw, "caption"),
        ],
        json!("No title"),
    );
    let id_link = if truthy(get(raw, "id")) {
        json!(format!("#{}", js::to_string(get(raw, "id"))))
    } else {
        Value::Null
    };
    // A web address of the item itself before an `#id` fallback (that one
    // resolves against the API URL: every Hearthstone article got the same
    // link, F04 H2).
    let web = |v: &Value| {
        v.as_str().is_some_and(|s| {
            s.starts_with("http://") || s.starts_with("https://") || s.starts_with('/')
        })
    };
    let link = [
        get(raw, "url"),
        get(raw, "link"),
        get(raw, "permalink"),
        get(raw, "defaultUrl"),
        get(raw, "canonical_url"),
        get(raw, "permalink_url"),
        get(raw, "html_url"),
    ]
    .into_iter()
    .find(|v| web(v))
    .cloned()
    .unwrap_or_else(|| js::or_else(&[get(raw, "url"), get(raw, "link"), &id_link], Value::Null));
    // Entries that used to fall back to `#id` keep that as their identity,
    // so history from before the article links does not post them again.
    let old_identity = (!truthy(get(raw, "url"))
        && !truthy(get(raw, "link"))
        && !truthy(get(raw, "permalink"))
        && truthy(&id_link)
        && link != id_link)
        .then(|| crate::text::normalize_link(&js::to_string(&id_link)));
    let description = or(&[
        get(raw, "summary"),
        get(raw, "description"),
        get(raw, "body"),
        get(raw, "text"),
        get(raw, "content"),
    ]);
    // Publication first: `created_at` is often the draft time (Hearthstone:
    // 7–39 days before the article went out, so MaxAgeHours dropped them).
    let date = js::or_else(
        &[
            get(raw, "published_at"),
            get(raw, "publish"),
            get(raw, "publishedAt"),
            get(raw, "date"),
            get(raw, "timestamp"),
            get(raw, "created_at"),
            get(raw, "updated_at"),
        ],
        Value::Null,
    );
    // An image may be an object with its address in `url`.
    let image = [
        get(raw, "image"),
        get(raw, "thumbnail"),
        get(raw, "banner"),
        get(raw, "header"),
        get(raw, "media_url"),
        get(raw, "preview_image"),
    ]
    .into_iter()
    .map(|v| if v.is_object() { get(v, "url") } else { v })
    .find(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
    .cloned()
    .unwrap_or(Value::Null);
    let author = [
        path(raw, &["author", "name"]),
        get(raw, "author"),
        path(raw, &["user", "name"]),
        get(raw, "user"),
        get(raw, "by"),
    ]
    .into_iter()
    .find(|v| v.as_str().is_some_and(|s| !s.trim().is_empty()))
    .cloned()
    .unwrap_or(Value::Null);
    let content = match description {
        Value::String(text) => js::trim(prefix16(&strip_html(text), 500)).to_string(),
        v if !truthy(v) => String::new(),
        _ => "No description.".to_string(),
    };
    let guid = js::or_else(&[get(raw, "id"), &link, &title], Value::Null);
    let item = entry(
        js::to_string(&title),
        link,
        content,
        date_or_now(&date, now),
        image,
        author,
        guid,
        js::or_else(&[get(raw, "tags"), get(raw, "categories")], json!([])),
    );
    let mut item = item;
    if let (Some(key), Some(map)) = (old_identity, item.as_object_mut()) {
        map.insert("identityKey".into(), json!(key));
    }
    (truthy(&item["link"]) && truthy(&item["title"])).then_some(item)
}

pub fn parse_api_x(url: &str, body: &Body) -> Vec<Value> {
    let Some(data) = &body.json else {
        return Vec::new();
    };
    let mut items: Vec<Value> = match data {
        Value::Array(list) => list.clone(),
        Value::Object(map) => {
            let direct = js::or_else(&JSON_LISTS.map(|k| get(data, k)), json!([]));
            match direct {
                Value::Array(list) if !list.is_empty() => list,
                _ => map
                    .values()
                    .find_map(|v| match v {
                        Value::Array(list) if !list.is_empty() => Some(list.clone()),
                        Value::Object(inner) => inner
                            .values()
                            .find_map(|x| x.as_array().filter(|l| !l.is_empty()).cloned()),
                        _ => None,
                    })
                    .unwrap_or_default(),
            }
        }
        _ => Vec::new(),
    };
    let now = std::cell::OnceCell::new();
    items = items
        .iter()
        .filter_map(|raw| standardize(raw, &now))
        .collect();
    if items.is_empty() {
        crate::info!("ApiX", "No entries in {}", crate::diag::sanitize_url(url));
    }
    items
}

// ----------------------------------------------------------- regex RSS --

/// A regex built from a tag name, compiled once per pattern (the regex RSS
/// parser asks for the same few tags for every item: 5 000 items took 19 s
/// when each call compiled its own, F09/F10).
fn tag_regex(pattern: String) -> Option<Regex> {
    static CACHE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Regex>>> =
        std::sync::LazyLock::new(Default::default);
    let mut cache = CACHE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(found) = cache.get(&pattern) {
        return Some(found.clone());
    }
    let compiled = Regex::new(&pattern).ok()?;
    // Tags come from the code, not the feed; the cap only guards a mistake.
    if cache.len() < 256 {
        cache.insert(pattern, compiled.clone());
    }
    Some(compiled)
}

fn tag_content(block: &str, tag: &str) -> String {
    let pattern = format!(
        r"(?is)<{}[^>]*>(.*?)</{}>",
        regex::escape(tag),
        regex::escape(tag)
    );
    let found = tag_regex(pattern)
        .and_then(|r| r.captures(block).map(|c| c[1].to_string()))
        .unwrap_or_default();
    static CDATA: OnceLock<Regex> = OnceLock::new();
    re(&CDATA, r"(?s)<!\[CDATA\[(.*?)\]\]>")
        .replace_all(&found, "$1")
        .trim()
        .to_string()
}

fn tag_attr(block: &str, tag: &str, attr: &str) -> Option<String> {
    let pattern = format!(
        r#"(?i)<{}[^>]*{}="([^"]+)"[^>]*>"#,
        regex::escape(tag),
        regex::escape(attr)
    );
    tag_regex(pattern)?
        .captures(block)
        .map(|c| c[1].to_string())
}

/// Pages listed by a sitemap kept from one answer (a sitemap can list
/// thousands): the newest by `lastmod`.
const SITEMAP_KEEP: usize = 50;

/// A sitemap (`<urlset>`, sitemaps.org) as a feed: one entry per page,
/// linked to `loc` and dated by `lastmod`, titled by a Google News sitemap's
/// `news:title` or else the page's last path segment ("grok-4-7" → "Grok
/// 4.7") until its page is read for a post (`og_image::with_page_title`). For
/// sites without a feed that keep a sitemap (x.ai's news); a filter on `link`
/// picks a section. A sitemap index (`<sitemapindex>`) is not read.
pub fn parse_sitemap(url: &str, body: &Body) -> Vec<Value> {
    if body.json.is_some() || !body.text.contains("<urlset") {
        return Vec::new();
    }
    let Some(doc) = xml_doc(body) else {
        return Vec::new();
    };
    let mut pages: Vec<(Option<String>, Value)> = as_list(path(doc, &["urlset", "url"]))
        .into_iter()
        .filter_map(|page| {
            let loc = crate::text::node_text(get(page, "loc")).trim().to_string();
            // `resolve_url` only resolves relative links.
            let link = match url::Url::parse(&loc) {
                Ok(abs) => matches!(abs.scheme(), "http" | "https").then_some(loc)?,
                Err(_) => resolve_url(url, &loc)?,
            };
            let news = get(page, "news:news");
            let title = crate::text::node_text(get(news, "news:title"));
            let title = Some(title.trim().to_string()).filter(|t| !t.is_empty());
            let named = title.is_some();
            let title = title.or_else(|| sitemap_title(&link))?;
            let date = [get(news, "news:publication_date"), get(page, "lastmod")]
                .into_iter()
                .find_map(|v| crate::text::parse_date_str(crate::text::node_text(v).trim()))
                .map(crate::text::iso);
            let image = crate::text::node_text(path(page, &["image:image", "image:loc"]));
            let image = image.trim();
            let mut entry = json!({
                "title": title,
                "link": link,
                "isoDate": date,
                "enclosure": (!image.is_empty()).then_some(image),
                "guid": link,
            });
            if !named {
                entry["titleFrom"] = json!("address");
            }
            Some((date, entry))
        })
        .collect();
    // Newest first; pages without a date last (sitemaps are not in order).
    pages.sort_by(|a, b| b.0.cmp(&a.0));
    pages.truncate(SITEMAP_KEEP);
    pages.into_iter().map(|(_, page)| page).collect()
}

/// The words of an address with its version: "grok 4 7" is "grok 4.7", and
/// "top 10 of 2026" stays.
fn with_versions(words: &str) -> String {
    let words: Vec<&str> = words.split(' ').collect();
    let digit = |at: usize| {
        let word = words.get(at).map_or("", |word| *word);
        word.len() == 1 && word.as_bytes()[0].is_ascii_digit()
    };
    let mut out = String::new();
    for (at, word) in words.iter().enumerate() {
        if at > 0 {
            // Two single digits, not three.
            let pair = crate::text::tidy() && digit(at - 1) && digit(at);
            let more = digit(at + 1) || at > 1 && digit(at - 2);
            out.push(if pair && !more { '.' } else { ' ' });
        }
        out.push_str(word);
    }
    out
}

/// "https://x.ai/news/grok-4-7" → "Grok 4.7"; the host for the home page.
fn sitemap_title(link: &str) -> Option<String> {
    let parsed = url::Url::parse(link).ok()?;
    let segment = parsed
        .path_segments()
        .and_then(|mut s| s.rfind(|p| !p.is_empty()))
        .map(|s| {
            let s = s.rsplit_once('.').map_or(s, |(stem, ext)| {
                if matches!(ext, "html" | "htm" | "php" | "aspx") {
                    stem
                } else {
                    s
                }
            });
            with_versions(&crate::text::percent_decode_lossy(s).replace(['-', '_'], " "))
        });
    let text = match segment {
        Some(s) if !s.trim().is_empty() => s.trim().to_string(),
        _ => parsed.host_str()?.to_string(),
    };
    let mut chars = text.chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

/// The entries of a feed the XML parsers cannot read (cut off, a PHP warning
/// around it, a bare `&` in one title), one by one. Each is read by those
/// same parsers, a broken one after its mending (`mended`), so it gets the
/// link and guid, and with them the identity, it has when the feed is
/// well-formed.
///
/// Until 3.1 patterns picked their fields out of the text: a feed broken for
/// one check gave entries another link (SteamDB: `&amp;` left in it, FFXIV:
/// the picture's), and they were posted again. A feed that is always broken
/// has its history under those links; `formerIdentity` keeps it.
pub fn parse_rss(url: &str, body: &Body) -> Vec<Value> {
    if body.json.is_some() || body.text.is_empty() {
        return Vec::new();
    }
    static ITEM: OnceLock<Regex> = OnceLock::new();
    static ENTRY: OnceLock<Regex> = OnceLock::new();
    let found = |regex: &'static Regex| -> Vec<(usize, &str, &str)> {
        regex
            .captures_iter(&body.text)
            .map(|c| {
                let (whole, inner) = (c.get(0).expect("a match"), c.get(1).expect("a group"));
                (whole.start(), whole.as_str(), inner.as_str())
            })
            .collect()
    };
    let mut blocks = found(re(&ITEM, r"(?is)<item(?-u:\b)[^>]*>(.*?)</item>"));
    let atom = blocks.is_empty();
    if atom {
        blocks = found(re(&ENTRY, r"(?is)<entry(?-u:\b)[^>]*>(.*?)</entry>"));
    }
    let Some(&(first, _, _)) = blocks.first() else {
        return Vec::new();
    };
    let blocks = both_ends(url, blocks);
    let now = std::cell::OnceCell::new();
    let plain: Vec<Value> = blocks
        .iter()
        .map(|(_, _, inner)| plain_entry(url, inner, &now))
        .collect();
    let mut items: Vec<Value> = whole_entries(url, &body.text[..first], atom, &blocks)
        .into_iter()
        .zip(&plain)
        .map(|(whole, plain)| whole.unwrap_or_else(|| plain.clone()))
        .collect();
    let identities = |items: Vec<Value>| -> Vec<String> {
        finish(url, items)
            .iter()
            .map(|entry| crate::text::entry_identity(entry, false))
            .collect()
    };
    let own = identities(items.clone());
    for ((item, former), own) in items.iter_mut().zip(identities(plain)).zip(own) {
        if former != own && !former.is_empty() {
            item["formerIdentity"] = json!(former);
        }
    }
    crate::info!(
        "RSS Parser",
        "Success ({}) [{}] → {}",
        items.len(),
        if atom { "Atom" } else { "RSS" },
        crate::diag::sanitize_url(url)
    );
    items
}

/// `blocks` (`<item>`s or `<entry>`s) read by the XML parsers; `None` for one
/// that stays unreadable.
fn whole_entries(
    url: &str,
    head: &str,
    atom: bool,
    blocks: &[(usize, &str, &str)],
) -> Vec<Option<Value>> {
    static ROOT: OnceLock<Regex> = OnceLock::new();
    static AUTHOR: OnceLock<Regex> = OnceLock::new();
    // The root names the namespaces; an Atom feed's author is its entries'.
    let (mut open, mut close) = re(&ROOT, r"<(rss|feed|rdf:RDF)(?-u:\b)[^>]*>")
        .captures(head)
        .map(|c| (c[0].to_string(), format!("</{}>", &c[1])))
        .filter(|(open, close)| well_formed(&format!("{open}{close}")))
        .unwrap_or_else(|| {
            let name = if atom { "feed" } else { "rss" };
            (format!("<{name}>"), format!("</{name}>"))
        });
    if close == "</rss>" {
        open.push_str("<channel>");
        close.insert_str(0, "</channel>");
    }
    if atom
        && let Some(author) = re(&AUTHOR, r"(?s)<author(?-u:\b)[^>]*>.*?</author>").find(head)
        && well_formed(author.as_str())
    {
        open.push_str(author.as_str());
    }
    let mut xml = open;
    let good: Vec<bool> = blocks
        .iter()
        .map(|(_, block, _)| {
            let block = match well_formed(block) {
                true => std::borrow::Cow::Borrowed(*block),
                false => std::borrow::Cow::Owned(mended(block)),
            };
            let good = matches!(block, std::borrow::Cow::Borrowed(_)) || well_formed(&block);
            if good {
                xml.push_str(&block);
            }
            good
        })
        .collect();
    xml.push_str(&close);
    let parser: Parser = match atom {
        true => parse_atom,
        false => parse_xml,
    };
    let body = Body::new(xml);
    let mut read = match parser(url, &body) {
        read if read.is_empty() && atom => parse_youtube(url, &body),
        read => read,
    }
    .into_iter();
    if read.len() != good.iter().filter(|good| **good).count() {
        return vec![None; blocks.len()];
    }
    good.into_iter()
        .map(|good| if good { read.next() } else { None })
        .collect()
}

fn well_formed(xml: &str) -> bool {
    xmltree::parse(xml).is_ok()
}

/// A broken `<item>` or `<entry>` put together again from its elements: the
/// whole ones as they are, the content of the others as text (a bare `&`,
/// HTML that was not escaped). A tag that is never closed is left out.
fn mended(block: &str) -> String {
    let (Some(open), Some(close)) = (block.find('>'), block.rfind("</")) else {
        return String::new();
    };
    let inner = block.get(open + 1..close).unwrap_or("");
    let mut out = block[..=open].to_string();
    let mut at = 0;
    while let Some(start) = inner[at..].find('<').map(|i| at + i) {
        let rest = &inner[start..];
        let skipped = |open: &str, close: &str| {
            let inside = rest.strip_prefix(open)?;
            Some(open.len() + inside.find(close).map_or(inside.len(), |i| i + close.len()))
        };
        if let Some(len) = skipped("<!--", "-->").or_else(|| skipped("<![CDATA[", "]]>")) {
            at = start + len;
            continue;
        }
        let name = rest[1..]
            .split(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.')))
            .next()
            .unwrap_or("");
        let Some(tag) = rest.find('>').map(|end| &rest[..=end]) else {
            break;
        };
        if !name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            at = start + 1;
            continue;
        }
        at = start + tag.len();
        if tag.ends_with("/>") {
            out.push_str(if well_formed(tag) { tag } else { "" });
            continue;
        }
        let end = format!("</{name}>");
        let Some(content) = rest[tag.len()..].find(&end) else {
            continue;
        };
        let element = &rest[..tag.len() + content + end.len()];
        at = start + element.len();
        if well_formed(element) {
            out.push_str(element);
            continue;
        }
        let text = xml_text(&element[tag.len()..tag.len() + content])
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let element = format!("{tag}{text}{end}");
        out.push_str(&match well_formed(&element) {
            true => element,
            false => format!("<{name}>{text}{end}"),
        });
    }
    out.push_str(&block[close..]);
    out
}

/// The text of an element: entities outside CDATA decoded, CDATA as it
/// stands.
fn xml_text(content: &str) -> String {
    let mut out = String::new();
    let mut rest = content;
    while let Some((before, cdata)) = rest.split_once("<![CDATA[") {
        out.push_str(&crate::text::decode_entities(before));
        let (inside, after) = cdata.split_once("]]>").unwrap_or((cdata, ""));
        out.push_str(inside);
        rest = after;
    }
    out.push_str(&crate::text::decode_entities(rest));
    out
}

/// One entry picked out of its text by patterns, as every entry of a broken
/// feed was until 3.1: the history of a feed that is always broken knows its
/// entries by these links.
fn plain_entry(url: &str, block: &str, now: &std::cell::OnceCell<String>) -> Value {
    let title = tag_content(block, "title");
    let link = Some(tag_content(block, "link"))
        .filter(|l| !l.is_empty())
        .or_else(|| tag_attr(block, "link", "href"))
        .unwrap_or_else(|| url.to_string());
    let description = [
        tag_content(block, "content:encoded"),
        tag_content(block, "description"),
        tag_content(block, "summary"),
    ]
    .into_iter()
    .find(|d| !d.is_empty())
    .unwrap_or_default();
    static IMG: OnceLock<Regex> = OnceLock::new();
    let image = tag_attr(block, "enclosure", "url")
        .filter(|u| {
            // Podcast enclosures are audio: use an enclosure only when
            // it is (or looks like) an image.
            let node = json!({ "ATTR": { "type": tag_attr(block, "enclosure", "type") } });
            is_image_media(&node, u)
        })
        .or_else(|| tag_attr(block, "media:content", "url"))
        .or_else(|| tag_attr(block, "media:thumbnail", "url"))
        .or_else(|| {
            re(&IMG, r#"(?i)<img[^>]+src="([^">]+)""#)
                .captures(&description)
                .map(|c| c[1].to_string())
        });
    let author = [
        tag_content(block, "author"),
        tag_content(block, "dc:creator"),
        tag_content(block, "creator"),
    ]
    .into_iter()
    .find(|a| !a.is_empty())
    .unwrap_or_default();
    let pub_date = [
        tag_content(block, "pubDate"),
        tag_content(block, "published"),
        tag_content(block, "updated"),
    ]
    .into_iter()
    .find(|d| !d.is_empty());
    let guid = Some(tag_content(block, "guid"))
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| link.clone());
    entry(
        strip_html(if title.is_empty() { "No title" } else { &title }),
        json!(link),
        snippet(&description, 500),
        date_or_now(&pub_date.map_or(Value::Null, Value::String), now),
        image.map_or(Value::Null, Value::String),
        json!(author),
        json!(guid),
        json!([]),
    )
}

/// Last-resort `<item>` extraction used by the pipeline after all parsers.
pub fn regex_items(body: &str) -> Vec<Value> {
    if !body.contains("<item") {
        return Vec::new();
    }
    static ITEM: OnceLock<Regex> = OnceLock::new();
    static TAGS: OnceLock<Regex> = OnceLock::new();
    re(&ITEM, r"<item(?-u:\b)[^>]*>([\s\S]*?)</item>")
        .captures_iter(body)
        .map(|c| {
            let block = &c[1];
            let tag = |name: &str| {
                let pattern = format!(r"(?i)<{name}[^>]*>([\s\S]*?)</{name}>");
                tag_regex(pattern).and_then(|r| r.captures(block).map(|m| js::trim(&m[1]).to_string())).unwrap_or_default()
            };
            let description = re(&TAGS, r"<[^>]+>").replace_all(&tag("description"), "").into_owned();
            let link = tag("link");
            let guid = Some(tag("guid")).filter(|g| !g.is_empty()).unwrap_or_else(|| link.clone());
            let pub_date = tag("pubDate");
            json!({
                "title": Some(tag("title")).filter(|t| !t.is_empty()).unwrap_or_else(|| "No title".into()),
                "link": link,
                "contentSnippet": prefix16(&description, 400),
                "isoDate": if pub_date.is_empty() { Value::Null } else { json!(pub_date) },
                "enclosure": Value::Null,
                "author": tag("author"),
                "guid": guid,
                "categories": [],
            })
        })
        .collect()
}

// -------------------------------------------------------------- fallback --

fn select_attr(doc: &Html, selector: &str, attr: &str) -> Option<String> {
    let selector = Selector::parse(selector).ok()?;
    doc.select(&selector)
        .next()
        .and_then(|el| el.value().attr(attr))
        .map(str::to_string)
        .filter(|s| !s.is_empty())
}

fn select_text(doc: &Html, selector: &str, first: bool) -> String {
    let Ok(selector) = Selector::parse(selector) else {
        return String::new();
    };
    let mut matches = doc.select(&selector);
    if first {
        matches
            .next()
            .map(|el| el.text().collect::<String>())
            .unwrap_or_default()
    } else {
        matches.map(|el| el.text().collect::<String>()).collect()
    }
}

/// Nesting above which a page is not parsed as HTML. html5ever's tree
/// building gets quadratic with depth: 10 000 nested `<div>` took 0.47 s for
/// two parses, 200 000 more than 5 minutes (F10); real pages stay far below
/// 512.
const HTML_MAX_DEPTH: usize = 512;
/// Challenge pages and `<head>` links are near the start of a page.
const HTML_HEAD_BYTES: usize = 256 * 1024;

/// Upper bound of the element nesting, in one linear pass (void elements,
/// self-closing tags, comments and `<!…>`/`<?…>` do not nest).
pub(crate) fn html_too_deep(html: &str) -> bool {
    // Void elements, and elements whose end tag may be left out (an
    // unclosed `<p>`, `<li>` or `<td>` does not make a page deep).
    const FLAT: [&str; 31] = [
        "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param",
        "source", "track", "wbr", "p", "li", "dt", "dd", "td", "th", "tr", "tbody", "thead",
        "tfoot", "option", "optgroup", "colgroup", "caption", "html", "head", "body",
    ];
    let bytes = html.as_bytes();
    let (mut depth, mut i) = (0usize, 0usize);
    while let Some(off) = memchr_lt(&bytes[i..]) {
        i += off + 1;
        match bytes.get(i) {
            Some(b'/') => depth = depth.saturating_sub(1),
            Some(b'!' | b'?') => {}
            Some(c) if c.is_ascii_alphabetic() => {
                let name_end = bytes[i..]
                    .iter()
                    .position(|b| !b.is_ascii_alphanumeric())
                    .map_or(bytes.len(), |p| i + p);
                let name = html[i..name_end].to_ascii_lowercase();
                // Script and style text is not markup (`a<b` in JavaScript).
                if matches!(name.as_str(), "script" | "style" | "textarea") {
                    static RAW_END: OnceLock<Regex> = OnceLock::new();
                    match re(&RAW_END, r"(?i)</(?:script|style|textarea)").find_at(html, name_end) {
                        Some(end) => {
                            i = end.start() + 1;
                            continue;
                        }
                        None => break,
                    }
                }
                let close = bytes[name_end..].iter().position(|b| *b == b'>');
                let self_closing = close.is_some_and(|c| c > 0 && bytes[name_end + c - 1] == b'/');
                if !FLAT.contains(&name.as_str()) && !self_closing {
                    depth += 1;
                    if depth > HTML_MAX_DEPTH {
                        return true;
                    }
                }
            }
            _ => {}
        }
    }
    false
}

fn memchr_lt(bytes: &[u8]) -> Option<usize> {
    bytes.iter().position(|b| *b == b'<')
}

/// The start of a page, cut on a character boundary.
fn html_head(html: &str) -> &str {
    if html.len() <= HTML_HEAD_BYTES {
        return html;
    }
    let mut end = HTML_HEAD_BYTES;
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    &html[..end]
}

/// A feed that a page names in its head.
struct NamedFeed {
    /// RSS before Atom before JSON Feed.
    rank: usize,
    href: String,
    title: String,
}

fn named_feeds(html: &str) -> Vec<NamedFeed> {
    // `<link rel="alternate">` lives in `<head>`.
    let head = html_head(html);
    let head = match head.to_ascii_lowercase().find("</head") {
        Some(end) => &head[..end],
        None => head,
    };
    if html_too_deep(head) {
        return Vec::new();
    }
    let doc = Html::parse_document(head);
    let Ok(selector) = scraper::Selector::parse("link[href][type]") else {
        return Vec::new();
    };
    doc.select(&selector)
        .filter_map(|link| {
            let rel = link.value().attr("rel").unwrap_or("").to_ascii_lowercase();
            if !rel.split_whitespace().any(|r| r == "alternate") {
                return None;
            }
            let kind = link
                .value()
                .attr("type")
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            let rank = [
                "application/rss+xml",
                "application/atom+xml",
                "application/feed+json",
            ]
            .iter()
            .position(|t| *t == kind)?;
            let text = |name| link.value().attr(name).unwrap_or("").trim().to_string();
            Some(NamedFeed {
                rank,
                href: text("href"),
                title: text("title"),
            })
        })
        .collect()
}

/// The feed of a section, a tag, an author or a topic among those its page
/// names: most sites name the whole site's first (`/feed/`, then
/// `/category/news/feed/`). Not the comments of a single post, which
/// WordPress names in the same way.
pub fn section_feed(asked: &str, ended: &str, html: &str) -> Option<String> {
    let pages = [asked, ended].map(|page| url::Url::parse(page).ok());
    let base = crate::find_feed::base_of(ended, html)?;
    if crate::find_feed::is_single_post(html_head(html)) {
        return None;
    }
    named_feeds(html)
        .into_iter()
        .filter(|feed| !crate::find_feed::says_comments(&feed.title))
        .filter_map(|feed| Some((feed.rank, base.join(&feed.href).ok()?)))
        .filter(|(_, feed)| ![asked, ended].contains(&feed.as_str()))
        .filter(|(_, feed)| {
            let of = |page: &url::Url| crate::find_feed::is_feed_of(page, feed);
            pages.iter().flatten().any(of)
        })
        .min_by_key(|(rank, _)| *rank)
        .map(|(_, feed)| feed.to_string())
}

/// The feed an HTML page names in its head (`<link rel="alternate"
/// type="application/rss+xml" href="…">`, also Atom and JSON Feed; RSS is
/// preferred over Atom over JSON Feed). A relative address is resolved
/// against the page `asked` for, as it always was: the feed's address is its
/// history's key. When the page `ended` elsewhere (redirects) or has a
/// `<base href>`, the address that gives comes second.
pub fn discover_feed(asked: &str, ended: &str, html: &str) -> Vec<String> {
    let links = named_feeds(html);
    let named = |base: &url::Url| {
        links
            .iter()
            .filter_map(|feed| Some((feed.rank, base.join(&feed.href).ok()?)))
            .filter(|(_, found)| {
                matches!(found.scheme(), "http" | "https")
                    && ![asked, ended].contains(&found.as_str())
            })
            .min_by_key(|(rank, _)| *rank)
            .map(|(_, found)| found.to_string())
    };
    let mut feeds: Vec<String> = [
        url::Url::parse(asked).ok(),
        crate::find_feed::base_of(ended, html),
    ]
    .iter()
    .flatten()
    .filter_map(named)
    .collect();
    feeds.dedup();
    feeds
}

/// The lists of entries that JSON answers have (`parse_api_x`).
const JSON_LISTS: [&str; 8] = [
    "items", "posts", "entries", "articles", "results", "children", "data", "response",
];

/// A well-formed RSS/Atom/RDF document, or a JSON answer whose list is
/// empty. Without entries it is an empty feed (e.g. a YouTube channel without
/// videos), not a web page.
pub fn is_feed_document(body: &Body) -> bool {
    let none = |list: &Value| list.as_array().is_some_and(Vec::is_empty);
    if let Some(json) = &body.json {
        return none(json) || JSON_LISTS.iter().any(|name| none(get(json, name)));
    }
    xml_doc(body)
        .and_then(|doc| {
            doc.as_object().map(|root| {
                root.keys()
                    .any(|k| matches!(k.as_str(), "rss" | "feed" | "rdf:RDF" | "RDF"))
            })
        })
        .unwrap_or(false)
}

/// `Settings.HtmlFallback`: `true` = any web page without a feed becomes
/// one entry (its title, description and image); a list = only URLs that
/// contain one of the texts. Off by default: a login wall, a parked domain
/// or an error page served with 200 used to become a post (feed review F10).
static HTML_FALLBACK: std::sync::RwLock<Option<Vec<String>>> = std::sync::RwLock::new(None);

pub fn set_html_fallback(root: &Value) {
    *HTML_FALLBACK
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = html_fallback_setting(root);
}

fn html_fallback_setting(root: &Value) -> Option<Vec<String>> {
    match js::get(js::get(root, "Settings"), "HtmlFallback") {
        Value::Bool(true) => Some(Vec::new()),
        Value::String(s) if !s.trim().is_empty() => Some(vec![s.trim().to_string()]),
        Value::Array(items) => Some(
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect::<Vec<_>>(),
        )
        .filter(|list| !list.is_empty()),
        _ => None,
    }
}

fn html_fallback_allows(setting: Option<&Vec<String>>, url: &str) -> bool {
    setting.is_some_and(|list| list.is_empty() || list.iter().any(|t| url.contains(t.as_str())))
}

pub fn html_fallback_for(url: &str) -> bool {
    let setting = HTML_FALLBACK
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    html_fallback_allows(setting.as_ref(), url)
}

pub fn parse_fallback(url: &str, body: &Body) -> Vec<Value> {
    if !html_fallback_for(url) {
        return Vec::new();
    }
    parse_html_page(url, body)
}

fn parse_html_page(url: &str, body: &Body) -> Vec<Value> {
    let now = std::cell::OnceCell::new();
    if html_too_deep(&body.text) {
        crate::warn!(
            "Fallback Parser",
            "{}: page nested too deep to parse",
            crate::diag::sanitize_url(url)
        );
        return Vec::new();
    }
    if body.json.is_some()
        || is_feed_document(body)
        || is_blocked_page(&body.text, 200, &serde_json::Map::new())
    {
        return Vec::new();
    }
    let Ok(base) = url::Url::parse(url) else {
        return Vec::new();
    };
    let doc = Html::parse_document(&body.text);
    let title = select_attr(&doc, r#"meta[property="og:title"]"#, "content")
        .or_else(|| select_attr(&doc, r#"meta[name="twitter:title"]"#, "content"))
        .or_else(|| {
            Some(js::trim(&select_text(&doc, "title", true)).to_string()).filter(|t| !t.is_empty())
        })
        .unwrap_or_else(|| "No title".into());
    let link = select_attr(&doc, r#"meta[property="og:url"]"#, "content")
        .or_else(|| select_attr(&doc, r#"meta[name="twitter:url"]"#, "content"))
        .unwrap_or_else(|| base.to_string());
    let description = select_attr(&doc, r#"meta[property="og:description"]"#, "content")
        .or_else(|| select_attr(&doc, r#"meta[name="description"]"#, "content"))
        .or_else(|| select_attr(&doc, r#"meta[name="twitter:description"]"#, "content"))
        .or_else(|| {
            Some(js::trim(&select_text(&doc, "article p", true)).to_string())
                .filter(|t| !t.is_empty())
        })
        .unwrap_or_else(|| "No description.".into());
    let mut image = select_attr(&doc, r#"meta[property="og:image"]"#, "content")
        .or_else(|| select_attr(&doc, r#"meta[name="twitter:image"]"#, "content"))
        .or_else(|| select_attr(&doc, r#"link[rel*="icon"]"#, "href"));
    if let Some(src) = image.as_ref().filter(|s| s.starts_with('/')) {
        image = Some(format!("{}{src}", base.origin().ascii_serialization()));
    }
    let author = select_attr(&doc, r#"meta[name="author"]"#, "content")
        .or_else(|| select_attr(&doc, r#"meta[property="article:author"]"#, "content"))
        .or_else(|| Some(select_text(&doc, "a[rel=author]", false)).filter(|t| !t.is_empty()));
    let date = select_attr(
        &doc,
        r#"meta[property="article:published_time"]"#,
        "content",
    )
    .or_else(|| select_attr(&doc, "time[datetime]", "datetime"));
    let description = js::trim(prefix16(&js::collapse_ws(&description), 500)).to_string();
    crate::info!(
        "Fallback Parser",
        "HTML fallback OK → {}",
        crate::diag::sanitize_url(url)
    );
    vec![entry(
        title,
        json!(link),
        description,
        date_or_now(&date.map_or(Value::Null, Value::String), &now),
        image.map_or(Value::Null, Value::String),
        author.map_or(Value::Null, Value::String),
        json!(link),
        json!([]),
    )]
}

// ---------------------------------------------------------- blocked page --

/// How the title, heading or whole text of a challenge or error page begins.
const INTERSTITIAL: &str = r"(?:(?:one|just) a?\s*moment(?:,? please)?|checking (?:your browser|if (?:the )?site connection is secure)|(?:please )?verify (?:that )?you are (?:a )?human|are you human|attention required|access denied|request blocked|(?:403\s*[-:|]?\s*)?forbidden|(?:404\s*[-:|]?\s*)?(?:page )?not found|(?:503\s*[-:|]?\s*)?service unavailable|(?:500\s*[-:|]?\s*)?internal server error|(?:502\s*[-:|]?\s*)?bad gateway|security (?:check|verification)|error 1020|making sure you(?:'|’)re not a bot|pardon our interruption|robot or human\?|(?:vercel )?security checkpoint|human verification|client challenge|request unsuccessful\.?(?:\s*incapsula incident id:?\s*[0-9a-z-]+)?)";

/// Whether a text begins like that; `Some(true)`: it says nothing else.
fn interstitial(text: &str) -> Option<bool> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let start = RE.get_or_init(|| {
        Regex::new(&format!(
            r"(?i)^{INTERSTITIAL}(?:[.!…\s]*(?:[|—-]\s*(?:cloudflare|security check))?$)?"
        ))
        .expect("static regex")
    });
    start.find(text).map(|found| found.end() == text.len())
}

/// The end of the tag that starts at `at`: past the first `>` outside quotes.
fn tag_end(bytes: &[u8], at: usize) -> usize {
    let mut quote = None;
    for (i, &b) in bytes.iter().enumerate().skip(at) {
        match (quote, b) {
            (None, b'>') => return i + 1,
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            _ => {}
        }
    }
    bytes.len()
}

/// The first `max` characters of the text after `at`, without tags and
/// comments.
fn text_after(html: &str, mut at: usize, max: usize) -> String {
    let mut text = String::new();
    while at < html.len() && text.len() < max {
        let next = html[at..].find('<').map_or(html.len(), |i| at + i);
        text.push_str(&html[at..next]);
        if next == html.len() {
            break;
        }
        at = match html[next..].strip_prefix("<!--") {
            Some(comment) => comment
                .find("-->")
                .map_or(html.len(), |end| next + 4 + end + 3),
            None => tag_end(html.as_bytes(), next),
        };
    }
    text
}

/// Whether a page is an ordinary one at first sight, so that it need not be
/// parsed: its body has more text than a challenge's, no title or heading
/// begins like one, and no tag names what challenges are made of. Never for
/// a page `page_is_blocked` finds; `false` only means a closer look.
/// (Parsing the first 256 KB of a page took 3 to 8 ms at every check.)
fn plainly_a_page(source: &str) -> bool {
    const NAMES: [&str; 5] = [
        "cdn-cgi",
        "_Incapsula_Resource",
        "challenge-form",
        "challenge-running",
        "anubis_challenge",
    ];
    // The last `<body`: a script in the head may name it too.
    let Some(body) = source.rfind("<body").or_else(|| source.rfind("<BODY")) else {
        return false;
    };
    // Characters that are certainly text of the body, up to the 240 that no
    // challenge page has (whitespace and entities are not counted).
    let bytes = source.as_bytes();
    let (mut at, mut count) = (tag_end(bytes, body), 0);
    while at < bytes.len() && count <= 240 {
        match bytes[at] {
            b'<' if source[at..].starts_with("<!--") => {
                at = source[at..].find("-->").map_or(bytes.len(), |i| at + i + 3);
            }
            b'<' if bytes
                .get(at + 1..at + 9)
                .is_some_and(|t| t.eq_ignore_ascii_case(b"template")) =>
            {
                return false;
            }
            b'<' => at = tag_end(bytes, at),
            b'&' => {
                at += 1 + bytes[at + 1..]
                    .iter()
                    .position(|b| !(b.is_ascii_alphanumeric() || *b == b'#'))
                    .unwrap_or(0);
                at += usize::from(bytes.get(at) == Some(&b';'));
            }
            b => {
                count +=
                    usize::from(b.is_ascii_graphic() || matches!(b, 0xD0..=0xD9 | 0xE4..=0xED));
                at += 1;
            }
        }
    }
    if count <= 240 {
        return false;
    }
    // Within a tag: a `<` is the nearest of these before it.
    let is_named = |name: &&str| {
        let mut from = 0;
        memchr::memmem::find_iter(bytes, name.as_bytes()).any(|at| {
            let before = &bytes[std::mem::replace(&mut from, at)..at];
            let open = before.iter().rposition(|b| matches!(b, b'<' | b'>'));
            open.is_some_and(|open| {
                before[open] == b'<' && before.get(open + 1).is_some_and(u8::is_ascii_alphabetic)
            })
        })
    };
    if NAMES.iter().any(is_named) {
        return false;
    }
    !crate::tag::tags(source, &["title", "h1"]).any(|tag| {
        let text = text_after(source, tag.end, 400);
        let text = js::collapse_ws(&crate::text::decode_entities(&text));
        interstitial(js::trim(&text)).is_some()
    })
}

/// Whether a document (without a byte order mark or leading space) has an
/// RSS, Atom or RDF root.
pub(crate) fn starts_as_feed(source: &str) -> bool {
    // A prolog may carry comments and a stylesheet (Steam store RSS, World of
    // Tanks).
    let mut rest = source;
    loop {
        let Some(tag) = rest.strip_prefix('<') else {
            return false;
        };
        let end = match tag.as_bytes().first() {
            Some(b'?') => tag.find('>').map(|at| at + 1),
            Some(b'!') if tag.starts_with("!--") => {
                tag[3..].find("-->").map(|at| 3 + at + "-->".len())
            }
            Some(b'!')
                if tag
                    .get(..8)
                    .is_some_and(|t| t.eq_ignore_ascii_case("!doctype")) =>
            {
                tag.find('>').map(|at| at + 1)
            }
            _ => {
                let end = tag
                    .find(|c: char| !(c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | ':')));
                let name = &tag[..end.unwrap_or(tag.len())];
                let name = name.split_once(':').map_or(name, |(_, name)| name);
                return ["rss", "feed", "RDF"]
                    .iter()
                    .any(|root| name.eq_ignore_ascii_case(root));
            }
        };
        let Some(end) = end else { return false };
        rest = tag[end..].trim_start();
    }
}

/// Challenge/error document detection (never scans entry prose).
pub fn is_blocked_page(body: &str, status: u16, headers: &serde_json::Map<String, Value>) -> bool {
    if status >= 400 {
        return true;
    }
    let source = js::trim(body.trim_start_matches('\u{feff}'));
    // A feed document is never a challenge page, even when the headers of a
    // solved request still carry `cf-mitigated: challenge`.
    if source.starts_with('{') || source.starts_with('[') || starts_as_feed(source) {
        return false;
    }
    // Cloudflare, Amazon's firewall and SiteGround say so.
    if headers.iter().any(|(k, v)| {
        ["cf-mitigated", "x-amzn-waf-action", "sg-captcha"]
            .iter()
            .any(|name| k.eq_ignore_ascii_case(name))
            && ["challenge", "captcha"]
                .iter()
                .any(|said| js::to_string(v).eq_ignore_ascii_case(said))
    }) {
        return true;
    }
    let is_page = || {
        const NAMES: [&str; 6] = ["html", "head", "title", "body", "h1", "form"];
        source
            .get(..9)
            .is_some_and(|start| start.eq_ignore_ascii_case("<!doctype"))
            || crate::tag::tags(source, &NAMES).next().is_some()
    };
    if !is_page() {
        return interstitial(source) == Some(true);
    }
    // "202 Accepted" with a page: the check of a firewall, in any language
    // (JDM Shield: "Weryfikacja bezpieczeństwa"). A page itself has 200.
    if status == 202 {
        return true;
    }
    // A challenge page is small; only its start is looked at.
    let source = html_head(source);
    !plainly_a_page(source) && page_is_blocked(source)
}

/// `is_blocked_page` for a web page: its title, heading and short text, and
/// the elements challenges are made of.
pub(crate) fn page_is_blocked(source: &str) -> bool {
    // Never a page nested deep enough to stall the parser.
    if html_too_deep(source) {
        return false;
    }
    let doc = Html::parse_document(source);
    let mut labels = vec![
        select_text(&doc, "head title", true),
        select_text(&doc, "body h1", true),
    ];
    let body_text = js::trim(&js::collapse_ws(&select_text(&doc, "body", false))).to_string();
    if js::len16(&body_text) <= 240 {
        labels.push(body_text);
    }
    if labels
        .iter()
        .any(|label| interstitial(js::trim(&js::collapse_ws(label))) == Some(true))
    {
        return true;
    }
    // Cloudflare, Incapsula (Imperva) and Anubis challenges. Incapsula also
    // puts its script (`/_Incapsula_Resource?SWJIYLWA=…`) on ordinary pages:
    // only its block page frames the resource.
    Selector::parse("script[src*='/cdn-cgi/challenge-platform/'], form#challenge-form, form[action*='/cdn-cgi/'], #cf-challenge-running, #challenge-running, iframe[src*='/_Incapsula_Resource'], script#anubis_challenge")
        .map(|s| doc.select(&s).next().is_some())
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 15 MB of `{"id":"a"},` were 1.4 million entries and 3.6 GB.
    #[test]
    fn a_feed_is_read_up_to_a_limit() {
        let url = "https://a.example/feed";
        let n = MOST_ENTRIES + 7;
        let all = |one: fn(usize) -> String| (0..n).map(one).collect::<String>();
        let items =
            all(|i| format!("<item><title>T{i}</title><link>https://a.example/{i}</link></item>"));
        let entries = all(|i| format!("<entry><id>{i}</id><title>T{i}</title></entry>"));
        let json = all(|i| format!(r#"{{"id":"{i}","title":"T{i}"}},"#));
        let json = json.trim_end_matches(',');
        for (parser, text) in [
            (
                parse_xml as Parser,
                format!("<rss><channel>{items}</channel></rss>"),
            ),
            (parse_rss, format!("<rss><channel>{items}<open></rss>")),
            (parse_atom, format!("<feed>{entries}</feed>")),
            (parse_json, format!(r#"{{"version":"1","items":[{json}]}}"#)),
            (parse_json, format!(r#"{{"posts":[{json}]}}"#)),
        ] {
            let read = parser(url, &Body::new(text));
            assert_eq!(read.len(), MOST_ENTRIES);
            let title = |i: usize| read[i]["title"].as_str().unwrap().to_string();
            assert_eq!([title(0), title(4_999)], ["T0", "T4999"]);
            // The seven in the middle are left out.
            assert_eq!([title(5_000), title(9_999)], ["T5007", "T10006"]);
        }
        let parts = 100 * MOST_ENTRIES;
        let wide = |n: usize| format!("<rss>{}</rss>", "<a/>".repeat(n));
        assert!(xmltree::parse(&wide(parts - 1)).is_ok());
        assert!(xmltree::parse(&wide(parts)).is_err());
        let list = |n: usize| format!("[{}0]", "0,".repeat(n));
        assert!(Body::new(list(parts)).json.is_some());
        assert!(Body::new(list(parts + 1)).json.is_none());
    }

    #[test]
    fn roots_of_feeds() {
        for feed in [
            "<rss version=\"2.0\">",
            "<RSS>",
            "<feed xmlns='x'>",
            "<rdf:RDF\nxmlns:rdf='x'>",
            "<?xml version='1.0'?>\n<?xml-stylesheet href='x'?><!-- a > b --><!DOCTYPE rss><atom:feed>",
        ] {
            assert!(starts_as_feed(feed), "{feed}");
        }
        for other in [
            "",
            "<",
            " <rss>",
            "rss",
            "<rssfeed>",
            "<html><rss>",
            "<!-- <rss>",
            "<?xml <rss>",
            "<!DOCTYPE html><html>",
            "<żółw><rss>",
            "<urlset>",
        ] {
            assert!(!starts_as_feed(other), "{other}");
        }
    }

    #[test]
    fn beginnings_of_challenges() {
        for (text, expected) in [
            ("Just a moment...", Some(true)),
            ("Access denied | Cloudflare", Some(true)),
            ("404 - Page not found!", Some(true)),
            (
                "Request unsuccessful. Incapsula incident ID: 443-12",
                Some(true),
            ),
            ("Access denied: what to do about it", Some(false)),
            ("Forbidden Lands", Some(false)),
            ("One day", None),
        ] {
            assert_eq!(interstitial(text), expected, "{text}");
        }
        // What challenges are made of counts within a tag, not in a text; a
        // page full of such words is read once.
        let text = "Long enough to be a page of its own. ".repeat(12);
        let page = |more: &str| {
            format!("<html><title>News</title><body>{more}<p>{text}</p></body></html>")
        };
        assert!(plainly_a_page(&page("<p>/cdn-cgi/ is a folder")));
        assert!(!plainly_a_page(&page(
            "<script src='/cdn-cgi/challenge-platform/x'></script>"
        )));
        let start = std::time::Instant::now();
        assert!(plainly_a_page(&page(&"cdn-cgi ".repeat(30_000))));
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn lines_that_only_lead_back_go() {
        let link = "https://site.example/2026/12/czy-ai-cos-ukrywa/";
        let title = "Czy AI coś przed nami ukrywa? [Aktualizacja]";
        let clean =
            |text: &str| without_home_lines(text, link, "https://site.example/?p=12", title);
        let named = format!("[Czy AI coś przed nami ukrywa? Aktualizacja]({link})");
        for last in [
            format!("Artykuł {named} pochodzi z serwisu [Site](https://site.example)."),
            format!("The post {named} first appeared on [Site](https://www.site.example/)."),
            format!(
                "Jeśli artykuł {named} nie wygląda prawidłowo w Twoim czytniku RSS, to zobacz go na [Site](https://site.example/)."
            ),
            format!(
                "Informacja {named} została opublikowana przez https://site.example/ 22 grudnia 2026."
            ),
            format!("[Read full article]({link}?utm_source=rss)\n[Comments]({link}#comments)"),
            format!("Pełna wersja strony {link}"),
            "Wpis pochodzi ze strony [site.example](https://site.example/)".to_string(),
            "[Read more](https://site.example/?p=12)".to_string(),
        ] {
            assert_eq!(clean(&format!("Tekst.\n{last}")), "Tekst.", "{last}");
        }
        // The last sentence of a line (Colossal).
        let ask = "Become a [Member](https://site.example/members) today for $7 per month.";
        for (last, kept) in [
            (
                format!(
                    "{ask} The article {named} appeared first on [Site](https://site.example)."
                ),
                ask.to_string(),
            ),
            (
                format!(
                    "{ask} O tym jest {named}, a o reszcie [gdzie indziej](https://other.example)."
                ),
                String::new(),
            ),
        ] {
            let kept = if kept.is_empty() { &last } else { &kept };
            assert_eq!(clean(&format!("Tekst.\n{last}")), format!("Tekst.\n{kept}"));
        }
        for first in [
            link.to_string(),
            format!("[Site](https://site.example)\n**{named}**"),
        ] {
            assert_eq!(
                clean(&format!("{first}\n\nTekst.\nWięcej.")),
                "Tekst.\nWięcej.",
                "{first}"
            );
        }
        for kept in [
            // Leads elsewhere, or says more than where it is.
            "Tekst.\nŹródło: [PAP](https://pap.example/1)".to_string(),
            format!(
                "Tekst.\nPobierz ze [strony gry]({link}) albo z [GitHuba](https://github.com/x/y)"
            ),
            "Tekst.\nPobierz program z [naszej strony](https://site.example/)".to_string(),
            "Tekst.\n[Kategoria: nauka](https://site.example/nauka/)".to_string(),
            // A table of contents, a quote.
            format!("• [Wstęp]({link}#wstep)\n• [Koniec]({link}#koniec)"),
            format!("Tekst.\n> [Cytat]({link})"),
            // The only line, a teaser inside the link.
            format!(
                "[Dwa zdania zapowiedzi, które feed w całości podlinkował do wpisu, a tytuł mówi co innego.]({link})"
            ),
            format!("Wersja [2.1]({link}) naprawia zapis gry"),
        ] {
            assert_eq!(clean(&kept), kept);
        }
        // Only the title again, or "Read more" and nothing else: no text.
        assert_eq!(clean(&named), "");
        assert_eq!(clean(&format!("[Read more]({link})")), "");
        // The blog in a folder of the site; no address to compare with.
        assert_eq!(
            without_home_lines(
                "Text.\nMore on [Site blog](https://site.example/blog/)",
                "https://site.example/blog/2026/a",
                "",
                "A title"
            ),
            "Text."
        );
        assert_eq!(
            without_home_lines("https://a.example/", "", "guid 1", "T"),
            "https://a.example/"
        );
    }

    #[test]
    fn cut_marks_and_tag_lines_at_the_end() {
        let link = "https://site.example/2026/post?utm_source=rss";
        for (text, expected) in [
            ("First words […]", "First words…"),
            (r"First words \[...\]", "First words…"),
            ("A sentence. [...]", "A sentence. …"),
            ("First words...", "First words…"),
            (
                "It bends. [...] [Czytaj całość »](https://site.example/2026/post)",
                "It bends. …",
            ),
            (
                "It bends. [Read on](https://site.example/2026/post)",
                "It bends.",
            ),
        ] {
            assert_eq!(without_cut_mark(text, link), expected, "{text}");
        }
        for text in [
            // The sentence goes on in the link, or it leads elsewhere.
            "You will find it [here](https://site.example/2026/post)",
            "It bends. [Source](https://other.example/)",
            "First line\n…",
            "…",
        ] {
            assert_eq!(without_cut_mark(text, link), text);
        }
        for line in [
            "Tags: [music](https://site.example/tag/music) · [TV](https://site.example/tag/TV)",
            "[ai](https://www.site.example/tags/ai)[llms](https://www.site.example/tags/llms)",
            "Filed under [Linux](https://site.example/category/linux/)",
        ] {
            assert!(is_tag_line(line, link), "{line}");
        }
        for line in [
            "Tags: music, TV",
            "All about [music](https://site.example/tag/music) in the last ten years",
            "[music](https://other.example/tag/music)",
            "• [music](https://site.example/tag/music)",
            "[Another post](https://site.example/2026/other)",
        ] {
            assert!(!is_tag_line(line, link), "{line}");
        }
    }

    #[test]
    fn first_lines_that_are_the_date_go() {
        let iso = "2026-12-22T21:32:06.000Z";
        for text in [
            "Dec 22, 2026\nTekst.\nWięcej.",
            "**22 grudnia 2026**\n\nTekst.\nWięcej.",
            "• December 22, 2026\n• 05:32 PM\nTekst.\nWięcej.",
            "22.12.2026, 22:32\nTekst.\nWięcej.",
            "\n23 December 2026\nTekst.\nWięcej.",
        ] {
            assert_eq!(without_dateline(text, iso), "Tekst.\nWięcej.", "{text}");
        }
        for text in [
            // Another day, more than a date, the only line, a time first.
            "Dec 12, 2026\nTekst.",
            "22 grudnia 2026 wyszła wersja 2.\nTekst.",
            "Dec 22, 2026",
            "21:32\nTekst.",
            "2026\nTekst.",
        ] {
            assert_eq!(without_dateline(text, iso), text);
        }
        assert_eq!(
            without_dateline("Dec 22, 2026\nTekst.", ""),
            "Dec 22, 2026\nTekst."
        );
    }

    #[test]
    fn a_wrapped_commit_message_is_paragraphs() {
        let feed = "<feed xmlns=\"http://www.w3.org/2005/Atom\"><title>Recent Commits</title><entry>\
            <id>tag:github.com,2008:Grit::Commit/228a53d</id>\
            <link type=\"text/html\" rel=\"alternate\" href=\"https://github.com/a/b/commit/228a53d\"/>\
            <title>Diagnostics: a page and the feed it leads to are one row</title>\
            <updated>2026-12-23T16:07:15Z</updated>\
            <content type=\"html\">&lt;pre style='white-space:pre-wrap;width:81ex'&gt;\
            Diagnostics: a page and the feed it leads to are one row\n\n\
            Since pages lead to their feeds, the report had two rows for such an address:\n\
            the page with its downloads, the feed with the age of its entries. And each of\n\
            Epic&amp;#39;s announced games counted as an entry from the future at every check.\n\n\
            - one row\n- no more\n\nSigned-off-by: Dev &amp;lt;dev@x.com&amp;gt;&lt;/pre&gt;</content>\
            </entry></feed>";
        let url = "https://github.com/a/b/commits/main.atom";
        let entries = finish(url, parse_atom(url, &Body::new(feed.to_string())));
        assert_eq!(
            entries[0]["contentText"],
            "Since pages lead to their feeds, the report had two rows for such an address: the page \
             with its downloads, the feed with the age of its entries. And each of Epic's announced \
             games counted as an entry from the future at every check.\n• one row\n• no more"
        );
    }

    #[test]
    fn what_hacker_news_says_is_one_line() {
        let page = "https://news.ycombinator.com/item?id=51013474";
        let entry = |link: &str| {
            let entry =
                json!({ "link": link, "guid": page, "title": "Blood – Programming Language" });
            entry.as_object().unwrap().clone()
        };
        let tail = format!("Comments URL: {page}\nPoints: 254\n\\# Comments: 122");
        let link = entry("https://github.com/anomalyco/blood");
        let line = format!("▲ 254 · [💬 122]({page})");
        let text = format!("Article URL: https://github.com/anomalyco/blood\n{tail}");
        assert_eq!(without_edges(&text, &link), line);
        // Again, and with an article after it.
        assert_eq!(without_edges(&line, &link), line);
        let long = format!("{line}\nA language.");
        assert_eq!(without_edges(&long, &link), long);
        let question = entry(page);
        assert_eq!(
            without_edges(&format!("How do you do it?\n{tail}"), &question),
            "▲ 254 · 💬 122\nHow do you do it?"
        );
    }

    #[test]
    fn first_lines_that_say_what_a_post_shows_below() {
        let entry = json!({
            "author": "Jane Doe", "isoDate": "2026-12-22T18:30:00.000Z",
            "link": "https://news.example/2026/12/moon", "title": "To the Moon and back again",
        });
        let kept = |text: &str| without_byline(text, entry.as_object().unwrap());
        for line in [
            "3 min read",
            "**3 min read**",
            "By Jane Doe",
            "By [Jane Doe](https://news.example/author/jane) · 3 min read",
            "Published on 22 December 2026, 5320 words, 20 minutes to read",
            "Jane Doe | 22 December 2026\n\nCzas czytania: 5 minut",
        ] {
            assert_eq!(
                kept(&format!("{line}\nText.\nMore.")),
                "Text.\nMore.",
                "{line}"
            );
        }
        // A text that says nothing else (naukawpolsce.pl).
        assert_eq!(kept("3 minuty"), "");
        for text in [
            "By John Smith\nText.",
            "20 December 2026\nText.",
            "Winter Update – 22 December 2026\nText.",
            "5 Minutes With Jane Doe\nText.",
            "By Jane Doe, who was there.\nText.",
            "Text.\n3 min read",
        ] {
            assert_eq!(kept(text), text);
        }
    }

    /// A long commit title is cut in GitHub's feed, and whole in the message.
    /// Hacker News writes `<p>` between paragraphs and never closes one.
    #[test]
    fn what_is_html_in_a_text() {
        for (text, html) in [
            ("One.<p>Two &amp; three.<p>Four.", true),
            ("One.<br>Two.<br/>Three.", true),
            ("<p>One.</p>", true),
            ("Use <p> for a paragraph.", false),
            ("A new movie<p>Have fun!", true),
            ("Vec<T> and Option<T> & <b>", false),
            ("I use https:&#x2F;&#x2F;a.example&#x2F; now", true),
            ("ML-DSA&apos;s decompose, Nest &amp; Google", true),
            ("Tom &amp; Jerry & others", false),
            ("a && b || &c;", false),
            ("https://a.example/?a=1&copy=2", false),
            ("", true),
        ] {
            assert_eq!(as_markup(text.to_string()) == text, html, "{text}");
        }
    }

    #[test]
    fn a_commit_has_its_whole_title() {
        let message = "New games of a studio, new add-ons of a game, the big announcements on\nSteam_x\n\nThe store has no feed for what a studio announces, for the add-ons of a\ngame.\n\nCo-Authored-By: A &lt;a@b.c&gt;";
        let message = message.replacen("on\nSteam_x", "on Steam_x", 1);
        let entry = |title: &str, link: &str| {
            format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><id>tag:github.com,2008:1</id><link type="text/html" rel="alternate" href="{link}"/><title>{title}</title><updated>2026-12-24T00:49:05Z</updated><content type="html">&lt;pre style='white-space:pre-wrap;width:81ex'&gt;{message}&lt;/pre&gt;</content></entry></feed>"#
            )
        };
        let read = |title: &str, link: &str| {
            let url = "https://github.com/yhymid/XFeeder/commits/Beta.atom";
            let entry = entry(title, link);
            finish(url, parse_atom(url, &Body::new(entry))).remove(0)
        };
        let commit = "https://github.com/yhymid/XFeeder/commit/715f33";
        let cut = "New games of a studio, new add-ons of a game, the big announcements o…";
        let whole =
            "New games of a studio, new add-ons of a game, the big announcements on Steam_x";
        let entry = read(cut, commit);
        assert_eq!(entry["title"], whole);
        let text = "The store has no feed for what a studio announces, for the add-ons of a game.";
        assert_eq!(entry["contentText"], text);
        assert_eq!(crate::text::entry_identity(&entry, false), commit);
        // Another title, and what is no commit.
        assert_eq!(read("Something else…", commit)["title"], "Something else…");
        assert_eq!(read(cut, "https://github.com/a/b/releases/1")["title"], cut);
    }

    /// The heading of a post is its title: the text need not begin with it.
    #[test]
    fn a_text_does_not_begin_with_its_title() {
        let kept = |title: &str, text: &str| {
            let entry = json!({ "title": title, "link": "https://news.example/1",
                "author": "Jane Doe", "isoDate": "2026-08-06T00:00:00.000Z" });
            without_edges(text, entry.as_object().unwrap())
        };
        for (title, text, rest) in [
            (
                "Mesa 26.3.3 is released",
                "Mesa 26.3.3 is released. This is a bug fix release.",
                "This is a bug fix release.",
            ),
            (
                "WARDOGS | Minor Patch 0.32",
                "**WARDOGS Minor Patch 0.32**\n**Maintenance**\nOn Monday.",
                "**Maintenance**\nOn Monday.",
            ),
            (
                "Zig's Io.Threaded is Neat",
                "**Zig’s Io.Threaded is Neat**\nAug 6, 2026\nIt is one of them.",
                "It is one of them.",
            ),
            (
                "Gemini Helium (gemini-helium) generally available",
                "**Gemini Helium (`gemini-helium`) generally available**: Released on both.",
                "Released on both.",
            ),
            (
                "SGI releases its GLX source code",
                "SGI releases its GLX source code.",
                "",
            ),
        ] {
            assert_eq!(kept(title, text), rest, "{title}");
        }
        for (title, text) in [
            // The sentence goes on.
            ("Rust Glancer", "Rust Glancer, a server for Rust, is cool."),
            ("Composer 2.5", "Composer 2.5 is now available."),
            (
                "Introducing ChatGPT agent",
                "Introducing ChatGPT agent: it thinks and acts.",
            ),
            (
                "Mesa 26.3 is released",
                "Mesa 26.3 is released/tagged today.",
            ),
            // A short title is a word of the text.
            ("Update", "Update.\nMore."),
            // Half of a mark would stay.
            (
                "Mesa 26.3.3 is released",
                "**Mesa 26.3.3 is released. A bug fix** release.",
            ),
            (
                "Mesa 26.3.3 is released",
                "> Mesa 26.3.3 is released.\nSays Jane.",
            ),
            // The heading takes over a link (`deliver::linked_title`).
            (
                "Mesa 20.0.8 is released",
                "[Mesa 20.0.8](https://docs.example/20.0.8.html) is released. A bug fix.",
            ),
        ] {
            assert_eq!(kept(title, text), text);
        }
    }

    #[test]
    fn a_post_keeps_its_text_when_the_footer_goes() {
        let feed = r#"<rss version="2.0"><channel><item><title>Nowa wersja programu</title><link>https://site.example/nowa/</link><guid>https://site.example/?p=1</guid><description>&lt;p&gt;&lt;a href="https://site.example/nowa/"&gt;&lt;img src="https://site.example/a.jpg"&gt;&lt;/a&gt;Opis zmian.&lt;/p&gt;&lt;p&gt;Artyku&#322; &lt;a href="https://site.example/nowa/"&gt;Nowa wersja programu&lt;/a&gt; pochodzi z serwisu &lt;a href="https://site.example"&gt;Site&lt;/a&gt;.&lt;/p&gt;</description></item></channel></rss>"#;
        let items = finish(
            "https://site.example/feed/",
            parse_xml("https://site.example/feed/", &Body::new(feed.into())),
        );
        assert_eq!(items[0]["contentText"], "Opis zmian.");
        // The snippet is what entries without a link are known by: as it was.
        assert_eq!(
            items[0]["contentSnippet"],
            "Opis zmian.\nArtykuł Nowa wersja programu pochodzi z serwisu Site."
        );
        assert_eq!(items[0]["enclosure"], "https://site.example/a.jpg");
    }

    #[test]
    fn drupal_puts_no_byline_into_the_text() {
        let feed = r#"<rss version="2.0"><channel><item><title>Phanteks EX6 Review</title><link>https://site.example/ex6</link><guid isPermaLink="false">12 at https://site.example</guid><description>&lt;span property="schema:name" class="field field--name-title field--type-string field--label-hidden"&gt;Phanteks EX6 Review&lt;/span&gt;&lt;span class="field field--name-uid field--type-entity-reference field--label-hidden"&gt;&lt;span lang about="https://site.example/user/7" typeof="schema:Person"&gt;jimmy&lt;/span&gt;&lt;/span&gt;
&lt;span class="field field--name-created field--type-created field--label-hidden"&gt;&lt;time datetime="2026-12-15T16:17:00-05:00"&gt;December 15, 2026&lt;/time&gt;
&lt;/span&gt;&lt;p&gt;We ran a lot of tests.&lt;/p&gt;</description></item></channel></rss>"#;
        let items = parse_xml("https://site.example/rss.xml", &Body::new(feed.into()));
        assert_eq!(items[0]["contentText"], "We ran a lot of tests.");
        assert_eq!(items[0]["contentSnippet"], "We ran a lot of tests.");
    }

    #[test]
    fn atom_text_that_is_markup_is_read_as_such() {
        let entry = |summary: &str| {
            let feed = format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>T</title><id>https://a.example/1</id><link href="https://a.example/1"/><summary>{summary}</summary></entry></feed>"#
            );
            parse_atom("https://a.example/atom.xml", &Body::new(feed)).remove(0)
        };
        let html = entry(
            r#"<![CDATA[Our most popular work.<br><br><a href="https://a.example/1"><img src="https://a.example/i.png"/></a>]]>"#,
        );
        assert_eq!(html["contentText"], "Our most popular work.");
        assert_eq!(html["enclosure"], "https://a.example/i.png");
        // Prose about markup and generics stays text.
        for (text, shown) in [
            ("Vec&lt;String&gt; and 5 &lt; 6", "Vec<String> and 5 < 6"),
            ("Use &lt;br&gt; sparingly", "Use <br> sparingly"),
        ] {
            assert_eq!(entry(text)["contentSnippet"], shown);
        }
    }

    #[test]
    fn a_relative_picture_is_looked_for_at_the_post_first() {
        let item = |image: &str| {
            let feed = format!(
                r#"<rss version="2.0"><channel><item><title>T</title><link>https://site.example/26/12/post</link><description>&lt;img src="{image}"&gt; Text.</description></item></channel></rss>"#
            );
            let url = "https://feeds.example/main";
            finish(url, parse_xml(url, &Body::new(feed))).remove(0)
        };
        let guess = item("/images/a.jpg");
        assert_eq!(guess["enclosure"], "https://site.example/images/a.jpg");
        assert_eq!(guess["imageFallback"], "https://feeds.example/images/a.jpg");
        assert_eq!(guess["imageFallbackCheck"], true);
        let sure = item("https://cdn.example/a.jpg");
        assert_eq!(sure["enclosure"], "https://cdn.example/a.jpg");
        assert!(sure.get("imageFallback").is_none());
    }

    #[test]
    fn a_firewall_check_is_no_page() {
        let none = serde_json::Map::new();
        let page = "<!DOCTYPE html><html lang=\"pl\"><head><title>Weryfikacja bezpiecze\u{144}stwa · JDM Shield</title></head><body>Sprawdzamy Twoje po\u{142}\u{105}czenie, to potrwa kilka sekund. Ten proces jest automatyczny.</body></html>";
        assert!(is_blocked_page(page, 202, &none));
        assert!(!is_blocked_page(page, 200, &none));
        assert!(!is_blocked_page("<rss version=\"2.0\"></rss>", 202, &none));
        let says = |name: &str, value: &str| {
            let mut headers = serde_json::Map::new();
            headers.insert(name.into(), json!(value));
            is_blocked_page(page, 200, &headers)
        };
        assert!(says("x-amzn-waf-action", "challenge"));
        assert!(says("sg-captcha", "challenge"));
        assert!(!says("x-cache", "challenge"));
    }

    /// RUSTSEC-2026-0650: before serde_json 1.0.157 a body with nested
    /// `"$serde_json::private::RawValue"` texts was parsed layer by layer past
    /// the depth limit, until the stack ran out and the worker was gone.
    #[test]
    fn nested_raw_values_do_not_exhaust_the_stack() {
        let mut nested = "1".to_string();
        for _ in 0..400 {
            let text = format!("{}{nested}{}", "[".repeat(120), "]".repeat(120))
                .replace('\\', "\\u005c")
                .replace('"', "\\u0022");
            nested = format!(r#"{{"$serde_json::private::RawValue":"{text}"}}"#);
        }
        let body = Body::new(nested);
        assert!(parse_json("https://a.example/feed.json", &body).is_empty());
    }

    #[test]
    fn mention_lists_are_shortened_as_by_the_old_pattern() {
        let old = Regex::new(r"\[(@(?:[\w.-]|\\_)+)\]\([^)\s]+\)").unwrap();
        let old_short = |line: &str| -> String {
            let names: Vec<&str> = old
                .captures_iter(line)
                .map(|c| c.get(1).map_or("", |m| m.as_str()))
                .collect();
            let rest = old.replace_all(line, "");
            let only = rest
                .chars()
                .all(|c| c.is_whitespace() || matches!(c, ',' | '·' | '•' | '-' | '&'));
            if names.len() <= 12 || !only {
                return line.to_string();
            }
            format!("{} … and {} more", names[..12].join(" "), names.len() - 12)
        };
        let links = [
            "[@ann](https://x/a)",
            "[@b-o.b](https://x/b)",
            "[@c\\_d](https://x/c)",
            "[@é1](https://x/e)",
            "[@e\u{301}](https://x/m)",
            "[@a b](https://x/s)",
            "[@a\\b](https://x/k)",
            "[@](https://x/n)",
            "[@x](https://x/ y)",
            "[@x](https://x/))",
            "[@[x](https://x/z)",
            "[@x]](https://x/q)",
            "[@٣](https://x/d)",
            "[@ⅻ](https://x/r)",
        ];
        let mut seed: u64 = 0x7777_1234_abcd_0042;
        let mut next = move || {
            seed ^= seed >> 12;
            seed ^= seed << 25;
            seed ^= seed >> 27;
            seed.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        let seps = [" ", ", ", " · ", " & ", "-", "", " x ", "\t"];
        let mut shortened = 0;
        for _ in 0..20_000 {
            // Half the lines only valid links and separators.
            let clean = next().is_multiple_of(2);
            let mut line = String::new();
            for _ in 0..(next() % 24) {
                let (links, seps) = if clean {
                    (&links[..4], &seps[..6])
                } else {
                    (&links[..], &seps[..])
                };
                line.push_str(links[(next() % links.len() as u64) as usize]);
                line.push_str(seps[(next() % seps.len() as u64) as usize]);
            }
            let old = old_short(&line);
            assert_eq!(old, short_mentions(&line), "{line:?}");
            shortened += usize::from(old != line);
        }
        assert!(shortened > 1_000, "{shortened}");
    }

    #[test]
    fn wordpress_trailers_as_the_bounded_pattern_found_them() {
        let old =
            Regex::new(r"(?im)^\*?The post .{1,400} appeared first on .{1,400}\.?\*?$").unwrap();
        let new = Regex::new(r"(?im)^\*?The post .+ appeared first on .+$").unwrap();
        let pieces = [
            "The post ",
            "the POST ",
            "*The post ",
            "**The post ",
            " appeared first on ",
            " APPEARED FIRST ON ",
            " appeared firſt on ",
            "\n",
            ".",
            "*",
            ".*",
            "*.",
            "x",
            "é",
            " ",
            "\r",
            "The post {} appeared first on {}",
            "\nThe post {} appeared first on {}.\n",
            "*The post {} appeared first on {} appeared first on {}.*",
        ];
        let mut seed = 0x0123_4567_89ab_cdef;
        let mut removed = 0;
        for _ in 0..20_000 {
            let text = crate::text::tests::random_text(&mut seed, &pieces, &[398, 400, 402]);
            let before = old.replace_all(&text, "").into_owned();
            let after = crate::text::replace_matches(&new, &text, |line| {
                wordpress_trailer(line).then(String::new)
            })
            .into_owned();
            assert_eq!(before, after, "{text:?}");
            removed += usize::from(before != text);
        }
        assert!(removed > 500, "{removed}");
    }

    #[test]
    fn undated_entries_of_one_feed_share_the_check_time() {
        // Two undated posts that share link and guid: the last in the feed
        // keeps the plain identity on every run (their "now" dates used to
        // differ by a millisecond now and then, and the holder flipped).
        let mut items = Vec::new();
        for _ in 0..3 {
            for title in ["Two", "One"] {
                items.push(format!(
                    "<item><title>{title}</title><link>https://a/x</link><guid>g</guid></item>"
                ));
            }
        }
        let xml = format!("<rss><channel>{}</channel></rss>", items.concat());
        for _ in 0..50 {
            let parsed = finish(
                "https://a/feed",
                parse_xml("https://a/feed", &Body::new(xml.clone())),
            );
            let dates: Vec<&Value> = parsed.iter().map(|i| &i["isoDate"]).collect();
            assert!(dates.iter().all(|d| *d == dates[0]), "{dates:?}");
            let plain: Vec<&str> = parsed
                .iter()
                .filter(|i| i.get("identityKey").is_none())
                .map(|i| i["title"].as_str().unwrap())
                .collect();
            assert_eq!(plain, ["One", "One", "One"]);
        }
    }

    #[test]
    fn sitemaps_as_feeds() {
        // x.ai's sitemap (18.12.2026): no news extension, lastmod in UTC,
        // not in date order, pages without lastmod.
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">
<url><loc>https://spacexsi.com/news</loc><changefreq>daily</changefreq><priority>1</priority></url>
<url><loc>https://spacexsi.com/news/grok-4-7</loc><lastmod>2026-09-21T00:00:00.000Z</lastmod><changefreq>never</changefreq><priority>0.8</priority></url>
<url><loc>https://spacexsi.com/news/partnernetworkannouncement</loc><lastmod>2026-10-22T00:00:00.000Z</lastmod><changefreq>never</changefreq><priority>0.8</priority></url>
</urlset>"#;
        let items = parse_sitemap("https://x.ai/sitemap.xml", &Body::new(xml.to_string()));
        let titles: Vec<&str> = items.iter().map(|i| i["title"].as_str().unwrap()).collect();
        assert_eq!(titles, ["Partnernetworkannouncement", "Grok 4.7", "News"]);
        assert_eq!(items[0]["titleFrom"], "address");
        assert_eq!(items[1]["link"], "https://spacexsi.com/news/grok-4-7");
        assert_eq!(items[1]["isoDate"], "2026-09-21T00:00:00.000Z");
        assert_eq!(items[2]["isoDate"], Value::Null);
        // A Google News sitemap gives the title, date and image.
        let news = r#"<?xml version="1.0"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:news="http://www.google.com/schemas/sitemap-news/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">
<url><loc>https://example.com/a/123.html</loc><news:news><news:publication>x</news:publication><news:publication_date>2026-12-18T09:00:00+01:00</news:publication_date><news:title>Big news &amp; more</news:title></news:news><image:image><image:loc>https://example.com/a.jpg</image:loc></image:image></url>
</urlset>"#;
        let items = parse_sitemap(
            "https://example.com/news-sitemap.xml",
            &Body::new(news.to_string()),
        );
        assert_eq!(items[0]["title"], "Big news & more");
        assert!(items[0].get("titleFrom").is_none());
        for (words, named) in [
            ("claude opus 5 6", "claude opus 5.6"),
            ("grok 4 6 microsoft foundry", "grok 4.6 microsoft foundry"),
            ("top 10 of 2026", "top 10 of 2026"),
            ("patch 1 2 3 notes", "patch 1 2 3 notes"),
            ("9 11", "9 11"),
        ] {
            assert_eq!(with_versions(words), named);
        }
        assert_eq!(items[0]["isoDate"], "2026-12-18T08:00:00.000Z");
        assert_eq!(items[0]["enclosure"], "https://example.com/a.jpg");
        assert_eq!(
            sitemap_title("https://example.com/blog/my-post.html").as_deref(),
            Some("My post")
        );
        assert_eq!(
            sitemap_title("https://example.com/news/caf%C3%A9_2026/").as_deref(),
            Some("Café 2026")
        );
        assert_eq!(
            sitemap_title("https://example.com/").as_deref(),
            Some("Example.com")
        );
        // Not a sitemap.
        assert!(
            parse_sitemap(
                "https://x",
                &Body::new("<rss><channel></channel></rss>".into())
            )
            .is_empty()
        );
    }

    #[test]
    fn source_only_parsers_are_listed_parsers() {
        for name in OWN_ONLY {
            assert!(PARSERS.iter().any(|(n, _)| *n == name), "{name}");
        }
    }

    #[test]
    fn a_version_has_the_name_of_its_package() {
        let title = |title: &str, link: &str| {
            let entry = json!({ "title": title, "link": link });
            let once = finish("https://x.example/feed", vec![entry]);
            let twice = finish("https://x.example/feed", once.clone());
            assert_eq!(once, twice);
            assert!(once[0].get("identityKey").is_none());
            once[0]["title"].as_str().unwrap().to_string()
        };
        let ruff = "https://pypi.org/project/ruff/0.17.8/";
        assert_eq!(title("0.17.8", ruff), "ruff 0.17.8");
        assert_eq!(title("ruff added to PyPI", ruff), "ruff added to PyPI");
        assert_eq!(
            title(
                "New crate version published: tokio v1.55.0",
                "https://crates.io/crates/tokio/1.55.0"
            ),
            "tokio v1.55.0"
        );
        assert_eq!(title("0.17.8", "https://a.example/0.17.8/"), "0.17.8");
    }

    #[test]
    fn long_mention_lists_are_shortened() {
        let line: Vec<String> = (0..20)
            .map(|i| format!("[@u{i}](https://github.com/u{i})"))
            .collect();
        let text = format!("**Thanks**\n{}", line.join(" "));
        let out = tidy_text(&text, "x", false);
        assert_eq!(
            out,
            "**Thanks**\n@u0 @u1 @u2 @u3 @u4 @u5 @u6 @u7 @u8 @u9 @u10 @u11 … and 8 more"
        );
        // A few, or mixed with other text: unchanged.
        let few = "[@a](https://github.com/a) and [@b](https://github.com/b) fixed it";
        assert_eq!(tidy_text(few, "x", false), few);
    }

    #[test]
    fn an_excerpt_above_its_text_goes() {
        let whole = "Choosing floating-point precision means balancing accuracy and performance. But what if it isn’t enough?";
        let cut =
            "Choosing floating-point precision means balancing accuracy and performance. But...";
        assert_eq!(without_cut_copy(&format!("{cut}\n{whole}")), whole);
        let linked = whole.replace("precision", "[precision](https://a.example/p)");
        assert_eq!(without_cut_copy(&format!("{cut}\n{linked}")), linked);
        for text in [
            format!("{whole}\n{whole}"),
            format!("{cut}\nAnother paragraph that begins in its own way and goes on."),
            format!("{cut}\n"),
            "Well…\nWell, no.".to_string(),
        ] {
            assert_eq!(without_cut_copy(&text), text);
        }
    }

    #[test]
    fn a_heading_that_is_a_part_of_the_title() {
        let rest = |title: &str, heading: &str| {
            let text = format!("**{heading}**\n\nWhat is new.");
            without_title_part(&text, title).map(str::to_string)
        };
        for (title, heading, goes) in [
            (
                "RUSTSEC-2026-0709: Unsoundness in tao",
                "RUSTSEC-2026-0709",
                true,
            ),
            ("[Resolved] Hotfix Deployment", "Hotfix Deployment", true),
            (
                "Risk of Rain: Hallowed Concepts is Available Now!",
                "Hallowed Concepts is Available Now!",
                true,
            ),
            ("Bodycam PATCH NOTES · V0.9.3", "PATCH NOTES V0.9.3", true),
            (
                "Wikimedia Commons picture of the day for December 23",
                "Picture of the day",
                true,
            ),
            // The first of several parts.
            ("Hotfix S6.01 & S6.02", "Hotfix S6.01", false),
            ("Shared Canvases and /loop Skill", "Shared canvases", false),
            ("Patch 1.2: what is new", "What changed", false),
            ("Rust 1.100", "Rust", false),
        ] {
            assert_eq!(rest(title, heading).is_some(), goes, "{title}");
        }
        let entry = |title: &str, link: &str| {
            json!({ "title": title, "link": link })
                .as_object()
                .unwrap()
                .clone()
        };
        // The Astronomy Picture of the Day in NASA's feed, 25.12.2026.
        let apod = "APOD\nAstronomy Picture of the Day\n[Discover the cosmos!](https://science.nasa.gov/apod/archive/) Each day a different image or photograph of our fascinating universe is featured, along with a brief explanation written by a professional astronomer.\n\n**Star Forming Region S106: The Celestial Snow Angel**\nExplanation: How does an angel get its wings?";
        let title = "APOD: 2026 December 25 – Star Forming Region S106: The Celestial Snow Angel";
        assert_eq!(
            without_edges(
                apod,
                &entry(
                    title,
                    "https://science.nasa.gov/image-article/apod-2026-december-25/"
                )
            ),
            "Explanation: How does an angel get its wings?"
        );
    }

    #[test]
    fn whose_the_picture_is_is_no_first_line() {
        for (text, expected) in [
            (
                "Obrazek wyróżniający: [ESA](https://www.esa.int/a)\nDnia 25 listopada…",
                "Dnia 25 listopada…",
            ),
            (
                "**Image Credit:** NASA/JPL\n\nThe rover drives.",
                "The rover drives.",
            ),
        ] {
            assert_eq!(without_picture_credit(text), expected);
        }
        for text in [
            "Obrazek wyróżniający: ESA",
            "Image formats: a comparison\nText.",
            "żżżżżżżżżżżżżżżżżżżżżżżżżżżżżżżż: ż\nText.",
            "",
        ] {
            assert_eq!(without_picture_credit(text), text);
        }
    }

    #[test]
    fn a_signature_under_a_text() {
        let shown = |text: &str, author: &str| {
            let entry = json!({ "title": "Release Notes for 751", "link": "https://a.example/1",
                "author": author, "contentText": text });
            let done = finish("https://a.example/latest.rss", vec![entry]);
            done[0]["contentText"].as_str().unwrap().to_string()
        };
        assert_eq!(shown("Hi all.\n\n– **IgnisRBX**", "IgnisRBX"), "Hi all.");
        assert_eq!(shown("Hi all.\nJane Doe", "Jane Doe"), "Hi all.");
        for text in ["Hi all.\nJane", "Hi all.\nThanks to Jane Doe", "Jane Doe"] {
            assert_eq!(shown(text, "Jane Doe"), text);
        }
        assert_eq!(shown("Hi all.\nadmin", "admin"), "Hi all.\nadmin");
    }

    #[test]
    fn a_topic_without_the_number_of_its_posts() {
        let shown = |text: &str, link: &str| {
            let entry =
                json!({ "title": "Release Notes for 751", "link": link, "contentText": text });
            let done = finish("https://forum.example/latest.rss", vec![entry]);
            done[0]["contentText"].as_str().unwrap().to_string()
        };
        let topic = "https://forum.example/t/release-notes-for-751/5034216";
        let more = format!("Hi all.\n23 posts - 16 participants\n[Read full topic]({topic})");
        assert_eq!(shown(&more, topic), "Hi all.");
        assert_eq!(shown("Hi all.\n1 post - 1 participant", topic), "Hi all.");
        assert_eq!(shown("Cześć.\n3 posty - 2 uczestników", topic), "Cześć.");
        assert_eq!(shown("1 post - 1 participant", topic), "");
        for text in [
            "Hi all.\n2 cats - 3 small dogs",
            "Hi all.\nposts - 16 people",
            "3 - 2",
        ] {
            assert_eq!(shown(text, topic), text);
        }
        // Elsewhere it is what somebody wrote.
        let score = "The final.\n3 goals - 2 goals";
        assert_eq!(shown(score, "https://sport.example/final"), score);
    }

    #[test]
    fn what_nasa_has_below_every_text() {
        let text = "The crew is safe.\nhttps://www.nasa.gov/live\n-end-\nJoshua Finch\nHeadquarters, Washington\n202-358-1100\njoshua.a.finch@nasa.gov\n\n**Share**\n**Details**\nLast Updated\nDec 22, 2026\nEditor\nJessica Taveau\n\n**Related Terms**\n• [Humans in Space](https://www.nasa.gov/humans-in-space/)";
        assert_eq!(
            without_page_end(text),
            "The crew is safe.\nhttps://www.nasa.gov/live"
        );
        for text in [
            "A text.\n**Details**\nMore of it.",
            "A text.\n-end-\nAnd a joke after it.",
            "",
        ] {
            assert_eq!(without_page_end(text), text);
        }
    }

    #[test]
    fn post_text_tidy() {
        assert_eq!(
            tidy_text(
                "Mesa 26.2.4 is released\nThis is a bug fix release.",
                "Mesa 26.2.4 is released",
                false
            ),
            "This is a bug fix release."
        );
        assert_eq!(
            tidy_text(
                "• inkling2: faster decode\nAdd kernels, gated\nby GPU generation.\n- next item",
                "v1",
                true
            ),
            "• inkling2: faster decode\nAdd kernels, gated by GPU generation.\n- next item"
        );
        // Not for other sites: an author's own line breaks stay.
        assert_eq!(tidy_text("one\ntwo", "x", false), "one\ntwo");
    }

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(format!(
            "{}/tests/fixtures/{name}",
            env!("CARGO_MANIFEST_DIR")
        ))
        .unwrap()
    }

    #[test]
    fn rss_fixture() {
        let body = Body::new(fixture("feed-pipeline/rss.xml"));
        let items = parse_xml("https://example.com/rss", &body);
        assert!(!items.is_empty());
        assert!(
            items
                .iter()
                .all(|i| i["title"].is_string() && i["isoDate"].is_string())
        );
    }

    #[test]
    fn atom_and_youtube_fixtures() {
        let atom = parse_atom(
            "https://example.com/atom",
            &Body::new(fixture("feed-pipeline/atom.xml")),
        );
        assert!(!atom.is_empty());
        let yt = parse_youtube(
            "https://www.youtube.com/feeds/videos.xml?channel_id=X",
            &Body::new(fixture("feed-pipeline/youtube.xml")),
        );
        assert!(!yt.is_empty());
        assert!(
            yt[0]["link"]
                .as_str()
                .unwrap()
                .contains("youtube.com/watch")
        );
        assert_eq!(yt[0]["categories"], json!([]));
        // A Short: the feed links it as /shorts/<id>.
        let feed = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns:media="http://search.yahoo.com/mrss/" xmlns="http://www.w3.org/2005/Atom">
 <entry>
  <id>yt:video:hfmjQUMNF7g</id>
  <yt:videoId>hfmjQUMNF7g</yt:videoId>
  <title>10 years of Stoney</title>
  <link rel="alternate" href="https://www.youtube.com/shorts/hfmjQUMNF7g"/>
  <author><name>YouTube</name></author>
  <published>2026-12-19T00:00:39+00:00</published>
 </entry>
</feed>"#;
        let short = parse_youtube(
            "https://www.youtube.com/feeds/videos.xml?channel_id=X",
            &Body::new(feed.to_string()),
        );
        assert_eq!(short[0]["categories"], json!(["Shorts"]));
    }

    #[test]
    fn json_feed_fixture() {
        let items = parse_json(
            "https://example.com/feed.json",
            &Body::new(fixture("feed-pipeline/json-feed.json")),
        );
        assert!(!items.is_empty());
    }

    /// Links, paragraphs, pictures and files of a JSON Feed are in the post,
    /// as those of an RSS feed are.
    #[test]
    fn json_feeds_have_their_whole_text() {
        let feed = json!({ "version": "https://jsonfeed.org/version/1.1", "title": "S", "items": [
            { "id": "1", "url": "https://s.example/1", "title": "One",
                "content_html": "<p>See <a href=\"/a?b=1\">this</a>.</p><p><img src=\"/p.jpg\"></p><ul><li>x</li></ul>",
                "content_text": "See this. x" },
            { "id": "2", "url": "https://s.example/2", "title": "Two", "content_text": "a < b\n\nVec<T> & c" },
            { "id": "3", "url": "https://s.example/3", "title": "Three", "summary": "<p>A <b>word</b></p><p>more</p>",
                "attachments": [{ "url": "https://s.example/3.png", "mime_type": "image/png" }] },
            { "id": "4", "url": "https://s.example/4", "title": "Four", "content_text": "A film",
                "attachments": [{ "url": "https://s.example/4.mp4", "mime_type": "video/mp4", "size_in_bytes": 1000 }] },
            { "id": "5", "url": "https://s.example/5", "content_text": "Without a title" },
        ] });
        let url = "https://s.example/feed.json";
        let items = finish(url, parse_json(url, &Body::new(feed.to_string())));
        let text = |at: usize| items[at]["contentText"].as_str().unwrap_or("");
        assert_eq!(text(0), "See [this](https://s.example/a?b=1).\n• x");
        assert_eq!(items[0]["enclosure"], "https://s.example/p.jpg");
        // The snippet is what it was: the plain text, on one line.
        assert_eq!(items[0]["contentSnippet"], "See this. x");
        assert_eq!(text(1), "a < b\nVec<T> & c");
        assert_eq!(text(2), "A word\nmore");
        assert_eq!(items[2]["enclosure"], "https://s.example/3.png");
        assert_eq!(items[3]["video"], "https://s.example/4.mp4");
        assert_eq!(items[4]["title"], "Without a title");
        // A list under other names.
        let list = json!({ "posts": [{ "name": "P", "url": "https://s.example/p",
            "content": "<p>One</p><p><a href=\"https://b.example\">two</a></p>" }] });
        let items = parse_json("https://s.example/api", &Body::new(list.to_string()));
        assert_eq!(items[0]["contentText"], "One\n[two](https://b.example)");
        assert_eq!(items[0]["contentSnippet"], "One two");
    }

    #[test]
    fn the_feed_of_a_section() {
        let link = |href: &str, title: &str| {
            format!(
                r#"<link rel="alternate" type="application/rss+xml" title="{title}" href="{href}">"#
            )
        };
        let wordpress = |own: &str, title: &str, more: &str| {
            format!(
                "<head>{}{}{}{more}</head>",
                link("https://a.example/feed/", "A » Feed"),
                link("https://a.example/comments/feed/", "A » Comments Feed"),
                link(own, title),
            )
        };
        let of = |page: &str, html: &str| section_feed(page, page, html);
        let news = "https://a.example/category/news/";
        let html = wordpress(&format!("{news}feed/"), "A » News Category Feed", "");
        assert_eq!(of(news, &html), Some(format!("{news}feed/")));
        assert_eq!(
            discover_feed(news, news, &html),
            ["https://a.example/feed/"]
        );
        assert_eq!(
            of(&format!("{news}page/2/"), &html),
            Some(format!("{news}feed/"))
        );
        assert_eq!(of("https://a.example/", &html), None, "the whole site");
        assert_eq!(of("https://a.example/tag/news/", &html), None);
        // The page moved.
        assert_eq!(
            section_feed("https://a.example/news", news, &html),
            Some(format!("{news}feed/"))
        );
        // A post: its comments.
        let post = "https://a.example/a-post/";
        for (title, mark) in [
            ("A » A post Comments Feed", ""),
            ("A » Wpis Kanał z komentarzami", ""),
            (
                "A » ?",
                r#"<link rel='shortlink' href='https://a.example/?p=12' />"#,
            ),
            (
                "A » ?",
                r#"<link rel="alternate" title="JSON" type="application/json" href="https://a.example/wp-json/wp/v2/posts/12" />"#,
            ),
        ] {
            let html = wordpress(&format!("{post}feed/"), title, mark);
            assert_eq!(of(post, &html), None, "{title} {mark}");
        }
        // Discourse, a forum's category; and feeds that are kept elsewhere.
        let category = "https://forum.example/c/news/6";
        let html = format!(
            "{}{}",
            link("https://forum.example/posts.rss", "Latest posts"),
            link(&format!("{category}.rss"), "RSS feed of topics in 'news'")
        );
        assert_eq!(of(category, &html), Some(format!("{category}.rss")));
        assert_eq!(
            of(
                "https://a.example/tags/df-direct",
                &link("/feeds/latest/tags/df-direct", "")
            )
            .as_deref(),
            Some("https://a.example/feeds/latest/tags/df-direct")
        );
        assert_eq!(
            of("https://a.example/news.html", &link("/news.xml", "")).as_deref(),
            Some("https://a.example/news.xml")
        );
    }

    #[test]
    fn feed_discovery() {
        let page = r#"<html><head>
            <link rel="alternate" type="application/feed+json" href="/feed.json">
            <link rel="alternate" type="application/atom+xml" href="atom.xml">
            <link rel="Alternate Home" type="application/rss+xml" href="https://cdn.example.com/rss">
            <link rel="stylesheet" type="text/css" href="/s.css">
        </head><body></body></html>"#;
        let named = |url: &str, html: &str| discover_feed(url, url, html);
        assert_eq!(
            named("https://example.com/blog/", page),
            ["https://cdn.example.com/rss"]
        );
        let atom = r#"<link rel="alternate" type="application/atom+xml" href="atom.xml">"#;
        assert_eq!(
            named("https://example.com/blog/", atom),
            ["https://example.com/blog/atom.xml"]
        );
        // The address it always had first; then from where the page is.
        assert_eq!(
            discover_feed(
                "https://example.com/blog",
                "https://example.com/blog/",
                atom
            ),
            [
                "https://example.com/atom.xml",
                "https://example.com/blog/atom.xml"
            ]
        );
        assert_eq!(
            named("https://example.com/", &format!("<base href='/c/'>{atom}")),
            [
                "https://example.com/atom.xml",
                "https://example.com/c/atom.xml"
            ]
        );
        assert!(named("https://e/", "<link rel=alternate type=text/html href=/x>").is_empty());
        assert!(
            named(
                "https://e/f",
                r#"<link rel="alternate" type="application/rss+xml" href="/f">"#
            )
            .is_empty()
        );
    }

    #[test]
    fn empty_feed_is_not_a_web_page() {
        let empty = Body::new(r#"<?xml version="1.0" encoding="UTF-8"?><feed xmlns:yt="http://www.youtube.com/xml/schemas/2015" xmlns="http://www.w3.org/2005/Atom"><title>Olek47</title><link rel="alternate" href="https://www.youtube.com/channel/UC1"/></feed>"#.into());
        assert!(
            parse_fallback(
                "https://www.youtube.com/feeds/videos.xml?channel_id=UC1",
                &empty
            )
            .is_empty()
        );
        let rss =
            Body::new("<rss version=\"2.0\"><channel><title>x</title></channel></rss>".into());
        assert!(parse_fallback("https://a/feed", &rss).is_empty());
        let page = Body::new("<html><head><title>Page</title></head><body></body></html>".into());
        assert_eq!(parse_html_page("https://a/", &page).len(), 1);
    }

    #[test]
    fn generic_json_takes_the_article_link_publish_date_and_image_url() {
        // Hearthstone's blog API (F04 H2), trimmed.
        let body = Body::new(r#"[{"id":24316976,"title":"37.0 Patch Notes","created_at":"2026-11-05T22:59:23.108Z","publish":1795456500000,"updated_at":"2026-11-23T19:41:10.535Z","defaultUrl":"https://playhearthstone.com/en-us/blog/24316976","thumbnail":{"mediaId":1,"url":"https://cdn.example/t.jpg"},"author":"Team 5","summary":"Patch"}]"#.into());
        let items = parse_api_x(
            "https://hearthstone.example/api/blog/articleList/?page=1",
            &body,
        );
        assert_eq!(
            items[0]["link"],
            "https://playhearthstone.com/en-us/blog/24316976"
        );
        assert_eq!(items[0]["isoDate"], "2026-11-23T17:55:00.000Z");
        assert_eq!(items[0]["enclosure"], "https://cdn.example/t.jpg");
        assert_eq!(items[0]["author"], "Team 5");
        // Same identity as before the article links.
        assert_eq!(crate::text::entry_identity(&items[0], true), "#24316976");
    }

    #[test]
    fn namespaces_are_matched_by_uri() {
        // sbox: Atom's author under the prefix a10 inside RSS.
        let body = Body::new(r#"<rss version="2.0" xmlns:a10="http://www.w3.org/2005/Atom" xmlns:m="http://search.yahoo.com/mrss/"><channel><title>s</title><item><title>t</title><link>https://s.example/1</link><a10:author><a10:name>Garry</a10:name></a10:author><m:thumbnail url="https://s.example/i.jpg"/></item></channel></rss>"#.into());
        let items = parse_xml("https://s.example/rss", &body);
        assert_eq!(items[0]["author"], "Garry");
        assert_eq!(items[0]["enclosure"], "https://s.example/i.jpg");
    }

    #[test]
    fn atom_fields_follow_rfc_4287() {
        let feed = |entry: &str| {
            Body::new(format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom"><title>f</title>{entry}</feed>"#
            ))
        };
        let one = |entry: &str| parse_atom("https://f.example/atom", &feed(entry)).remove(0);
        // A link without rel is the alternate one; self is never the post link.
        let e = one(
            r#"<entry><id>x1</id><title>a</title><link href="https://f.example/a1"/><link rel="replies" href="https://f.example/r"/></entry>"#,
        );
        assert_eq!(e["link"], "https://f.example/a1");
        let e = one(
            r#"<entry><id>https://f.example/e2</id><title>a</title><link rel="self" href="https://f.example/e2.atom"/></entry>"#,
        );
        assert_eq!(e["link"], "https://f.example/e2");
        let e = one(
            r#"<entry><id>x3</id><title>a</title><link rel="alternate" type="application/pdf" href="https://f.example/a.pdf"/><link rel="http://www.iana.org/assignments/relation/alternate" type="text/html" href="https://f.example/a"/></entry>"#,
        );
        assert_eq!(e["link"], "https://f.example/a");
        // Published, not the last edit.
        let e = one(
            r#"<entry><id>x4</id><title>a</title><link href="https://f.example/4"/><published>2026-11-10T00:00:00Z</published><updated>2026-11-26T00:00:00Z</updated></entry>"#,
        );
        assert_eq!(e["isoDate"], "2026-11-10T00:00:00.000Z");
        // type="text" is plain text; Unreal's <p> in titles still goes.
        let e = one(
            r#"<entry><id>x5</id><title>Use Vec&lt;String&gt; in parser</title><link href="https://f.example/5"/><content type="text">Compare a &lt;b&gt; c and 5 &lt; 6</content></entry>"#,
        );
        assert_eq!(e["title"], "Use Vec<String> in parser");
        assert!(
            e["contentSnippet"]
                .as_str()
                .unwrap()
                .contains("a <b> c and 5 < 6"),
            "{e}"
        );
        let e = one(
            r#"<entry><id>x6</id><title>&lt;p&gt;Over 25 games nominated</title><link href="https://f.example/6"/></entry>"#,
        );
        assert_eq!(e["title"], "Over 25 games nominated");
        let e = one(
            r#"<entry><id>x7</id><title type="html">&lt;b&gt;Bold&lt;/b&gt; news</title><link href="https://f.example/7"/></entry>"#,
        );
        assert_eq!(e["title"], "Bold news");
        // Several authors are joined; a summary that repeats the title is no text.
        let e = one(
            r#"<entry><id>x8</id><title>Maintenance</title><link href="https://f.example/8"/><author><name>Ann</name></author><author><name>Bob</name></author><summary>Maintenance</summary><content type="html">&lt;p&gt;Servers down at 9&lt;/p&gt;</content></entry>"#,
        );
        assert_eq!(e["author"], "Ann, Bob");
        assert_eq!(e["contentSnippet"], "Servers down at 9");
        // Images: several thumbnails, a video skipped for a picture, the HTML.
        let e = one(
            r#"<entry xmlns:media="http://search.yahoo.com/mrss/"><id>x9</id><title>i</title><link href="https://f.example/9"/><media:thumbnail url="https://f.example/t1.jpg"/><media:thumbnail url="https://f.example/t2.jpg"/></entry>"#,
        );
        assert_eq!(e["enclosure"], "https://f.example/t1.jpg");
        let e = one(
            r#"<entry xmlns:media="http://search.yahoo.com/mrss/"><id>x10</id><title>i</title><link href="https://f.example/10"/><media:group><media:content url="https://f.example/v.mp4" type="video/mp4"/><media:content url="https://f.example/p.jpg" type="image/jpeg"/></media:group></entry>"#,
        );
        assert_eq!(e["enclosure"], "https://f.example/p.jpg");
        let e = one(
            r#"<entry><id>x11</id><title>i</title><link href="https://f.example/11"/><content type="html">&lt;img src="https://f.example/e.png" class="emoji"&gt;&lt;img src="https://f.example/real.jpg?w=1&amp;amp;h=2"&gt;</content></entry>"#,
        );
        assert_eq!(e["enclosure"], "https://f.example/real.jpg?w=1&h=2");
    }

    #[test]
    fn json_feed_1_1_authors_are_read() {
        let body = Body::new(r#"{"version":"https://jsonfeed.org/version/1.1","title":"j","authors":[{"name":"Feed"}],"items":[{"id":"1","url":"https://j.example/1","title":"a","content_text":"x","authors":[{"name":"Ann"},{"name":"Bob"}]},{"id":"2","url":"https://j.example/2","title":"b","content_text":"y"}]}"#.into());
        let items = parse_json("https://j.example/feed.json", &body);
        assert_eq!(items[0]["author"], "Ann, Bob");
        assert_eq!(items[1]["author"], "Feed");
    }

    #[test]
    fn different_posts_under_one_link_and_guid_are_told_apart() {
        let item = |title: &str, date: &str| {
            json!({ "title": title, "link": "https://openai.com/index/retell-ai", "guid": "https://openai.com/index/retell-ai",
                    "contentSnippet": title, "isoDate": date })
        };
        let out = finish(
            "https://openai.com/news/rss.xml",
            vec![
                item("Retell uses OpenAI models", "2026-10-27T00:00:00.000Z"),
                item("No-code voice agents", "2025-06-26T00:00:00.000Z"),
                item("No-code voice agents", "2025-06-26T00:00:00.000Z"),
            ],
        );
        let ids: Vec<String> = out
            .iter()
            .map(|e| crate::text::entry_identity(e, true))
            .collect();
        // The 2025 post keeps its identity (and its exact copy shares it).
        assert_eq!(ids[1], "https://openai.com/index/retell-ai");
        assert_eq!(ids[2], ids[1]);
        assert!(
            ids[0].starts_with("https://openai.com/index/retell-ai#c:"),
            "{ids:?}"
        );
    }

    #[test]
    fn deeply_nested_pages_are_not_parsed() {
        let page = |n: usize| {
            format!(
                "<html><body>{}{}</body></html>",
                "<div>".repeat(n),
                "</div>".repeat(n)
            )
        };
        assert!(!html_too_deep(&page(100)));
        assert!(html_too_deep(&page(600)));
        // Void and self-closing elements do not nest.
        assert!(!html_too_deep(&"<br><img src=x><p/>".repeat(5000)));
        assert!(!html_too_deep(&"<p>a</p>".repeat(5000)));
        let started = std::time::Instant::now();
        assert!(!is_blocked_page(
            &page(200_000),
            200,
            &serde_json::Map::new()
        ));
        assert!(discover_feed("https://a/", "https://a/", &page(200_000)).is_empty());
        assert!(started.elapsed() < std::time::Duration::from_secs(2));
    }

    #[test]
    fn web_pages_become_entries_only_when_asked() {
        let allows = |config: Value, url: &str| {
            html_fallback_allows(html_fallback_setting(&config).as_ref(), url)
        };
        // Off by default: the page parser is not even reached.
        let page = Body::new("<html><head><title>Page</title></head><body></body></html>".into());
        assert!(parse_fallback("https://a/", &page).is_empty());
        assert!(!allows(json!({}), "https://a/"));
        let list = json!({ "Settings": { "HtmlFallback": ["shop.example"] } });
        assert!(!allows(list.clone(), "https://a/"));
        assert!(allows(list, "https://shop.example/item"));
        assert!(allows(
            json!({ "Settings": { "HtmlFallback": true } }),
            "https://a/"
        ));
        assert!(!allows(
            json!({ "Settings": { "HtmlFallback": [] } }),
            "https://a/"
        ));
    }

    #[test]
    fn invalid_xml_falls_through() {
        let body = Body::new(fixture("feed-pipeline/invalid.xml"));
        assert!(parse_xml("https://e/x", &body).is_empty());
    }

    #[test]
    fn solved_feed_with_challenge_headers_is_not_blocked() {
        let mut headers = serde_json::Map::new();
        headers.insert("cf-mitigated".into(), json!("challenge"));
        headers.insert("server".into(), json!("cloudflare"));
        let rss = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<rss version=\"2.0\"><channel></channel></rss>";
        assert!(!is_blocked_page(rss, 200, &headers));
        assert!(is_blocked_page(
            "<html><title>Weryfikacja</title></html>",
            200,
            &headers
        ));
        assert!(is_blocked_page(rss, 403, &headers));
    }

    #[test]
    fn challenge_pages() {
        let empty = serde_json::Map::new();
        for name in [
            "checking.html",
            "just-moment.html",
            "one-moment.html",
            "error.html",
            "incapsula.html",
            "anubis.html",
        ] {
            assert!(
                is_blocked_page(&fixture(&format!("challenge-pages/{name}")), 200, &empty),
                "{name}"
            );
        }
        assert!(!is_blocked_page(
            &fixture("challenge-pages/article.html"),
            200,
            &empty
        ));
        assert!(!is_blocked_page(
            "<rss><channel></channel></rss>",
            200,
            &empty
        ));
        assert!(is_blocked_page("ok", 403, &empty));
        // Incapsula's script on an ordinary page is not a block.
        let guarded = "<!DOCTYPE html><html><head><title>Patch 2.5 notes</title><script src=\"/_Incapsula_Resource?SWJIYLWA=719d34d31c8e3a6e\"></script></head><body><h1>Patch 2.5 notes</h1><p>New raid, fixes and balance changes for every class in the game.</p></body></html>";
        assert!(!is_blocked_page(guarded, 200, &empty));
        let prolog = "<?xml version=\"1.0\"?><!-- generated --><?xml-stylesheet href=\"x.xsl\"?>\n<rss><channel><title>Not Found</title></channel></rss>";
        let mut cf = serde_json::Map::new();
        cf.insert("cf-mitigated".into(), Value::String("challenge".into()));
        assert!(!is_blocked_page(prolog, 200, &cf));
    }

    #[test]
    fn commit_trailers_and_post_tails_never_reach_the_discord_text() {
        let items = vec![
            json!({
                "title": "Fix the parser",
                "link": "https://github.com/a/b/commit/1",
                "contentText": "Fix the parser\n\nKeeps entities.\n\nCo-Authored-By: Bot <[noreply@x.com](mailto:noreply@x.com)>\nSigned-off-by: Dev <dev@x.com>\nClaude-Session: [https://claude.ai/code/session_1](https://claude.ai/code/session_1)",
                "contentSnippet": "Fix the parser Keeps entities. Co-Authored-By: Bot <noreply@x.com>",
            }),
            json!({
                "title": "New feature",
                "link": "https://github.blog/x",
                "contentText": "Body text.\n\nThe post [New feature](https://github.blog/x/very/long/path/that/goes/on) appeared first on [The GitHub Blog](https://github.blog).",
            }),
        ];
        let out = finish("https://github.com/a/b/commits/main.atom", items);
        let text = out[0]["contentText"].as_str().unwrap();
        assert_eq!(text, "Keeps entities.");
        assert_eq!(out[1]["contentText"].as_str().unwrap(), "Body text.");
    }

    /// gitlab.com, 25.12.2026.
    #[test]
    fn pictures_of_people_on_gitlab() {
        let entry = |image: &str| json!({ "title": "INKSCAPE_1_4_4", "link": "https://gitlab.com/inkscape/inkscape/-/tags/INKSCAPE_1_4_4", "enclosure": image });
        let nobody = "https://gitlab.com/assets/no_avatar-53242e3b7bd7df7a35b7dd4217f8035f.png";
        let someone =
            "https://gitlab.com/uploads/-/system/user/avatar/8651774/avatar.png?v=1798095480";
        let items = finish(
            "https://gitlab.com/inkscape/inkscape/-/tags?format=atom",
            vec![entry(nobody), entry(someone)],
        );
        assert!(items[0]["enclosure"].is_null());
        assert_eq!(items[1]["enclosure"], someone);
        assert!(crate::text::is_avatar(&items[1]["enclosure"]));
    }

    #[test]
    fn finish_fixes_links_images_and_repeated_titles() {
        let items = vec![
            json!({ "title": "Recenzenci GTA 6 muszą uważać", "link": "/news/1", "enclosure": "https://a.pl/wp-content/uploads/x-150x150.png",
                    "contentSnippet": "Gry-Wideo.pl\nRecenzenci GTA 6 muszą uważać\nPatrick O’Rourke twierdzi" }),
            json!({ "title": "removed site", "link": "https://g/c/1", "enclosure": "https://avatars.githubusercontent.com/u/1?s=30", "contentSnippet": "removed site" }),
        ];
        let once = finish("https://a.pl/rss", items);
        assert_eq!(once[0]["link"], "https://a.pl/news/1");
        assert_eq!(once[0]["sourceLink"], "/news/1");
        assert_eq!(
            once[0]["enclosure"],
            "https://a.pl/wp-content/uploads/x.png"
        );
        assert_eq!(
            once[0]["imageFallback"],
            "https://a.pl/wp-content/uploads/x-150x150.png"
        );
        assert_eq!(once[0]["contentSnippet"], "Patrick O’Rourke twierdzi");
        assert_eq!(once[1]["contentSnippet"], "");
        assert_eq!(
            finish("https://a.pl/rss", once.clone()),
            once,
            "finish is idempotent"
        );

        let steam = finish(
            "https://store.steampowered.com/feeds/news/app/730",
            vec![
                json!({ "title": "Counter-Strike 2 Update", "link": "https://s/1", "enclosure": null }),
            ],
        );
        assert_eq!(
            steam[0]["enclosure"],
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/header.jpg"
        );
        assert_eq!(
            steam[0]["imageFallback"],
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/library_hero.jpg"
        );
        assert_eq!(steam[0]["imageFallbackCheck"], true);
    }

    #[test]
    fn commit_cards_drop_trailers_and_name_unlinked_authors() {
        let text = "Fix it\nCo-Authored-By: Claude <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/session_x";
        assert_eq!(without_trailers(text), "Fix it");
        assert_eq!(
            name_from_email("86289848+yhymid@users.noreply.github.com").as_deref(),
            Some("yhymid")
        );
        assert_eq!(
            name_from_email("codex@openai.local").as_deref(),
            Some("codex")
        );
        let long = format!("<p>{}</p>", "word ".repeat(200));
        let cut = snippet(&long, 500);
        assert!(
            cut.ends_with("word…") && cut.chars().count() <= 501,
            "{cut}"
        );
    }

    #[test]
    fn read_more_links_and_shorts_thumbnails() {
        assert_eq!(
            without_read_more("Oferta w Empiku. Czytaj więcej »"),
            "Oferta w Empiku."
        );
        assert_eq!(
            without_read_more("Text\nThe post X appeared first on Site."),
            "Text"
        );
        assert_eq!(
            without_read_more("To kosztuje więcej"),
            "To kosztuje więcej"
        );
        let items = finish(
            "https://www.youtube.com/feeds/videos.xml?channel_id=x",
            vec![
                json!({ "title": "s", "link": "https://www.youtube.com/shorts/txyNotYMZ_A", "enclosure": "https://i1.ytimg.com/vi/txyNotYMZ_A/hqdefault.jpg" }),
                json!({ "title": "v", "link": "https://www.youtube.com/watch?v=GOUuN2Zivys", "enclosure": "https://i1.ytimg.com/vi/GOUuN2Zivys/hqdefault.jpg" }),
            ],
        );
        assert_eq!(
            items[0]["enclosure"],
            "https://i.ytimg.com/vi/txyNotYMZ_A/oardefault.jpg"
        );
        assert_eq!(
            items[0]["imageFallback"],
            "https://i1.ytimg.com/vi/txyNotYMZ_A/hqdefault.jpg"
        );
        assert_eq!(
            items[1]["enclosure"],
            "https://i.ytimg.com/vi/GOUuN2Zivys/maxresdefault.jpg"
        );
    }

    #[test]
    fn rdf_feed_items_are_read() {
        let xml = r#"<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <channel rdf:about="https://example.org/"><title>Ex</title></channel>
  <item rdf:about="https://example.org/a"><title>First</title><link>https://example.org/a</link><dc:date>2026-11-20T10:00:00Z</dc:date></item>
  <item rdf:about="https://example.org/b"><title>Second</title><dc:date>2026-11-21T10:00:00Z</dc:date></item>
</rdf:RDF>"#;
        let items = parse_xml("https://example.org/rdf", &Body::new(xml.into()));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["title"], "First");
        assert_eq!(items[0]["isoDate"], "2026-11-20T10:00:00.000Z");
        assert_eq!(items[1]["link"], "https://example.org/b");
        let regex = parse_rss("https://example.org/rdf", &Body::new(xml.into()));
        assert_eq!(regex.len(), 2);
    }

    #[test]
    fn a_page_is_ordinary_at_first_sight_only_without_any_doubt() {
        let text = "Patch notes for the new season. ".repeat(20);
        let page = |head: &str, body: &str| {
            format!(
                "<!doctype html><html><head>{head}</head><body class=\"a>b\">{body}</body></html>"
            )
        };
        let ordinary = [
            page(
                "<title>News</title>",
                &format!("<h1>News</h1><p>{text}</p>"),
            ),
            // Cloudflare's script on ordinary pages (Path of Exile).
            page(
                "<title>Forum</title>",
                &format!(
                    "<p>{text}</p><script>a.src='/cdn-cgi/challenge-platform/scripts/jsd/main.js'</script>"
                ),
            ),
            page(
                "<title>Is the site down? 503 errors explained</title>",
                &text,
            ),
        ];
        for html in &ordinary {
            assert!(plainly_a_page(html), "{html}");
            assert!(!page_is_blocked(html));
        }
        let long = format!("<p>{text}</p>");
        let doubtful = [
            // Challenges among a lot of text.
            page("<title>Just a moment...</title>", &long),
            page(
                "",
                &format!("<H1 title='a>b'><b>Access</b> denied</H1>{long}"),
            ),
            page("", &format!("{long}<h1><!-- x -->403&nbsp;Forbidden</h1>")),
            page(
                "",
                &format!("{long}<form id=\"challenge-form\" action=\"/x\"></form>"),
            ),
            page(
                "",
                &format!("{long}<iframe src='/_Incapsula_Resource?x=1'></iframe>"),
            ),
            page("", &format!("{long}<div id=cf-challenge-running></div>")),
        ];
        for html in &doubtful {
            assert!(!plainly_a_page(html), "{html}");
            assert!(page_is_blocked(html), "{html}");
        }
        // Little text, or none that can be counted: a closer look.
        for html in [
            page(
                "<title>App</title>",
                "<div id=root></div><!-- lots of text -->",
            ),
            page(
                "<title>App</title>",
                &format!("<template>{text}</template>"),
            ),
            page("<title>App</title>", &"&nbsp;".repeat(300)),
            format!("<html><title>App</title><p>{text}</p></html>"),
        ] {
            assert!(!plainly_a_page(&html), "{html}");
            assert!(!page_is_blocked(&html));
        }
    }

    #[test]
    fn a_broken_feed_gives_the_entries_of_the_whole_one() {
        // SteamDB's links hold `&amp;`; FFXIV links its picture first.
        let rss = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/"><channel><title>T</title>
<item><title>Update &amp; fix</title><link>https://s.example/1/?a=1&amp;utm_source=x</link><guid isPermaLink="false">build#1</guid>
<description>&lt;p&gt;One &amp;amp; two&lt;/p&gt;</description><category>News</category><dc:creator>Ann</dc:creator>
<enclosure url="https://s.example/1.png?w=1&amp;h=2" type="image/png"/><pubDate>Fri, 20 Nov 2026 10:00:00 GMT</pubDate></item>
<item><title><![CDATA[Second & last]]></title><link>https://s.example/2/?a=2&amp;b=1</link><description><![CDATA[<b>Bold</b>]]></description>
<pubDate>Sat, 21 Nov 2026 10:00:00 GMT</pubDate></item>
</channel></rss>"#;
        let atom = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom"><author><name>Site</name></author>
<entry><title>One</title><link rel="enclosure" type="image/png" href="https://f.example/a.png"/><link rel="alternate" href="https://f.example/1"/>
<id>https://f.example/1</id><published>2026-11-20T10:00:00Z</published><content type="html">&lt;p&gt;Text&lt;/p&gt;</content></entry>
<entry><title>Two</title><link rel="enclosure" type="image/png" href="https://f.example/a.png"/><link rel="alternate" href="https://f.example/2"/>
<id>https://f.example/2</id><published>2026-11-21T10:00:00Z</published><content type="html">More</content></entry></feed>"#;
        for (url, text, read) in [
            ("https://s.example/rss", rss, parse_xml as Parser),
            ("https://f.example/atom", atom, parse_atom),
        ] {
            let whole = read(url, &Body::new(text.into()));
            assert_eq!(whole.len(), 2);
            let end = if text == rss { "</item>" } else { "</entry>" };
            let cut = text.rfind(end).unwrap() + end.len();
            for broken in [
                text[..cut].to_string(),
                text.replacen("<title>", "<title><br>", 1),
                // Inside every entry: a tag nobody closes.
                text.replace(end, &format!("<br>{end}")),
            ] {
                assert!(read(url, &Body::new(broken.clone())).is_empty());
                let mut items = parse_rss(url, &Body::new(broken));
                for item in &mut items {
                    // Until 3.1 the links were others; history is kept.
                    let former = item.as_object_mut().unwrap().remove("formerIdentity");
                    assert!(former.is_some(), "{item}");
                }
                assert_eq!(items, whole);
            }
        }
        // One title with a bare `&`: that entry is mended, the other whole.
        let title = rss.replace("Update &amp; fix", "Update & fix <now>");
        let items = parse_rss("https://s.example/rss", &Body::new(title));
        assert_eq!(items[0]["title"], "Update & fix");
        assert_eq!(items[0]["link"], "https://s.example/1/?a=1&utm_source=x");
        assert_eq!(items[0]["categories"], json!(["News"]));
        assert_eq!(items[1]["contentText"], "**Bold**");
        // Nothing to compare with: read as well as it can be.
        let odd = "<rss><channel><item><title>A<title>B</item><item><link>https://a/1</link></item></channel>";
        let items = parse_rss("https://a/feed", &Body::new(odd.into()));
        assert_eq!(items.len(), 2);
        assert_eq!(items[1]["link"], "https://a/1");
    }

    #[test]
    fn formats_nobody_shows_are_no_pictures() {
        let xml = r#"<?xml version="1.0"?><rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel>
<item><title>A</title><link>https://p.example/a</link>
    <enclosure url="https://p.example/a.TIFF?x=1" type="image/tiff"/><media:thumbnail url="https://p.example/a.jpg"/></item>
<item><title>B</title><link>https://p.example/b</link>
    <description>&lt;img src="https://p.example/logo.svg#x"&gt;&lt;img src="https://p.example/b.webp"&gt; text</description></item>
<item><title>C</title><link>https://p.example/c</link><enclosure url="https://p.example/c.svg" type="image/svg+xml"/></item>
</channel></rss>"#;
        let items = parse_xml("https://p.example/feed", &Body::new(xml.into()));
        assert_eq!(items[0]["enclosure"], "https://p.example/a.jpg");
        assert_eq!(items[1]["enclosure"], "https://p.example/b.webp");
        assert_eq!(items[2]["enclosure"], Value::Null);
        // Also from a parser of its own, and a Steam post gets its header.
        let steam = "https://store.steampowered.com/feeds/news/app/730/";
        for (url, image) in [
            ("https://a.example/", Value::Null),
            (
                steam,
                json!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/header.jpg"
                ),
            ),
        ] {
            let entry = json!({ "title": "T", "link": "https://a.example/1", "enclosure": "https://a.example/1.ico" });
            assert_eq!(finish(url, vec![entry])[0]["enclosure"], image);
        }
        for shown in [
            "https://a.example/svg",
            "https://a.example/x.svg/w=300",
            "https://a.example/x.png?f=y.svg",
            "https://a.example/x.avif",
        ] {
            assert!(crate::text::is_shown_format(shown), "{shown}");
        }
    }

    #[test]
    fn posts_without_a_title() {
        let read = |url: &str, item: &str| {
            let xml = format!(
                "<rss version=\"2.0\" xmlns:media=\"http://search.yahoo.com/mrss/\"><channel><title>Mastodon</title><item>{item}</item></channel></rss>"
            );
            finish(url, parse_xml(url, &Body::new(xml))).remove(0)
        };
        let url = "https://mastodon.example/@godot.rss";
        let post = |text: &str| {
            format!(
                "<guid isPermaLink=\"true\">https://mastodon.example/@godot/115555555555555555</guid><link>https://mastodon.example/@godot/115555555555555555</link><pubDate>Wed, 23 Dec 2026 18:41:40 +0000</pubDate><description>{}</description>",
                text.replace('<', "&lt;").replace('>', "&gt;")
            )
        };
        let gift = post("<p>One last gift! 🎁</p><p>Multi-node snapping, <br>and more.</p>");
        let item = read(url, &gift);
        assert_eq!(item["title"], "One last gift! 🎁");
        assert_eq!(item["contentText"], "Multi-node snapping,\nand more.");
        assert_eq!(item["contentSnippet"], "Multi-node snapping,\nand more.");
        assert_eq!(item["author"], "@godot@mastodon.example");
        // Again: the same.
        assert_eq!(finish(url, vec![item.clone()]), [item]);
        // A long first line: the title is its start, the text has all of it.
        let long = "Mastodon is getting a commitment from Lou Reynolds to improve portability starting early next year, repeatable for everyone.";
        let item = read(url, &post(&format!("<p>{long}</p>")));
        assert_eq!(
            item["title"],
            "Mastodon is getting a commitment from Lou Reynolds to improve portability starting early next year, repeatable for…"
        );
        assert_eq!(item["contentText"], long);
        // Nothing but a picture or a video.
        let media = |kind: &str| {
            format!(
                r#"{}<media:content url="https://files.example/1" type="{kind}"/>"#,
                post("")
            )
        };
        assert_eq!(
            read(url, &media("image/png"))["title"],
            "@godot@mastodon.example: picture"
        );
        assert_eq!(
            read(url, &media("video/mp4"))["title"],
            "@godot@mastodon.example: video"
        );
        // Known by title and text alone: its title is part of what it is.
        let bare = read(
            "https://a.example/rss",
            "<link></link><description>Text</description>",
        );
        assert_ne!(bare["title"], "No title", "the feed's address is its link");
        let nameless = finish(
            "https://a.example/json",
            vec![
                json!({ "title": "No title", "link": null, "guid": null, "contentSnippet": "Text" }),
            ],
        );
        assert_eq!(nameless[0]["title"], "No title");

        for (link, account) in [
            (
                "https://ohai.social/@eren/116000000000000001",
                Some("@eren@ohai.social"),
            ),
            ("https://medium.com/@someone/a-title-0a1b2c", None),
            (
                "https://www.tiktok.com/@someone/video/7123456789012345678",
                None,
            ),
            ("https://www.youtube.com/@name", None),
        ] {
            assert_eq!(fediverse_account(link).as_deref(), account, "{link}");
        }
    }

    #[test]
    fn pictures_and_videos_escaped_twice() {
        // Cursor's changelog, 23.12.2026.
        let read = |html: &str| {
            let xml = format!(
                "<rss version=\"2.0\"><channel><item><title>Build Live Apps</title><link>https://a.example/1</link><content:encoded xmlns:content=\"http://purl.org/rss/1.0/modules/content/\"><![CDATA[{html}]]></content:encoded></item></channel></rss>"
            );
            parse_xml("https://a.example/rss", &Body::new(xml)).remove(0)
        };
        let video = read(
            "<p>Describe it.</p>\n<p>&lt;figure&gt;&lt;video src=&quot;https://a.example/1.mp4?x=1&amp;amp;y=2&quot; controls&gt;&lt;/video&gt;&lt;/figure&gt;</p>\n<p>Then &lt;video&gt; it.</p>",
        );
        assert_eq!(video["video"], "https://a.example/1.mp4?x=1&y=2");
        assert_eq!(
            video["contentText"],
            "Describe it.\n[Video](https://a.example/1.mp4?x=1&y=2)\nThen <video> it."
        );
        let picture =
            read("<p>&lt;img src=&quot;/1.png&quot; alt=&quot;&quot; /&gt;</p><p>Text.</p>");
        assert_eq!(picture["enclosure"], "/1.png");
        assert_eq!(picture["contentText"], "Text.");
    }

    #[test]
    fn a_feed_about_youtube_is_not_youtubes() {
        let atom = |entries: &str| {
            Body::new(format!(
                r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:yt="http://www.youtube.com/xml/schemas/2015">{entries}</feed>"#
            ))
        };
        let post = |n: u32| {
            format!(
                r#"<entry><author><name>Ann</name></author><title>Post {n}</title><link rel="alternate" type="text/html" href="https://a.example/{n}"/><link rel="replies" href="https://a.example/{n}#comments"/><id>https://a.example/?p={n}</id><updated>2026-12-2{n}T10:00:00Z</updated><category term="Video"/><content type="html">&lt;p&gt;Its text.&lt;/p&gt;&lt;img src="https://a.example/{n}.png"&gt;</content></entry>"#
            )
        };
        let url = "https://a.example/tag/youtube/feed/atom/";
        let body = atom(&format!("{}{}", post(1), post(2)));
        assert!(parse_youtube(url, &body).is_empty());
        let items = finish(url, parse_atom(url, &body));
        assert_eq!(items[0]["link"], "https://a.example/1");
        assert_eq!(items[0]["contentSnippet"], "Its text.");
        assert_eq!(items[0]["author"], "Ann");
        assert_eq!(items[0]["enclosure"], "https://a.example/1.png");
        assert_eq!(items[0]["categories"], json!(["Video"]));
        // What such an entry was known by until 3.1.
        assert_eq!(
            items[0]["formerIdentity"],
            "https://a.example/tag/youtube/feed/atom/#https://a.example/?p=1"
        );
        let elsewhere = finish(
            "https://a.example/atom",
            parse_atom("https://a.example/atom", &body),
        );
        assert!(elsewhere[0].get("formerIdentity").is_none());

        let video = r#"<entry><id>yt:video:abcdefghijk</id><yt:videoId>abcdefghijk</yt:videoId><title>V</title><link rel="alternate" href="https://www.youtube.com/watch?v=abcdefghijk"/><published>2026-12-23T10:00:00+00:00</published></entry>"#;
        for relay in [
            "https://relay.example/youtube?channel=UC1",
            "https://www.youtube.com/feeds/videos.xml?channel_id=UC1",
        ] {
            assert_eq!(parse_youtube(relay, &atom(video)).len(), 1, "{relay}");
            assert!(parse_atom(relay, &atom(video)).is_empty(), "{relay}");
        }
    }

    #[test]
    fn rss_1_0_subjects_are_categories() {
        let xml = r#"<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns="http://purl.org/rss/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/">
  <channel rdf:about="https://a.example/"><title>A</title></channel>
  <item rdf:about="https://a.example/1"><title>One</title><link>https://a.example/1</link><dc:subject>news</dc:subject><dc:subject>apple</dc:subject><dc:date>2026-12-23T22:00:00+09:00</dc:date></item>
  <item rdf:about="https://a.example/2"><title>Two</title><link>https://a.example/2</link><dc:subject>Hardware, Science,</dc:subject></item>
</rdf:RDF>"#;
        let items = parse_xml("https://a.example/rdf", &Body::new(xml.into()));
        assert_eq!(items[0]["categories"], json!(["news", "apple"]));
        assert_eq!(items[0]["isoDate"], "2026-12-23T13:00:00.000Z");
        assert_eq!(items[1]["categories"], json!(["Hardware", "Science"]));
    }

    #[test]
    fn several_authors_with_a_name_inside() {
        // blog.google, 23.12.2026.
        let xml = r#"<rss version="2.0"><channel><item><title>T</title><link>https://a.example/1</link>
    <author><name>Mira Lane</name><title>VP</title></author><author><name>Amit Sood</name><title/></author></item></channel></rss>"#;
        let items = parse_xml("https://a.example/rss", &Body::new(xml.into()));
        assert_eq!(items[0]["author"], "Mira Lane, Amit Sood");
    }

    #[test]
    fn a_picture_comes_before_the_authors() {
        let xml = r#"<rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel><title>Blog</title>
  <item><title>One</title><link>https://blog.example/1</link>
    <media:content url="https://0.gravatar.com/avatar/3a42?s=96&amp;d=identicon" medium="image"/>
    <media:content url="https://blog.example/1.png" medium="image"/></item>
  <item><title>Two</title><link>https://blog.example/2</link>
    <description>&lt;img src="https://blog.example/2.png"&gt; Text</description>
    <media:content url="https://0.gravatar.com/avatar/3a42" medium="image"/></item>
  <item><title>Three</title><link>https://blog.example/3</link>
    <media:content url="https://0.gravatar.com/avatar/3a42" medium="image"/></item>
</channel></rss>"#;
        let url = "https://blog.example/feed/";
        let items = finish(url, parse_xml(url, &Body::new(xml.into())));
        assert_eq!(items[0]["enclosure"], "https://blog.example/1.png");
        assert_eq!(items[1]["enclosure"], "https://blog.example/2.png");
        let last = items[2]["enclosure"].as_str().unwrap();
        assert!(last.contains("gravatar.com"), "{last}");
    }

    #[test]
    fn an_address_on_a_line_of_its_own() {
        let xml = r#"<rss version="2.0"><channel><title>Blog</title><item><title>One</title><link>
    https://blog.example/1
  </link><description>&lt;p&gt;Text&lt;/p&gt; &lt;a href="https://blog.example/1"&gt;Read more&lt;/a&gt;</description></item></channel></rss>"#;
        let url = "https://blog.example/feed/";
        let read = parse_xml(url, &Body::new(xml.into()));
        let before = crate::text::entry_identity(&read[0], false);
        let items = finish(url, read);
        assert_eq!(items[0]["link"], "https://blog.example/1");
        assert_eq!(items[0]["contentText"], "Text");
        let identity = crate::text::entry_identity(&items[0], false);
        assert_eq!(identity, "https://blog.example/1");
        assert_eq!(identity, before, "as it always was");
    }

    #[test]
    fn gitlab_activity_has_its_text() {
        // As https://gitlab.gnome.org/GNOME/gtk.atom on 23.12.2026.
        let xml = r#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:media="http://search.yahoo.com/mrss/">
<title>gtk activity</title>
<entry>
  <id>tag:gitlab.example,2026-12-23:3270176</id>
  <link href="https://gitlab.example/GNOME/gtk/-/merge_requests/10890"/>
  <title>Jane opened merge request !10890: alertdialog: add usage examples at GNOME / gtk</title>
  <updated>2026-12-23T19:18:32Z</updated>
  <media:thumbnail width="40" height="40" url="https://secure.gravatar.com/avatar/f6e2?s=80&amp;d=identicon"/>
  <author><username>jane</username><name>Jane</name><email/></author>
  <summary type="xhtml">
<div xmlns="http://www.w3.org/1999/xhtml">
<p data-sourcepos="1:1-1:3" dir="auto">Hi!</p>&#x000A;<p data-sourcepos="3:1-3:133" dir="auto">This MR adds examples to <code>GtkAlertDialog</code> &amp; more.</p>
</div>
  </summary>
</entry></feed>"#;
        let url = "https://gitlab.example/GNOME/gtk.atom";
        let items = finish(url, parse_atom(url, &Body::new(xml.into())));
        assert_eq!(
            items[0]["contentText"],
            "Hi!\nThis MR adds examples to `GtkAlertDialog` & more."
        );
        assert_eq!(items[0]["author"], "Jane");
        assert_eq!(items[0]["isoDate"], "2026-12-23T19:18:32.000Z");
    }

    #[test]
    fn podcast_audio_is_not_an_image() {
        let xml = r#"<?xml version="1.0"?>
<rss version="2.0" xmlns:itunes="http://www.itunes.com/dtds/podcast-1.0.dtd">
<channel><title>P</title>
  <item><title>Ep 1</title><link>https://p.example/1</link>
    <enclosure url="https://p.example/1.mp3" type="audio/mpeg" length="1"/>
    <itunes:image href="https://p.example/1.jpg"/></item>
  <item><title>Ep 2</title><link>https://p.example/2</link>
    <enclosure url="https://p.example/2.mp3?x=1" length="1"/></item>
  <item><title>Ep 3</title><link>https://p.example/3</link>
    <enclosure url="https://p.example/3.mp3" type="audio/mpeg"/>
    <enclosure url="https://p.example/3.png" type="image/png"/></item>
</channel></rss>"#;
        let items = parse_xml("https://p.example/feed", &Body::new(xml.into()));
        assert_eq!(items[0]["enclosure"], "https://p.example/1.jpg");
        assert_eq!(items[1]["enclosure"], Value::Null);
        assert_eq!(items[2]["enclosure"], "https://p.example/3.png");
        let regex = parse_rss("https://p.example/feed", &Body::new(xml.into()));
        assert_ne!(regex[0]["enclosure"], "https://p.example/1.mp3");
    }

    #[test]
    fn categories_are_plain_text() {
        let atom = r#"<?xml version="1.0"?><feed xmlns="http://www.w3.org/2005/Atom">
<entry><title>T</title><id>x</id><link rel="alternate" href="https://a/1"/>
<category term="AI"/><category term="ai-x" label="Policy"/><category term="AI"/></entry></feed>"#;
        let items = parse_atom("https://a/feed", &Body::new(atom.into()));
        assert_eq!(items[0]["categories"], json!(["AI", "Policy"]));
        let rss = r#"<?xml version="1.0"?><rss version="2.0"><channel><item><title>T</title>
<link>https://a/1</link><category domain="changelog-type">Improvement</category>
<category domain="changelog-label">copilot</category></item></channel></rss>"#;
        let items = parse_xml("https://a/rss", &Body::new(rss.into()));
        assert_eq!(items[0]["categories"], json!(["Improvement", "copilot"]));
        let (filter, _) = crate::filter::Filter::parse(
            &json!({ "Include": ["copilot"], "Fields": ["categories"] }),
        );
        assert!(filter.unwrap().accepts(&items[0], "", 0));
    }

    #[test]
    fn entries_sharing_a_link_get_their_own_identity() {
        let xml = r#"<?xml version="1.0"?><rss version="2.0"><channel>
<item><title>7.4-rc4</title><link>https://www.kernel.org/</link><guid isPermaLink="false">kernel.org,mainline,7.4-rc4</guid></item>
<item><title>7.3.2</title><link>https://www.kernel.org/</link><guid isPermaLink="false">kernel.org,stable,7.3.2</guid></item>
<item><title>Other</title><link>https://www.kernel.org/other</link><guid>g3</guid></item>
</channel></rss>"#;
        let url = "https://www.kernel.org/feeds/kdist.xml";
        let items = finish(url, parse_xml(url, &Body::new(xml.into())));
        let ids: Vec<String> = items
            .iter()
            .map(|e| crate::text::entry_identity(e, false))
            .collect();
        assert_ne!(ids[0], ids[1]);
        assert!(ids[0].ends_with("#kernel.org,mainline,7.4-rc4"), "{ids:?}");
        // A unique link keeps the identity it always had.
        assert_eq!(
            ids[2],
            crate::text::normalize_link("https://www.kernel.org/other")
        );
        assert_eq!(finish(url, items.clone()), items);
    }

    /// Notes under a day's heading have the day's address. The key that the
    /// parser made for one stays when a second one appears there.
    #[test]
    fn a_key_of_the_parser_stays() {
        let page = "https://help.example/notes";
        let note = |day: &str, title: &str| {
            let address = format!("{page}#{day}");
            json!({ "title": title, "link": address, "guid": address,
                "identityKey": format!("notes:{day}:{title}"), "contentSnippet": "Text." })
        };
        let former = |entry: &Value| -> Vec<String> {
            let former = crate::moved::former_identities(entry);
            former.map(str::to_string).collect()
        };
        let one = finish(page, vec![note("d2", "b"), note("d1", "a")]);
        let key = |entry: &Value| crate::text::entry_identity(entry, false);
        assert_eq!(key(&one[0]), "notes:d2:b");
        // What it was known by until 24.12.2026.
        assert_eq!(former(&one[0]), [format!("{page}#{page}#d2")]);
        assert_eq!(finish(page, one.clone()), one);
        let two = finish(
            page,
            vec![note("d2", "c"), note("d2", "b"), note("d1", "a")],
        );
        assert_eq!(key(&two[1]), "notes:d2:b");
        assert_eq!(key(&two[0]), "notes:d2:c");
        assert_eq!((former(&two[0]), former(&two[1])), (vec![], vec![]));
    }
}
