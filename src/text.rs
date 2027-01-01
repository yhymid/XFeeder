//! Text helpers: HTML stripping, entity decoding, link normalization, entry
//! identity (must match the identities stored by previous versions) and
//! permissive date parsing.

use std::sync::OnceLock;

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeZone, Utc};
use regex::Regex;
use serde_json::Value;
use sha1::{Digest, Sha1};
use url::Url;

use crate::js;
use crate::tag::{Attributes, find_ignore_case, tags};
use crate::words::pick;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

/// The matches a bounded pattern would find, from an unbounded `regex` and
/// a length check: `x{0,300}` over a Unicode class compiles to hundreds of
/// kilobytes (and milliseconds), `x*` to almost nothing. A match that does
/// not fit is no match at its start, so the search goes on from the next
/// character, as the bounded pattern's would. For patterns that never
/// match an empty string.
pub(crate) fn bounded_matches<'h>(
    regex: &'static Regex,
    haystack: &'h str,
    fits: impl Fn(&str) -> bool,
) -> impl Iterator<Item = regex::Match<'h>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            let found = regex.find_at(haystack, at)?;
            if fits(found.as_str()) {
                at = found.end().max(found.start() + 1);
                return Some(found);
            }
            at = found.start()
                + haystack[found.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
        }
    })
}

/// At most `max` characters (bytes first: no more bytes, no more chars).
pub(crate) fn at_most_chars(text: &str, max: usize) -> bool {
    text.len() <= max || text.chars().count() <= max
}

/// [`replace_matches`] where there may be one (`has`).
fn replace_if<'a>(
    has: bool,
    regex: &Regex,
    text: &'a str,
    replacement: impl FnMut(&str) -> Option<String>,
) -> std::borrow::Cow<'a, str> {
    match has {
        true => replace_matches(regex, text, replacement),
        false => text.into(),
    }
}

/// `regex.replace_all` for a replacement that needs only the matched text:
/// asking for capture groups costs a second search over every match. The
/// matches are the same; `None` keeps a match as it is.
pub(crate) fn replace_matches<'h>(
    regex: &Regex,
    text: &'h str,
    mut replace: impl FnMut(&str) -> Option<String>,
) -> std::borrow::Cow<'h, str> {
    let mut out = String::new();
    let mut last = 0;
    let mut changed = false;
    for found in regex.find_iter(text) {
        if let Some(new) = replace(found.as_str()) {
            if !changed {
                out.reserve(text.len() + 16);
                changed = true;
            }
            out.push_str(&text[last..found.start()]);
            out.push_str(&new);
            last = found.end();
        }
    }
    if !changed {
        return std::borrow::Cow::Borrowed(text);
    }
    out.push_str(&text[last..]);
    std::borrow::Cow::Owned(out)
}

/// Finds tags by their names, one after the other. By hand: patterns like
/// `(?is)<h[1-6]\b[^>]*>(.*?)</h[1-6]\s*>` go over what they find twice, and
/// most of them were a third of the work on a post's text.
/// Where a byte of ASCII is next in a text, from `from` on. (`str::find` takes
/// 16 bytes at a time, and the first and the last ones one by one: four times
/// the work between two tags.)
pub(crate) fn next_byte(text: &str, from: usize, byte: u8) -> Option<usize> {
    debug_assert!(byte.is_ascii());
    memchr::memchr(byte, text.as_bytes().get(from..)?).map(|at| from + at)
}

#[derive(Clone)]
pub(crate) struct TagFinder<'h> {
    html: &'h str,
    from: usize,
    /// The next `>`: one far away is looked for once, not for every `<`.
    close: usize,
}

impl<'h> TagFinder<'h> {
    pub(crate) fn new(html: &'h str) -> Self {
        Self {
            html,
            from: 0,
            close: 0,
        }
    }

    /// The next tag (an end, `</name>`, or not; `None`: either) whose name in
    /// small letters is `named` and that has `fitting` text after it.
    pub(crate) fn next(
        &mut self,
        ends: Option<bool>,
        named: impl Fn(&[u8]) -> bool,
        fitting: impl Fn(&str) -> bool,
    ) -> Option<std::ops::Range<usize>> {
        let bytes = self.html.as_bytes();
        loop {
            let start = next_byte(self.html, self.from, b'<')?;
            self.from = start + 1;
            let is_end = bytes.get(start + 1) == Some(&b'/');
            if ends.is_some_and(|ends| ends != is_end) {
                continue;
            }
            let name = start + 1 + usize::from(is_end);
            let mut letters = [0; "blockquote".len()];
            let word = |byte: &&u8| byte.is_ascii_alphanumeric() || **byte == b'_';
            let length = bytes[name..].iter().take(letters.len() + 1);
            let length = length.take_while(word).count();
            let Some(letters) = letters.get_mut(..length) else {
                continue;
            };
            for (to, byte) in letters.iter_mut().zip(&bytes[name..]) {
                *to = byte.to_ascii_lowercase();
            }
            if !named(letters) {
                continue;
            }
            let after = name + length;
            if self.close < after {
                self.close = next_byte(self.html, after, b'>')?;
            }
            if fitting(&self.html[after..self.close]) {
                self.from = self.close + 1;
                return Some(start..self.from);
            }
        }
    }

    /// The next element from its tag to the next end of such a one, and what
    /// is in it: `(?is)<(?:names)(?-u:\b)…>(.*?)</(?:names)\s*>`, where
    /// `opens` says what can stand after the name.
    fn element(
        &mut self,
        named: impl Fn(&[u8]) -> bool + Copy,
        opens: impl Fn(&str) -> bool,
    ) -> Option<Element<'h>> {
        let open = self.next(Some(false), named, opens)?;
        let end = self.next(Some(true), named, |rest| rest.trim_start().is_empty())?;
        Some(Element {
            whole: open.start..end.end,
            tag: &self.html[open.clone()],
            inner: &self.html[open.end..end.start],
        })
    }
}

pub(crate) struct Element<'h> {
    pub(crate) whole: std::ops::Range<usize>,
    pub(crate) tag: &'h str,
    pub(crate) inner: &'h str,
}

/// Nothing, or attributes after a space.
fn has_attributes(rest: &str) -> bool {
    rest.is_empty() || rest.starts_with(char::is_whitespace)
}

/// The elements of these names replaced; `None` keeps one as it is.
pub(crate) fn replace_elements<'h>(
    html: &'h str,
    named: impl Fn(&[u8]) -> bool + Copy,
    opens: impl Fn(&str) -> bool + Copy,
    mut replace: impl FnMut(&Element) -> Option<String>,
) -> std::borrow::Cow<'h, str> {
    let mut found = TagFinder::new(html);
    let mut out = String::new();
    let mut last = 0;
    while let Some(element) = found.element(named, opens) {
        if let Some(new) = replace(&element) {
            if last == 0 {
                out.reserve(html.len() + 16);
            }
            out.push_str(&html[last..element.whole.start]);
            out.push_str(&new);
            last = element.whole.end;
        }
    }
    if last == 0 {
        return html.into();
    }
    out.push_str(&html[last..]);
    out.into()
}

/// The elements of these names (in small letters) that are `wanted` by name
/// and tag, replaced, each from its tag to the first end of such a one; `None`
/// keeps one as it is. One in `alone` and one that ends itself (`/>`) are only
/// their tag, and one that never ends is left.
pub(crate) fn replace_named<'h>(
    html: &'h str,
    names: &[&str],
    alone: &[&str],
    wanted: impl Fn(&str, &str) -> bool,
    mut replace: impl FnMut(&str, &Element) -> Option<String>,
) -> std::borrow::Cow<'h, str> {
    let mut found = TagFinder::new(html);
    let mut out = String::new();
    let mut last = 0;
    // Nothing ends one of these any more: looked for once.
    let mut endless: Vec<&str> = Vec::new();
    let is_named = |letters: &[u8]| names.iter().any(|name| name.as_bytes() == letters);
    while let Some(open) = found.next(Some(false), is_named, |_| true) {
        let tag = &html[open.clone()];
        let is = |name: &&&str| {
            let (letters, behind) = tag.as_bytes()[1..].split_at(name.len().min(tag.len() - 1));
            letters.eq_ignore_ascii_case(name.as_bytes())
                && !behind
                    .first()
                    .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
        };
        let Some(&name) = names.iter().find(is).filter(|name| wanted(name, tag)) else {
            continue;
        };
        let mut element = Element {
            whole: open.clone(),
            tag,
            inner: "",
        };
        if !(alone.contains(&name) || tag.ends_with("/>")) {
            if endless.contains(&name) {
                continue;
            }
            let here = found.clone();
            let is_own = |letters: &[u8]| letters == name.as_bytes();
            let end = found.next(Some(true), is_own, |rest| rest.trim_start().is_empty());
            let Some(end) = end else {
                found = here;
                endless.push(name);
                continue;
            };
            element.inner = &html[open.end..end.start];
            element.whole.end = end.end;
        }
        if let Some(new) = replace(name, &element) {
            if last == 0 {
                out.reserve(html.len() + 16);
            }
            out.push_str(&html[last..element.whole.start]);
            out.push_str(&new);
            last = element.whole.end;
        }
    }
    if last == 0 {
        return html.into();
    }
    out.push_str(&html[last..]);
    out.into()
}

/// The opening tag and the inner text of a match of `<name…>(.*?)</name\s*>`
/// patterns whose opening tag cannot hold a `>`: it ends at the first `>`,
/// and the inner text ends at the last `</` (the closing tag ends the
/// match). The same parts the capture groups held.
fn tag_parts(whole: &str) -> (&str, &str) {
    let open = whole.find('>').map_or(whole.len(), |i| i + 1);
    let close = whole
        .rfind("</")
        .filter(|&i| i >= open)
        .unwrap_or(whole.len());
    (&whole[..open], &whole[open..close])
}

fn entity() -> &'static Regex {
    static ENTITY: OnceLock<Regex> = OnceLock::new();
    re(
        &ENTITY,
        r"&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[a-zA-Z][a-zA-Z0-9]{1,31});",
    )
}

/// Whether a text without a tag is HTML all the same: no `&` or `<` of it
/// stands for itself, and some `&` is there.
pub fn is_escaped(text: &str) -> bool {
    let signs = text.matches('&').count();
    let known = |found: &regex::Match<'_>| {
        let name = &found.as_str()[1..found.len() - 1];
        name.starts_with('#') || named_entity(name).is_some()
    };
    signs > 0 && !text.contains('<') && entity().find_iter(text).filter(known).count() == signs
}

pub fn decode_entities(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    replace_matches(entity(), text, |whole| {
        let name = &whole[1..whole.len() - 1];
        if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
            u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
        } else if let Some(dec) = name.strip_prefix('#') {
            dec.parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .map(String::from)
        } else {
            named_entity(name).map(String::from)
        }
    })
    .into_owned()
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "ndash" => "–",
        "mdash" => "—",
        "hellip" => "…",
        "laquo" => "«",
        "raquo" => "»",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "bdquo" => "„",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "euro" => "€",
        "pound" => "£",
        "middot" => "·",
        "bull" => "•",
        "deg" => "°",
        "times" => "×",
        "shy" => "",
        "zwnj" => "\u{200c}",
        "zwj" => "\u{200d}",
        _ => return html_entity(name),
    })
}

/// What an HTML entity stands for (`eacute`, `rarr`, `lstrok`), `None` for a
/// name the standard does not have. The HTML parser knows them all; each is
/// looked up once. (quick-xml has a table too, wrong for 444 names: `&pi;`
/// gives `<` and `&lstrok;` a control character, version 0.41.)
pub(crate) fn html_entity(name: &str) -> Option<&'static str> {
    static KNOWN: std::sync::Mutex<std::collections::BTreeMap<String, Option<&'static str>>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    /// The standard has 2,125 names; the rest of the room is for others.
    const ROOM: usize = 5_000;
    // The longest name is `CounterClockwiseContourIntegral`.
    if !(2..=31).contains(&name.len()) || !name.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return None;
    }
    let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = known.get(name) {
        return *found;
    }
    if known.len() >= ROOM {
        // Only made-up names take that much room.
        known.retain(|_, found| found.is_some());
    }
    let written = format!("&{name};");
    let read: String = scraper::Html::parse_fragment(&written)
        .root_element()
        .text()
        .collect();
    // An unknown name stays as it is, or loses its start to a short one
    // that needs no `;` (`&notit;` is `¬it;`).
    let found: Option<&'static str> = (read == ";" || !(read.is_empty() || read.ends_with(';')))
        .then(|| &*Box::leak(read.into_boxed_str()));
    known.insert(name.to_string(), found);
    found
}

/// Whether an element begins a line of its own.
fn is_block(name: &str) -> bool {
    let mut lower = [0; "blockquote".len()];
    let Some(lower) = lower.get_mut(..name.len()) else {
        return false;
    };
    for (to, byte) in lower.iter_mut().zip(name.bytes()) {
        *to = byte.to_ascii_lowercase();
    }
    matches!(
        &*lower,
        b"br"
            | b"p"
            | b"div"
            | b"li"
            | b"ul"
            | b"ol"
            | [b'h', b'1'..=b'6']
            | b"tr"
            | b"td"
            | b"th"
            | b"table"
            | b"blockquote"
            | b"section"
            | b"article"
            | b"header"
            | b"footer"
            | b"hr"
            | b"img"
            | b"pre"
    )
}

/// Whether an `href` needs its page to be an address.
fn is_relative(href: &str) -> bool {
    let href = href.trim();
    (!href.is_empty() && !href.starts_with('#') && !href.contains(':')) || href.starts_with("//")
}

/// `href`s made absolute against `base` (only web results; `#top`,
/// `mailto:` and other schemes stay as they are).
pub fn absolute_hrefs<'a>(html: &'a str, base: &Url) -> std::borrow::Cow<'a, str> {
    let mut out = String::new();
    let mut last = 0;
    for link in links(html, true) {
        let href = html[link.href.clone()].trim();
        // A link around only an image (an avatar, a screenshot) has no
        // text to show; it stays as it was and is left out.
        if !is_relative(href) || strip_html(&html[link.inner]).trim().is_empty() {
            continue;
        }
        let address = base.join(&decode_entities(href)).ok();
        if let Some(address) = address.filter(|u| matches!(u.scheme(), "http" | "https")) {
            out.push_str(&html[last..link.href.start]);
            out.push_str(&address.as_str().replace('"', "%22").replace('\'', "%27"));
            last = link.href.end;
        }
    }
    if last == 0 {
        return html.into();
    }
    out.push_str(&html[last..]);
    out.into()
}

/// A link of an HTML: all of it, its address and what is between its tags.
#[derive(Debug, PartialEq)]
struct Link {
    whole: std::ops::Range<usize>,
    href: std::ops::Range<usize>,
    inner: std::ops::Range<usize>,
}

/// The matches of `(?is)<a\b[^>]*?\bhref\s*=\s*["'][^"']+["'][^>]*>.*?</a\s*>`
/// (ASCII `\b`), also with an empty address when `empty`. By hand where the
/// tags are in order: the regex looks at every link twice, and again for its
/// parts.
fn links(html: &str, empty: bool) -> Vec<Link> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    static EMPTY: OnceLock<Regex> = OnceLock::new();
    links_by_hand(html, empty).unwrap_or_else(|| {
        let link = match empty {
            false => re(
                &LINK,
                r#"(?is)<a(?-u:\b)[^>]*?(?-u:\b)href\s*=\s*["']([^"']+)["'][^>]*>(.*?)</a\s*>"#,
            ),
            true => re(
                &EMPTY,
                r#"(?is)<a(?-u:\b)[^>]*?(?-u:\b)href\s*=\s*["']([^"']*)["'][^>]*>(.*?)</a\s*>"#,
            ),
        };
        let found = link.captures_iter(html).filter_map(|found| {
            Some(Link {
                whole: found.get(0)?.range(),
                href: found.get(1)?.range(),
                inner: found.get(2)?.range(),
            })
        });
        found.collect()
    })
}

/// `None`: a tag in another or a quote that does not end in its tag, which
/// the pattern reads in a way of its own.
fn links_by_hand(html: &str, empty: bool) -> Option<Vec<Link>> {
    let bytes = html.as_bytes();
    let word = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = next_byte(html, from, b'<') {
        from = at + 1;
        if !matches!(bytes.get(at + 1), Some(b'a' | b'A')) || bytes.get(at + 2).is_some_and(word) {
            continue;
        }
        let Some(tag) = next_byte(html, at + 2, b'>').map(|end| &html[at + 2..end]) else {
            break;
        };
        if tag.contains('<') {
            return None;
        }
        let mut names = tag.as_bytes().windows(4).enumerate();
        let href = loop {
            let Some((name, _)) = names.find(|(_, name)| name.eq_ignore_ascii_case(b"href")) else {
                break None;
            };
            // Not `data-xhref`.
            if name > 0 && word(&tag.as_bytes()[name - 1]) {
                continue;
            }
            let value = tag[name + 4..].trim_start().strip_prefix('=');
            let value = value.and_then(|value| value.trim_start().strip_prefix(['"', '\'']));
            let Some(value) = value else { continue };
            let end = value.find(['"', '\''])?;
            if end > 0 || empty {
                let start = at + 2 + tag.len() - value.len();
                break Some(start..start + end);
            }
        };
        let Some(href) = href else { continue };
        let start = at + 2 + tag.len() + 1;
        let mut ends = html[start..].match_indices("</").filter_map(|(end, _)| {
            let rest = html[start + end + 2..].strip_prefix(['a', 'A'])?;
            let rest = rest.trim_start().strip_prefix('>')?;
            Some((start + end, html.len() - rest.len()))
        });
        // Without an end there is none for a later one either.
        let Some((inner, end)) = ends.next() else {
            break;
        };
        found.push(Link {
            whole: at..end,
            href,
            inner: start..inner,
        });
        from = end;
    }
    Some(found)
}

/// Whether `text` has U+200B–U+200F, U+202A–U+202E, U+2060, U+2066–U+2069
/// or U+FEFF, checked on the UTF-8 bytes (`E2 80 8B`…, `EF BB BF`): most
/// texts have no `E2` or `EF` byte at all.
fn has_invisible(text: &str) -> bool {
    let bytes = text.as_bytes();
    if !bytes.contains(&0xE2) && !bytes.contains(&0xEF) {
        return false;
    }
    // (Quotes and dashes begin with the same byte: every few hundred.)
    let mut leads = bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| matches!(b, 0xE2 | 0xEF));
    leads.any(|(at, _)| {
        matches!(
            bytes[at..],
            [0xE2, 0x80, 0x8B..=0x8F | 0xAA..=0xAE, ..]
                | [0xE2, 0x81, 0xA0 | 0xA6..=0xA9, ..]
                | [0xEF, 0xBB, 0xBF, ..]
        )
    })
}

/// Signs of an icon font (a thumb or an arrow by its number in that font) go
/// from a post: Discord has another font and shows a box or nothing. A bold
/// or a link that held nothing else goes with them. (U+F8FF stays: Apple's
/// devices have their sign there.)
pub fn without_icons(text: &str) -> std::borrow::Cow<'_, str> {
    let icon = |c: char| matches!(c, '\u{e000}'..='\u{f8fe}');
    if !tidy() || !text.contains(icon) {
        return text.into();
    }
    let space = |c: char| matches!(c, ' ' | '\t');
    let (mut out, mut rest) = (String::with_capacity(text.len()), text);
    while let Some(at) = rest.find(icon) {
        let before = rest[..at].trim_end_matches(space);
        let after = rest[at..].trim_start_matches(|c| icon(c) || space(c));
        let spaced = before.len() < at || rest[..rest.len() - after.len()].ends_with(space);
        out.push_str(before);
        rest = after;
        let line = out.rsplit('\n').next().unwrap_or_default();
        let bold = line.matches("**").count() % 2 == 1;
        let (begins, ends) = (bold && out.ends_with("**"), bold && rest.starts_with("**"));
        if begins && ends {
            out.truncate(out.len() - 2);
            rest = &rest[2..];
        } else if out.ends_with('[')
            && let Some(end) = rest.strip_prefix("](").and_then(|link| link.find(')'))
        {
            out.pop();
            rest = &rest[end + 3..];
        } else if spaced
            && !(begins || ends || line.is_empty() || line.ends_with('['))
            && !rest.starts_with(['\n', ']'])
        {
            out.push(' ');
        }
    }
    out.push_str(rest);
    out.into()
}

/// Invisible characters that only cause trouble go: zero-width spaces, the
/// BOM, bidi overrides and isolates (`dev \u{202E}txt.exe` spoofing), and
/// lines made only of direction marks. A zero-width joiner stays between two
/// non-ASCII characters (🧑‍🎨, 🐈‍⬛ were split into two emoji) and a
/// non-joiner between two letters (Persian).
pub fn clean_invisible(text: &str) -> String {
    // Most texts have none of these characters: nothing to drop or check.
    if !has_invisible(text) {
        return text.to_string();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    for (i, &c) in chars.iter().enumerate() {
        let prev = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i + 1).copied();
        let keep = match c {
            '\u{200b}'
            | '\u{2060}'
            | '\u{feff}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}' => false,
            '\u{200d}' => {
                let symbol =
                    |c: Option<char>| c.is_some_and(|c| !c.is_ascii() && !c.is_whitespace());
                symbol(prev) && symbol(next)
            }
            '\u{200c}' => {
                let letter =
                    |c: Option<char>| c.is_some_and(|c| !c.is_ascii() && c.is_alphabetic());
                letter(prev) && letter(next)
            }
            _ => true,
        };
        if keep {
            out.push(c);
        }
    }
    if !out.contains(['\u{200e}', '\u{200f}']) {
        return out;
    }
    out.split('\n')
        .map(|line| {
            if line
                .chars()
                .all(|c| c.is_whitespace() || c == '\u{200e}' || c == '\u{200f}')
            {
                ""
            } else {
                line
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Remove markup like `string-strip-html`: script/style bodies and comments
/// disappear, block tags become whitespace, inline tags vanish.
pub fn strip_html(input: &str) -> String {
    static DROP: OnceLock<Regex> = OnceLock::new();
    if !input.contains('<') {
        return js::trim(&decode_entities(input)).to_string();
    }
    let stripped = without_tags(input, true).unwrap_or_else(|| {
        let drop = re(
            &DROP,
            r"(?is)<!--.*?-->|<script(?-u:\b)[^>]*>.*?</script\s*>|<style(?-u:\b)[^>]*>.*?</style\s*>",
        );
        without_tags(&drop.replace_all(input, " "), false).unwrap_or_default()
    });
    // Runs of blanks with a line break become one line break (the old
    // SPACES pattern, by hand: `newline_runs`).
    let text = newline_runs(&stripped);
    js::trim(&decode_entities(&text)).to_string()
}

/// The text between the tags, with a line break for one that begins a line.
/// They are found by hand (`tag_at`, the old TAG pattern). `None` (only when
/// `whole`): there may be a comment, a script or a style sheet, which have to
/// go first with all that is in them; most texts have none.
fn without_tags(text: &str, whole: bool) -> Option<String> {
    let mut stripped = String::with_capacity(text.len());
    let (mut last, mut from) = (0, 0);
    while let Some(at) = next_byte(text, from, b'<') {
        // (Also one in a tag: `title="<!-- … -->"`.)
        if whole && may_be_dropped(&text.as_bytes()[at + 1..]) {
            return None;
        }
        from = at + 1;
        if at < last {
            continue;
        }
        let Some((end, name, name_end)) = tag_at(text, at) else {
            continue;
        };
        stripped.push_str(&text[last..at]);
        last = end;
        if is_block(&text[name..name_end]) {
            stripped.push('\n');
        }
    }
    stripped.push_str(&text[last..]);
    Some(stripped)
}

/// Whether `<!--`, `<script` or `<style` may begin with these bytes after the
/// `<`. (`ſ`, the bytes `C5 BF`, is an `s` for a pattern without cases.)
fn may_be_dropped(tag: &[u8]) -> bool {
    matches!(
        tag,
        [b'!', b'-', ..]
            | [0xC5, ..]
            | [b's' | b'S', b'c' | b'C', ..]
            | [b's' | b'S', b't' | b'T', b'y' | b'Y', ..]
    )
}

/// `\s{2,}|[\s&&[^ ]]` replaced by one space, without the regex: every run
/// of whitespace (Unicode `White_Space`, the same set as `\s`) becomes one
/// space, and a lone space stays as it is. Borrowed when nothing changes.
pub(crate) fn collapse_ws(text: &str) -> std::borrow::Cow<'_, str> {
    // Bytes that can start whitespace: ASCII `\t\n\x0B\x0C\r ` and the lead
    // bytes of U+0085/U+00A0 (C2), U+1680 (E1), U+2000–U+205F (E2) and
    // U+3000 (E3). Text between them is skipped a byte at a time on a table.
    const fn starts() -> [bool; 256] {
        let mut table = [false; 256];
        let mut b = 0x09;
        while b <= 0x0D {
            table[b] = true;
            b += 1;
        }
        table[0x20] = true;
        table[0xC2] = true;
        table[0xE1] = true;
        table[0xE2] = true;
        table[0xE3] = true;
        table
    }
    static STARTS: [bool; 256] = starts();
    let bytes = text.as_bytes();
    let space_at = |i: usize| -> Option<usize> {
        match bytes[i] {
            b' ' | b'\t' | b'\n' | 0x0B | 0x0C | b'\r' => Some(1),
            _ => text[i..]
                .chars()
                .next()
                .filter(|c| c.is_whitespace())
                .map(char::len_utf8),
        }
    };
    let mut out: Option<String> = None;
    let (mut last, mut i) = (0, 0);
    loop {
        while i < bytes.len() && !STARTS[usize::from(bytes[i])] {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        // One space between two words, as nearly always.
        if bytes[i] == b' ' && bytes.get(i + 1).is_some_and(|b| !STARTS[usize::from(*b)]) {
            i += 2;
            continue;
        }
        let Some(len) = space_at(i) else {
            i += 1;
            continue;
        };
        let (start, mut end, mut count) = (i, i + len, 1);
        while end < bytes.len()
            && STARTS[usize::from(bytes[end])]
            && let Some(len) = space_at(end)
        {
            end += len;
            count += 1;
        }
        if count > 1 || bytes[start] != b' ' {
            let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
            out.push_str(&text[last..start]);
            out.push(' ');
            last = end;
        }
        i = end;
    }
    match out {
        None => std::borrow::Cow::Borrowed(text),
        Some(mut out) => {
            out.push_str(&text[last..]);
            std::borrow::Cow::Owned(out)
        }
    }
}

/// `[ \t\u{a0}]+\n[ \t\n\u{a0}]*|\n[ \t\n\u{a0}]+` replaced by `\n`, without the
/// regex: every run of spaces, tabs, no-break spaces and line breaks that
/// holds a line break becomes one line break (a lone `\n` is already one).
fn newline_runs(text: &str) -> std::borrow::Cow<'_, str> {
    let bytes = text.as_bytes();
    let mut out: Option<String> = None;
    let (mut last, mut from) = (0, 0);
    // From one line break to the next: most of a text is neither.
    while let Some(at) = next_byte(text, from, b'\n') {
        let mut start = at;
        while start > from {
            start -= match bytes[start - 1] {
                b' ' | b'\t' => 1,
                0xA0 if start > from + 1 && bytes[start - 2] == 0xC2 => 2,
                _ => break,
            };
        }
        let mut end = at + 1;
        while end < bytes.len() {
            end += match bytes[end] {
                b' ' | b'\t' | b'\n' => 1,
                0xC2 if bytes.get(end + 1) == Some(&0xA0) => 2,
                _ => break,
            };
        }
        if end - start > 1 {
            let out = out.get_or_insert_with(|| String::with_capacity(text.len()));
            out.push_str(&text[last..start]);
            out.push('\n');
            last = end;
        }
        from = end;
    }
    match out {
        None => std::borrow::Cow::Borrowed(text),
        Some(mut out) => {
            out.push_str(&text[last..]);
            std::borrow::Cow::Owned(out)
        }
    }
}

/// The tag `(?s)</?[A-Za-z][A-Za-z0-9:-]*(?:\s[^>]*)?/?>|<![^>]*>` matches at
/// `at` (a `<`), found by hand: its end and the name's range (empty for
/// `<!…>`).
fn tag_at(text: &str, at: usize) -> Option<(usize, usize, usize)> {
    let bytes = text.as_bytes();
    let close_after = |from: usize| text[from..].find('>').map(|i| from + i + 1);
    let mut i = at + 1;
    if bytes.get(i) == Some(&b'!') {
        return close_after(i + 1).map(|end| (end, i, i));
    }
    if bytes.get(i) == Some(&b'/') {
        i += 1;
    }
    let name = i;
    if !bytes.get(i).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    while bytes
        .get(i)
        .is_some_and(|&b| b.is_ascii_alphanumeric() || b == b':' || b == b'-')
    {
        i += 1;
    }
    let name_end = i;
    match bytes.get(i) {
        Some(b'>') => Some((i + 1, name, name_end)),
        Some(b'/') if bytes.get(i + 1) == Some(&b'>') => Some((i + 2, name, name_end)),
        Some(_) if text[i..].chars().next().is_some_and(char::is_whitespace) => {
            close_after(i).map(|end| (end, name, name_end))
        }
        _ => None,
    }
}

/// Readable text from HTML for message bodies: one line per paragraph or
/// list item (`• `), no empty lines, no invisible characters.
pub fn html_to_text(input: &str) -> String {
    // (Its marks are its own.)
    if may_have_marks(input) && (input.contains(LIST_MARK) || input.contains(LIST_END)) {
        return lines_of(&input.replace([LIST_MARK, LIST_END], ""));
    }
    lines_of(input)
}

/// [`html_to_text`] of an HTML without the marks of lists.
fn lines_of(input: &str) -> String {
    static PRE: OnceLock<Regex> = OnceLock::new();
    // In HTML a line break in the source is just a space (GitHub's activity
    // feed breaks lines between every tag); only `<pre>` keeps them.
    let input: std::borrow::Cow<str> = if input.contains('<') {
        let pre = re(&PRE, r"(?is)<pre(?-u:\b).*?</pre\s*>");
        // Whitespace runs become one space (`collapse_ws`, the old WS
        // pattern `\s{2,}|[\s&&[^ ]]` by hand).
        let mut out = String::with_capacity(input.len());
        let mut last = 0;
        for m in pre.find_iter(input) {
            out.push_str(&collapse_ws(&input[last..m.start()]));
            out.push_str(m.as_str());
            last = m.end();
        }
        out.push_str(&collapse_ws(&input[last..]));
        out.into()
    } else {
        input.into()
    };
    // WordPress feeds (blender.org) start every body with `<?xml encoding="utf-8"?>`.
    static PI: OnceLock<Regex> = OnceLock::new();
    let input = match input.contains("<?") {
        true => re(&PI, r"(?s)<\?.*?\?>").replace_all(&input, ""),
        false => input,
    };
    let marked = list_markers(&input);
    let mut text = strip_html(&marked);
    if has_invisible(&text) {
        text = clean_invisible(&text);
    }
    // Steam escapes BBCode brackets in its HTML ("\[ MAPS ]").
    if text.contains('\\') {
        text = text.replace("\\[", "[").replace("\\]", "]");
    }
    let mut out = String::with_capacity(text.len());
    // Where its last line begins.
    let mut line_start = 0;
    let mut bullet: Option<&str> = None;
    // The last line is an item that is over.
    let mut ended = false;
    for line in text.lines() {
        if may_have_marks(line) {
            // A list marker keeps its EM SPACE indent (`\s` would flatten it).
            let label = line.trim_matches(|c: char| c.is_ascii_whitespace());
            if let Some(label) = label.strip_prefix(LIST_MARK) {
                bullet = Some(label);
                continue;
            }
            // An item without text (an icon) leaves its bullet to nothing
            // that comes after it.
            if line.contains(LIST_END) {
                (bullet, ended) = (None, true);
                continue;
            }
        }
        let line = collapse_ws(line);
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // Markup escaped twice in the feed (Cursor: `&lt;figure&gt;&lt;video
        // …&gt;`) is left after one decode; a line of only such tags goes.
        // Text like `<DmgType>` is not a known tag and stays.
        static LEFTOVER: OnceLock<Regex> = OnceLock::new();
        if line.starts_with('<')
            && re(
                &LEFTOVER,
                r"(?i)^(?:\s*</?(?:figure|figcaption|video|audio|source|track|img|iframe|picture|div|p|span|br)(?-u:\b)[^<>]*>)+\s*$",
            )
            .is_match(line)
        {
            continue;
        }
        // "• 7f3a037" + "docs: crop…" (a commit id on its own) → one line.
        if bullet.is_none()
            && !ended
            && let Some(word) = out[line_start..].strip_prefix("• ")
            && !word.contains(' ')
            && word.len() <= 12
        {
            out.push(' ');
            out.push_str(line);
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        line_start = out.len();
        if let Some(label) = bullet.take() {
            out.push_str(label);
            out.push(' ');
        }
        out.push_str(line);
        ended = false;
    }
    out
}

/// Marks a list item on its own line; the rest of the line is the item's
/// prefix (indent and label).
const LIST_MARK: char = '\u{E020}';
/// The end of an item, on a line of its own.
const LIST_END: char = '\u{E01A}';
/// Nested lists are indented with EM SPACE (Discord trims ordinary spaces
/// and would read four of them as code).
const LIST_INDENT: char = '\u{2003}';

/// `<li>` becomes a marker line carrying its prefix: `• `, `◦ ` and `▪ ` by
/// depth for bullets, `1. `, `2. `… for ordered lists (`start` honoured),
/// indented one EM SPACE per level below the first (at most two).
fn list_markers(input: &str) -> std::borrow::Cow<'_, str> {
    static START: OnceLock<Regex> = OnceLock::new();
    let mut stack: Vec<Option<u64>> = Vec::new();
    let mut out = String::new();
    let (mut last, mut from) = (0, 0);
    while let Some((start, close, name)) = next_list_tag(input, from) {
        // `(?i)<(/?)(ul|ol|li)\b([^>]*)>` by hand.
        let Some(end) = input[start..].find('>').map(|at| start + at + 1) else {
            break;
        };
        if last == 0 {
            out.reserve(input.len() + input.len() / 8);
        }
        out.push_str(&input[last..start]);
        (last, from) = (end, end);
        let tag = &input[start..end];
        let attributes = &tag[3 + usize::from(close)..tag.len() - 1];
        match (close, &name) {
            (false, b"ul") => stack.push(None),
            (false, b"ol") => {
                let start = re(&START, r#"(?i)(?-u:\b)start\s*=\s*["']?([0-9]{1,6})"#)
                    .captures(attributes)
                    .and_then(|s| s[1].parse::<u64>().ok())
                    .unwrap_or(1);
                stack.push(Some(start.saturating_sub(1)));
            }
            (true, _) => {
                if name != *b"li" {
                    stack.pop();
                }
                out.push_str(tag);
                out.push('\n');
                out.push(LIST_END);
                out.push('\n');
                continue;
            }
            (false, _) => {
                let depth = stack.len().clamp(1, 3) - 1;
                out.push('\n');
                out.push(LIST_MARK);
                out.extend(std::iter::repeat_n(LIST_INDENT, depth));
                match stack.last_mut() {
                    Some(Some(n)) => {
                        *n += 1;
                        out.push_str(&n.to_string());
                        out.push('.');
                    }
                    _ => out.push_str(["•", "◦", "▪"][depth]),
                }
                out.push('\n');
                continue;
            }
        }
        // List tags themselves are block breaks, like before.
        out.push_str(tag);
    }
    if last == 0 {
        return input.into();
    }
    out.push_str(&input[last..]);
    out.into()
}

/// The next tag of a list from `from` on: where it is, whether it ends the
/// element, and its name.
fn next_list_tag(html: &str, mut from: usize) -> Option<(usize, bool, [u8; 2])> {
    let bytes = html.as_bytes();
    loop {
        let at = next_byte(html, from, b'<')?;
        from = at + 1;
        let close = bytes.get(from) == Some(&b'/');
        let name = from + usize::from(close);
        let (Some(first), Some(second)) = (bytes.get(name), bytes.get(name + 1)) else {
            continue;
        };
        let name_of = [first.to_ascii_lowercase(), second.to_ascii_lowercase()];
        let ends = |byte: &u8| !byte.is_ascii_alphanumeric() && *byte != b'_';
        if matches!(&name_of, b"ul" | b"ol" | b"li") && bytes.get(name + 2).is_none_or(ends) {
            return Some((at, close, name_of));
        }
    }
}

// Markers that survive `strip_html` (they are not tags) and become Discord
// markdown afterwards.
const HEAD_OPEN: char = '\u{E010}';
const HEAD_CLOSE: char = '\u{E011}';
const LINK_OPEN: char = '\u{E012}';
const LINK_MID: char = '\u{E013}';
const LINK_CLOSE: char = '\u{E014}';
/// Where a link around the page was (`is_page_mark`): it goes with the
/// brackets around it (`<sup>[<a href="#fn1">1</a>]</sup>`).
const PAGE_MARK: char = '\u{E015}';

/// `Settings.TidyPosts` (on unless `false`): post texts without what only
/// leads around the page or back to it: links with nothing to read (the
/// address of a picture was printed), a heading's `¶` and footnote numbers
/// ("Python1"), the words for a browser without video, and first and last
/// lines like "The post X first appeared on Y" (`parsers::finish`). Embedded
/// players become a line with a link. `false` = the texts as they were.
static TIDY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_tidy(root: &Value) {
    let on = js::get(js::get(root, "Settings"), "TidyPosts") != &Value::Bool(false);
    TIDY.store(on, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn tidy() -> bool {
    TIDY.load(std::sync::atomic::Ordering::Relaxed)
}

/// Post text for Discord: like [`html_to_text`], plus headings (`<h1>`–`<h6>`,
/// a paragraph or line that is only bold, `<Section name>` lines) in bold,
/// links with their own text as `[text](url)` and a line that is only a URL
/// as a short named link. Telegram and delivery identities keep using the
/// plain `contentSnippet`.
pub fn html_to_rich(input: &str) -> String {
    rich_from(input, tidy())
}

/// Whether the text of `html` starts and ends with a space, inside its tags.
fn spaced_ends(html: &str) -> (bool, bool) {
    let (mut head, mut tail) = (html, html);
    while head.starts_with('<')
        && let Some(end) = head.find('>')
    {
        head = &head[end + 1..];
    }
    while tail.ends_with('>')
        && let Some(start) = tail.rfind('<')
    {
        tail = &tail[..start];
    }
    (
        head.starts_with(char::is_whitespace) || head.starts_with("&nbsp;"),
        tail.ends_with(char::is_whitespace) || tail.ends_with("&nbsp;"),
    )
}

/// A feed that cuts its HTML by length can end inside a tag ("…</str..."),
/// which would be shown as text.
pub(crate) fn without_cut_tag(html: &str) -> std::borrow::Cow<'_, str> {
    const LONGEST: usize = 600;
    let trimmed = html.trim_end();
    let Some(at) = trimmed.rfind('<') else {
        return html.into();
    };
    let tag = &trimmed[at + 1..];
    let name = tag.trim_end_matches(['.', '…']);
    let begins_a_tag = name.strip_prefix('/').unwrap_or(name);
    let begins_a_tag = name.len() < tag.len()
        && (begins_a_tag.is_empty() || begins_a_tag.starts_with(|c: char| c.is_ascii_alphabetic()));
    if tag.contains('>') || tag.len() > LONGEST || !begins_a_tag {
        return html.into();
    }
    let kept = trimmed[..at].trim_end();
    match kept.ends_with(['.', '…']) {
        true => kept.into(),
        false => format!("{kept}…").into(),
    }
}

/// `[shortcode id="5877305"/]`: what the Pepper sites leave in a deal's text
/// of a picture or a video that stood there.
pub(crate) fn without_shortcodes(text: &str) -> std::borrow::Cow<'_, str> {
    static SHORTCODE: OnceLock<Regex> = OnceLock::new();
    if !text.contains("[shortcode ") {
        return text.into();
    }
    let shortcode = re(
        &SHORTCODE,
        r#"\[shortcode id=(?:"|&quot;)?[0-9]+(?:"|&quot;)?\s*/?\]"#,
    );
    shortcode.replace_all(text, "")
}

/// Text escaped twice has "Killzone&apos;a" (gry-online.pl). Between two
/// letters it is an apostrophe, and "5:1 -&gt; 5:7" has an arrow (Weszło);
/// other entities may be what a text is about.
fn with_apostrophes(line: &str) -> Option<String> {
    const NAMES: [&str; 6] = ["apos;", "#39;", "#039;", "#x27;", "rsquo;", "#8217;"];
    let mut out = String::new();
    let mut last = 0;
    for (at, _) in line.match_indices('&') {
        let rest = &line[at + 1..];
        let before = line[..at].chars().next_back();
        if rest.starts_with("gt; ") && matches!(before, Some('-' | '=')) {
            out.push_str(&line[last..at]);
            out.push('>');
            last = at + 1 + "gt;".len();
            continue;
        }
        let Some(name) = NAMES.iter().find(|name| rest.starts_with(**name)) else {
            continue;
        };
        let after = rest[name.len()..].chars().next();
        if [before, after]
            .iter()
            .all(|c| c.is_some_and(char::is_alphabetic))
        {
            out.push_str(&line[last..at]);
            out.push('\'');
            last = at + 1 + name.len();
        }
    }
    (last > 0).then(|| out + &line[last..])
}

/// Who copies the table of a product from Amazon into a deal copies a script
/// of the page along: "4,2 (1 456) var dpAcr…; P.when('A').execute(function(A)
/// { … }); 4,2 of 5 stars" (dealabs).
fn without_script(line: &str) -> Option<String> {
    let (before, script) = line.split_once("P.when(")?;
    let after = script[script.rfind("});")? + 3..].trim_start();
    let before = before.trim_end();
    let before = match before.rsplit_once(" var ") {
        Some((text, name)) if name.ends_with(';') && !name.contains(' ') => text,
        _ => before,
    };
    Some(format!("{before} {after}").trim_end().to_string())
}

/// Menus, buttons and drawings are no text: a button says "Copy to
/// clipboard", the letters of a diagram come one by one. A button in a
/// sentence stays, and one that is or holds a link. `None`: there are none.
fn without_controls(html: &str) -> Option<String> {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = re(&TAG, r"(?i)<(/?)(nav|button|select|svg)(?:\s[^>]*)?>");
    let mut out = String::new();
    let mut last = 0;
    // The element that is open: its name, start and how many of the name.
    let mut open: Option<(&str, usize, usize)> = None;
    for found in tag.captures_iter(html) {
        let whole = found.get(0).expect("the whole match");
        let name = found.get(2).map_or("", |name| name.as_str());
        let closes = found.get(1).is_some_and(|slash| !slash.is_empty());
        if !closes && whole.as_str().ends_with("/>") {
            continue;
        }
        let Some((outer, start, depth)) = &mut open else {
            if !closes {
                open = Some((name, whole.start(), 1));
            }
            continue;
        };
        if !outer.eq_ignore_ascii_case(name) {
            continue;
        }
        if !closes {
            *depth += 1;
            continue;
        }
        *depth -= 1;
        if *depth > 0 {
            continue;
        }
        let start = *start;
        // In a sentence or a link, or with a link in it.
        let before = html[..start].trim_end();
        let tag_before = before.rfind('<').map_or("", |at| &before[at..]);
        let said = name.eq_ignore_ascii_case("button")
            && (!(before.is_empty() || before.ends_with('>'))
                || tag_before.starts_with("<a ")
                || html[start..whole.start()].contains("<a "));
        if !said {
            out.push_str(&html[last..start]);
            out.push(' ');
            last = whole.end();
        }
        open = None;
    }
    if last == 0 {
        return None;
    }
    out.push_str(&html[last..]);
    Some(out)
}

/// Which elements an HTML may have, by the first letters of its tags: one
/// look at each `<` instead of one search of the whole text for every step
/// of [`rich_from`] that most texts do not need.
#[derive(Default)]
struct Tags {
    control: bool,
    pre: bool,
    code: bool,
    player: bool,
    quote: bool,
    heading: bool,
    bold: bool,
    strike: bool,
    link: bool,
    table: bool,
    terms: bool,
    small: bool,
}

impl Tags {
    fn of(html: &str) -> Self {
        let mut tags = Self::default();
        let bytes = html.as_bytes();
        for (at, _) in html.match_indices('<') {
            let letter = |n: usize| bytes.get(at + n).map_or(0, u8::to_ascii_lowercase);
            match [letter(1), letter(2), letter(3)] {
                [b'n', b'a', b'v'] | [b's', b'e', b'l'] | [b'b', b'u', b't'] => tags.control = true,
                [b's', b'v', b'g'] => (tags.control, tags.player) = (true, true),
                [b'p', b'r', b'e'] => tags.pre = true,
                [b'c', b'o', b'd'] | [b'k', b'b', b'd'] | [b's', b'a', b'm'] => tags.code = true,
                [b't', b't', next] if !next.is_ascii_alphanumeric() => tags.code = true,
                [b'i', b'f', b'r']
                | [b'l', b'i', b't']
                | [b'v', b'i', b'd']
                | [b'c', b'a', b'n']
                | [b'a', b'u', b'd'] => {
                    tags.player = true;
                }
                [b'b', b'l', b'o'] => tags.quote = true,
                [b'h', b'1'..=b'6', _] => tags.heading = true,
                [b's', b't', b'r'] => (tags.bold, tags.strike) = (true, true),
                [b'b', next, _] if !next.is_ascii_alphanumeric() => tags.bold = true,
                [b's', b'>', _] | [b'd', b'e', b'l'] => tags.strike = true,
                [b'a', next, _] if !next.is_ascii_alphanumeric() => tags.link = true,
                [b't', b'a', b'b'] => tags.table = true,
                [b'd', b't', next] if !next.is_ascii_alphanumeric() => tags.terms = true,
                [b's', b'u', b'p' | b'b'] | [b'm', b'a', b't'] => tags.small = true,
                _ => {}
            }
        }
        tags
    }
}

fn rich_from(input: &str, tidy: bool) -> String {
    static HEADING: OnceLock<Regex> = OnceLock::new();
    static BOLD_LINE: OnceLock<Regex> = OnceLock::new();
    // The private-use characters below mark headings, links and kept bold
    // while a text is built; a feed must not be able to send them.
    let private = |c: char| ('\u{E010}'..='\u{E022}').contains(&c);
    let cleaned: std::borrow::Cow<str> = if may_have_marks(input) && input.contains(private) {
        input.replace(private, "").into()
    } else {
        input.into()
    };
    let input = match tidy {
        true => without_cut_tag(cleaned.as_ref()),
        false => cleaned.as_ref().into(),
    };
    let input = match tidy
        .then(|| crate::steam_tables::as_tables(&input))
        .flatten()
    {
        Some(tables) => tables.into(),
        None => input,
    };
    let tags = Tags::of(&input);
    let input = match (tidy && tags.control)
        .then(|| without_controls(&input))
        .flatten()
    {
        Some(rest) => rest.into(),
        None => input,
    };
    let input = match tidy {
        true => without_shortcodes(&input),
        false => input.as_ref().into(),
    };
    // Some feeds cut a text in the middle of a letter: "do grona dost\u{fffd}...".
    let input = match tidy && input.contains('\u{fffd}') {
        true => ["...", "…", "</p>"]
            .iter()
            .fold(input.into_owned(), |text, end| {
                text.replace(&format!("\u{fffd}{end}"), end)
            })
            .into(),
        false => input,
    };
    // React's marks between two texts: “<!-- -->the<!-- -->”.
    let input = match tidy && input.contains("<!-- -->") {
        true => input.replace("<!-- -->", "").into(),
        false => input,
    };
    let input = match tidy && tags.terms {
        true => terms(&input).into(),
        false => input,
    };
    let input = match tidy && tags.small {
        true => crate::formula::written(&input),
        false => input,
    };
    let input = input.as_ref();
    // Code keeps its lines and indent and is not escaped: each `<pre>` is
    // set aside and comes back as a fenced block.
    let mut code: Vec<String> = Vec::new();
    // GitHub commit messages are prose in `<pre style="white-space:pre-wrap">`;
    // they stay text.
    let input = match tags.pre {
        true => replace_elements(
            input,
            |name| name == b"pre",
            |_| true,
            |pre| {
                if pre.tag["<pre".len()..]
                    .to_ascii_lowercase()
                    .contains("pre-wrap")
                {
                    let flowing = tidy.then(|| crate::wrapped::prose(pre.inner)).flatten()?;
                    return Some(format!("{}{flowing}</pre>", pre.tag));
                }
                code.push(code_text(pre.inner));
                Some(format!("<p>{CODE_MARK}{}{CODE_MARK}</p>", code.len() - 1))
            },
        ),
        false => input.into(),
    };
    let input = match tidy && tags.player {
        true => players(&input),
        false => input,
    };
    let input = match tidy.then(|| without_captions(&input)).flatten() {
        Some(rest) => rest.into(),
        None => input,
    };
    // A quote's lines get `> ` once they are built.
    let quoted = |quote: &Element| {
        let inner = quote.inner;
        Some(format!(
            "<div>{QUOTE_OPEN}</div>{inner}<div>{QUOTE_CLOSE}</div>"
        ))
    };
    let input = match tags.quote {
        true => replace_elements(&input, |name| name == b"blockquote", |_| true, quoted),
        false => input,
    };
    let input = input.as_ref();
    // `<hN>`, and Steam's RSS form `<div class="bb_h1">` (557 of 564
    // headings in the 11 Steam RSS feeds, 27.11).
    let heading = |text: &str| Some(format!("<p>{HEAD_OPEN}{text}{HEAD_CLOSE}</p>"));
    let html = if input.contains("bb_h") {
        let headings = re(
            &HEADING,
            r#"(?is)<h[1-6](?-u:\b)[^>]*>(.*?)</h[1-6]\s*>|<div\s+class=["']bb_h[1-6]["'][^>]*>([^<]*(?:<(?:[^d/]|/[^d])[^<]*)*?)</div\s*>"#,
        );
        replace_matches(headings, input, |whole| heading(tag_parts(whole).1))
    } else if tags.heading {
        let named = |name: &[u8]| matches!(name, [b'h', b'1'..=b'6']);
        replace_elements(input, named, |_| true, |found| heading(found.inner))
    } else {
        input.into()
    };
    let html = match tags.bold.then(|| plain_bold(&html)).flatten() {
        Some(plain) => plain.into(),
        None => html,
    };
    // The bold text is `[^<]{1,100}`, checked after the match (see
    // [`bounded_matches`]).
    let bold = re(
        &BOLD_LINE,
        r"(?is)(^|<br\s*/?>|<p(?-u:\b)[^>]*>|</(?:p|ul|ol|div|blockquote)>|<div(?-u:\b)[^>]*>|\n)\s*<(?:b|strong)>([^<]+)</(?:b|strong)>\s*(<br\s*/?>|</p>|</div>|<[uo]l(?-u:\b)[^>]*>|\n|$)",
    );
    // Twice: two bold lines in a row share the break between them.
    let mut html = html;
    for _ in 0..2 {
        match tags.bold.then(|| bold_lines(bold, &html)).flatten() {
            Some(marked) => html = marked.into(),
            None => break,
        }
    }
    // Spoilers stay hidden, struck-through text stays struck through.
    static SPOILER: OnceLock<Regex> = OnceLock::new();
    let spoiler = re(
        &SPOILER,
        r#"(?is)<span\s+class=["']bb_spoiler["'][^>]*>(.*?)</span\s*>"#,
    );
    let html = replace_if(html.contains("bb_spoiler"), spoiler, &html, |whole| {
        Some(format!(
            "{SPOILER_MARK}{}{SPOILER_MARK}",
            tag_parts(whole).1
        ))
    });
    let html = match tags.strike {
        true => replace_elements(
            &html,
            |name| matches!(name, b"s" | b"strike" | b"del"),
            str::is_empty,
            |struck| Some(format!("{STRIKE_MARK}{}{STRIKE_MARK}", struck.inner)),
        ),
        false => html,
    };
    let shown = |link: &Link| {
        let (href, inner) = (&html[link.href.clone()], &html[link.inner.clone()]);
        // Link text on one line, without tags (a <br> or <p> inside the
        // link would split the markers over lines).
        let text = strip_html(inner);
        let text = collapse_ws(&text);
        let text = text.trim();
        if tidy && is_page_mark(href, text) {
            return PAGE_MARK.to_string();
        }
        let text = text
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        let href = match tidy.then(|| direct_link(href)).flatten() {
            Some(target) => target,
            None => href.to_string(),
        };
        // Reddit's own code for a quoted post has none: "by<a …>u/X</a> in<a …>".
        let joined = |c: char| c.is_alphabetic();
        let glued =
            tidy && href.contains("reddit.com/") && html[..link.whole.start].ends_with(joined);
        // A space inside the link's end parts it from the next word:
        // `<a href="…">vote </a>as always`.
        let (starts, ends) = spaced_ends(inner);
        let apart = |space: bool, outside: Option<char>| {
            let wanted = outside.is_some_and(|c| !".,;:!?)]}»”’\"'…".contains(c));
            if tidy && space && wanted { " " } else { "" }
        };
        // Addresses in a row ("…/Black_Mesa/https://store…"): Steam shows a
        // card for each of them, and its feeds have nothing between them.
        let bare = tidy && text.starts_with("http") && text.contains("://");
        let cards = [
            "//store.steam",
            "//steamcommunity.",
            "youtube.com/",
            "youtu.be/",
        ];
        let gap = match cards.iter().any(|site| href.contains(site)) {
            true => "<br>",
            false => " ",
        };
        // A word that runs into the link, or out of it: "like<a …>ZooKeeper",
        // "what time it is</a>that". (Not the ending of one: "commit</a>s".)
        let word = |text: &mut dyn Iterator<Item = char>| {
            text.take_while(|c| c.is_alphabetic()).take(4).count() == 4
        };
        let linked = |c: Option<char>| tidy && !bare && c.is_some_and(char::is_alphabetic);
        let runs_in =
            linked(text.chars().next()) && word(&mut html[..link.whole.start].chars().rev());
        let runs_out =
            linked(text.chars().next_back()) && word(&mut html[link.whole.end..].chars());
        let before = match glued || runs_in {
            true => " ",
            false if bare && letter_before(&html[..link.whole.start]).is_some_and(ends_word) => gap,
            false => apart(starts, html[..link.whole.start].chars().next_back()),
        };
        let after = match bare && letter_after(&html[link.whole.end..]).is_some_and(begins_word) {
            true => gap,
            false if runs_out => " ",
            false => apart(ends, html[link.whole.end..].chars().next()),
        };
        format!("{before}{LINK_OPEN}{text}{LINK_MID}{href}{LINK_CLOSE}{after}")
    };
    let mut linked = String::new();
    let mut last = 0;
    // A player is a link by now.
    let found = (tags.link || tidy && tags.player).then(|| links(&html, false));
    let mut before: Option<Link> = None;
    for link in found.into_iter().flatten() {
        // The card of the link right before it: its address once more.
        let again = tidy
            && before.as_ref().is_some_and(|before| {
                let between = &html[before.whole.end..link.whole.start];
                html[before.href.clone()] == html[link.href.clone()]
                    && html[link.inner.clone()].trim_start().starts_with("http")
                    && between.chars().all(|c| ".,!?:)".contains(c))
            });
        linked.push_str(&html[last..link.whole.start]);
        match again {
            true if letter_after(&html[link.whole.end..]).is_some_and(begins_word) => {
                linked.push(' ')
            }
            true => {}
            false => linked.push_str(&shown(&link)),
        }
        last = link.whole.end;
        before = Some(link);
    }
    let html = match last {
        0 => html,
        _ => {
            linked.push_str(&html[last..]);
            linked.into()
        }
    };
    let html = match (tidy && tags.code).then(|| inline_code(&html)).flatten() {
        Some(marked) => marked.into(),
        None => html,
    };
    let html = match tags.table {
        true => render_tables(&html, tidy).into(),
        false => html,
    };
    let text = lines_of(&html);
    // An empty line before a heading that follows text sets sections apart.
    let mut out: Vec<String> = Vec::new();
    let mut quoted = false;
    let block = |line: &str| {
        let number = line.strip_prefix(CODE_MARK)?.strip_suffix(CODE_MARK)?;
        code.get(number.parse::<usize>().ok()?)
    };
    for line in text.lines() {
        let line = if line.contains([QUOTE_OPEN, QUOTE_CLOSE]) {
            if line.contains(QUOTE_OPEN) {
                quoted = true;
            }
            if line.contains(QUOTE_CLOSE) {
                quoted = false;
            }
            let rest = line.replace([QUOTE_OPEN, QUOTE_CLOSE], "");
            if rest.trim().is_empty() {
                continue;
            }
            rest
        } else {
            line.to_string()
        };
        let fence = |block: &String| format!("```\n{block}\n```");
        if let Some(block) = block(line.trim()) {
            if !block.is_empty() {
                out.push(fence(block));
            }
            continue;
        }
        let Some(line) = rich_line(&line, tidy) else {
            continue;
        };
        // Code in a heading, a link or a table.
        let line = match line.contains(CODE_MARK) {
            true => match block(line.trim_matches('*')) {
                Some(block) if !block.is_empty() => fence(block),
                _ => code_in_line(&line, &code),
            },
            false => line,
        };
        if line.is_empty() {
            continue;
        }
        let line = match tidy.then(|| with_apostrophes(&line)).flatten() {
            Some(line) => line,
            None => line,
        };
        let line = match tidy.then(|| without_script(&line)).flatten() {
            Some(line) => line,
            None => line,
        };
        let line = if quoted { format!("> {line}") } else { line };
        // A large first letter in a paragraph of its own (nfsec.pl).
        let first = out.len() == 1;
        if tidy
            && line.starts_with(char::is_alphabetic)
            && let Some(letter) = out.last_mut()
            && let capital = letter.trim_matches('*')
            && capital.chars().count() == 1
            // (Its "iMessage" has a small one.)
            && match line.starts_with(char::is_lowercase) {
                true => capital.starts_with(char::is_uppercase),
                false => first && capital.starts_with(char::is_lowercase),
            }
        {
            *letter = format!("{capital}{line}");
            continue;
        }
        let heading = line.starts_with("**") && line.ends_with("**");
        let after_text = out
            .last()
            .is_some_and(|l| !(l.starts_with("**") && l.ends_with("**")));
        if heading && after_text {
            out.push(String::new());
        }
        out.push(line);
    }
    if tidy {
        out.iter_mut().for_each(without_broken_picture);
        out.iter_mut().for_each(crate::addresses::without_picture);
        crate::typed::headings(&mut out);
        crate::typed::lists(&mut out);
        crate::contents::leave_out(&mut out);
        crate::buttons::leave_out(&mut out);
        crate::short_lines::join(&mut out);
    }
    out.join("\n")
}

/// Takes the end of a picture's tag out of a line: with a curly quote in it
/// (WordPress's own doing) the tag ends too early, and the post said "wp-image-
/// 471309″ />" (mlecznepodroze.pl).
fn without_broken_picture(line: &mut String) {
    static END: OnceLock<Regex> = OnceLock::new();
    if line.contains("wp-image-") {
        let end = re(
            &END,
            r#"\s*(?:[a-z0-9_-]+\s+)*wp-image-\d+\s*[″”“"']?\s*/?>"#,
        );
        if let std::borrow::Cow::Owned(rest) = end.replace_all(line, "") {
            *line = rest.trim_end().to_string();
        }
    }
}

/// A list of terms: "**Reported:** December 21, 2026" in a line each
/// (RustSec's advisories were one line of names and values).
fn terms(html: &str) -> String {
    static TAG: OnceLock<Regex> = OnceLock::new();
    let tag = re(&TAG, r"(?i)<(/?)(dl|dt|dd)(?:\s[^>]*)?>");
    let mut out = String::with_capacity(html.len() + 200);
    let mut last = 0;
    // Where the open term begins, and whether a value came last.
    let (mut term, mut value) = (None, false);
    for found in tag.captures_iter(html) {
        let whole = found.get(0).expect("the whole match");
        out.push_str(&html[last..whole.start()]);
        last = whole.end();
        let name = found[2].to_ascii_lowercase();
        match (name.as_str(), found[1].is_empty()) {
            ("dt", true) => {
                out.push_str("<p>");
                term = Some(out.len());
                value = false;
            }
            ("dt", false) => {
                let Some(start) = term.take() else {
                    continue;
                };
                let text = out[start..].trim().to_string();
                out.truncate(start);
                let colon = match text.ends_with([':', '?', '!', '.']) {
                    true => "",
                    false => ":",
                };
                out.push_str(&match text.is_empty() || text.contains(['<', '*']) {
                    true => format!("{text}{colon} "),
                    false => format!("**{text}{colon}** "),
                });
            }
            // A second value of the same term.
            ("dd", true) if value => out.push_str("<br>"),
            ("dd", false) => value = true,
            ("dl", open) => out.push_str(if open { "<div>" } else { "</div>" }),
            _ => {}
        }
    }
    out + &html[last..]
}

/// `<code>` in a sentence between backticks, which Discord and Telegram show
/// as code: `cargo update` and `--locked` were words like any other. Only
/// where the backticks work ([`escape_markdown`] keeps them): not next to a
/// letter (`Vec`s), nor in a long piece, around a link or an address, which
/// would not lead anywhere then. `None`: there is none.
fn inline_code(html: &str) -> Option<String> {
    const LONGEST: usize = 80;
    let named = |name: &[u8]| matches!(name, b"code" | b"kbd" | b"samp" | b"tt");
    let mut found = TagFinder::new(html);
    let mut out = String::new();
    let mut last = 0;
    while let Some(Element { whole, inner, .. }) = found.element(named, has_attributes) {
        let marked = |c: char| ('\u{E010}'..='\u{E022}').contains(&c);
        if inner.contains("://") || inner.contains(marked) || !only_inline(inner) {
            continue;
        }
        let shown = strip_html(inner);
        let shown = shown.trim();
        if !shown.contains(|c: char| !c.is_whitespace())
            || shown.contains(['`', '\n'])
            || !at_most_chars(shown, LONGEST)
        {
            continue;
        }
        let (starts, ends) = spaced_ends(inner);
        let before = letter_before(&html[..whole.start]);
        let after = letter_after(&html[whole.end..]);
        let joins = |c: char| c.is_alphanumeric() || "*`\\".contains(c);
        if !starts && before.is_some_and(joins) || !ends && after.is_some_and(joins) {
            continue;
        }
        // `the<code> name</code>`: the space goes out of the code.
        let gap = |space: bool| if space { " " } else { "" };
        out.push_str(&html[last..whole.start]);
        let shown = shown
            .replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;");
        out.push_str(&format!("{}`{shown}`{}", gap(starts), gap(ends)));
        last = whole.end;
    }
    (last > 0).then(|| out + &html[last..])
}

/// Whether an HTML has no element that begins a line.
fn only_inline(html: &str) -> bool {
    html.match_indices('<').all(|(at, _)| {
        let name = html[at + 1..].trim_start_matches('/');
        let end = name.find(|c: char| !c.is_ascii_alphanumeric());
        let name = &name[..end.unwrap_or(name.len())];
        !is_block(name)
    })
}

/// Whether an address right after this character is not read as one.
fn ends_word(c: char) -> bool {
    c.is_alphanumeric() || ".,;:!?…)]}/”’".contains(c)
}

/// Whether an address right before this character goes on with it.
fn begins_word(c: char) -> bool {
    c.is_alphanumeric() || "([„“".contains(c)
}

/// The character shown before the end of `html` on the same line, tags that
/// only format passed over.
pub(crate) fn letter_before(html: &str) -> Option<char> {
    let mut rest = html;
    loop {
        let c = rest.chars().next_back()?;
        let tag = match c {
            '>' => rest.rfind('<')?,
            ';' => {
                let entity = rest.rfind('&').filter(|at| rest.len() - at <= 10);
                return match entity {
                    Some(at) => decode_entities(&rest[at..]).chars().next_back(),
                    None => Some(c),
                };
            }
            _ => return Some(c),
        };
        if !only_inline(&rest[tag..]) {
            return None;
        }
        rest = &rest[..tag];
    }
}

/// The character shown at the start of `html` on the same line.
pub(crate) fn letter_after(html: &str) -> Option<char> {
    let mut rest = html;
    loop {
        let c = rest.chars().next()?;
        match c {
            '<' => {
                let end = rest.find('>')?;
                if !only_inline(&rest[..end]) {
                    return None;
                }
                rest = &rest[end + 1..];
            }
            '&' => {
                let end = rest.char_indices().take(12).find(|(_, c)| *c == ';');
                return match end {
                    Some((at, _)) => decode_entities(&rest[..=at]).chars().next(),
                    None => Some(c),
                };
            }
            _ => return Some(c),
        }
    }
}

/// Bold text as the rule for bold lines (`bold_lines`) knows it: `<b>`
/// without attributes and without other formatting in or around it
/// (`<strong class="x"><u>Balance</u></strong>`), neighbours joined, breaks
/// and invisible characters outside. Such formatting is not shown in a post,
/// so the text stays the same. `None`: there is no bold text.
fn plain_bold(html: &str) -> Option<String> {
    let bold = |name: &[u8]| matches!(name, b"b" | b"strong");
    let mut found = TagFinder::new(html);
    let first = found.next(None, bold, has_attributes)?;
    // Steam's spoilers are spans.
    let spans = !html.contains("bb_spoiler");
    let format = |name: &[u8]| match name {
        b"em" | b"i" | b"u" | b"font" | b"small" | b"big" | b"mark" | b"ins" => true,
        b"span" => spans,
        _ => false,
    };
    let formatting = |tag: &str| {
        let whole = TagFinder::new(tag).next(None, format, has_attributes);
        whole == Some(0..tag.len())
    };
    let unseen = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{feff}');
    let mut out = String::with_capacity(html.len());
    out.push_str(&html[..first.start]);
    let mut last = first.start;
    let mut open = false;
    let others = std::iter::from_fn(|| found.next(None, bold, has_attributes));
    for tag in std::iter::once(first).chain(others) {
        // Skipped after the bold text before it.
        if tag.start < last {
            continue;
        }
        let text = &html[last..tag.start];
        last = tag.end;
        if !html[tag.start..].starts_with("</") {
            out.push_str(text);
            // One in another; past a tag the first was never closed.
            if open && !text.contains('<') {
                continue;
            }
            // `<em><b>`, `<br></span><b>`: the formatting around it goes.
            loop {
                let kept = out.trim_end();
                let end = kept.len();
                match kept.ends_with('>').then(|| kept.rfind('<')).flatten() {
                    Some(at) if formatting(&kept[at..]) => out.replace_range(at..end, ""),
                    _ => break,
                }
            }
            // `<b>New</b> <b>maps</b>` is one.
            let kept = out.trim_end().len();
            if out[..kept].ends_with("</b>") {
                let gap = out[kept..].to_string();
                out.truncate(kept - "</b>".len());
                out.push_str(&gap);
            } else {
                out.push_str("<b>");
            }
            open = true;
            continue;
        }
        if !std::mem::take(&mut open) {
            out.push_str(text);
            continue;
        }
        let mut inner = String::new();
        let mut kept = 0;
        let mut formats = TagFinder::new(text);
        while let Some(tag) = formats.next(None, format, has_attributes) {
            inner.push_str(&text[kept..tag.start]);
            kept = tag.end;
        }
        inner.push_str(&text[kept..]);
        // Breaks and what cannot be seen go behind it.
        let mut content = inner.as_str();
        loop {
            let shorter = content.trim_end_matches(|c: char| c.is_whitespace() || unseen(c));
            let shorter = shorter.strip_suffix("&nbsp;").unwrap_or(shorter);
            let shorter = match shorter.ends_with('>').then(|| shorter.rfind('<')).flatten() {
                Some(at) if is_break(&shorter[at..]) => &shorter[..at],
                _ => shorter,
            };
            if shorter.len() == content.len() {
                break;
            }
            content = shorter;
        }
        out.push_str(content);
        out.push_str("</b>");
        out.push_str(&inner[content.len()..].replace("&nbsp;", " "));
        // `</b></em>`, `</b> <em>`, `</b>&nbsp;`, `</b>&zwj;`.
        loop {
            let rest = &html[last..];
            let seen = rest.trim_start_matches(|c: char| c.is_whitespace() || unseen(c));
            let next = match (seen.strip_prefix("&nbsp;"), seen.find('>')) {
                (Some(next), _) => next,
                (None, Some(at)) if seen.starts_with('<') && formatting(&seen[..=at]) => {
                    &seen[at + 1..]
                }
                _ => break,
            };
            let gap = &rest[..rest.len() - seen.len()];
            out.extend(gap.chars().filter(|c| !unseen(*c)));
            if seen.starts_with('&') {
                out.push(' ');
            }
            last = html.len() - next.len();
        }
        last = html.len() - html[last..].trim_start_matches(unseen).len();
    }
    out.push_str(&html[last..]);
    Some(out)
}

fn is_break(tag: &str) -> bool {
    let name = tag
        .trim_start_matches('<')
        .trim_end_matches(['>', '/', ' ']);
    name.eq_ignore_ascii_case("br")
}

/// Embedded YouTube and Vimeo players as a line with the video's address
/// (`named_url` names it), a `<video>` or `<audio>` as a link to its file,
/// and no text inside them, `<canvas>` and `<svg>`: it is for a browser
/// without them ("Your browser does not support the video tag.") or the name
/// of an icon.
fn players(html: &str) -> std::borrow::Cow<'_, str> {
    const NAMES: [&str; 6] = ["iframe", "lite", "video", "audio", "canvas", "svg"];
    // The clock of Ghost's own player: "0:00 / 1:08", under each video.
    static CLOCK: OnceLock<Regex> = OnceLock::new();
    let clock = re(
        &CLOCK,
        r#"(?is)<(?:span|div)\s+class=["']kg-(?:video|audio)-(?:current-)?time["'][^>]*>.*?</(?:span|div)\s*>"#,
    );
    let html = replace_if(html.contains("kg-"), clock, html, |_| Some(" ".into()));
    // One for the phone and one for the computer are one.
    let mut files = std::collections::HashSet::new();
    let shown = replace_named(
        &html,
        &NAMES,
        &NAMES[..2],
        |_, _| true,
        |name, element| {
            if matches!(name, "iframe" | "lite") {
                return embedded_video(element.tag).map(|url| format!("<p>{url}</p>"));
            }
            // One that is not closed before the next: what follows is the text.
            if find_ignore_case(element.inner, &format!("<{name}")).is_some() {
                return None;
            }
            let label = match name {
                "video" => pick("Video", "Film"),
                "audio" => pick("Audio", "Dźwięk"),
                _ => return Some(" ".to_string()),
            };
            let file = media_file(&html[element.whole.clone()], None);
            let file = file.filter(|file| files.insert(file.clone()));
            Some(file.map_or(" ".to_string(), |file| {
                let href = file.replace('&', "&amp;").replace(['"', '\''], "%22");
                format!("<p><a href=\"{href}\">{label}</a></p>")
            }))
        },
    );
    match shown {
        std::borrow::Cow::Borrowed(_) => html,
        std::borrow::Cow::Owned(shown) => shown.into(),
    }
}

/// The file a `<video>` or `<audio>` plays, when it is a web address (on the
/// page at `base`, if that is known): its own, else that of a `<source>`, an
/// MP4 before the others.
pub(crate) fn media_file(element: &str, base: Option<&Url>) -> Option<String> {
    let mut files = tags(element, &["video", "audio", "source"]).filter_map(|tag| {
        let file = Some(tag.get("src")).filter(|file| !file.is_empty())?;
        let url = Url::options().base_url(base).parse(&file).ok()?;
        let own = !tag.name.eq_ignore_ascii_case("source");
        matches!(url.scheme(), "http" | "https").then_some((own, url))
    });
    let (own, first) = files.next()?;
    let mp4 = |url: &Url| url.path().to_ascii_lowercase().ends_with(".mp4");
    let file = match own || mp4(&first) {
        true => first,
        false => files.map(|(_, url)| url).find(mp4).unwrap_or(first),
    };
    Some(file.to_string())
}

/// Paragraphs that are only a picture or a video escaped twice (Cursor's
/// changelog), as the elements they were.
pub fn media_escaped_twice(html: &str) -> std::borrow::Cow<'_, str> {
    static BLOCK: OnceLock<Regex> = OnceLock::new();
    if !html.contains("<p>&lt;") {
        return html.into();
    }
    let block = re(
        &BLOCK,
        r"(?i)<p>(?:&lt;/?(?:figure|figcaption|video|audio|source|img|picture)(?-u:\b)[^<]*?&gt;\s*)+</p>",
    );
    replace_matches(block, html, |whole| Some(decode_entities(whole)))
}

/// The addresses of players made absolute against `base`.
pub fn absolute_media<'a>(html: &'a str, base: &Url) -> std::borrow::Cow<'a, str> {
    if !["<video", "<audio"].iter().any(|tag| html.contains(tag)) {
        return html.into();
    }
    let mut out = String::new();
    let mut last = 0;
    let players = tags(html, &["video", "audio", "source"]);
    for (name, value) in players.flat_map(|tag| tag.attributes()) {
        let is_address = ["src", "poster"]
            .iter()
            .any(|own| name.eq_ignore_ascii_case(own));
        if !is_address || !is_relative(value) {
            continue;
        }
        let url = base.join(decode_entities(value).trim()).ok();
        let Some(url) = url.filter(|url| matches!(url.scheme(), "http" | "https")) else {
            continue;
        };
        let at = value.as_ptr() as usize - html.as_ptr() as usize;
        out.push_str(&html[last..at]);
        out.push_str(&url.as_str().replace('&', "&amp;").replace('\'', "%27"));
        last = at + value.len();
    }
    if last == 0 {
        return html.into();
    }
    out.push_str(&html[last..]);
    out.into()
}

/// A picture's caption is a sentence out of place where the picture is not
/// ("Booster 23 during its catch. (Credit: …)"). `None`: there is none, or
/// little else to read. A caption under a quote, a table or a video stays.
fn without_captions(html: &str) -> Option<String> {
    /// Less text than this besides the captions: they are the post.
    const LITTLE: usize = 100;
    if !html.contains("caption") {
        return None;
    }
    // (Wikipedia's main page has it in a `<div>`.)
    const NAMES: [&str; 5] = ["figure", "figcaption", "p", "dd", "div"];
    let names = match html.contains("thumbcaption") {
        true => &NAMES[..],
        false => &NAMES[..4],
    };
    let is_caption = |name: &str, tag: &str| match name {
        "div" => tag.contains("\"thumbcaption"),
        _ => {
            name.starts_with("fig")
                || tag.contains("wp-caption-text")
                || tag.contains("wp-caption-dd")
        }
    };
    let shown = |html: &str| -> usize {
        let text = strip_html(html);
        text.chars().filter(|c| !c.is_whitespace()).count()
    };
    // A caption with a link in bold is a deal under its picture.
    let is_deal = |caption: &str| {
        let bold = ["<strong", "<b>"].iter().any(|b| caption.contains(b));
        bold && caption.contains("<a ")
    };
    let mut captions = 0;
    let rest = replace_named(html, names, &[], is_caption, |name, element| {
        let whole = &html[element.whole.clone()];
        let lower = whole.to_ascii_lowercase();
        // (chip.pl has it after the `</figure>`.)
        if name != "figure" {
            let before = html[..element.whole.start].trim_end();
            let of_a_quote = before.ends_with("</blockquote>");
            if name == "figcaption" && (is_deal(&lower) || of_a_quote) {
                return None;
            }
            captions += shown(whole);
            return Some(" ".into());
        }
        let other = ["<blockquote", "<pre", "<table", "<iframe", "<video"];
        let start = lower.find("<figcaption")?;
        let end = start + lower[start..].rfind("</figcaption")?;
        let end = end + lower[end..].find('>')? + 1;
        if is_deal(&lower[start..end])
            || !lower.contains("<img")
            || other.iter().any(|tag| lower.contains(tag))
        {
            return None;
        }
        captions += shown(&whole[start..end]);
        Some(format!("{} {}", &whole[..start], &whole[end..]))
    });
    match rest {
        std::borrow::Cow::Owned(rest) => {
            let left = shown(&rest);
            (left >= LITTLE && captions * 3 <= left).then_some(rest)
        }
        std::borrow::Cow::Borrowed(_) => None,
    }
}

/// What the author of a page wrote for the mouse over its only picture, for
/// a post that has nothing else to read (xkcd's second joke).
pub(crate) fn picture_title(html: &str) -> Option<String> {
    let mut pictures = tags(html, &["img"]);
    let picture = pictures.next().filter(|_| pictures.next().is_none())?;
    let text = collapse_ws(&picture.get("title")).trim().to_string();
    // A sentence, not a file name.
    (text.chars().count() >= 20 && text.contains(' ')).then(|| escape_markdown(&text))
}

/// The page of the video an `<iframe>` plays: YouTube (also without
/// cookies) and Vimeo. Some sites load it when the reader gets there
/// (`data-src`, `<lite-youtube videoid="…">`).
pub(crate) fn embedded_video(player: &str) -> Option<String> {
    // Eleven signs and no more. A list or a channel's live player has no
    // video of its own.
    let video = |text: &str| {
        let is_sign = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
        let end = text.bytes().position(|b| !is_sign(b)).unwrap_or(text.len());
        let id = Some(&text[..end])
            .filter(|id| id.len() == 11 && !matches!(*id, "videoseries" | "live_stream"));
        id.map(|id| format!("https://youtu.be/{id}"))
    };
    let page = |address: &str| {
        let address = address.trim_start();
        let (scheme, rest) = address.split_once("//")?;
        if !["", "https:", "http:"]
            .iter()
            .any(|web| scheme.eq_ignore_ascii_case(web))
        {
            return None;
        }
        let (host, path) = rest.split_once('/')?;
        let host = host.to_ascii_lowercase();
        match host.strip_prefix("www.").unwrap_or(&host) {
            "youtube.com" | "youtube-nocookie.com" => video(path.strip_prefix("embed/")?),
            "player.vimeo.com" => {
                let id = path.strip_prefix("video/")?;
                let end = id.bytes().position(|b| !b.is_ascii_digit());
                let id = &id[..end.unwrap_or(id.len())];
                (5..=12)
                    .contains(&id.len())
                    .then(|| format!("https://vimeo.com/{id}"))
            }
            _ => None,
        }
    };
    Attributes::of(player).find_map(|(name, value)| {
        let name = name.to_ascii_lowercase();
        if name == "videoid" {
            return video(value);
        }
        // `src`, `data-src`, `data-lazy-src`; `data-video-url` of a block that
        // asks about cookies first (GamingOnLinux).
        let is_address = name == "src" || name.starts_with("data-");
        is_address.then(|| page(value))?
    })
}

/// Where a link through a "you are leaving" page leads: Steam wraps every
/// link out of its news so (`linkfilter/?u=…`), Google the ones copied from a
/// search. Empty: nowhere.
fn direct_link(href: &str) -> Option<String> {
    if !href.contains("/linkfilter/") && !href.contains("google.com/url") {
        return None;
    }
    let url = Url::parse(&decode_entities(href)).ok()?;
    let keys: &[&str] = match (url.host_str()?, url.path()) {
        ("steamcommunity.com", "/linkfilter/") => &["u", "url"],
        ("www.google.com" | "google.com", "/url") => &["q", "url"],
        _ => return None,
    };
    let target = url
        .query_pairs()
        .find(|(key, _)| keys.contains(&key.as_ref()))
        .map(|(_, value)| value.into_owned())?;
    let web = Url::parse(target.trim()).is_ok_and(|page| {
        matches!(page.scheme(), "http" | "https")
            && page.host_str().is_some_and(|host| host.contains('.'))
    });
    // `http://#v0.39.3`, a place in the page to Steam: text without a link.
    Some(if web {
        target
            .trim()
            .replace(['"', '<', '>'], "")
            .replace('&', "&amp;")
    } else {
        String::new()
    })
}

/// A link that only leads around its own page: a heading's `¶`, a footnote's
/// number and the `↩` back. Its text says nothing in a post ("Rust1").
fn is_page_mark(href: &str, text: &str) -> bool {
    let Some((page, fragment)) = href.split_once('#') else {
        return false;
    };
    // (A footnote's number is a small one by now.)
    let mark: String = text.trim().chars().map(crate::formula::full_size).collect();
    let mark = mark.trim_matches(['[', ']', '(', ')']);
    const NAMES: [&str; 5] = [
        "permalink",
        "permanent link",
        "copy link",
        "link to this heading",
        "link to this section",
    ];
    if NAMES.iter().any(|name| mark.eq_ignore_ascii_case(name)) {
        return true;
    }
    // U+FE0E and U+FE0F only choose how the arrow before them looks.
    let shown = mark
        .chars()
        .filter(|c| !matches!(c, '\u{fe0e}' | '\u{fe0f}'));
    if shown.clone().count() > 3 || shown.clone().any(char::is_alphabetic) {
        return false;
    }
    if !shown.clone().any(|c| c.is_ascii_digit()) {
        return true;
    }
    // `#43` with an address before it is an issue; a note says so.
    let fragment = fragment
        .trim_start_matches("user-content-")
        .trim_start_matches('_')
        .to_ascii_lowercase();
    !mark.starts_with('#')
        && (page.is_empty()
            || ["fn", "footnote", "ftn", "note", "cite", "ref"]
                .iter()
                .any(|name| fragment.starts_with(name)))
}

/// One pass of the bold-line rule: each `<b>` line whose text has at most
/// 100 characters becomes a heading; `None` when there is none.
fn bold_lines(bold: &Regex, html: &str) -> Option<String> {
    let mut out = String::new();
    let (mut last, mut at) = (0, 0);
    while let Some(c) = bold.captures_at(html, at) {
        let whole = c.get(0).expect("match");
        if !at_most_chars(&c[2], 100) {
            at = whole.start()
                + html[whole.start()..]
                    .chars()
                    .next()
                    .map_or(1, char::len_utf8);
            continue;
        }
        if out.is_empty() {
            out.reserve(html.len() + 16);
        }
        out.push_str(&html[last..whole.start()]);
        out.push_str(&c[1]);
        out.push(HEAD_OPEN);
        out.push_str(&c[2]);
        out.push(HEAD_CLOSE);
        out.push_str(&c[3]);
        (last, at) = (whole.end(), whole.end());
    }
    if last == 0 && out.is_empty() {
        return None;
    }
    out.push_str(&html[last..]);
    Some(out)
}

/// Tables as lines Discord can show (it has no tables; every cell was its
/// own line and bold cells became headings). Innermost tables first.
/// - one cell: its text; one column: one line (a bullet each if several),
///   under the name of the box when it has one;
/// - two columns without a header row: `**key**: value`;
/// - a header row over a header column (a matrix): `**row** — H1: v1 · H2: v2`;
/// - up to eight short columns (four without `TidyPosts`): `**H1 · H2**` then
///   `v1 · v2` per row;
/// - else one bullet per row with its fields below.
fn render_tables(html: &str, tidy: bool) -> String {
    let mut html = html.to_string();
    for _ in 0..64 {
        let lower = html.to_ascii_lowercase();
        let Some(end) = lower.find("</table") else {
            break;
        };
        let Some(start) = lower[..end].rfind("<table") else {
            break;
        };
        let close = lower[end..].find('>').map_or(html.len(), |i| end + i + 1);
        let open_end = lower[start..end].find('>').map_or(end, |i| start + i + 1);
        let inner = &html[open_end..end];
        let rendered = if layout_table(inner) {
            // Kept as before: each cell becomes its own block.
            format!("<div>{inner}</div>")
        } else {
            render_table(inner, tidy)
        };
        html.replace_range(start..close, &rendered);
    }
    html
}

/// A table used for page layout (lowcygier: a picture cell beside a text
/// cell with paragraphs), not for data: a cell holds a picture or blocks.
fn layout_table(inner: &str) -> bool {
    static MEDIA: OnceLock<Regex> = OnceLock::new();
    static BREAK: OnceLock<Regex> = OnceLock::new();
    if re(
        &MEDIA,
        r"(?i)<(?:img|ul|ol|blockquote|pre|figure|video|iframe)(?-u:\b)",
    )
    .is_match(inner)
    {
        return true;
    }
    // More than one paragraph or line of text in one cell (a callout box).
    let breaks = re(&BREAK, r"(?i)</?(?:p|div|br)(?-u:\b)[^>]*>");
    parts(inner, is_cell)
        .filter(|(_, cell)| cell.contains('<'))
        .any(|(_, cell)| {
            breaks
                .split(cell)
                .filter(|part| !strip_html(part).trim().is_empty())
                .count()
                > 1
        })
}

fn is_cell(name: &[u8]) -> bool {
    matches!(name, b"td" | b"th")
}

/// The rows of a table or the cells of a row: the tag of each, and what is in
/// it up to its end (the last one's may be missing). These have no others of
/// their name in them: tables are drawn from the inside out.
fn parts(html: &str, named: impl Fn(&[u8]) -> bool + Copy) -> impl Iterator<Item = (&str, &str)> {
    let mut tags = TagFinder::new(html);
    std::iter::from_fn(move || {
        let open = tags.next(Some(false), named, |_| true)?;
        let end = tags.next(Some(true), named, |rest| rest.trim_start().is_empty());
        let end = end.map_or(html.len(), |end| end.start);
        Some((&html[open.clone()], &html[open.end..end]))
    })
}

/// Puts the cells of a table under its columns: one that spans two of them, or
/// two rows, leaves the other places empty.
#[derive(Default)]
struct Columns {
    /// In how many more rows a cell from above has each column.
    taken: Vec<usize>,
}

impl Columns {
    fn row(
        &mut self,
        cells: impl Iterator<Item = ((String, bool), usize, usize)>,
    ) -> Vec<(String, bool)> {
        let mut row = Vec::new();
        for (cell, across, down) in cells {
            self.pass(&mut row);
            let mut cell = Some(cell);
            for _ in 0..across {
                if self.taken.len() <= row.len() {
                    self.taken.resize(row.len() + 1, 0);
                }
                self.taken[row.len()] = down - 1;
                row.push(cell.take().unwrap_or_default());
            }
        }
        self.pass(&mut row);
        row
    }

    fn pass(&mut self, row: &mut Vec<(String, bool)>) {
        while let Some(rows) = self.taken.get_mut(row.len()).filter(|rows| **rows > 0) {
            *rows -= 1;
            row.push(Default::default());
        }
    }
}

/// `colspan="3"` of a cell; 1 without it.
fn span(tag: &str, name: &str) -> usize {
    const MOST: usize = 30;
    if tag.len() <= name.len() {
        return 1;
    }
    let lower = tag.to_ascii_lowercase();
    let value = lower.split_once(name).map_or("", |(_, value)| value);
    let value = value.trim_start_matches(|c: char| c.is_whitespace() || "=\"'".contains(c));
    let digits = value.bytes().take_while(u8::is_ascii_digit).count();
    value[..digits.min(3)].parse().unwrap_or(1).clamp(1, MOST)
}

fn render_table(inner: &str, tidy: bool) -> String {
    static BOLD: OnceLock<Regex> = OnceLock::new();
    let bold_re = re(
        &BOLD,
        r"(?is)^\s*(?:<p(?-u:\b)[^>]*>\s*)?<(?:b|strong)>.*</(?:b|strong)>\s*(?:</p>\s*)?$",
    );
    let esc = |s: &str| {
        s.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let mut columns = Columns::default();
    let mut rows: Vec<Vec<(String, bool)>> = parts(inner, |name| name == b"tr")
        .map(|(_, row)| {
            let cells = parts(row, is_cell).map(|(tag, raw)| {
                let headed = raw.contains(HEAD_OPEN);
                let text = strip_html(&raw.replace([HEAD_OPEN, HEAD_CLOSE], ""))
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join(" ");
                // (A list of one item that was typed.)
                let text = match text.strip_prefix("• ").filter(|_| tidy) {
                    Some(item) if !item.contains('•') => item.to_string(),
                    _ => text,
                };
                let header = tag.as_bytes()[2].eq_ignore_ascii_case(&b'h')
                    || headed
                    || raw.contains('<') && bold_re.is_match(raw);
                let spans = |name| if tidy { span(tag, name) } else { 1 };
                ((text, header), spans("colspan"), spans("rowspan"))
            });
            columns.row(cells)
        })
        .collect();
    rows.retain(|r| r.iter().any(|(t, _)| !t.is_empty()));
    let mut counts: Vec<usize> = rows.iter().map(Vec::len).collect();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let used: Vec<usize> = (0..width)
        .filter(|&i| {
            rows.iter()
                .any(|r| r.get(i).is_some_and(|(t, _)| !t.is_empty()))
        })
        .collect();
    let rows: Vec<Vec<(String, bool)>> = rows
        .into_iter()
        .map(|r| {
            used.iter()
                .map(|&i| r.get(i).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    let cols = used.len();
    if rows.is_empty() {
        return " ".to_string();
    }
    let b = |s: &str| format!("{AUTHOR_BOLD_MARK}{}{AUTHOR_BOLD_MARK}", esc(s));
    // A first row with a single header cell over several columns is the
    // table's title (Black Desert: "Featured Rewards" over a grid).
    let mut rows = rows;
    let mut title = None;
    if rows.len() > 1 && cols > 1 {
        let filled: Vec<&(String, bool)> = rows[0].iter().filter(|(t, _)| !t.is_empty()).collect();
        if let [(text, true)] = filled.as_slice() {
            title = Some(format!("<p>{}</p>", b(text)));
            rows.remove(0);
            counts.remove(0);
        }
    }
    // A row with more or fewer cells than the first one: some of them span
    // columns, and it does not say which (Steam's RSS). No name of a column
    // fits there.
    let merged: Vec<bool> = counts.iter().map(|n| tidy && *n != counts[0]).collect();
    let body = render_rows(&rows, &merged, cols, tidy, &b, &esc);
    match title {
        Some(title) => format!("{title}{body}"),
        None => body,
    }
}

/// The visible length of a cell text: a link counts as its text only.
fn visible_len(text: &str) -> usize {
    let mut n = 0;
    let mut in_url = false;
    for c in text.chars() {
        match c {
            LINK_MID => in_url = true,
            LINK_CLOSE => in_url = false,
            LINK_OPEN => {}
            _ if !in_url => n += 1,
            _ => {}
        }
    }
    n
}

fn render_rows(
    rows: &[Vec<(String, bool)>],
    merged: &[bool],
    cols: usize,
    tidy: bool,
    b: &dyn Fn(&str) -> String,
    esc: &dyn Fn(&str) -> String,
) -> String {
    // "Version:" in the table's own cell.
    let label = |text: &str| -> String { text.trim_end_matches([':', ' ']).to_string() };
    let para = |lines: Vec<String>| format!("<p>{}</p>", lines.join("<br>"));
    let list = |items: Vec<String>| {
        format!(
            "<ul>{}</ul>",
            items
                .iter()
                .map(|i| format!("<li>{i}</li>"))
                .collect::<String>()
        )
    };
    let joined = |r: &Vec<(String, bool)>| {
        r.iter()
            .map(|(t, _)| t.as_str())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    };
    if cols <= 1 {
        // What the box is called stands above it.
        let named = tidy && rows.len() > 1 && rows[0][0].1 && rows[1..].iter().all(|r| !r[0].1);
        let name = match named {
            true => format!("<p>{}</p>", b(&label(&rows[0][0].0))),
            false => String::new(),
        };
        let rows = &rows[usize::from(named)..];
        let lines: Vec<String> = rows.iter().map(|r| esc(&r[0].0)).collect();
        let lines = match lines.len() > 1 {
            true => list(lines),
            false => para(lines),
        };
        return name + &lines;
    }
    // One row: its cells on one line, or one line each when long
    // (language links, a row of buttons).
    if rows.len() == 1 {
        let line = joined(&rows[0]);
        return if visible_len(&line) <= 200 {
            para(vec![esc(&line)])
        } else {
            para(
                rows[0]
                    .iter()
                    .filter(|(t, _)| !t.is_empty())
                    .map(|(t, _)| esc(t))
                    .collect(),
            )
        };
    }
    let header_row = rows[0].iter().all(|(t, h)| t.is_empty() || *h)
        && rows[0].iter().any(|(t, _)| !t.is_empty());
    let key_value = |data: &[Vec<(String, bool)>]| {
        para(
            data.iter()
                .map(|r| match (r[0].0.is_empty(), r[1].0.is_empty()) {
                    (false, false) => format!("{}: {}", b(&label(&r[0].0)), esc(&r[1].0)),
                    (true, _) => esc(&r[1].0),
                    (_, true) => esc(&r[0].0),
                })
                .collect(),
        )
    };
    if cols == 2 && !header_row {
        return key_value(rows);
    }
    let (data, merged) = match header_row {
        true => (&rows[1..], &merged[1..]),
        false => (rows, merged),
    };
    let heads: Vec<&str> = if header_row {
        rows[0].iter().map(|(t, _)| t.as_str()).collect()
    } else {
        Vec::new()
    };
    let field = |i: usize, v: &str| match heads.get(i).filter(|h| !h.is_empty()) {
        Some(h) => format!("{}: {}", esc(&label(h)), esc(v)),
        None => esc(v),
    };
    let most = if tidy { 8 } else { 4 };
    // Its rows have names, too. (A wide one has many more cells than a post
    // has lines: a tournament's hours for each of its days.)
    let named = |(r, merged): (&Vec<(String, bool)>, &bool)| r[0].1 || *merged;
    let wide = tidy && cols > most;
    let matrix = header_row
        && match heads[0].is_empty() {
            true => tidy || data.iter().zip(merged).all(named),
            false => wide && data.iter().zip(merged).all(named),
        };
    if matrix {
        let nothing = |text: &str| text.is_empty() || wide && matches!(text, "-" | "–" | "—");
        return para(
            data.iter()
                .zip(merged)
                .map(|(r, merged)| {
                    if *merged {
                        return esc(&joined(r));
                    }
                    let rest: Vec<String> = (1..cols)
                        .filter(|&i| !nothing(&r[i].0))
                        .map(|i| field(i, &r[i].0))
                        .collect();
                    match tidy && r[0].0.is_empty() {
                        true => rest.join(" · "),
                        false => format!("{} — {}", b(&r[0].0), rest.join(" · ")),
                    }
                })
                .collect(),
        );
    }
    let lengths = || rows.iter().map(|r| visible_len(&joined(r)));
    let short = cols <= most
        && match tidy {
            // (One long row does not make a list of lists of the others.)
            true if cols > 2 => {
                lengths().filter(|n| *n > 100).count() * 4 <= rows.len()
                    && lengths().all(|n| n <= 180)
            }
            _ => lengths().all(|n| n <= 100),
        };
    if short {
        let mut lines = Vec::new();
        if header_row {
            lines.push(b(&joined(&rows[0])));
        }
        lines.extend(data.iter().map(|r| esc(&joined(r))));
        return para(lines);
    }
    // Two long columns under a header (Roblox "Field / Meaning").
    if cols == 2 {
        return key_value(data);
    }
    list(
        data.iter()
            .zip(merged)
            .map(|(r, merged)| {
                if *merged {
                    return esc(&joined(r));
                }
                let fields: Vec<String> = (0..cols)
                    .filter(|&i| !r[i].0.is_empty())
                    .map(|i| field(i, &r[i].0))
                    .collect();
                match fields.split_first() {
                    Some((first, rest)) if !rest.is_empty() => {
                        format!("{first}{}", list(rest.to_vec()))
                    }
                    Some((first, _)) => first.clone(),
                    None => String::new(),
                }
            })
            .collect(),
    )
}

/// Feed text as Discord markdown that shows exactly what the feed says:
/// `*`, `_`, `~`, `|`, `` ` `` and `\` are escaped (censored names like
/// `C***p` no longer turn bold), so are `[`/`]` of a fake masked link and
/// `<@…>`/`<#…>`/`<t:…>` syntax. Bare URLs stay as they are (Discord links
/// them; a `\` would break them), and a balanced `**bold**` or `` `code` ``
/// span the author wrote is kept.
pub fn escape_markdown(text: &str) -> String {
    // Most texts have none of the signs: one look at each byte says which.
    const ESCAPED: u8 = 1;
    const SPAN: u8 = 2;
    const ADDRESS: u8 = 4;
    const MENTION: u8 = 8;
    const fn signs() -> [u8; 256] {
        let mut signs = [0; 256];
        let mut at = 0;
        let escaped = b"\\*_~|`[]<";
        while at < escaped.len() {
            signs[escaped[at] as usize] = ESCAPED;
            at += 1;
        }
        signs[b'*' as usize] |= SPAN;
        signs[b'`' as usize] |= SPAN;
        signs[b':' as usize] = ADDRESS;
        signs[b'@' as usize] = MENTION;
        signs
    }
    static SIGNS: [u8; 256] = signs();
    let has = text
        .bytes()
        .fold(0, |has, byte| has | SIGNS[usize::from(byte)]);
    if has & (ESCAPED | MENTION) == 0 {
        return text.to_string();
    }
    static URL: OnceLock<Regex> = OnceLock::new();
    static KEEP: OnceLock<Regex> = OnceLock::new();
    let url = re(&URL, r"https?://[^\s<>]+[^\s<>.,;:!?)\]]");
    // `\*\*[^*\s](?:[^*\n]{0,98}[^*\s])?\*\*|`[^`\n]{1,80}`` (bold of at most
    // 100 characters, code of at most 80), see [`bounded_matches`].
    let keep = re(&KEEP, r"\*\*[^*\s](?:[^*\n]*[^*\s])?\*\*|`[^`\n]+`");
    let fits = |span: &str| match span.strip_prefix('`') {
        Some(code) => at_most_chars(&code[..code.len() - 1], 80),
        None => at_most_chars(&span[2..span.len() - 2], 100),
    };
    let fake_link = text.contains("](");
    let mut out = String::with_capacity(text.len() + 8);
    let mut last = 0;
    let plain = |part: &str, out: &mut String| {
        let mut kept = 0;
        // Only a span the author meant: it starts and ends at a word
        // boundary ("C***p, q***q" is not "**p, q**").
        let edge =
            |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '*' && c != '\\');
        let spans = (has & SPAN != 0).then(|| bounded_matches(keep, part, fits));
        for span in spans.into_iter().flatten().filter(|m| {
            edge(part[..m.start()].chars().next_back()) && edge(part[m.end()..].chars().next())
        }) {
            escape_plain(&part[kept..span.start()], fake_link, out);
            out.push_str(span.as_str());
            kept = span.end();
        }
        escape_plain(&part[kept..], fake_link, out);
    };
    let addresses = (has & ADDRESS != 0).then(|| url.find_iter(text));
    for found in addresses.into_iter().flatten() {
        plain(&text[last..found.start()], &mut out);
        out.push_str(found.as_str());
        last = found.end();
    }
    plain(&text[last..], &mut out);
    // Visual only: allowed_mentions already stops pings. Once for the whole
    // text (it was after every plain part, over everything so far: the
    // same result, since the last part always comes last).
    if has & MENTION != 0 && (out.contains("@everyone") || out.contains("@here")) {
        out = out
            .replace("@everyone", "@\u{200B}everyone")
            .replace("@here", "@\u{200B}here");
    }
    out
}

fn escape_plain(part: &str, brackets: bool, out: &mut String) {
    // Every character escaped is ASCII, so bytes are compared and the text
    // between them is copied in runs.
    let bytes = part.as_bytes();
    let mut last = 0;
    for (i, &b) in bytes.iter().enumerate() {
        let escape = match b {
            b'\\' | b'*' | b'_' | b'~' | b'|' | b'`' => true,
            b'[' | b']' => brackets,
            b'<' => matches!(
                bytes.get(i + 1),
                Some(b'@' | b'#' | b':' | b't' | b'a' | b'/')
            ),
            _ => false,
        };
        if escape {
            out.push_str(&part[last..i]);
            out.push('\\');
            last = i;
        }
    }
    out.push_str(&part[last..]);
}

/// Markdown a line would start with by accident: `# `, `-# `, `> `, `1. `.
fn escape_line_start(line: String) -> String {
    // `^(?:(#{1,3}) |(-#) |(>{1,3}) |([0-9]{1,4})([.)]) )` by hand.
    let bytes = line.as_bytes();
    let run = |mark: u8| bytes.iter().take_while(|&&b| b == mark).count();
    let end = match bytes.first() {
        Some(&mark @ (b'#' | b'>')) => {
            let n = run(mark);
            (n <= 3 && bytes.get(n) == Some(&b' ')).then(|| (n + 1, format!("\\{} ", &line[..n])))
        }
        Some(b'-') => line.starts_with("-# ").then(|| (3, "\\-# ".to_string())),
        Some(b'0'..=b'9') => {
            let n = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
            let is_list = n <= 4
                && matches!(bytes.get(n), Some(b'.' | b')'))
                && bytes.get(n + 1) == Some(&b' ');
            is_list.then(|| (n + 2, format!("{}\\{}", &line[..n], &line[n..n + 2])))
        }
        _ => None,
    };
    match end {
        Some((end, head)) => format!("{head}{}", &line[end..]),
        None => line,
    }
}

fn rich_line(line: &str, tidy: bool) -> Option<String> {
    // A nested list item's indent is not trimmed away.
    let body = line.trim_start_matches(LIST_INDENT);
    let text = rich_line_body(body, tidy)?;
    Some(match line.len() - body.len() {
        0 => text,
        indent => format!("{}{text}", &line[..indent]),
    })
}

/// Where the typed bullet of a list item is that has one already.
fn second_bullet(line: &str) -> Option<std::ops::Range<usize>> {
    let item = line.strip_prefix(['•', '◦', '▪'])?.strip_prefix(' ')?;
    let rest = item
        .strip_prefix(['•', '◦', '▪', '·', '-', '–', '—'])
        .or_else(|| {
            item.strip_prefix("\\*")
                .or_else(|| item.strip_prefix("\\-"))
        })?;
    let start = line.len() - item.len();
    let text = rest.strip_prefix(' ')?;
    Some(start..line.len() - text.len())
}

/// Whether the text of a link looks like the address of another site.
/// Versions and file names ("v1.2.3", "3.0-beta", "README.md") are not
/// addresses (37 GitHub links showed the long URL).
pub(crate) fn names_another_site(text: &str, url: &str) -> bool {
    static ADDRESS: OnceLock<Regex> = OnceLock::new();
    const NO_SITE: [&str; 31] = [
        "md", "js", "ts", "json", "rs", "toml", "txt", "exe", "zip", "yml", "yaml", "lock", "sh",
        "py", "html", "css", "png", "jpg", "gif", "svg", "pdf", "dll", "so", "deb", "rpm", "tar",
        "gz", "xz", "msi", "apk", "jar",
    ];
    let address = re(
        &ADDRESS,
        r"(?i)^(?:[a-z][a-z0-9+.-]*://|www\.)|^[a-z0-9-]+(?:\.[a-z0-9-]+)*\.([a-z]{2,24})(?:[/:]\S*)?$",
    );
    let is_address = address.captures(text).is_some_and(|c| {
        c.get(1)
            .is_none_or(|end| !NO_SITE.contains(&end.as_str().to_ascii_lowercase().as_str()))
    });
    let host = |address: &str| {
        let url = match address.contains("://") {
            true => Url::parse(address),
            false => Url::parse(&format!("https://{address}")),
        };
        let host = url.ok()?.host_str()?.trim_start_matches("www.").to_string();
        Some(host.to_ascii_lowercase())
    };
    is_address && host(text).is_none_or(|site| Some(site) != host(url))
}

/// Whether a text with dots in it is the name of something else than a site:
/// `anthropic.messages.create`, "llama.cpp", "1.6.beta", "BeamNG.drive".
fn is_dotted_name(text: &str) -> bool {
    // (The other endings that sites have; one like `.run` or `.build` is
    // more often a function.)
    const SITES: [&str; 33] = [
        "app", "biz", "blog", "cloud", "club", "com", "dev", "edu", "games", "gov", "info", "int",
        "live", "media", "mil", "net", "network", "news", "online", "org", "pro", "shop", "site",
        "social", "space", "store", "studio", "support", "tech", "top", "website", "wiki", "xyz",
    ];
    if text.contains("://") || text.starts_with("www.") {
        return false;
    }
    let site = text.split(['/', ':', '#', '?']).next().unwrap_or(text);
    let end = site.rsplit('.').next().unwrap_or(site).to_ascii_lowercase();
    let end = end.as_str();
    match end.len() {
        // The countries, without what no country has: "1.6.rc", "Windows.UI".
        2 => matches!(
            end,
            "cs" | "db" | "ex" | "fn" | "go" | "hs" | "kt" | "on" | "rb" | "rc" | "ui" | "vb"
        ),
        _ => !SITES.contains(&end),
    }
}

/// The address that a link shows as its text, in short: the page that a
/// forum cut, the shop of a deal behind the forum's own counter. (One of X's
/// `t.co` says no less than "pic.twitter.com/…".)
fn written_address(text: &str, url: &str) -> Option<String> {
    const LONG: usize = 60;
    let words = text.contains(char::is_whitespace);
    if words || !text.contains('.') || url.starts_with("https://t.co/") {
        return None;
    }
    let text = text.split_once("://").map_or(text, |(_, address)| address);
    let text = text.trim_start_matches("www.").trim_end_matches('/');
    let mut shown: String = text.chars().take(LONG).collect();
    if shown.len() < text.len() {
        shown.push('…');
    }
    Some(shown)
}

/// Bold text an author wrote with stars, between two markers. `None`: none.
fn author_bold(line: &str) -> Option<String> {
    static AUTHOR_BOLD: OnceLock<Regex> = OnceLock::new();
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '*' && c != '\\');
    // `\*\*[^*\s][^*]{0,300}?[^*\s]\*\*|\*\*[^*\s]\*\*`: at most 302
    // characters between the stars, see [`bounded_matches`].
    let bold = re(&AUTHOR_BOLD, r"\*\*[^*\s](?:[^*]*[^*\s])?\*\*");
    let mut marked = String::new();
    let mut last = 0;
    for m in bounded_matches(bold, line, |m| at_most_chars(&m[2..m.len() - 2], 302)) {
        if !(edge(line[..m.start()].chars().next_back()) && edge(line[m.end()..].chars().next())) {
            continue;
        }
        marked.push_str(&line[last..m.start()]);
        marked.push(AUTHOR_BOLD_MARK);
        marked.push_str(&m.as_str()[2..m.len() - 2]);
        marked.push(AUTHOR_BOLD_MARK);
        last = m.end();
    }
    (last > 0).then(|| marked + &line[last..])
}

/// The next link between its markers from `from` on, as the pattern
/// `\u{E012}([^\u{E013}]*)\u{E013}([^\u{E014}]*)\u{E014}` finds it: the text
/// runs to the first LINK_MID, the address to the LINK_CLOSE after it.
fn marked_link(line: &str, from: usize) -> Option<Link> {
    let mark = LINK_OPEN.len_utf8();
    let start = from + line[from..].find(LINK_OPEN)?;
    let mid = start + mark + line[start + mark..].find(LINK_MID)?;
    let end = mid + mark + line[mid + mark..].find(LINK_CLOSE)?;
    Some(Link {
        whole: start..end + mark,
        href: mid + mark..end,
        inner: start + mark..mid,
    })
}

/// A link in a post: its text with the address behind it, or only one of
/// them. `alone`: there is nothing else on its line.
fn masked_link(text: &str, address: &str, alone: bool, tidy: bool) -> String {
    use crate::addresses::clean;
    let mut raw = text.trim().replace(['[', ']'], "");
    let mut address = std::borrow::Cow::Borrowed(address.trim());
    if tidy {
        if raw.contains("://") && !raw.contains(char::is_whitespace) {
            raw = clean(&raw).into_owned();
        }
        address = clean(address.as_ref()).into_owned().into();
    }
    let text = escape_markdown(&raw);
    // Junk like `https://(SWTOR.COM/…)` has no host and shows only its text.
    let encoded = markdown_url(&address);
    let url = encoded.as_ref();
    let web = (url.starts_with("https://") || url.starts_with("http://"))
        && Url::parse(url).is_ok_and(|u| {
            u.host_str().is_some_and(|h| {
                h.contains('.')
                    && h.chars().all(|c| {
                        c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '[' | ']' | ':')
                    })
            })
        });
    if !web || tidy && crate::addresses::is_file_name(&raw, url) {
        text
    } else if tidy && raw.is_empty() {
        // Nothing to read: a picture that leads somewhere (often to
        // itself), a share button. A video or a game on a line of its
        // own keeps its name (`named_url`).
        let says = !url.contains("steamcommunity.com/") && !url.contains("/news/");
        match alone && says && named_url(url).is_some() {
            true => url.to_string(),
            false => String::new(),
        }
    } else if raw.is_empty() || raw == url {
        url.to_string()
    } else if names_another_site(&raw, url) && !(tidy && is_dotted_name(&raw)) {
        // Text that looks like an address shows the real one: no
        // "[https://bank.example](https://evil.example)".
        match tidy.then(|| written_address(&raw, url)).flatten() {
            // Its own counter, which leads to the shop that it names.
            Some(written) if url.starts_with("https://slickdeals.net/click") => {
                let shop = written.split(['/', '?', '…']).next().unwrap_or(&written);
                format!("[→ {}]({url})", escape_markdown(shop))
            }
            Some(written) => format!("{} ({url})", escape_markdown(&written)),
            None => url.to_string(),
        }
    } else if tidy && raw.contains("://") {
        // Discord makes no link of a text with a whole address in it: the
        // reader saw the brackets.
        match written_address(&raw, url) {
            Some(written) => format!("[{}]({url})", escape_markdown(&written)),
            None if raw.starts_with("http") => url.to_string(),
            None => {
                let words = raw.replace("https://", "").replace("http://", "");
                format!("{} ({url})", escape_markdown(&words))
            }
        }
    } else {
        format!("[{text}]({url})")
    }
}

fn rich_line_body(line: &str, tidy: bool) -> Option<String> {
    use std::borrow::Cow;
    // Most lines have no link, no bold text and no spoiler: none of the steps
    // that look for a marker.
    let marks = may_have_marks(line);
    let mut line = Cow::Borrowed(line);
    if marks && line.contains(PAGE_MARK) {
        static MARK: OnceLock<Regex> = OnceLock::new();
        let mark = re(
            &MARK,
            "[\\[(]\\s*\u{E015}(?:[\\s,;]*\u{E015})*\\s*[\\])]|\u{E015}",
        );
        line = mark.replace_all(&line, "").into_owned().into();
    }
    // "[Sold by Danqing](…) [amazon.com]" (every deal of Slickdeals): the site
    // that the link before it leads to, itself linked through the same page.
    if marks && tidy && (line.contains("[\u{E012}") || line.contains("(\u{E012}")) {
        static SITE: OnceLock<Regex> = OnceLock::new();
        let site_after_link = re(
            &SITE,
            "\u{E014} ?[\\[(]\u{E012}[^\u{E012}-\u{E014}]*\u{E013}[^\u{E014}]*\u{E014}[\\])]",
        );
        let site = |found: &str| {
            let link = found.find(LINK_OPEN)?;
            let (text, address) = found[link + 3..].split_once(LINK_MID)?;
            let address = address.split(LINK_CLOSE).next()?;
            let (before, after) = (&found[..link], &found[found.len() - 1..]);
            names_another_site(text.trim(), address.trim())
                .then(|| format!("{before}{text}{after}"))
        };
        if let Cow::Owned(without) = replace_matches(site_after_link, &line, site) {
            line = without.into();
        }
    }
    // Decorative rules ("______", "=====", "* * *") are not text.
    const SIGNS: [char; 15] = [
        '_', '-', '=', '~', '*', '#', '+', '•', '·', '★', '☆', '✦', '⋆', '—', '–',
    ];
    if line.trim_start().starts_with(SIGNS) {
        static RULE: OnceLock<Regex> = OnceLock::new();
        static STARS: OnceLock<Regex> = OnceLock::new();
        let rule = match tidy {
            true => re(&STARS, r"^\s*(?:[_\-=~*#+•·★☆✦⋆—–]\s*){3,}$"),
            false => re(&RULE, r"^\s*[_\-=~*]{5,}\s*$"),
        };
        if rule.is_match(&line) {
            return None;
        }
    }
    if tidy
        && line.contains('*')
        && let Some(even) = crate::typed::stars(&line)
    {
        line = even.into();
    }
    // Bold the author wrote around whole phrases, links included
    // (Cursor: "**[Google Drive](…):** search files"), is kept: its `**`
    // become a marker that escaping leaves alone.
    let bold = line.contains("**").then(|| author_bold(&line)).flatten();
    if let Some(marked) = bold {
        line = marked.into();
    }
    // Feed text is escaped piece by piece; the links and bold built around
    // it are not.
    let mut out = String::with_capacity(line.len() + line.len() / 8 + 8);
    let mut last = 0;
    while let Some(found) = marks.then(|| marked_link(&line, last)).flatten() {
        out.push_str(&escape_markdown(&line[last..found.whole.start]));
        let alone = line.trim().len() == found.whole.len();
        let (text, address) = (&line[found.inner], &line[found.href]);
        out.push_str(&masked_link(text, address, alone, tidy));
        last = found.whole.end;
    }
    out.push_str(&escape_markdown(&line[last..]));
    let line = out;
    // Markers of a link that did not close on this line must not leak.
    let mut line = match marks && may_have_marks(&line) {
        true => line.replace([LINK_OPEN, LINK_MID, LINK_CLOSE], " "),
        false => line,
    };
    // A link that left no text (an avatar) leaves no double space.
    if line.contains("  ") {
        static SPACES: OnceLock<Regex> = OnceLock::new();
        line = re(&SPACES, r" {2,}").replace_all(&line, " ").into_owned();
    }
    let line = line.trim();
    let whole = line.starts_with(HEAD_OPEN)
        && line.ends_with(HEAD_CLOSE)
        && line.matches(HEAD_OPEN).count() == 1;
    let line = if whole {
        // (A broken link before it can leave one more end.)
        let inner = line.replace([HEAD_OPEN, HEAD_CLOSE], "");
        let inner = inner.trim();
        let inner = inner
            .trim_start_matches(['<'])
            .trim_end_matches(['>'])
            .trim();
        if inner.is_empty() || inner.contains("**") {
            inner.to_string()
        } else {
            format!("**{inner}**")
        }
    } else {
        if may_have_marks(line) {
            line.replace([HEAD_OPEN, HEAD_CLOSE], "")
        } else {
            line.to_string()
        }
    };
    // "<New Events>" written as a section name.
    let line = match line.strip_prefix('<').and_then(|l| l.strip_suffix('>')) {
        Some(name) if !name.is_empty() && name.len() <= 60 && !name.contains(['<', '>', '/']) => {
            format!("**{}**", name.trim())
        }
        _ => line,
    };
    let mut line = line.trim().to_string();
    // "• - 10.2 TFLOP/s": a list whose items were typed with a bullet.
    if tidy && let Some(at) = second_bullet(&line) {
        line.replace_range(at, "");
    }
    // A list item can be left with its bullet only, or with a button's "×".
    let item = line.trim_start_matches(['•', '◦', '▪', ' ']);
    // Nor is a picture with its caption that the feed escaped twice (Cursor).
    let figure = || line.starts_with("<figure") && line.ends_with("</figure>");
    if line.is_empty()
        || (tidy && figure())
        || (tidy && item.len() < line.len() && item.chars().all(|c| "×✕✖✗·|\\-–—".contains(c)))
    {
        return None;
    }
    let line = escape_line_start(line);
    let line = if may_have_marks(&line) {
        let line = line.replace(AUTHOR_BOLD_MARK, "**");
        let line = marker_pairs(&line, SPOILER_MARK, "||");
        marker_pairs(&line, STRIKE_MARK, "~~")
    } else {
        line
    };
    if let Some(named) = named_url(&line) {
        return Some(named);
    }
    Some(match tidy.then(|| short_addresses(&line)).flatten() {
        Some(short) => short,
        None => line,
    })
}

/// The last part of an address when it says something: a file, a commit
/// (its first ten digits) or a title, the words of which end at 40.
fn short_page(part: &str) -> Option<String> {
    const LONG: usize = 40;
    let scripts = [".php", ".html", ".htm", ".aspx", ".cgi"];
    // "nine-backdoored-releases.html"
    let title = part.trim_end_matches(".html").trim_end_matches(".htm");
    let part = match title.contains('-') && !title.contains('%') {
        true => title,
        false => part,
    };
    if !part.is_ascii() || part.contains('%') || scripts.iter().any(|end| part.ends_with(end)) {
        return None;
    }
    if part.len() == 40 && part.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some(part[..10].to_string());
    }
    if part.len() <= LONG {
        return part.contains(['.', '-', '_']).then(|| part.to_string());
    }
    let words = part[..LONG].rfind(['-', '_']).filter(|&end| end >= 10)?;
    Some(format!("{}…", &part[..words]))
}

/// A long bare address (a shop's tracking link of 500 characters) shows its
/// site and its last part; the link stays whole. Over 50 characters it takes
/// two lines on a phone, and Discord on a computer has one on a line of its
/// own, with a gap before it.
fn short_addresses(line: &str) -> Option<String> {
    const LONG: usize = 50;
    static ADDRESS: OnceLock<Regex> = OnceLock::new();
    if line.len() <= LONG && !line.contains("utm_") || !line.contains("://") {
        return None;
    }
    let mut out = String::with_capacity(line.len());
    let mut last = 0;
    for found in re(&ADDRESS, r"https?://[^\s<>()\[\]\\]+").find_iter(line) {
        let url = found
            .as_str()
            .trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '"', '*']);
        // (Not the address of a masked link, nor one in quoted code.)
        let before = &line[..found.start()];
        if before.ends_with("](") || before.ends_with(['"', '\'', '=', '`']) {
            continue;
        }
        let end = found.start() + url.len();
        let clean = crate::addresses::clean(url);
        if clean.len() <= LONG {
            if clean.len() < url.len() {
                out.push_str(&line[last..found.start()]);
                out.push_str(&clean);
                last = end;
            }
            continue;
        }
        let url = clean.as_ref();
        let Ok(address) = Url::parse(url) else {
            continue;
        };
        let Some(host) = address.host_str().filter(|host| host.contains('.')) else {
            continue;
        };
        // A file, a commit or a title at its end says more than the site
        // ("watch", "click" and "index.php" do not).
        let page = address
            .path_segments()
            .and_then(|mut path| path.rfind(|part| !part.is_empty()))
            .and_then(short_page)
            .map(|part| format!("/{}", escape_markdown(&part)))
            .unwrap_or_default();
        let site = host.trim_start_matches("www.");
        // (Only when it is much shorter.)
        if url.len() <= 80 && site.len() + page.len() + 2 + 12 > url.len() {
            continue;
        }
        out.push_str(&line[last..found.start()]);
        out.push_str(&format!("[{site}/…{page}]({})", markdown_url(url)));
        last = end;
    }
    (last > 0).then(|| out + &line[last..])
}

/// A `<pre>` block set aside (`\u{E021}N\u{E021}`) and a quote's start and end.
const CODE_MARK: char = '\u{E021}';
const QUOTE_OPEN: char = '\u{E022}';
const QUOTE_CLOSE: char = '\u{E019}';

/// The text of a `<pre>` block for a Discord code fence: tags gone,
/// entities decoded, lines and indent kept, a ``` inside broken up, and at
/// most 1500 characters.
fn code_text(html: &str) -> String {
    static BR: OnceLock<Regex> = OnceLock::new();
    static TAG: OnceLock<Regex> = OnceLock::new();
    let text = re(&BR, r"(?i)<br\s*/?>").replace_all(html, "\n");
    let text = re(&TAG, r"<[^>]*>").replace_all(&text, "");
    let text = decode_entities(&text)
        .replace("```", "`\u{200b}``")
        .replace("\r\n", "\n");
    let text = text.trim_matches(['\n', '\r']).trim_end();
    if text.chars().count() <= 1500 {
        return text.to_string();
    }
    let cut: String = text.chars().take(1500).collect();
    format!("{}\n…", cut.trim_end())
}

/// `line` with the code blocks that have no line of their own as code inside
/// it: on one line, 200 characters at most.
fn code_in_line(line: &str, code: &[String]) -> String {
    const LONGEST: usize = 200;
    let mut out = String::with_capacity(line.len());
    // Text, number, text, …: the marks come in pairs.
    let mut parts = line.split(CODE_MARK);
    while let Some(text) = parts.next() {
        out.push_str(text);
        let block = parts
            .next()
            .and_then(|n| code.get(n.parse::<usize>().ok()?));
        let block = block.map(|block| collapse_ws(block).replace('`', "'"));
        let Some(block) = block.filter(|block| !block.trim().is_empty()) else {
            continue;
        };
        let mut shown: String = block.trim().chars().take(LONGEST).collect();
        if shown.len() < block.trim().len() {
            shown.push('…');
        }
        out.push_str(&format!("`{shown}`"));
    }
    out
}

/// Stands for an author's `**` while a line is escaped.
const AUTHOR_BOLD_MARK: char = '\u{E016}';

/// The markers are U+E010–U+E022 (UTF-8 `EE 80 90`–`EE 80 A2`): a text
/// without an `EE` byte has none, and its marker passes change nothing.
fn may_have_marks(text: &str) -> bool {
    text.as_bytes().contains(&0xEE)
}
/// Spoiler (`||…||`) and struck-through (`~~…~~`) text while a line is
/// escaped.
const SPOILER_MARK: char = '\u{E017}';
const STRIKE_MARK: char = '\u{E018}';

/// A marker pair becomes Discord markdown when it is balanced on the line
/// and holds text; otherwise it goes.
fn marker_pairs(line: &str, mark: char, markdown: &str) -> String {
    let count = line.matches(mark).count();
    if count == 0 {
        return line.to_string();
    }
    let empty = format!("{mark}{mark}");
    if count % 2 == 1 || line.contains(&empty) {
        return line.replace(&empty, "").replace(mark, "");
    }
    line.replace(mark, markdown)
}

/// `url` inside a Discord masked link: a space or a bracket would end the
/// link early; encoded, `Foo_(bar)` keeps its address.
pub fn markdown_url(url: &str) -> std::borrow::Cow<'_, str> {
    if !url.contains([' ', '(', ')', '<', '>']) {
        return url.into();
    }
    url.replace(' ', "%20")
        .replace('(', "%28")
        .replace(')', "%29")
        .replace('<', "%3C")
        .replace('>', "%3E")
        .into()
}

/// `text` with its addresses in `<…>`, of which Discord makes no previews.
pub fn without_previews(text: &str) -> std::borrow::Cow<'_, str> {
    static ADDRESS: OnceLock<Regex> = OnceLock::new();
    let address = re(
        &ADDRESS,
        r"<?https?://[^\s<>()\[\]`]+(?:\([^\s<>()]*\)[^\s<>()\[\]`]*)*",
    );
    address.replace_all(text, |found: &regex::Captures| match &found[0] {
        done if done.starts_with('<') => done.to_string(),
        found => {
            // (The end of a sentence is none of the address.)
            let address = found.trim_end_matches(['.', ',', ';', ':', '!', '?', '\'', '"', '…']);
            format!("<{address}>{}", &found[address.len()..])
        }
    })
}

/// `text` with the texts of its links as Discord reads them. A `\` escapes
/// nothing there: the reader saw it ("j\_asava"). And a text that holds an
/// address (`www.` is enough) makes no link: the reader saw the brackets.
/// Both as the author of SteamDB found out for his GitHub posts
/// (xPaw/GitHub-WebHook, commits 42480b4 and 59b7924).
pub fn link_labels(text: &str) -> std::borrow::Cow<'_, str> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    if !tidy() || !text.contains("](http") {
        return text.into();
    }
    let link = re(&LINK, r"\[((?:\\.|[^\[\]\\\n])+)\]\(https?://");
    let mut out = String::new();
    let mut last = 0;
    for found in link.captures_iter(text) {
        let label = found.get(1).expect("a label");
        let before = &text[..label.start() - 1];
        // The bracket itself is escaped, or all of it stands in code.
        let slashes = before.len() - before.trim_end_matches('\\').len();
        let line = before.rsplit('\n').next().unwrap_or("");
        if slashes % 2 == 1
            || before.matches("```").count() % 2 == 1
            || line.replace("\\`", "").matches('`').count() % 2 == 1
        {
            continue;
        }
        let shown = link_label(label.as_str());
        if shown != label.as_str() {
            out.push_str(&text[last..label.start()]);
            out.push_str(&shown);
            last = label.end();
        }
    }
    if last == 0 {
        return text.into();
    }
    (out + &text[last..]).into()
}

/// The text of a link without `\`: a sign that would format is one that
/// looks like it, any other stands for itself.
fn link_label(label: &str) -> String {
    static ADDRESS: OnceLock<Regex> = OnceLock::new();
    let mut signs = Vec::with_capacity(label.len());
    let mut chars = label.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => signs.push((chars.next().unwrap_or('\\'), true)),
            c => signs.push((c, false)),
        }
    }
    let count = |sign: char| signs.iter().filter(|(c, _)| *c == sign).count();
    let (stars, ticks, lines) = (count('*'), count('`'), count('_'));
    let shown = signs.iter().enumerate().map(|(at, &(c, escaped))| {
        let near = |at: usize| signs.get(at).map_or(' ', |(c, _)| *c);
        let (before, after) = (near(at.wrapping_sub(1)), near(at + 1));
        let twin = before == c || after == c;
        // (Letters as JavaScript's `\w` has them.)
        let inside = before.is_ascii_alphanumeric() && after.is_ascii_alphanumeric();
        match c {
            _ if !escaped => c,
            '*' if stars > 1 => '∗',
            '_' if lines > 1 && !inside => '＿',
            '`' if ticks > 1 => 'ˋ',
            '~' if twin => '∼',
            '|' if twin => '∣',
            '[' => '(',
            ']' => ')',
            '<' => '‹',
            c => c,
        }
    });
    let shown: String = shown.collect();
    if !shown.contains("//") && !shown.contains("www.") {
        return shown;
    }
    let address = re(
        &ADDRESS,
        r"(?i)(?:(?:https?:)?//(?:www\.)?|\bwww\.)([\w\u{a1}-\u{ffff}-]+\.)",
    );
    address.replace_all(&shown, "$1").into_owned()
}

/// A line that is only a URL becomes a short named link.
pub(crate) fn named_url(line: &str) -> Option<String> {
    let url = Url::parse(line).ok()?;
    if !matches!(url.scheme(), "http" | "https") || line.contains(char::is_whitespace) {
        return None;
    }
    let host = url
        .host_str()?
        .trim_start_matches("www.")
        .to_ascii_lowercase();
    let segments: Vec<&str> = url.path_segments().map(|s| s.collect()).unwrap_or_default();
    // (Of a name in Japanese the address has only "8_3".)
    let is_name = |name: &str| {
        let whole = |word: &str| word.len() >= 3 || word.chars().all(char::is_alphabetic);
        name.split('_').any(|word| word.len() >= 2 && whole(word))
    };
    let label = match (host.as_str(), segments.as_slice()) {
        ("store.steampowered.com", ["app" | "bundle", _, name, ..]) if is_name(name) => {
            // (`Company_of_Heroes__Definitive_Edition`: a dash was there.)
            let words: Vec<&str> = name.split('_').filter(|word| !word.is_empty()).collect();
            format!("{} {}", words.join(" "), pick("on Steam", "na Steamie"))
        }
        ("store.steampowered.com", ["app" | "sub" | "bundle", ..]) => {
            pick("Steam store page", "Strona w sklepie Steam").to_string()
        }
        ("store.steampowered.com", ["news", "app" | "group", _, "view", ..])
        | ("steamcommunity.com", [_, _, "announcements", ..]) => {
            pick("Post on Steam", "Wpis na Steamie").to_string()
        }
        ("steamcommunity.com", ["sharedfiles" | "workshop", "filedetails", ..]) => {
            pick("Steam Community", "Społeczność Steam").to_string()
        }
        ("youtu.be", _) | ("youtube.com", ["watch" | "shorts" | "live" | "embed" | "v", ..]) => {
            pick("YouTube video", "Film na YouTube").to_string()
        }
        ("youtube.com", ["playlist", ..]) => {
            pick("YouTube playlist", "Playlista na YouTube").to_string()
        }
        ("vimeo.com", [id, ..]) if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) => {
            pick("Vimeo video", "Film na Vimeo").to_string()
        }
        _ => return None,
    };
    Some(format!("[{label}]({})", markdown_url(line)))
}

/// Cut a post text at the end of a line (or a word) before `max` UTF-16
/// units and show that it goes on.
pub fn cut_text(text: &str, max: usize) -> String {
    const FENCE: &str = "```";
    if js::fits16(text, max) {
        return text.to_string();
    }
    let in_code = |cut: &str| {
        let fences = cut.lines().filter(|l| l.trim_start().starts_with(FENCE));
        fences.count() % 2 == 1
    };
    let out = cut_end(text, max);
    if !in_code(&out) {
        let closed = |out: String| match tidy().then(|| without_open_marks(&out, text)).flatten() {
            Some(closed) => closed,
            None => out,
        };
        let shown = closed(out);
        // The end of a spoiler takes two more.
        return match js::len16(&shown) > max {
            true => closed(cut_end(text, max.saturating_sub(2))),
            false => shown,
        };
    }
    // Cut inside a code block: without its end Discord shows three backticks
    // and the code as text.
    let out = cut_end(text, max.saturating_sub(FENCE.len() + 1));
    if !in_code(&out) {
        return out;
    }
    match out.trim_end_matches(['…', '\n']).rsplit_once('\n') {
        // Nothing of the code is left.
        Some((before, last)) if last.trim_start().starts_with(FENCE) => {
            format!("{}\n…", before.trim_end())
        }
        _ => format!("{out}\n{FENCE}"),
    }
}

/// [`cut_text`] after `shown` units that a reader sees, at most `max` in
/// all. In `[text](address)` nobody sees the address, but it counted: posts
/// full of links (Wikipedia's anniversaries, a week of GNOME) ended after
/// half of what others say.
pub fn cut_shown(text: &str, shown: usize, max: usize) -> String {
    if !tidy() || js::fits16(text, shown) {
        return cut_text(text, shown);
    }
    let (mut left, mut units, mut rest) = (shown, 0, text);
    while let Some(at) = rest.find("](http") {
        let seen = js::len16(&rest[..at]);
        let Some(end) = rest[at..].find([')', '\n']).filter(|_| seen <= left) else {
            break;
        };
        left -= seen;
        units += seen + js::len16(&rest[at..at + end]);
        rest = &rest[at + end..];
    }
    let units = units + js::len16(rest).min(left);
    cut_text(text, units.min(max))
}

fn cut_end(text: &str, max: usize) -> String {
    let mut out = cut_raw(text, max);
    // A heading with nothing under it is not worth keeping before the "…"
    // (19 % of cut posts ended like that on 27.11), nor the one above it.
    // More of them are a list written as headings (deals with prices).
    for _ in 0..2 {
        if let Some(body) = out.strip_suffix("\n…")
            && let Some((before, last)) = body.trim_end().rsplit_once('\n')
            && (last.starts_with("**") && last.ends_with("**")
                || tidy() && only_announces(last, before))
            && !before.trim().is_empty()
        {
            out = format!("{}\n…", before.trim_end());
        }
    }
    // An escape cut off from its character would escape the "…".
    let body = out.trim_end_matches(['…', '\n']);
    let slashes = body.len() - body.trim_end_matches('\\').len();
    if slashes % 2 == 1 {
        let rest = &out[body.len()..];
        return format!("{}{rest}", &body[..body.len() - 1]);
    }
    out
}

/// A cut text without the marks of its last line that the cut left open: "in
/// the [DAEVA LOO…" is the text of a link without its address, and the reader
/// saw the bracket (15 of 4,582 cut posts of the saved feeds). `whole` is the
/// text before the cut, where such a link has its address. A spoiler stays
/// hidden: it gets its end. `None`: all marks have theirs.
pub(crate) fn without_open_marks(text: &str, whole: &str) -> Option<String> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    let link = re(&LINK, r"^\[(?:\\.|[^\[\]\\\n])+\]\(https?://");
    let start = text.rfind('\n').map_or(0, |at| at + 1);
    let line = &text[start..];
    let bytes = line.as_bytes();
    let mut open: Vec<(&str, usize)> = Vec::new();
    let mut code: Option<usize> = None;
    let mut at = 0;
    while at < bytes.len() {
        let pair = bytes.get(at + 1) == Some(&bytes[at]);
        match bytes[at] {
            b'\\' if code.is_none() => at += 1,
            b'`' => {
                code = match code {
                    Some(_) => None,
                    None => Some(at),
                }
            }
            _ if code.is_some() => {}
            b'[' if whole.get(start + at..).is_some_and(|t| link.is_match(t)) => {
                open.push(("[", at));
            }
            b']' => {
                let last = open.iter().rposition(|(mark, _)| *mark == "[");
                if let Some(last) = last {
                    open.remove(last);
                }
                // An address has marks of its own (`_`, `*`).
                if bytes.get(at + 1) == Some(&b'(') {
                    at += line[at..].find(')').unwrap_or(0);
                }
            }
            mark @ (b'*' | b'~' | b'|') if pair => {
                let mark = match mark {
                    b'*' => "**",
                    b'~' => "~~",
                    _ => "||",
                };
                match open.iter().rposition(|(other, _)| *other == mark) {
                    Some(last) => {
                        open.remove(last);
                    }
                    None => open.push((mark, at)),
                }
                at += 1;
            }
            _ => {}
        }
        at += 1;
    }
    if let Some(at) = code {
        open.push(("`", at));
    }
    if open.is_empty() {
        return None;
    }
    open.sort_by_key(|(_, at)| *at);
    let mut out = text[..start].to_string();
    let mut last = 0;
    let mut end = "";
    for (mark, at) in open {
        if mark == "||" {
            end = mark;
            continue;
        }
        out.push_str(&line[last..at]);
        last = at + mark.len();
    }
    out.push_str(&line[last..]);
    Some(out + end)
}

/// Whether the last line of a cut text only announces what was cut off: "This
/// update includes:", a heading in capitals, in a quote, or a few words under
/// a paragraph, a number or picture character by itself.
pub(crate) fn only_announces(last: &str, before: &str) -> bool {
    let last = last.trim_start_matches(['>', ' ']);
    if last.starts_with("```") {
        return false;
    }
    if last.starts_with("**") && last.ends_with("**") {
        return true;
    }
    let shown = |line: &str| -> String {
        let line = without_addresses(line);
        line.chars().filter(|c| !"*_~`\\".contains(*c)).collect()
    };
    let item = list_item(last);
    let text = shown(item.map_or(last, |(_, text)| text));
    let text = text.trim();
    let long = text.chars().count();
    // "This update includes:", a question of an interview.
    if text.ends_with(':') || text.ends_with('?') && item.is_none() {
        return long <= 160;
    }
    if !text.contains(char::is_alphabetic) {
        return long <= 12;
    }
    if text.contains(char::is_lowercase) {
        // In a run of short lines it is one of them; a link by itself is content.
        let above = shown(before.rsplit('\n').next().unwrap_or(""));
        return item.is_none()
            && long <= 60
            && text.ends_with(char::is_alphabetic)
            && !text.contains(|c: char| c.is_ascii_digit())
            && !text.contains("://")
            && !text.contains(" · ")
            && !(last.starts_with('[') && last.ends_with(')'))
            && above.chars().count() > 60;
    }
    long <= 80 && text.chars().filter(|c| c.is_uppercase()).count() >= 4
}

/// The line as it is shown: links without their addresses.
pub fn without_addresses(line: &str) -> std::borrow::Cow<'_, str> {
    static LINK: OnceLock<Regex> = OnceLock::new();
    re(&LINK, r"\[([^\[\]]*)\]\([^()\s]*\)").replace_all(line, "$1")
}

/// A line of a list: its indent with the marker, and its text. A hyphen
/// before a number is a minus.
pub(crate) fn list_item(line: &str) -> Option<(&str, &str)> {
    let body = line.trim_start_matches([' ', '\u{2003}']);
    let marker = body.chars().next().filter(|c| "•◦▪■-–".contains(*c))?;
    let at = line.len() - body.len() + marker.len_utf8();
    let text = &line[at..];
    let spaced = text.starts_with(' ');
    let text = text.trim();
    let first = text.chars().next()?;
    (spaced || !"-–".contains(marker) || first.is_alphabetic()).then_some((&line[..at], text))
}

/// Lists of names and other few words on one line, "Deadpool · Venom ·
/// Morbius": with a line for each, the 27 heroes and skins of a game made a
/// post two screens high. Sentences and items with a list of their own keep
/// their lines.
pub fn compact_lists(text: &str) -> std::borrow::Cow<'_, str> {
    const ITEMS: usize = 6;
    const CHARS: usize = 40;
    if !tidy() {
        return text.into();
    }
    let mut code = false;
    let lines: Vec<(&str, Option<(&str, &str)>)> = text
        .split('\n')
        .map(|line| {
            code ^= line.trim_start().starts_with("```");
            (line, list_item(line).filter(|_| !code))
        })
        .collect();
    let short = |at: usize| -> Option<(&str, &str)> {
        let (mark, text) = lines[at].1?;
        let below = lines.get(at + 1).and_then(|(_, item)| *item);
        let heads_a_list = below.is_some_and(|(under, _)| under.len() > mark.len());
        let fits = !heads_a_list
            && !text.ends_with(':')
            && !text.contains(" · ")
            && without_addresses(text).chars().count() <= CHARS;
        fits.then_some((mark, text))
    };
    let mut out = String::new();
    let mut at = 0;
    let mut kept = 0;
    while at < lines.len() {
        let mut items: Vec<&str> = Vec::new();
        let mark = short(at).map(|(mark, _)| mark);
        while let Some((mine, text)) = (at + items.len() < lines.len())
            .then(|| short(at + items.len()))
            .flatten()
            && Some(mine) == mark
        {
            items.push(text);
        }
        let sentences = items.iter().filter(|i| i.ends_with(['.', '!', '?']));
        if let Some(mark) = mark
            && items.len() >= ITEMS
            && sentences.count() * 3 <= items.len()
        {
            for (line, _) in &lines[kept..at] {
                out.push_str(line);
                out.push('\n');
            }
            let items_len = items.len();
            let items = items.iter().map(|item| item.trim_end_matches([',', ';']));
            let items: Vec<&str> = items.collect();
            out.push_str(&format!("{mark} {}\n", items.join(" · ")));
            at += items_len;
            kept = at;
        } else {
            at += items.len().max(1);
        }
    }
    if out.is_empty() {
        return text.into();
    }
    for (line, _) in &lines[kept..] {
        out.push_str(line);
        out.push('\n');
    }
    out.pop();
    out.into()
}

fn cut_raw(text: &str, max: usize) -> String {
    let cut = js::prefix16(text, max.saturating_sub(2));
    // The cut already ends a word or a line.
    let next = text[cut.len()..].chars().next();
    if next == Some('\n') {
        return format!("{}\n…", cut.trim_end());
    }
    // Within a list on one line (`compact_lists`): after its last whole item.
    let line = cut.rfind('\n').map_or(0, |i| i + 1);
    if tidy()
        && list_item(&cut[line..]).is_some()
        && let Some(at) = cut[line..].rfind(" · ")
    {
        return format!("{} · …", &cut[..line + at]);
    }
    if let Some(i) = cut.rfind('\n').filter(|&i| i > cut.len() / 2) {
        return format!("{}\n…", cut[..i].trim_end());
    }
    if next.is_some_and(char::is_whitespace) {
        return format!("{}…", cut.trim_end());
    }
    let cut = cut
        .rfind(char::is_whitespace)
        .filter(|&i| i > cut.len() / 2)
        .map_or(cut, |i| &cut[..i]);
    format!("{}…", cut.trim_end())
}

/// Absolute form of a possibly relative link found in a feed.
/// Percent-decoding (`%20`, `%C3%A9`; `+` stays a plus). A broken escape
/// is kept as written, and bytes that are not UTF-8 become U+FFFD.
pub fn percent_decode_lossy(text: &str) -> String {
    let raw = text.as_bytes();
    if !raw.contains(&b'%') {
        return text.to_string();
    }
    let hex = |b: u8| (b as char).to_digit(16);
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%'
            && let (Some(hi), Some(lo)) = (
                raw.get(i + 1).copied().and_then(hex),
                raw.get(i + 2).copied().and_then(hex),
            )
        {
            bytes.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

pub fn resolve_url(base: &str, href: &str) -> Option<String> {
    if href.is_empty() || Url::parse(href).is_ok() {
        return None;
    }
    let joined = Url::parse(base).ok()?.join(href).ok()?;
    matches!(joined.scheme(), "http" | "https").then(|| joined.to_string())
}

/// Whether an address may be a picture that gets shown: not one of a format
/// Discord refuses, going by its ending. (It loads JPEG, PNG, WebP, GIF, AVIF
/// and video, and none of these: tried on 22.12.2026.)
pub fn is_shown_format(url: &str) -> bool {
    const NOT_SHOWN: [&str; 10] = [
        ".svg", ".svgz", ".ico", ".tif", ".tiff", ".bmp", ".heic", ".heif", ".jp2", ".psd",
    ];
    let path = url.split(['?', '#']).next().unwrap_or("");
    let end = path.rfind('.').map_or("", |at| &path[at..]);
    !NOT_SHOWN
        .iter()
        .any(|format| end.eq_ignore_ascii_case(format))
}

/// Profile pictures (GitHub, Gravatar): shown small, next to the text.
pub fn is_avatar(value: &Value) -> bool {
    let Some(url) = value.as_str().and_then(|u| Url::parse(u).ok()) else {
        return false;
    };
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path();
    host == "avatars.githubusercontent.com"
        || (host.ends_with("gravatar.com") && path.starts_with("/avatar/"))
        // GitLab, on whatever site it runs.
        || path.starts_with("/uploads/-/system/user/avatar/")
        || path.starts_with("/assets/no_avatar-")
        // `github.com/<name>.png` is the picture of an account.
        || (host == "github.com"
            && path
                .strip_prefix('/')
                .and_then(|file| file.strip_suffix(".png"))
                .is_some_and(|name| !name.contains('/')))
        // A program's icon (`registries.rs`).
        || (host == "dl.flathub.org" && path.contains("/icons/"))
        || (host == "addons.mozilla.org" && path.contains("/addon_icons/"))
        || (host.ends_with(".mzstatic.com") && path.contains("AppIcon"))
        || host == "play-lh.googleusercontent.com"
        || (host == "img.utdstc.com" && path.starts_with("/icon/"))
        || (host == "img.samsungapps.com" && path.contains("/IconImage_"))
        || host.ends_with(".apkmirror.com")
        // An achievement's (`achievements.rs`), 64 pixels wide.
        || (host == "shared.fastly.steamstatic.com"
            && path.starts_with("/community_assets/images/apps/"))
        // A blog's `/assets/avatar.jpeg`: its author, with every post.
        || path
            .rsplit('/')
            .next()
            .and_then(|file| file.split_once('.'))
            .is_some_and(|(name, _)| name.eq_ignore_ascii_case("avatar"))
}

/// A larger version of a known small feed image, if the site offers one:
/// GitHub/Gravatar avatars (30 px), YouTube `hqdefault` (480×360,
/// letterboxed), WordPress thumbnails (`name-224x224.jpg`) and the sizes some
/// sites write into the address (tried on 23.12.2026): Pepper and its sister
/// sites 150 → 1024 px, WP.pl 308 → 1280, ITHardware 195 → 925, Wikimedia
/// 120 → 960, Slickdeals 300 → 600, Google 528 → 1440, Steam 460 → 920.
pub fn upgrade_image(input: &str) -> Option<String> {
    static YT: OnceLock<Regex> = OnceLock::new();
    static WP: OnceLock<Regex> = OnceLock::new();
    let mut url = Url::parse(input).ok()?;
    let host = url.host_str()?.to_ascii_lowercase();
    // Sites made with Next.js send their pictures through themselves, smaller:
    // the whole one is in the address.
    if url.path() == "/_next/image" {
        let whole = url.query_pairs().find(|(key, _)| key == "url")?.1;
        let whole = url.join(&whole).ok()?;
        return (whole.scheme() == "https").then(|| whole.to_string());
    }
    if is_avatar(&Value::String(input.to_string())) {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .filter(|(k, _)| k != "s" && k != "size")
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        // A picture on the blog itself has one size.
        let name = match host.as_str() {
            "github.com" => "size",
            "avatars.githubusercontent.com" => "s",
            _ if host.ends_with("gravatar.com") => "s",
            _ => return None,
        };
        url.query_pairs_mut()
            .clear()
            .extend_pairs(pairs)
            .append_pair(name, "460");
    } else if let Some(path) = larger_path(&host, url.path()) {
        // Wikimedia adds `?utm_source=…` to the pictures of its feeds.
        if host.ends_with(".wikimedia.org") {
            url.set_query(None);
        }
        url.set_path(&path);
    } else if host.ends_with("ytimg.com") {
        let caps = re(
            &YT,
            r"^/vi(?:_webp)?/([A-Za-z0-9_-]{11})/(?:default|mqdefault|hqdefault|sddefault)\.(?:jpg|webp)$",
        )
        .captures(url.path())?;
        return Some(format!(
            "https://i.ytimg.com/vi/{}/maxresdefault.jpg",
            &caps[1]
        ));
    } else if ["/wp-content/uploads/", "/uploads/", "/images/"]
        .iter()
        .any(|folder| url.path().contains(folder))
    {
        // `[0-9]`, not `\d`: a parsed URL's path is ASCII (and Unicode
        // `\d` cost 259 KB).
        let size = re(
            &WP,
            r"(?i)-([0-9]{2,4})x[0-9]{2,4}(\.(?:jpe?g|png|webp|gif))$",
        );
        let found = size.captures(url.path())?;
        // Outside WordPress only a small one is worth a try: the name may
        // be all there is.
        let small = found[1].parse::<u32>().is_ok_and(|width| width < 700);
        if !small && !url.path().contains("/wp-content/uploads/") {
            return None;
        }
        let start = found.get(0).map_or(0, |m| m.start());
        let path = format!("{}{}", &url.path()[..start], &found[2]);
        url.set_path(&path);
    } else {
        return None;
    }
    let upgraded = url.to_string();
    (upgraded != input).then_some(upgraded)
}

/// The path of a larger picture on a site that has its sizes in there.
fn larger_path(host: &str, path: &str) -> Option<String> {
    // `/threads/raw/…/re/150x150/qt/55/…`: pepper.pl, hotukdeals.com,
    // mydealz.de, dealabs.com and the others of the group.
    if path.starts_with("/threads/raw/") {
        return path
            .contains("/re/150x150/qt/55/")
            .then(|| path.replacen("/re/150x150/qt/55/", "/re/1024x1024/qt/60/", 1));
    }
    let after = |start: &str| path.strip_prefix(start);
    match host {
        // `/308x/<the original's address>`
        "i.wpimg.pl" => {
            let (size, rest) = after("/")?.split_once('/')?;
            let width: u32 = size.split('x').next()?.parse().ok()?;
            (width < 700).then(|| format!("/1280x/{rest}"))
        }
        "ithardware.pl" => Some(format!("/artykuly/max/{}", after("/artykuly/min/")?)),
        "static.slickdealscdn.com" => path
            .contains("/300x300/")
            .then(|| path.replacen("/300x300/", "/600x600/", 1)),
        // `…=w528-h297-n-nu-rw-lo`
        "lh3.googleusercontent.com" => {
            let (picture, size) = path.rsplit_once("=w")?;
            let width: u32 = size.split('-').next()?.parse().ok()?;
            (width < 1000).then(|| format!("{picture}=w1440"))
        }
        // `/wikipedia/commons/thumb/1/1e/Name.jpg/120px-Name.jpg`; Wikimedia
        // makes only some widths, 960 is one of them.
        _ if host.ends_with(".wikimedia.org") && path.contains("/thumb/") => {
            let (folder, file) = path.rsplit_once('/')?;
            let (width, name) = file.split_once("px-")?;
            let width: u32 = width.parse().ok()?;
            (width < 960).then(|| format!("{folder}/960px-{name}"))
        }
        // `/store_item_assets/steam/apps/730/162664aa…/header.jpg`: 460×215,
        // next to it one twice as large (62 of 62 games). An older game's
        // picture without the hash has none.
        _ if host.starts_with("shared.") && host.ends_with(".steamstatic.com") => {
            let folder = path.strip_suffix("/header.jpg")?;
            let hash = folder.rsplit('/').next()?;
            (hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| format!("{folder}/header_2x.jpg"))
        }
        _ => None,
    }
}

/// Text of an xml2js-like value (`a?.VALUE` for nodes with attributes).
pub fn node_text(value: &Value) -> String {
    match value {
        Value::Object(map) => map.get("VALUE").map(node_text).unwrap_or_default(),
        Value::Null => String::new(),
        other => js::to_string(other),
    }
}

pub fn first_image_in_html(html: &str) -> Option<String> {
    static IMG: OnceLock<Regex> = OnceLock::new();
    static SRC: OnceLock<Regex> = OnceLock::new();
    static SIZE: OnceLock<Regex> = OnceLock::new();
    let src = re(&SRC, r#"(?i)(?-u:\b)src\s*=\s*["']([^"']+)["']"#);
    let size = re(&SIZE, r#"(?i)(?-u:\b)(?:width|height)\s*=\s*["']?([0-9]+)"#);
    // A share button's (Slashdot: `twitter_icon_large.png`).
    let shares = |before: &str| {
        let before = before.trim_end();
        let link = before.strip_suffix('>').and(before.rfind('<'));
        link.map(|at| &before[at..])
            .filter(|tag| tag.starts_with("<a ") || tag.starts_with("<A "))
            .and_then(tag_href)
            .is_some_and(|url| crate::full_text::shares(&url))
    };
    // The first real picture: not an emoji or icon (Discourse forums put
    // 20 px emoji first), not inline data, not a tracking pixel.
    re(&IMG, r"(?i)<img\s[^>]*>")
        .find_iter(html)
        .find_map(|found| {
            let tag = found.as_str();
            let mut url = decode_entities(src.captures(tag)?.get(1)?.as_str());
            // Line breaks inside an address are none of it (URL standard).
            url.retain(|c| !matches!(c, '\n' | '\r' | '\t'));
            let url = url.trim().to_string();
            let lower = tag.to_ascii_lowercase();
            let small = size
                .captures_iter(tag)
                .any(|c| c[1].parse::<u32>().is_ok_and(|n| n <= 64));
            let junk = small
                || lower.contains("emoji")
                || lower.contains("class=\"icon")
                // The author's face next to the byline (Docusaurus blogs).
                || lower.contains("class=\"avatar")
                || url.starts_with("data:")
                || !is_shown_format(&url)
                // The site's icon next to a link to it, "Get it on Flathub".
                || url.contains("favicon")
                || url.contains("/badges/")
                || is_avatar(&Value::String(url.clone()))
                || shares(&html[..found.start()]);
            (!junk).then_some(url)
        })
}

/// Where a link's opening tag leads.
fn tag_href(tag: &str) -> Option<Url> {
    Url::parse(&Attributes::of(tag).get("href")).ok()
}

/// The still of the first video a post has in it, for a post without a
/// picture of its own ([`upgrade_image`] asks for the large one).
pub fn first_video_still(html: &str) -> Option<String> {
    if !html.contains("youtube") {
        return None;
    }
    tags(html, &["iframe", "lite-youtube"]).find_map(|tag| {
        let video = embedded_video(&html[tag.start..tag.end])?;
        let id = video.strip_prefix("https://youtu.be/")?;
        Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"))
    })
}

const TRACKING: [&str; 8] = [
    "utm_name",
    "fbclid",
    "gclid",
    "yclid",
    "mc_cid",
    "mc_eid",
    "ref",
    "utm_source",
];

/// `normalizeLink`: drop the fragment and tracking parameters.
pub fn normalize_link(input: &str) -> String {
    let Ok(mut url) = Url::parse(input) else {
        return input.to_string();
    };
    url.set_fragment(None);
    if url.query().is_some() {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let keep: Vec<&(String, String)> = pairs
            .iter()
            .filter(|(key, _)| {
                !key.to_lowercase().starts_with("utm_") && !TRACKING.contains(&key.as_str())
            })
            .collect();
        if keep.len() != pairs.len() {
            if keep.is_empty() {
                url.set_query(None);
            } else {
                url.query_pairs_mut()
                    .clear()
                    .extend_pairs(keep.iter().map(|(k, v)| (k.as_str(), v.as_str())));
            }
        }
    }
    url.to_string()
}

/// What a post without a title is called: its first line that says something,
/// not only hashtags, an address or a date, cut at a word.
pub fn headline(text: &str, max: usize) -> Option<String> {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let date = re(
        &DATE,
        r"(?i)^(?:[a-z]{3,9}\.? [0-9]{1,2}|[0-9]{1,2} [a-z]{3,9}\.?),?(?: [0-9]{4})?,?(?: [-–])? ?[0-9]{1,2}:[0-9]{2}(?: ?[ap]m)?(?: [a-z]{2,4})?$",
    );
    let lines = || text.lines().map(str::trim).filter(|line| !line.is_empty());
    let says = |line: &&str| {
        !date.is_match(line)
            && !line
                .split_whitespace()
                .all(|word| word.starts_with('#') || word.contains("://"))
    };
    let line = lines().find(says).or_else(|| lines().next())?;
    // Too long with an address in it: the text has that.
    let words = || line.split_whitespace().filter(|word| !word.contains("://"));
    let without = match js::len16(line) > max && words().count() > 2 {
        true => words().collect::<Vec<_>>().join(" "),
        false => line.to_string(),
    };
    let line = without.as_str();
    let cut = js::prefix16(line, max);
    Some(if cut.len() == line.len() {
        line.to_string()
    } else {
        let cut = cut
            .rfind(char::is_whitespace)
            .filter(|&i| i > cut.len() / 2)
            .map_or(cut, |i| &cut[..i]);
        format!("{}…", js::trim_end(cut))
    })
}

/// Whether a title is only the start of the text, cut off ("As an em-dash
/// (and parenthetical and footnoting and..."): the text says all of it.
pub fn is_cut_start(title: &str, text: &str) -> bool {
    const SHORTEST: usize = 10;
    let title = title.trim_end_matches([' ', ']', ')']);
    let Some(said) = title
        .strip_suffix('…')
        .or_else(|| title.strip_suffix("..."))
    else {
        return false;
    };
    let letters = |text: &str| -> Vec<char> {
        let letters = text.chars().filter(|c| c.is_alphanumeric());
        letters.flat_map(char::to_lowercase).collect()
    };
    let said = letters(said);
    let shown = without_addresses(text);
    let start = shown.chars().take(said.len() * 3 + 40).collect::<String>();
    said.len() >= SHORTEST && letters(&start).starts_with(&said)
}

/// Delivery identity: `identityKey` (set by `parsers::finish` for entries
/// that share a link) > link > guid > stable content hash.
pub fn entry_identity(entry: &Value, discord: bool) -> String {
    if let Some(key) = js::trimmed_str(js::get(entry, "identityKey")) {
        return key.to_string();
    }
    // `sourceLink`: the link as the feed wrote it, before it was made absolute,
    // so entries delivered earlier keep their identity.
    let link = js::or(&[js::get(entry, "sourceLink"), js::get(entry, "link")]);
    let from_guid = !js::truthy(link);
    let direct = js::to_string_or_empty(js::or(&[link, js::get(entry, "guid")]));
    let key = normalize_link(&direct);
    if !key.is_empty() {
        // A guid keeps its `#…`: for link-less entries it is what tells them
        // apart (`url#<hash>` from the parsers, JSON Feed `…/changelog#v1`).
        // Stripping it gave every such entry the feed URL (F07-7).
        if from_guid
            && let Some((_, fragment)) = direct.trim().split_once('#')
            && !fragment.is_empty()
            && !key.contains('#')
        {
            return format!("{key}#{fragment}");
        }
        return key;
    }
    let parts: Vec<String> = ["title", "isoDate", "author", "contentSnippet"]
        .iter()
        .map(|field| js::get(entry, field))
        .filter(|value| js::truthy(value))
        .map(js::to_string)
        .collect();
    let fallback = js::trim(&parts.join("\n")).to_string();
    if fallback.is_empty() {
        return if discord {
            js::to_string_or_empty(js::get(entry, "guid"))
        } else {
            String::new()
        };
    }
    format!(
        "hash:{}",
        &hex::encode(Sha1::digest(fallback.as_bytes()))[..20]
    )
}

/// "2026-12-26 17:00" by a clock there, for a text that no program turns into
/// the reader's own time. "UTC" behind it where that is the time of the place:
/// most often nobody has set another.
pub fn by_the_clock<Z: chrono::TimeZone>(time: DateTime<Utc>, zone: &Z) -> String {
    use chrono::Offset;
    let there = time.with_timezone(zone);
    let utc = there.offset().fix().local_minus_utc() == 0;
    let said = there.naive_local().format("%Y-%m-%d %H:%M");
    format!("{said}{}", if utc { " UTC" } else { "" })
}

pub fn iso(datetime: DateTime<Utc>) -> String {
    datetime.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

pub fn now_iso() -> String {
    iso(Utc::now())
}

/// `parseDate`: a date text ([`parse_date_str`]) or a Unix timestamp →
/// ISO string.
pub fn parse_date(value: &Value) -> Option<String> {
    if !js::truthy(value) {
        return None;
    }
    match value {
        Value::Number(number) => {
            let n = number.as_f64()?;
            // Seconds, milli-, micro- or nanoseconds, by size (1973–2286).
            let millis = match n {
                1e8..1e10 => n * 1e3,
                1e11..1e13 => n,
                1e14..1e16 => n / 1e3,
                1e17..1e19 => n / 1e6,
                // 20261216
                _ => return crate::dates::loose(&js::to_string(value)).map(iso),
            };
            Utc.timestamp_millis_opt(millis as i64).single().map(iso)
        }
        Value::String(text) => parse_date_str(text).map(iso),
        _ => None,
    }
}

/// A date text: the standard formats first, then the ones feeds and pages
/// also write (`dates::loose`). A date that cannot be real (year 1, the
/// Unix epoch, a year read from a day) is no date.
pub fn parse_date_str(text: &str) -> Option<DateTime<Utc>> {
    standard_date(text)
        .filter(crate::dates::plausible)
        .or_else(|| crate::dates::loose(text))
}

fn standard_date(text: &str) -> Option<DateTime<Utc>> {
    let text = text.trim();
    // As written: the weekday rule below also eats a month ("November 4").
    let written = text;
    // JavaScript ignores a wrong weekday ("Mon, 02 Jan 2024"); chrono rejects
    // it, and feeds get this wrong often enough to matter.
    static WEEKDAY: OnceLock<Regex> = OnceLock::new();
    let text = re(&WEEKDAY, r"^[A-Za-z]{3,9},?\s+([0-9])")
        .find(text)
        .map_or(text, |m| &text[m.end() - 1..]);
    if let Ok(dt) = DateTime::parse_from_rfc3339(text) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(text) {
        return Some(dt.with_timezone(&Utc));
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f%z",
        "%Y-%m-%dT%H:%M%z",
        "%Y-%m-%d %H:%M:%S%.f%z",
        "%a, %d %b %Y %H:%M:%S %z",
        "%d %b %Y %H:%M:%S %z",
    ] {
        if let Ok(dt) = DateTime::parse_from_str(text, format) {
            return Some(dt.with_timezone(&Utc));
        }
    }
    // "2026-11-19 12:58:18 UTC" (GitHub activity feeds).
    if let Some(naive) = text
        .strip_suffix(" UTC")
        .or_else(|| text.strip_suffix(" GMT"))
        .and_then(|t| NaiveDateTime::parse_from_str(t, "%Y-%m-%d %H:%M:%S%.f").ok())
    {
        return Some(Utc.from_utc_datetime(&naive));
    }
    // RFC 822 dates with a named zone chrono does not know (e.g. "CEST");
    // a name nobody knows is taken as UTC. "PM" is no zone.
    static ZONE: OnceLock<Regex> = OnceLock::new();
    if let Some(caps) = re(
        &ZONE,
        r"^(.*[0-9]{1,2}:[0-9]{2}(?::[0-9]{2})?)\s+([A-Z]{2,5})$",
    )
    .captures(text)
        && !matches!(&caps[2], "AM" | "PM")
    {
        let offset = crate::dates::zone_offset(&caps[2]).unwrap_or(0);
        if let Ok(dt) = DateTime::parse_from_rfc2822(&format!("{} +0000", &caps[1])) {
            // (The last hours of the last year that chrono knows overflow.)
            let offset = chrono::Duration::minutes(i64::from(offset));
            return dt.with_timezone(&Utc).checked_sub_signed(offset);
        }
    }
    for format in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%d %H:%M:%S%.f",
        "%Y-%m-%dT%H:%M",
        "%Y/%m/%d %H:%M:%S",
    ] {
        if let Ok(naive) = NaiveDateTime::parse_from_str(text, format) {
            return Some(Utc.from_utc_datetime(&naive));
        }
    }
    // JavaScript's `Date.toString()` (Ubisoft): "Tue Nov 03 2026 10:30:00
    // GMT+0000 (Coordinated Universal Time)".
    if let Some(stamp) = written
        .rsplit_once(" (")
        .filter(|(_, zone)| zone.ends_with(')'))
        .map(|(stamp, _)| stamp.trim())
        && let Ok(dt) = DateTime::parse_from_str(stamp, "%a %b %d %Y %H:%M:%S GMT%z")
    {
        return Some(dt.with_timezone(&Utc));
    }
    // Days written out (Intel, NVIDIA, help centers): "November 4, 2026",
    // "Nov 4, 2026", "Tue Dec 01, 2026", "4 November 2026", and "2026.11.19".
    // A day without a time is midnight UTC, like `YYYY-MM-DD`.
    let day = match written.split_once(' ') {
        Some((word, rest)) if is_weekday(word) => rest.trim(),
        _ => written,
    };
    for format in [
        "%Y-%m-%d",
        "%Y/%m/%d",
        "%Y.%m.%d",
        "%B %d, %Y",
        "%B %d %Y",
        "%d %B %Y",
    ] {
        if let Ok(date) = NaiveDate::parse_from_str(day, format) {
            return Some(Utc.from_utc_datetime(&date.and_hms_opt(0, 0, 0)?));
        }
    }
    None
}

/// "Tue", "Tue,", "Tuesday": a weekday in front of a written-out day.
fn is_weekday(word: &str) -> bool {
    let word = word.trim_end_matches(',').to_ascii_lowercase();
    ["mon", "tue", "wed", "thu", "fri", "sat", "sun"]
        .iter()
        .any(|day| {
            word.starts_with(day)
                && (word.len() == 3
                    || word.ends_with("day")
                    || word == "tues"
                    || word == "thur"
                    || word == "thurs")
        })
}

/// A feed that knows only the day of an entry says midnight in UTC, a quarter
/// of all dates. With an hour that would be "01:00" in Poland, and in America
/// the evening before. This is an hour of that day at which it is the same day
/// from Hawaii to New Zealand.
pub fn day_alone(date: DateTime<Utc>) -> Option<i64> {
    const HOUR: i64 = 3600;
    let at = date.timestamp();
    (tidy() && at % (24 * HOUR) == 0).then_some(at + 10 * HOUR)
}

/// Discord timestamp markup: every reader sees the date in their own time
/// zone and language. Empty when the date cannot be read.
pub fn discord_time(value: &str) -> String {
    let Some(date) = parse_date_str(value) else {
        return String::new();
    };
    match day_alone(date) {
        Some(at) => format!("<t:{at}:D>"),
        None => format!("<t:{}:f>", date.timestamp()),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn times_by_the_clock_of_a_place() {
        let at = "2026-12-26T23:30:00Z".parse().unwrap();
        let warsaw = chrono::FixedOffset::east_opt(3_600).unwrap();
        assert_eq!(by_the_clock(at, &warsaw), "2026-12-27 00:30");
        assert_eq!(by_the_clock(at, &Utc), "2026-12-26 23:30 UTC");
    }

    #[test]
    fn elements_replaced_by_name() {
        let html = "<p>1<nav>a<svg><path/></svg></nav>2<SVG x='1'>b</svg>3<svg/>4<navy>5</navy><video>6<svg>7";
        let shown = replace_named(
            html,
            &["nav", "svg", "video"],
            &[],
            |_, _| true,
            |name, element| (name != "video").then(|| format!("[{name}:{}]", element.inner)),
        );
        let expected = "<p>1[nav:a<svg><path/></svg>]2[svg:b]3[svg:]4<navy>5</navy><video>6<svg>7";
        assert_eq!(shown, expected);
        // Only those that are wanted, and what is within the others.
        let html = "<p>1<b>2</b></p><p class='x'>3</p>";
        let wanted = |name: &str, tag: &str| name == "b" || tag.contains("class");
        let shown = replace_named(html, &["p", "b"], &[], wanted, |name, _| {
            Some(name.to_uppercase())
        });
        assert_eq!(shown, "<p>1B</p>P");
        // A hostile page: what never ends is looked for once.
        let start = std::time::Instant::now();
        let html = "<nav><svg><video>".repeat(100_000);
        let same = replace_named(
            &html,
            &["nav", "svg", "video"],
            &[],
            |_, _| true,
            |_, _| None,
        );
        assert!(matches!(same, std::borrow::Cow::Borrowed(_)));
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }

    #[test]
    fn a_date_past_all_dates_is_none() {
        for date in [
            "Sat, 31 Dec 262142 23:59:59 HST",
            "31 Dec 262142 23:59:59 PDT",
            "-262143-01-01 00:00:00",
        ] {
            assert_eq!(parse_date_str(date), None, "{date}");
        }
    }

    #[test]
    fn written_out_days_and_javascript_dates() {
        let iso = |t: &str| parse_date_str(t).map(iso);
        assert_eq!(
            iso("November 4, 2026").as_deref(),
            Some("2026-11-04T00:00:00.000Z")
        );
        assert_eq!(
            iso("December 11, 2026").as_deref(),
            Some("2026-12-11T00:00:00.000Z")
        );
        assert_eq!(
            iso("Nov 19, 2026").as_deref(),
            Some("2026-11-19T00:00:00.000Z")
        );
        assert_eq!(
            iso("Tue Dec 01, 2026").as_deref(),
            Some("2026-12-01T00:00:00.000Z")
        );
        assert_eq!(
            iso("Tuesday, December 1, 2026").as_deref(),
            Some("2026-12-01T00:00:00.000Z")
        );
        assert_eq!(
            iso("4 November 2026").as_deref(),
            Some("2026-11-04T00:00:00.000Z")
        );
        assert_eq!(
            iso("2026.11.19").as_deref(),
            Some("2026-11-19T00:00:00.000Z")
        );
        assert_eq!(
            iso("Tue Nov 03 2026 10:30:00 GMT+0000 (Coordinated Universal Time)").as_deref(),
            Some("2026-11-03T10:30:00.000Z")
        );
        assert_eq!(
            iso("Tue Nov 03 2026 12:30:00 GMT+0200 (Central European Summer Time)").as_deref(),
            Some("2026-11-03T10:30:00.000Z")
        );
        // Still not read: ambiguous or yearless days (only 25 can be the
        // day of the first one).
        assert_eq!(
            iso("9/25/2026").as_deref(),
            Some("2026-09-25T00:00:00.000Z")
        );
        assert_eq!(iso("9/5/2026"), None);
        assert_eq!(iso("Nov 19"), None);
        assert_eq!(iso("Monday"), None);
        // "PM" was taken for a time zone (02:30), a month and a year for a
        // day of the year 26, and "no date" values for dates.
        assert_eq!(
            iso("Wed, 16 Dec 2026 02:30 PM").as_deref(),
            Some("2026-12-16T14:30:00.000Z")
        );
        for none in [
            "Dec 2026",
            "26.12.1",
            "0001-01-01T00:00:00Z",
            "Mon, 01 Jan 0001 00:00:00 +0000",
            "Thu, 01 Jan 1970 00:00:00 GMT",
            "9999-12-31T23:59:59Z",
        ] {
            assert_eq!(iso(none), None, "{none}");
        }
        // Unix times by their size, and a day written as one number.
        for (number, expected) in [
            (json!(1_797_431_400), "2026-12-16T14:30:00.000Z"),
            (json!(1_797_431_400_000_u64), "2026-12-16T14:30:00.000Z"),
            (json!(1_797_431_400.5), "2026-12-16T14:30:00.500Z"),
            (json!(1_797_431_400_000_000_u64), "2026-12-16T14:30:00.000Z"),
            (json!(20_261_216), "2026-12-16T00:00:00.000Z"),
        ] {
            assert_eq!(parse_date(&number).as_deref(), Some(expected), "{number}");
        }
        assert_eq!(parse_date(&json!(7)), None);
        // The forms read before are unchanged.
        assert_eq!(
            iso("Mon, 02 Jan 2024 10:00:00 +0000").as_deref(),
            Some("2024-01-02T10:00:00.000Z")
        );
        assert_eq!(
            iso("2026-11-19").as_deref(),
            Some("2026-11-19T00:00:00.000Z")
        );
    }

    #[test]
    fn guid_fragments_keep_link_less_entries_apart() {
        let a = json!({ "guid": "https://f.example/feed.json#0123456789abcdef" });
        let b = json!({ "guid": "https://f.example/feed.json#fedcba9876543210" });
        assert_ne!(entry_identity(&a, false), entry_identity(&b, false));
        assert_eq!(
            entry_identity(&json!({ "guid": "https://site/changelog#v1" }), false),
            "https://site/changelog#v1"
        );
        // A link still drops its fragment, as before.
        assert_eq!(
            entry_identity(
                &json!({ "link": "https://site/post#comments", "guid": "x" }),
                false
            ),
            "https://site/post"
        );
    }

    #[test]
    fn code_and_quotes() {
        assert_eq!(
            html_to_rich(
                "<p>Run:</p><pre><code>fn main() {\n    let x = a*b_c;\n}</code></pre><p>done</p>"
            ),
            "Run:\n```\nfn main() {\n    let x = a*b_c;\n}\n```\ndone"
        );
        assert_eq!(
            html_to_rich("<pre>a ``` b</pre>"),
            "```\na `\u{200b}`` b\n```"
        );
        assert_eq!(
            html_to_rich("<blockquote><p>Quoted *one*</p><p>&gt; two</p></blockquote><p>after</p>"),
            "> Quoted \\*one\\*\n> \\> two\nafter"
        );
        // A GitHub commit message stays text.
        assert_eq!(
            html_to_rich(
                "<pre style='white-space:pre-wrap;width:81ex'>Fix the parser\n\nKeeps entities.</pre>"
            ),
            "Fix the parser\nKeeps entities."
        );
        // Twice-escaped markup leaves no tag line; real angle-bracket text stays.
        assert_eq!(
            html_to_text(
                "<p>a</p><p>&lt;figure&gt;&lt;video src=\"https://x/v.mp4\" controls&gt;&lt;/video&gt;&lt;/figure&gt;</p><p>&lt;DmgType&gt; b</p>"
            ),
            "a\n<DmgType> b"
        );
        // Plain text keeps the words only.
        assert_eq!(html_to_text("<blockquote><p>q</p></blockquote>"), "q");
    }

    #[test]
    fn what_a_post_without_a_title_is_called() {
        let title = |text: &str| headline(text, 120).unwrap();
        assert_eq!(title("Dec 11, 02:28 UTC\nScheduled"), "Scheduled");
        assert_eq!(title("#a #b\n\nText"), "Text");
        assert_eq!(title("https://a.example/1\nLook at this"), "Look at this");
        assert_eq!(title("#only"), "#only");
        assert_eq!(title("May 5 is the day"), "May 5 is the day");
        assert_eq!(headline(" \n", 120), None);
        let long = "word ".repeat(40);
        assert_eq!(title(&long), format!("{}…", "word ".repeat(24).trim_end()));
        let address = format!("https://a.example/{}", "x".repeat(100));
        assert_eq!(
            title(&format!("The statement: {address}")),
            format!("The statement: {}…", &address[..105])
        );
        assert_eq!(
            title(&format!("Here is the statement: {address} (PDF)")),
            "Here is the statement: (PDF)"
        );

        // Kottke, a newsletter, and titles that are not the start of a text.
        for (title, text, start) in [
            (
                "As an em-dash (and parenthetical and footnoting and...",
                "As an em-dash (and parenthetical and footnoting and ellipsis) person, [this tracks](https://a.example/x): “non-em",
                true,
            ),
            (
                "I’ve been stalling sending out […]",
                "I’ve been stalling\nsending out an email.",
                true,
            ),
            (
                "[Mastodon](https://a.example) is getting…",
                "[Mastodon](https://b.example/longer) is getting a grant",
                false,
            ),
            (
                "Mastodon is getting…",
                "[Mastodon](https://b.example/longer) is getting a grant",
                true,
            ),
            ("What comes next", "What comes next is unknown.", false),
            ("Wait...", "Wait... what", false),
            ("And now for something else…", "Another text", false),
        ] {
            assert_eq!(is_cut_start(title, text), start, "{title}");
        }
    }

    #[test]
    fn a_button_is_no_picture_of_a_post() {
        let first = |html: &str| first_image_in_html(html);
        // Slashdot, 23.12.2026.
        let share = r#"<p>Text.</p><a class="slashpop" href="http://twitter.com/home?status=Slate+Auto"><img src="https://a.fsdn.example/sd/twitter_icon_large.png"></a>
<a class="slashpop" href="http://www.facebook.com/sharer.php?u=x"><img src="https://a.fsdn.example/sd/facebook_icon_large.png"></a>"#;
        assert_eq!(first(share), None);
        let real =
            r#"<a href="https://x.com/someone/status/1"> <img src="https://a.example/1.png"></a>"#;
        assert_eq!(
            first(&format!("{share}{real}")).as_deref(),
            Some("https://a.example/1.png")
        );
        for icon in [
            "https://cdn-ak2.favicon.st-hatena.example/64?url=https%3A%2F%2Fa.example",
            "https://flathub.org/assets/badges/flathub-badge-i-en.png",
            "https://0.gravatar.com/avatar/3a42?s=96",
        ] {
            assert_eq!(first(&format!("<img src=\"{icon}\">")), None, "{icon}");
        }
        // A picture may be called an icon.
        let icon = r#"<img src="https://a.example/vr_headset_icon.png">"#;
        assert!(first(icon).is_some());
    }

    #[test]
    fn a_cut_leaves_no_mark_open() {
        let link = "[a long name of a page](https://a.example/a_b)";
        for (text, max, shown) in [
            (format!("See {link} for more"), 20, "See a long name…"),
            // The link is whole.
            (
                format!("See {link} for more of it"),
                62,
                "See [a long name of a page](https://a.example/a_b) for more…",
            ),
            (
                "Run `cargo install xfeeder` now".into(),
                20,
                "Run cargo install…",
            ),
            (
                "Sold: **[~~239 zł~~ -> 111 zł](https://a.example/1)** today".into(),
                28,
                "Sold: ~~239 zł~~ -> 111…",
            ),
            // A spoiler stays hidden, and the text no longer than allowed.
            ("Is ||the very last|| one".into(), 18, "Is ||the very…||"),
            ("Is ||the very last|| one".into(), 15, "Is ||the…||"),
            // What is escaped or only stands there stays.
            (
                "a \\[b\\] \\*\\* c [d] 2 * 3 and more".into(),
                30,
                "a \\[b\\] \\*\\* c [d] 2 * 3 and…",
            ),
            ("[Update: it is over now]".into(), 20, "[Update: it is…"),
        ] {
            assert_eq!(cut_text(&text, max), shown, "{text}");
            assert!(js::len16(shown) <= max, "{text}");
        }
    }

    /// chipsandcheese.com, rascal.pl, pluralistic.net.
    #[test]
    fn a_second_bullet_and_a_link_named_permalink() {
        for (html, text) in [
            (
                "<ul><li>- 10.2 TFLOP/s</li><li>• Fire TV</li></ul>",
                "• 10.2 TFLOP/s\n• Fire TV",
            ),
            (
                "<ul><li>–</li><li>-10 °C</li><li>* a</li></ul>",
                "• -10 °C\n• a",
            ),
            (
                "<h1>More of something worse (<a href=\"https://a.example/1/#pile\">permalink</a>)</h1><p>In the history</p>",
                "**More of something worse**\nIn the history",
            ),
            (
                "<p>The <a href=\"https://a.example/1\">permalink</a> stays.</p>",
                "The [permalink](https://a.example/1) stays.",
            ),
        ] {
            assert_eq!(rich_from(html, true), text, "{html}");
        }
    }

    /// rustsec.org, 24.12.2026, shortened.
    #[test]
    fn a_list_of_terms() {
        let html = "<h3>RUSTSEC-1</h3><dl>\n<dt id=\"reported\">Reported</dt>\n<dd>\n<time>\nDecember 21, 2026\n</time></dd>\n<dt>Package</dt><dd><a href=\"https://a.example/p\">p</a></dd><dt>Aliases</dt>\n<dd><ul><li>CVE-1</li></ul></dd><dt>What?</dt><dd>One</dd><dd>Two</dd></dl><p>Text.</p>";
        let lines = "**RUSTSEC-1**\n**Reported:** December 21, 2026\n**Package:** [p](https://a.example/p)\n\n**Aliases:**\n• CVE-1\n**What?** One\nTwo\nText.";
        assert_eq!(rich_from(html, true), lines);
        assert!(rich_from(html, false).contains("Reported December 21, 2026 Package"));
        // oxide.computer.
        let html = "any single layer is <!-- -->“<!-- --><em>the</em><!-- -->”<!-- --> story";
        assert_eq!(rich_from(html, true), "any single layer is “the” story");
    }

    #[test]
    fn what_pepper_leaves_of_a_picture() {
        let html = r#"<p>37 zł</p>[shortcode id="5877328"/][shortcode id=&quot;1&quot;/]<br>Goat<br>[shortcode id="2"/]"#;
        assert_eq!(rich_from(html, true), "37 zł\nGoat");
        assert!(rich_from(html, false).contains("shortcode id="));
        let text = "Goat\n[shortcode id=\"5877328\"/] and [shortcode x]";
        assert_eq!(without_shortcodes(text), "Goat\n and [shortcode x]");
    }

    #[test]
    fn code_in_a_sentence() {
        for (html, shown) in [
            (
                "<p>Run <code>cargo update</code>, then <kbd>Ctrl</kbd>+<kbd>C</kbd>.</p>",
                "Run `cargo update`, then `Ctrl`+`C`.",
            ),
            // Nothing in it formats, so nothing is escaped.
            (
                "<ul><li><code>__init__</code></li><li><code class=\"x\"><span>Vec&lt;T&gt;</span></code> &amp; <tt>a*b*c</tt></li></ul>",
                "• `__init__`\n• `Vec<T>` & `a*b*c`",
            ),
            (
                "<h2>The <code>async</code> keyword</h2><p>New.</p>",
                "**The `async` keyword**\nNew.",
            ),
            // The spaces around it are not part of it.
            ("<p>the<code> name</code>: x</p>", "the `name`: x"),
            // Next to a letter the backticks would be shown.
            (
                "<p><code>Vec</code>s of <b>a</b><code>b</code></p>",
                "Vecs of ab",
            ),
            ("<p>&eacute;<code>b</code>&ccedil;</p>", "ébç"),
            ("<p><code>a</code><code>b</code></p>", "ab"),
            // What leads somewhere goes on doing so.
            (
                "<p>At <code>https://a.example/x</code> or <code><a href=\"https://a.example/y\">y</a></code></p>",
                "At https://a.example/x or [y](https://a.example/y)",
            ),
            (
                "<p><a href=\"https://a.example/y\"><code>Vec::push</code></a> is new</p>",
                "[Vec::push](https://a.example/y) is new",
            ),
            // Lines, nothing, and a backtick of its own.
            ("<p><code>a<br>b</code></p>", "a\nb"),
            ("<p>x <code> </code> y</p>", "x y"),
            ("<p>x <code>`</code> y</p>", "x \\` y"),
        ] {
            assert_eq!(rich_from(html, true), shown, "{html}");
        }
        let long = format!("<p>x <code>{}</code></p>", "a ".repeat(60));
        assert!(!rich_from(&long, true).contains('`'));
        let before = rich_from("<p>Run <code>cargo_update_x</code></p>", false);
        assert_eq!(before, "Run cargo\\_update\\_x");
    }

    #[test]
    fn code_that_has_no_line_of_its_own() {
        for (html, expected) in [
            // The whole heading, as the block that it is.
            (
                "<h3><pre>cargo run</pre></h3><p>Then wait.</p>",
                "```\ncargo run\n```\nThen wait.",
            ),
            (
                "<p>See <a href=\"https://a.example/x\">the type <pre>struct A;\n// `b`</pre> of it</a>.</p>",
                "See [the type `struct A; // 'b'` of it](https://a.example/x).",
            ),
            (
                "<table><tr><th>Name</th><th>How</th></tr><tr><td>Start</td><td><pre>xf start</pre></td></tr></table>",
                "**Name · How**\nStart · `xf start`",
            ),
            // An empty block leaves nothing.
            ("<h3><pre> </pre></h3><p>text</p>", "text"),
        ] {
            assert_eq!(html_to_rich(html), expected, "{html}");
            let off = rich_from(html, false);
            assert!(!off.contains(CODE_MARK), "{off:?}");
        }
        let long = "long ".repeat(100);
        let text = html_to_rich(&format!(
            "<a href=\"https://a.example/x\">A <pre>{long}</pre></a>"
        ));
        assert_eq!(
            text,
            format!("[A `{}…`](https://a.example/x)", &long[..200])
        );
        // A heading that a broken link before it cut in two.
        let line = format!("{HEAD_OPEN}One{HEAD_CLOSE} two{HEAD_CLOSE}");
        assert_eq!(rich_line(&line, true).as_deref(), Some("**One two**"));
    }

    #[test]
    fn tables_become_readable_lines() {
        let e = '\u{2003}';
        // A matrix (World of Tanks event times).
        assert_eq!(
            html_to_rich(
                "<table><tr><th></th><th>EU (CET)</th><th>NA (PT | ET)</th></tr><tr><td><b>Event Start</b></td><td>December 1 at 05:00</td><td>December 1 at 02:00 | 05:00</td></tr></table>"
            ),
            "**Event Start** — EU (CET): December 1 at 05:00 · NA (PT \\| ET): December 1 at 02:00 \\| 05:00"
        );
        // A one-cell layout box: its text, the bold no heading of its own.
        assert_eq!(
            html_to_rich(
                "<p>Before</p><table><tr><td><b>Update 02/10</b> is live</td></tr></table>"
            ),
            "Before\nUpdate 02/10 is live"
        );
        // A box with a name (Wikimedia Commons), and one without.
        let boxed = |rows: &str| html_to_rich(&format!("<table>{rows}</table>"));
        assert_eq!(
            boxed("<tr><th>Picture of the day:</th></tr><tr><td>The Broderie Room.</td></tr>"),
            "**Picture of the day**\nThe Broderie Room."
        );
        assert_eq!(
            boxed("<tr><th>Names</th></tr><tr><td>One</td></tr><tr><td>Two</td></tr>"),
            "**Names**\n• One\n• Two"
        );
        assert_eq!(
            boxed("<tr><td>One</td></tr><tr><td>Two</td></tr>"),
            "• One\n• Two"
        );
        // Key and value, with an empty spacer column dropped.
        assert_eq!(
            html_to_rich(
                "<table><tr><td>Event Name</td><td></td><td>[Attendance] Support</td></tr><tr><td>Event Period</td><td></td><td>Dec 1 - Dec 8</td></tr></table>"
            ),
            "**Event Name**: [Attendance] Support\n**Event Period**: Dec 1 - Dec 8"
        );
        // Short columns with a header.
        assert_eq!(
            html_to_rich(
                "<table><tr><th>State</th><th>Icon</th><th>Meaning</th></tr><tr><td>Open</td><td>green</td><td>active</td></tr><tr><td>Closed</td><td>purple</td><td>done</td></tr></table>"
            ),
            "**State · Icon · Meaning**\nOpen · green · active\nClosed · purple · done"
        );
        // One row of links: one line; a title cell over a grid.
        assert_eq!(
            html_to_rich(
                r#"<table><tr><td><a href="https://x.example/ko">한국어</a></td><td><a href="https://x.example/de">Deutsch</a></td></tr></table>"#
            ),
            "[한국어](https://x.example/ko) · [Deutsch](https://x.example/de)"
        );
        assert_eq!(
            html_to_rich(
                "<table><tr><th>Featured Rewards</th><th></th><th></th></tr><tr><td>Box</td><td>Horn</td><td>Draught</td></tr><tr><td>Censer</td><td>Gear</td><td>Perfume</td></tr></table>"
            ),
            "**Featured Rewards**\nBox · Horn · Draught\nCenser · Gear · Perfume"
        );
        // A layout table (picture beside paragraphs) keeps its blocks.
        assert_eq!(
            html_to_rich(
                r#"<table><tr><td><img src="https://x.example/i.jpg"></td><td><p>One.</p><p>Two.</p></td></tr></table>"#
            ),
            "One.\nTwo."
        );
        // Up to eight short columns, four without TidyPosts.
        let table = "<table><tr><th>Name</th><th>Date</th><th>LD</th><th>m</th><th>v</th></tr><tr><td>2026 AU</td><td>08.01</td><td>0,66</td><td>8</td><td>9</td></tr></table>";
        assert_eq!(
            html_to_rich(table),
            "**Name · Date · LD · m · v**\n2026 AU · 08.01 · 0,66 · 8 · 9"
        );
        assert!(rich_from(table, false).starts_with("• Name: 2026 AU\n"));
        // Long rows: one bullet per row, fields below.
        let long = "x".repeat(120);
        assert_eq!(
            html_to_rich(&format!(
                "<table><tr><th>Component</th><th>Version</th><th>Notes</th></tr><tr><td>IGC</td><td>2.20</td><td>{long}</td></tr></table>"
            )),
            format!("• Component: IGC\n{e}◦ Version: 2.20\n{e}◦ Notes: {long}")
        );
    }

    #[test]
    fn a_name_of_a_column_stands_only_where_it_fits() {
        let row = |cells: &[&str]| -> String {
            let cells = cells.iter().map(|cell| match cell.strip_prefix('#') {
                Some(head) => format!("<th>{head}</th>"),
                None => format!("<td>{cell}</td>"),
            });
            format!("<tr>{}</tr>", cells.collect::<String>())
        };
        let table = |rows: &[&[&str]]| -> String {
            let rows: String = rows.iter().map(|cells| row(cells)).collect();
            html_to_rich(&format!("<table>{rows}</table>"))
        };
        // The first column has no name: its cells name the rows, bold or not.
        assert_eq!(
            table(&[&["#", "#VM", "#Container"], &["Size", "GBs", "MBs"]]),
            "**Size** — VM: GBs · Container: MBs"
        );
        // One long row does not make a list of lists of the others.
        let long = "y".repeat(110);
        let rows: [&[&str]; 5] = [
            &["#Night", "#Date", "#Rewards"],
            &["1", "Dec 24", "A present"],
            &["2", "Dec 25", "Two presents"],
            &["3", "Dec 26", "Three presents"],
            &["4", "Dec 27", &long],
        ];
        assert_eq!(
            table(&rows),
            format!(
                "**Night · Date · Rewards**\n1 · Dec 24 · A present\n2 · Dec 25 · Two presents\n\
                 3 · Dec 26 · Three presents\n4 · Dec 27 · {long}"
            )
        );
        // A wide one: a line for each row, without the empty places. A row
        // with fewer cells has none of the names.
        let days = ["#Day", "#1", "#2", "#3", "#4", "#5", "#6", "#7", "#8"];
        let open = [
            "#Open", "07:00", "–", "08:00", "–", "–", "09:00", "–", "10:00",
        ];
        assert_eq!(
            table(&[&days, &["Group stage", "Finals"], &open]),
            "Group stage · Finals\n**Open** — 1: 07:00 · 3: 08:00 · 6: 09:00 · 8: 10:00"
        );
        // Cells that say how many columns and rows they take.
        let spans = r#"<table><tr><th></th><th colspan="2">2005</th><th colspan=1>2017</th></tr><tr><td rowspan='2'>ext3</td><td>read</td><td>write</td><td>silent</td></tr><tr><td>prop</td><td>ignore</td><td>prop</td></tr></table>"#;
        assert_eq!(
            html_to_rich(spans),
            "**ext3** — 2005: read · write · 2017: silent\n2005: prop · ignore · 2017: prop"
        );
        for (attributes, wide) in [
            ("", 1),
            (" colspan=\"3\"", 3),
            (" COLSPAN = 2", 2),
            (" colspan=\"0\"", 1),
            (" colspan=\"99999999999999999999999\"", 30),
            (" colspan", 1),
        ] {
            assert_eq!(span(attributes, "colspan"), wide, "{attributes}");
        }
    }

    #[test]
    fn nested_and_ordered_lists() {
        let e = '\u{2003}';
        assert_eq!(
            html_to_text("<ul><li>A<ul><li>A1</li><li>A2</li></ul></li><li>B</li></ul>"),
            format!("• A\n{e}◦ A1\n{e}◦ A2\n• B")
        );
        assert_eq!(
            html_to_text("<ol><li>one</li><li>two<ol><li>sub</li></ol></li></ol>"),
            format!("1. one\n2. two\n{e}1. sub")
        );
        assert_eq!(
            html_to_text(r#"<ol start="5"><li>five</li></ol>"#),
            "5. five"
        );
        assert_eq!(
            html_to_text("<li><p>Fixed ledges</p></li>"),
            "• Fixed ledges"
        );
        assert_eq!(
            html_to_text(
                "<ul><li>1<ul><li>2<ul><li>3<ul><li>4</li></ul></li></ul></li></ul></li></ul>"
            ),
            format!("• 1\n{e}◦ 2\n{e}{e}▪ 3\n{e}{e}▪ 4")
        );
        // Discord: the indent stays, a number is escaped (no markdown list).
        assert_eq!(
            html_to_rich("<ol><li>one</li><li>two<ol><li>sub</li></ol></li></ol>"),
            format!("1\\. one\n2\\. two\n{e}1\\. sub")
        );
    }

    #[test]
    fn links_keep_their_target() {
        let base = Url::parse("https://github.com/yhymid/XFeeder/compare/a...b").unwrap();
        let html = r##"<a href="/yhymid/XFeeder/tree/3.0-beta">3.0-beta</a> <a href="#top">top</a> <a href="mailto:a@b.c">mail</a>"##;
        let abs = absolute_hrefs(html, &base);
        assert!(
            abs.contains(r#"href="https://github.com/yhymid/XFeeder/tree/3.0-beta""#),
            "{abs}"
        );
        assert!(abs.contains(r##"href="#top""##) && abs.contains("mailto:a@b.c"));
        assert_eq!(
            html_to_rich(&abs),
            "[3.0-beta](https://github.com/yhymid/XFeeder/tree/3.0-beta) top mail"
        );
        // Versions and file names are link text, not addresses.
        assert_eq!(
            html_to_rich(r#"<a href="https://github.com/o/r/releases/tag/v1.2.3">v1.2.3</a>"#),
            "[v1.2.3](https://github.com/o/r/releases/tag/v1.2.3)"
        );
        assert_eq!(
            html_to_rich(r#"<a href="https://github.com/o/r/blob/main/README.md">README.md</a>"#),
            "[README.md](https://github.com/o/r/blob/main/README.md)"
        );
        // Brackets and spaces are encoded instead of losing the link.
        assert_eq!(
            html_to_rich(r#"<a href="https://en.wikipedia.org/wiki/Foo_(bar)">Foo</a>"#),
            "[Foo](https://en.wikipedia.org/wiki/Foo_%28bar%29)"
        );
        assert_eq!(
            html_to_rich(r#"<a href="https://(SWTOR.COM/x)">site</a>"#),
            "site"
        );
    }

    #[test]
    fn signs_of_an_icon_font_go() {
        for (text, shown) in [
            ("a\n**\u{f184}**\nb", "a\n\nb"),
            ("**\u{f164} Good:** x", "**Good:** x"),
            ("**Good \u{f164}** x", "**Good** x"),
            ("**a** \u{f164} **b**", "**a** **b**"),
            (
                "up \u{e000}\u{e001} down\u{e002}\n\u{e003} on",
                "up down\non",
            ),
            ("Get it [\u{f08e}](https://a.example/1) now", "Get it  now"),
            (
                "[\u{f08e} Get it](https://a.example/1)",
                "[Get it](https://a.example/1)",
            ),
            ("**a****b** \u{f8ff} Music", "**a****b** \u{f8ff} Music"),
        ] {
            assert_eq!(without_icons(text), shown);
        }
    }

    #[test]
    fn invisible_characters_are_cleaned_but_emoji_stay_whole() {
        assert_eq!(
            html_to_text("🧑&zwj;🎨 and 🐈\u{200d}⬛"),
            "🧑\u{200d}🎨 and 🐈\u{200d}⬛"
        );
        assert_eq!(
            html_to_text("👨&#x200D;💻 dev &#x202E;txt.exe"),
            "👨\u{200d}💻 dev txt.exe"
        );
        assert_eq!(clean_invisible("a\u{200d}b c\u{200b}d\u{feff}"), "ab cd");
        assert_eq!(
            clean_invisible("می\u{200c}خواهم x\u{200c}y"),
            "می\u{200c}خواهم xy"
        );
        assert_eq!(clean_invisible("one\n\u{200e}\ntwo"), "one\n\ntwo");
    }

    #[test]
    fn feed_text_is_escaped_for_discord() {
        let r = |html: &str| html_to_rich(html);
        assert_eq!(
            r("<p># PST 11.25.2026 – revised</p>"),
            "\\# PST 11.25.2026 – revised"
        );
        assert_eq!(r("<p>-# small</p>"), "\\-# small");
        assert_eq!(r("<p>&gt; A: When Ready</p>"), "\\> A: When Ready");
        assert_eq!(r("<p>C***pBiet, q***q</p>"), "C\\*\\*\\*pBiet, q\\*\\*\\*q");
        assert_eq!(
            r("<h2>*** INCOMING ***</h2>"),
            "**\\*\\*\\* INCOMING \\*\\*\\***"
        );
        assert_eq!(
            r("<p>node_modules/, operator.local.*, *.sqlite*</p>"),
            "node\\_modules/, operator.local.\\*, \\*.sqlite\\*"
        );
        assert_eq!(
            r("<p>See https://en.wikipedia.org/wiki/Foo_(bar)_baz now</p>"),
            "See https://en.wikipedia.org/wiki/Foo_(bar)_baz now"
        );
        assert_eq!(
            r("<p>[click](https://evil.example)</p>"),
            "\\[click\\](https://evil.example)"
        );
        assert_eq!(
            r("<p>Ping &lt;@&amp;123&gt; at &lt;t:1795093098:R&gt; @everyone</p>"),
            "Ping \\<@&123> at \\<t:1795093098:R> @\u{200B}everyone"
        );
        assert_eq!(
            r("<p>**Start voice chat** lets you</p>"),
            "**Start voice chat** lets you"
        );
        assert_eq!(r("<p>a ** b</p>"), "a \\*\\* b");
        assert_eq!(r("<p>______________________________</p><p>x</p>"), "x");
        for rule in ["***", "* * *", "---", "—---------", "•••", "=="] {
            let html = format!("<p>a</p><p>{rule}</p><p>b</p>");
            let kept = rule == "==";
            assert_eq!(r(&html), if kept { "a\n==\nb" } else { "a\nb" }, "{rule}");
            let before = rich_from(&html, false);
            assert_eq!(before.lines().count(), 3, "{rule}: {before}");
        }
        // A large first letter.
        for cap in ["<p>W</p>", "<p><b>W</b></p>"] {
            let html = format!("{cap}<p>ykryto <b>lukę</b></p>");
            assert_eq!(r(&html), "Wykryto lukę");
        }
        assert_eq!(r("<p>i</p><p>Message pobiera</p>"), "iMessage pobiera");
        assert_eq!(r("<p>Tak</p><p>i</p><p>Nie</p>"), "Tak\ni\nNie");
        assert_eq!(r("<p>A</p><p>B</p><p>x</p>"), "A\nBx");
        assert_eq!(r("<p>Plan A</p><p>x</p>"), "Plan A\nx");
        assert_eq!(
            r("<p>1. Back up saves</p><p>2. Right-click</p>"),
            "1\\. Back up saves\n2\\. Right-click"
        );
        assert_eq!(r("<p>- White Fox</p>"), "• White Fox");
        assert_eq!(r("<p>Use `npx init` now</p>"), "Use `npx init` now");
        assert_eq!(
            r(r#"<p><a href="https://a.example/x">snake_case beta</a></p>"#),
            "[snake\\_case beta](https://a.example/x)"
        );
        assert_eq!(
            r(r#"<p>**<a href="https://c.example/gd">Google Drive</a>:** search files</p>"#),
            "**[Google Drive](https://c.example/gd):** search files"
        );
        let text = format!("{}\n\n**Next section**\n{}", "a".repeat(60), "b".repeat(80));
        assert_eq!(cut_text(&text, 90), format!("{}\n…", "a".repeat(60)));
        // An escape never dangles before the "…" of a cut.
        let cut = cut_text("aaaaaaaa \\*bbbbbbbbbbbbbbbbbbbbbbbb", 12);
        assert!(!cut.contains("\\…"), "{cut}");
    }

    #[test]
    fn the_first_real_picture_is_the_post_image() {
        let html = r#"<p><img src="https://forum/images/emoji/twitter/tada.png?v=12" class="emoji" width="20" height="20"> Hi</p><img src="https://cdn/x.jpg?a=1&amp;b=2" width="1200">"#;
        assert_eq!(
            first_image_in_html(html).as_deref(),
            Some("https://cdn/x.jpg?a=1&b=2")
        );
        assert_eq!(
            first_image_in_html(r#"<img src="data:image/gif;base64,R0">"#),
            None
        );
    }

    #[test]
    fn steam_rss_headings_are_bold() {
        let out = html_to_rich(
            r#"<div class="bb_h1">Bug Fixes and Change Notes</div><p>Fixed a crash.</p>"#,
        );
        assert!(out.starts_with("**Bug Fixes and Change Notes**"), "{out}");
        assert!(out.contains("Fixed a crash."));
    }

    #[test]
    fn rich_text_for_discord() {
        let html = "<h2>All-New Content</h2><p><b>New In Store</b></p><p>- White Fox<br>- Jeff</p>\
            <p><b>&lt;New Events&gt;</b></p><p>Read <a href=\"https://a.example/notes\">the notes</a> now.</p>\
            <p>https://store.steampowered.com/app/3531720/ELDEN_RING_NIGHTREIGN_The_Forsaken_Hollows/</p>\
            <p>https://youtu.be/2UNC9EkMWHY</p><p>Text with <b>bold</b> inside.</p>";
        assert_eq!(
            html_to_rich(html),
            "**All-New Content**\n**New In Store**\n• White Fox\n• Jeff\n\n**New Events**\n\
             Read [the notes](https://a.example/notes) now.\n\
             [ELDEN RING NIGHTREIGN The Forsaken Hollows on Steam](https://store.steampowered.com/app/3531720/ELDEN_RING_NIGHTREIGN_The_Forsaken_Hollows/)\n\
             [YouTube video](https://youtu.be/2UNC9EkMWHY)\n\
             Text with bold inside."
        );
        // A link whose text is its URL stays a plain URL; other schemes lose the link.
        assert_eq!(
            html_to_rich(
                "<a href=\"https://x.example/a\">https://x.example/a</a> <a href=\"javascript:x\">click</a>"
            ),
            "https://x.example/a click"
        );
    }

    #[test]
    fn every_entity_name_is_decoded() {
        assert_eq!(
            strip_html(
                "Caf&eacute; &rarr; 4&pi; km&sup2; &para; &lstrok;&oacute;d&zacute; &CounterClockwiseContourIntegral;"
            ),
            "Café → 4π km² ¶ łódź ∳"
        );
        // A plain space for the no-break one, no soft hyphen; what is no
        // name stays.
        assert_eq!(
            strip_html("a&nbsp;b so&shy;ft &bogus; &notit; AT&T;"),
            "a b soft &bogus; &notit; AT&T;"
        );
        for (name, text) in [
            ("semi", Some(";")),
            ("nbsp", Some("\u{a0}")),
            ("NotEqualTilde", Some("\u{2242}\u{338}")),
            ("LT", Some("<")),
            ("x", None),
            ("", None),
            ("#60", None),
            ("lt;<script", None),
        ] {
            assert_eq!(html_entity(name), text, "{name}");
        }
        for made_up in 0..6_000 {
            assert_eq!(html_entity(&format!("zz{made_up}")), None);
        }
        assert_eq!(html_entity("eogon"), Some("ę"));
    }

    #[test]
    fn links_with_nothing_to_read_go() {
        // A picture that leads to its large version, a share button, a
        // heading's own address (all as the feeds have them).
        let html = r#"<p><a href="https://site.example/big.jpg"><img src="https://site.example/s.jpg"></a>Fot. Autor</p><h2>New Build<a class="hash-link" href="https://site.example/post#new-build">&#8203;</a></h2><ul><li><a href="https://www.linkedin.com/shareArticle?url=x"><svg><title>Share</title></svg></a></li></ul><p>Text.</p>"#;
        assert_eq!(rich_from(html, true), "Fot. Autor\n\n**New Build**\nText.");
        assert!(rich_from(html, false).starts_with("https://site.example/big.jpgFot. Autor"));
        // A game or a video alone on its line says what it is.
        let game = r#"<p><a href="https://store.steampowered.com/app/1/Half_Life/"><img src="b.jpg"></a></p><p><a href="https://youtu.be/2UNC9EkMWHY"><img src="t.jpg"></a></p>"#;
        assert_eq!(
            rich_from(game, true),
            "[Half Life on Steam](https://store.steampowered.com/app/1/Half_Life/)\n[YouTube video](https://youtu.be/2UNC9EkMWHY)"
        );
        for (address, name) in [
            (
                "https://store.steampowered.com/app/4129110/8_3/",
                "Steam store page",
            ),
            (
                "https://store.steampowered.com/app/242820/140/",
                "140 on Steam",
            ),
            (
                "https://store.steampowered.com/app/9/GO_2/",
                "GO 2 on Steam",
            ),
        ] {
            let named = named_url(address);
            assert_eq!(named, Some(format!("[{name}]({address})")));
        }
        // A channel is no video.
        assert_eq!(
            rich_from("<p>https://www.youtube.com/@someone/videos</p>", true),
            "https://www.youtube.com/@someone/videos"
        );
    }

    #[test]
    fn marks_that_lead_around_the_page_go() {
        for (html, text) in [
            (
                r##"<h3>Hotfix 2609b<a class="headerlink" href="#hotfix" title="Permanent link">&para;</a></h3>"##,
                "**Hotfix 2609b**",
            ),
            (
                r##"<p>by a factor of 1000<sup><a href="#fn:2">2</a></sup>.</p>"##,
                "by a factor of 1000.",
            ),
            (
                r##"<p>engineer,[<a href="#note1">1</a>] focused [<a href="#a">1</a>, <a href="#b">2</a>]</p>"##,
                "engineer, focused",
            ),
            (
                r#"<p>high rate<a href="https://blog.example/post/#fn-success">1</a> of projects</p>"#,
                "high rate of projects",
            ),
            (
                "<ol><li>A note. <a href=\"#ref1\">↩\u{fe0e}</a></li></ol>",
                "1\\. A note.",
            ),
        ] {
            assert_eq!(rich_from(html, true), text, "{html}");
            assert_ne!(rich_from(html, false), text, "{html}");
        }
        // Not marks: a word, an issue, a link out.
        for html in [
            r##"<p><a href="#top">Top</a></p>"##,
            r#"<p><a href="https://git.example/r/issues#43">#43</a></p>"#,
            r#"<p>Libadwaita <a href="https://gitlab.example/x">↗</a></p>"#,
            r#"<p><a href="https://site.example/list#page-2">2</a></p>"#,
        ] {
            assert_eq!(rich_from(html, true), rich_from(html, false), "{html}");
        }
    }

    #[test]
    fn links_that_xfeeder_names_are_in_the_language_of_the_posts() {
        let html = r#"<p>https://youtu.be/f_gvLhn_CQ4</p><iframe src="https://player.vimeo.com/video/123456789"></iframe><video src="https://a.example/1.mp4"></video><p>https://store.steampowered.com/app/1/Half_Life/</p>"#;
        assert_eq!(
            crate::words::in_polish(|| rich_from(html, true)),
            "[Film na YouTube](https://youtu.be/f_gvLhn_CQ4)\n\
             [Film na Vimeo](https://vimeo.com/123456789)\n\
             [Film](https://a.example/1.mp4)\n\
             [Half Life na Steamie](https://store.steampowered.com/app/1/Half_Life/)"
        );
    }

    #[test]
    fn players_become_links_and_fallbacks_go() {
        let html = r#"<p>Watch:</p><iframe width="560" src="https://www.youtube-nocookie.com/embed/f_gvLhn_CQ4?feature=oembed" allowfullscreen></iframe><iframe src='//player.vimeo.com/video/123456789?h=1'></iframe><iframe src="https://www.youtube.com/embed/videoseries?list=PL1"></iframe><video controls><source src="a.mp4">Your browser does not support the video tag.</video><p>End.</p>"#;
        assert_eq!(
            rich_from(html, true),
            "Watch:\n[YouTube video](https://youtu.be/f_gvLhn_CQ4)\n[Vimeo video](https://vimeo.com/123456789)\nEnd."
        );
        assert_eq!(
            rich_from(html, false),
            "Watch:\nYour browser does not support the video tag.\nEnd."
        );
        // One that a script loads later, a light one, a number with a dash
        // at its end (konsolowe.info, simonwillison.net; 25.12.2026).
        for player in [
            r#"<iframe title="Zwiastun" data-src="https://www.youtube.com/embed/Tif7gh7lTq-?feature=oembed"></iframe>"#,
            r#"<iframe data-lazy-priority="high" data-lazy-src="https://www.youtube-nocookie.com/embed/Tif7gh7lTq-"></iframe>"#,
            "<p><lite-youtube videoid=\"Tif7gh7lTq-\" js-api=\"js-api\"\n title=\"A\"\n> </lite-youtube></p>",
        ] {
            let html = format!("<p>Watch:</p>{player}");
            let link = "[YouTube video](https://youtu.be/Tif7gh7lTq-)";
            assert_eq!(rich_from(&html, true), format!("Watch:\n{link}"));
            assert_eq!(
                first_video_still(&html).unwrap(),
                "https://i.ytimg.com/vi/Tif7gh7lTq-/hqdefault.jpg"
            );
        }
        // What follows a player that is not closed is the post.
        for open in ["<video src=\"a.mp4\"/>", "<video src=\"a.mp4\">"] {
            let html = format!("{open}<p>Text.</p><video>No video.</video><p>End.</p>");
            assert!(rich_from(&html, true).starts_with("Text."), "{open}");
        }
    }

    #[test]
    fn a_video_of_the_post_is_a_link() {
        let rich = |html: &str| rich_from(html, true);
        // Dolphin's blog, Counter-Strike 2, It's FOSS (Ghost), Factorio.
        for (html, link) in [
            (
                r#"<video controls muted playsinline style="max-width: 100%;"><source src="https://a.example/1-h264.mp4" type="video/mp4">No video.</video>"#,
                "[Video](https://a.example/1-h264.mp4)",
            ),
            (
                r#"<video class="bb_video" poster="https://a.example/1.png" muted autoplay loop ><source src="https://a.example/1.webm" type="video/webm"><source src="https://a.example/1.mp4" type="video/mp4"></video>"#,
                "[Video](https://a.example/1.mp4)",
            ),
            (
                r#"<VIDEO SRC='https://a.example/1.webm?t=1&amp;x=(2)'></VIDEO>"#,
                "[Video](https://a.example/1.webm?t=1&x=%282%29)",
            ),
            (
                r#"<video src="https://a.example/1.mp4"/>"#,
                "[Video](https://a.example/1.mp4)",
            ),
            (
                "<audio controls src=https://a.example/1.mp3></audio>",
                "[Audio](https://a.example/1.mp3)",
            ),
            ("<video controls></video>", ""),
            (r#"<video src="blob:https://a.example/1"></video>"#, ""),
            (
                r#"<video poster="x"><img src="https://a.example/1.png"></video>"#,
                "",
            ),
        ] {
            let text = rich(&format!("<p>One.</p>{html}<p>Two.</p>"));
            let lines: Vec<&str> = ["One.", link, "Two."]
                .into_iter()
                .filter(|line| !line.is_empty())
                .collect();
            assert_eq!(text, lines.join("\n"), "{html}");
        }
        // Ghost puts its player's clock into the feed (It's FOSS, 404 Media).
        let card = r#"<figure class="kg-card kg-video-card"><div class="kg-video-container"><video src="https://a.example/1.mp4"></video><div class="kg-video-player"><button class="kg-video-play-icon"><svg></svg></button><span class="kg-video-current-time">0:00</span>
<div class="kg-video-time">
  /<span class="kg-video-duration">1:08</span>
</div><button class="kg-video-playback-rate">1&times;</button></div></div><figcaption><p><span>The screenshot tool</span></p></figcaption></figure><p>It has delays.</p>"#;
        assert_eq!(
            rich(card),
            "[Video](https://a.example/1.mp4)\nThe screenshot tool\nIt has delays."
        );
        // The same one for small screens again.
        let twice = r#"<video src="https://a.example/1.mp4"></video>"#.repeat(2);
        assert_eq!(rich(&twice), "[Video](https://a.example/1.mp4)");

        let base = Url::parse("https://blog.example/2026/post/").unwrap();
        assert_eq!(
            absolute_media(
                r#"<a href="x"></a><video poster='1.png' src="/v/1.mp4?a=1&amp;b=2"><source src="//cdn.example/1.webm"><source src="https://a.example/2.webm">"#,
                &base
            ),
            r#"<a href="x"></a><video poster='https://blog.example/2026/post/1.png' src="https://blog.example/v/1.mp4?a=1&amp;b=2"><source src="https://cdn.example/1.webm"><source src="https://a.example/2.webm">"#
        );
        let picture = r#"<picture><source src="1.webp"></picture>"#;
        assert_eq!(absolute_media(picture, &base), picture);
    }

    #[test]
    fn captions_go_unless_they_are_the_post() {
        let text = "A sentence of the article itself. ".repeat(12);
        let picture = |caption: &str| {
            format!(
                r#"<figure class="wp-caption"><img src="/a.jpg"><figcaption>{caption}</figcaption></figure>"#
            )
        };
        let old = r#"<div class="wp-caption"><img src="/a.jpg"><p id="c1" class="wp-caption-text">Photo: somebody</p></div>"#;
        let html = format!(
            "{}<p>{text}</p>{old}",
            picture("Booster 23. (Credit: <a href=\"/x\">NSF</a>)")
        );
        assert_eq!(rich_from(&html, true), text.trim());
        assert!(rich_from(&html, false).contains("Booster 23"));
        // Under a quote it names the author, in bold with a link it is a
        // deal; a post of captions keeps them.
        let quote =
            "<figure><blockquote>Said.</blockquote><figcaption>A. Author</figcaption></figure>";
        assert!(rich_from(&format!("<p>{text}</p>{quote}"), true).contains("A. Author"));
        let deal = picture("<strong>Mouse: <a href=\"https://shop.example/1\">99 zł</a></strong>");
        assert!(rich_from(&format!("<p>{text}</p>{deal}"), true).contains("99 zł"));
        // Without a figure around it (chip.pl).
        let outside = |before: &str| {
            let html = format!("<p>{text}</p>{before}<figcaption><p>By a tool.</p></figcaption>");
            rich_from(&html, true).contains("By a tool.")
        };
        assert!(!outside("<figure><img src=\"/a.jpg\"></figure>"));
        assert!(outside("<blockquote>Said.</blockquote>\n"));
        let wiki = r#"<div id="mp-tfa-img"><div class="thumbinner mp-thumb"><span typeof="mw:File"><a href="https://en.wikipedia.org/wiki/File:X.jpg" class="mw-file-description"><img src="https://upload.wikimedia.org/x.jpg"/></a></span><div class="thumbcaption">DTL platform at <a href="https://en.wikipedia.org/wiki/S">Stevens MRT station</a></div></div></div>"#;
        assert_eq!(
            rich_from(&format!("{wiki}<p>{text}</p>"), true),
            text.trim()
        );
        let gallery = picture("The first picture of the day.") + &picture("And the second one.");
        assert_eq!(
            rich_from(&format!("<p>Today:</p>{gallery}"), true),
            "Today:\nThe first picture of the day.\nAnd the second one."
        );
    }

    #[test]
    fn names_and_letters_that_were_cut() {
        assert_eq!(
            rich_from(
                "<p>https://store.steampowered.com/app/1/Company_of_Heroes__Definitive_Edition/</p>",
                true
            ),
            "[Company of Heroes Definitive Edition on Steam](https://store.steampowered.com/app/1/Company_of_Heroes__Definitive_Edition/)"
        );
        assert_eq!(
            rich_from("do grona dost\u{fffd}...", true),
            "do grona dost..."
        );
        assert_eq!(rich_from("<p>dost\u{fffd}</p>", true), "dost");
        assert_eq!(rich_from("a \u{fffd} b", true), "a \u{fffd} b");
    }

    #[test]
    fn who_wrote_a_quoted_reddit_post() {
        let quote = r#"<blockquote class="reddit-embed-bq"><a href="https://www.reddit.com/r/iOS27/comments/1/">Worse again</a><br> by<a href="https://www.reddit.com/user/Motu_motu/">u/Motu_motu</a> in<a href="https://www.reddit.com/r/iOS27/">iOS27</a></blockquote>"#;
        assert_eq!(
            rich_from(quote, true),
            "> [Worse again](https://www.reddit.com/r/iOS27/comments/1/)\n> by [u/Motu\\_motu](https://www.reddit.com/user/Motu_motu/) in [iOS27](https://www.reddit.com/r/iOS27/)"
        );
        // Another site's link stays a part of its word.
        let html = r#"Re<a href="https://a.example/">Verse</a>"#;
        assert_eq!(rich_from(html, true), "Re[Verse](https://a.example/)");
    }

    #[test]
    fn a_post_that_is_only_a_picture_says_what_its_author_wrote_there() {
        let comic = r#"<img src="https://imgs.xkcd.com/comics/a.png" title="It&#39;s &lt;not&gt; on the *exam* for Earth." alt="It's">"#;
        assert_eq!(
            picture_title(comic).as_deref(),
            Some(r"It's <not> on the \*exam\* for Earth.")
        );
        // A name, no title, more than one picture.
        for html in [
            r#"<img src="/a.png" title="landing_rockets.png">"#,
            r#"<img src="/a.png" alt="A sentence about the picture.">"#,
            &format!("{comic}{comic}"),
        ] {
            assert_eq!(picture_title(html), None, "{html}");
        }
    }

    #[test]
    fn links_through_a_leaving_page_and_long_addresses() {
        let steam = |target: &str, text: &str| {
            format!(
                r#"<p>Tell us: <a href="https://steamcommunity.com/linkfilter/?u={target}" target="_blank">{text}</a> now.</p>"#
            )
        };
        for (html, expected) in [
            (
                steam(
                    "https%3A%2F%2Fdrops.example.com%2F%3Fa%3D1%26b%3D2",
                    "Drops",
                ),
                "Tell us: [Drops](https://drops.example.com/?a=1&b=2) now.",
            ),
            (
                steam(
                    "https%3A%2F%2Fdrops.example.com%2F",
                    "https://drops.example.com/",
                ),
                "Tell us: https://drops.example.com/ now.",
            ),
            // A button of a post, a link that counts its visits.
            (
                steam("https%3A%2F%2Fdiscord.gg%2Friskofrain2%20style%3Dpill", "Join"),
                "Tell us: [Join](https://discord.gg/riskofrain2) now.",
            ),
            (
                steam(
                    "https%3A%2F%2Fa.example%2Fa%3Futm_source%3Dsteam",
                    "https://a.example/a?utm_source=steam",
                ),
                "Tell us: https://a.example/a now.",
            ),
            // A place in the page, to Steam.
            (
                steam("http%3A%2F%2F%23v0.39", "v0.39"),
                "Tell us: v0.39 now.",
            ),
            // The site that the link before it leads to (Slickdeals).
            (
                r#"<p><a href="https://shop.example/click?a=1">Sold by Amazon</a> [<a href="https://shop.example/click?a=2">amazon.com</a>] has it.</p>"#.into(),
                "[Sold by Amazon](https://shop.example/click?a=1) [amazon.com] has it.",
            ),
            // (Another page of that site is a link of its own.)
            (
                r#"<p><a href="https://a.example/x">rquickjs-sys</a> (<a href="https://crates.io/crates/rquickjs-sys">crates.io</a>)</p>"#.into(),
                "[rquickjs-sys](https://a.example/x) ([crates.io](https://crates.io/crates/rquickjs-sys))",
            ),
            // Text that names another site is no link: the real address is,
            // shortly.
            (
                format!(
                    r#"<p>Men's <a href="https://deals.example/click?u={}">https://shop.example.com/offers/1-o...hoodie-1</a>.</p>"#,
                    "x".repeat(200)
                ),
                &format!(
                    "Men's shop.example.com/offers/1-o...hoodie-1 ([deals.example/…](https://deals.example/click?u={})).",
                    "x".repeat(200)
                ),
            ),
            (
                r#"<p>Later <a href="https://t.co/2jjRpqfpPk">pic.twitter.com/2jjRpqfpPk</a></p>"#.into(),
                "Later https://t.co/2jjRpqfpPk",
            ),
            // Words that run into a link, and an ending that belongs to it.
            (
                r#"<p>like<a href="https://a.example/1">ZooKeeper</a>that runs, three <a href="https://a.example/2">commit</a>s, <b>see</b><a href="https://a.example/3">this</a></p>"#.into(),
                "like [ZooKeeper](https://a.example/1) that runs, three [commit](https://a.example/2)s, see[this](https://a.example/3)",
            ),
            // A name with dots in it is no site.
            (
                r#"<p><a href="https://github.com/ggerganov/llama.cpp">llama.cpp</a> has <a href="https://docs.example/spans#a-b-create">anthropic.messages.create</a>, <a href="https://git.example/mr/1236">1.6.beta</a>, <a href="https://shop.example/1">Libro.fm</a>.</p>"#.into(),
                "[llama.cpp](https://github.com/ggerganov/llama.cpp) has [anthropic.messages.create](https://docs.example/spans#a-b-create), [1.6.beta](https://git.example/mr/1236), Libro.fm (https://shop.example/1).",
            ),
            (
                r#"<p><a href="https://shop.example/1">Buy it at https://www.shop.example/1</a></p>"#.into(),
                "Buy it at www.shop.example/1 (https://shop.example/1)",
            ),
            // An address that the forum's page cuts.
            (
                r#"<p>See <a href="https://www.joel.example/2002/11/11/the-law-of-leaky-abstractions/">https://www.joel.example/2002/11/11/the-law-of-leaky-a...</a></p>"#.into(),
                "See [joel.example/2002/11/11/the-law-of-leaky-a...](https://www.joel.example/2002/11/11/the-law-of-leaky-abstractions/)",
            ),
        ] {
            assert_eq!(rich_from(&html, true), expected);
        }
        let long = "https://code.example/owner/repository/src/commit/16b42da3fd359bf5ae602aa0153e3ec1d6d14822";
        for (line, expected) in [
            (
                format!("{long}/lib/Io.zig is new."),
                format!("[code.example/…/Io.zig]({long}/lib/Io.zig) is new."),
            ),
            (
                format!("• {long}"),
                format!("• [code.example/…/16b42da3fd]({long})"),
            ),
            (
                format!("See {long}/a-title-of-many-words-that-goes-on-and-on-to-the-end."),
                format!(
                    "See [code.example/…/a-title-of-many-words-that-goes-on-and…]({long}/a-title-of-many-words-that-goes-on-and-on-to-the-end)."
                ),
            ),
        ] {
            assert_eq!(short_addresses(&line), Some(expected));
        }
        assert_eq!(
            short_addresses("At https://a.example/a?utm_source=rss&id=3, today").as_deref(),
            Some("At https://a.example/a?id=3, today")
        );
        for line in [
            "Short: https://code.example/a and a text that makes the line itself longer than eighty characters.".to_string(),
            format!("[named]({long})"),
            format!("src=\"{long}\""),
        ] {
            assert_eq!(short_addresses(&line), None, "{line}");
        }
    }

    #[test]
    fn addresses_in_a_row_are_apart() {
        let card = |address: &str| {
            format!(r#"<a class="bb_link" href="{address}" target="_blank" rel="" >{address}</a>"#)
        };
        let store = |page: &str| card(&format!("https://store.steampowered.com/{page}"));
        let mesa = store("app/362890/Black_Mesa/");
        let vietnam = store("app/1012110/Military_Conflict_Vietnam/");
        for (html, expected) in [
            // Garry's Mod, Steam's feed of a game.
            (
                format!(
                    r#"<p class="bb_paragraph">Two games{mesa}{vietnam}As with others, you need them.</p>"#
                ),
                "Two games\n[Black Mesa on Steam](https://store.steampowered.com/app/362890/Black_Mesa/)\n[Military Conflict Vietnam on Steam](https://store.steampowered.com/app/1012110/Military_Conflict_Vietnam/)\nAs with others, you need them.",
            ),
            // Kingdom Come: Deliverance II, DayZ, Borderlands 4.
            (
                format!("Royal Edition{}", store("sub/1109733/")),
                "Royal Edition\n[Steam store page](https://store.steampowered.com/sub/1109733/)",
            ),
            (
                format!(
                    "Read it here:{}Until then!",
                    store("news/app/221100/view/712290127331727642?l=english")
                ),
                "Read it here:\n[Post on Steam](https://store.steampowered.com/news/app/221100/view/712290127331727642?l=english)\nUntil then!",
            ),
            (
                format!(
                    "{}{}",
                    card("https://steamcommunity.com/sharedfiles/filedetails/?id=1"),
                    card("https://steamcommunity.com/sharedfiles/filedetails/?id=2")
                ),
                "[Steam Community](https://steamcommunity.com/sharedfiles/filedetails/?id=1) · [2](https://steamcommunity.com/sharedfiles/filedetails/?id=2)",
            ),
            (
                format!("Take a look below.{}", card("https://youtu.be/LdyQKvYFooM")),
                "Take a look below.\n[YouTube video](https://youtu.be/LdyQKvYFooM)",
            ),
            // Other sites are a part of the line.
            (
                format!(
                    "Fixed a crash.{}Thanks!",
                    card("https://jira.example/SK8-85759")
                ),
                "Fixed a crash. https://jira.example/SK8-85759 Thanks!",
            ),
            // The card of the link before it (Subnautica 2, Hell Let Loose).
            (
                format!(
                    r#"Vote on <a href="https://a.example/">Nolt.io.</a>{}Keep diving!"#,
                    card("https://a.example/")
                ),
                "Vote on [Nolt.io.](https://a.example/) Keep diving!",
            ),
            (
                format!(
                    r#"Tomorrow on <a href="https://youtu.be/8oMD1H5cmG0">our channel</a>.{}"#,
                    card("https://youtu.be/8oMD1H5cmG0")
                ),
                "Tomorrow on [our channel](https://youtu.be/8oMD1H5cmG0).",
            ),
            // Nothing to part.
            (
                format!(
                    "See ({}), \u{201e}{}\u{201d}.",
                    card("https://a.example/1"),
                    card("https://a.example/2")
                ),
                "See (https://a.example/1), \u{201e}https://a.example/2\u{201d}.",
            ),
        ] {
            assert_eq!(rich_from(&html, true), expected);
        }
        let html = format!("Two games{mesa}{vietnam}");
        assert!(rich_from(&html, false).contains("Black_Mesa/https://store"));
    }

    #[test]
    fn leftovers_of_pages_in_post_texts() {
        // A button in a list, a figure escaped twice.
        assert_eq!(
            rich_from(
                "<ul><li>Paper</li><li>×</li></ul><p>&lt;figure&gt;&lt;img src=\"/a.png\"&gt;Caption&lt;/figure&gt;</p>",
                true
            ),
            "• Paper"
        );
        // A picture whose tag ends too early, by a curly quote.
        let link = |n: u8| {
            format!(
                "<p><a href=\"https://a.example/{n}\">SEE THE OFFER</a> wp-image-471309″ /&gt;</p>"
            )
        };
        assert_eq!(
            rich_from(
                &format!(
                    "<p>One.</p>{}{}<p>A wp-image-1 is one.</p>",
                    link(1),
                    link(2)
                ),
                true
            ),
            "One.\n[SEE THE OFFER](https://a.example/1) · [2](https://a.example/2)\nA wp-image-1 is one."
        );
    }

    #[test]
    fn a_bold_line_is_a_heading_whatever_formats_it() {
        let zwj = '\u{200d}';
        for html in [
            "<p>Text</p><p><b>Balance</b></p><p>More</p>",
            "<p>Text</p><p><strong class='x' id=y>Balance</strong></p><p>More</p>",
            "<p>Text</p><p><strong><span style=\"color:red\"><u>Balance</u></span></strong></p><p>More</p>",
            "<p>Text</p><p><i></i><em><b>Balance</b> </em></p><p>More</p>",
            // Substack: the break before it closes in another span.
            "<p>Text<br></span><strong><span>Balance</span></strong></p><p>More</p>",
            // Webflow (discord.com) and Import AI: the break inside.
            "<p>Text</p><p><strong>Balance<br/></strong>More</p>",
            "<p>Text</p><p><b>Balance&nbsp;<br></b><i><br>More</i></p>",
            &format!("<p>Text</p><p><b>Balance</b>{zwj}</p><p>More</p>"),
            "<p>Text</p><p><b>Balance</b>&nbsp;</p><p>More</p>",
            "<p>Text</p><p><b>Bal</b><strong>ance</strong><b> </b></p><p>More</p>",
            "<p>Text</p><p><b><strong>Balance</strong></b></p><p>More</p>",
        ] {
            assert_eq!(rich_from(html, true), "Text\n\n**Balance**\nMore", "{html}");
        }
        // The words and the spaces between them stay.
        for (html, text) in [
            (
                "<p>A <em><b>bold</b></em> <b>word</b> in <i>a</i> line</p>",
                "A bold word in a line",
            ),
            (
                "<div class=\"bb_h3\"><b><i>The Old Guard</i></b><u> <i>by</i> <b><i>silver</i></b></u></div>",
                "**The Old Guard by silver**",
            ),
            ("<p><b>Name:</b> value</p>", "Name: value"),
            ("<p>x<b></b>y</p>", "xy"),
            ("<p><b>open", "open"),
            (
                "<p><b>never closed</p><p><b>[Notice]</b></p><p>x</p>",
                "never closed\n\n**[Notice]**\nx",
            ),
            ("<p>a</b> b</p>", "a b"),
            (
                "<p><b>It was <span class=\"bb_spoiler\">him</span></b></p>",
                "It was ||him||",
            ),
        ] {
            assert_eq!(rich_from(html, true), text, "{html}");
        }
    }

    #[test]
    fn labels_and_headings_before_a_cut() {
        assert_eq!(
            rich_from(
                "<table><tr><th>Version:</th><td>7.4</td></tr><tr><th>Released:</th><td>2026-12-20</td></tr></table>",
                true
            ),
            "**Version**: 7.4\n**Released**: 2026-12-20"
        );
        // Two headings over nothing go before the cut, a list of them stays.
        let body = "Text of the post. ".repeat(10);
        assert_eq!(
            cut_text(
                &format!("{body}\n**Schedule**\n**Monday**\n{}", "x".repeat(300)),
                230
            ),
            format!("{}\n…", body.trim_end())
        );
        let deals: String = (1..40).map(|n| format!("\n**Deal {n}: 99 zł**")).collect();
        assert!(cut_text(&format!("{body}{deals}"), 400).contains("Deal 5"));
    }

    #[test]
    fn a_video_in_a_post_has_a_still() {
        let list = r#"<iframe src="https://www.youtube.com/embed/videoseries?list=PL1"></iframe>"#;
        let video = r#"<iframe src="https://www.youtube-nocookie.com/embed/f_gvLhn_CQ4?rel=0">"#;
        assert_eq!(
            first_video_still(&format!("{list}<p>Text.</p>{video}")).as_deref(),
            Some("https://i.ytimg.com/vi/f_gvLhn_CQ4/hqdefault.jpg")
        );
        assert_eq!(first_video_still(list), None);
        assert_eq!(first_video_still("<p>youtube</p>"), None);
    }

    #[test]
    fn rich_links_cannot_leak_markers_or_spoof() {
        assert_eq!(
            html_to_rich("<a href=\"https://x.example/a\">first<br>second</a>"),
            "[first second](https://x.example/a)"
        );
        // The real address is the link, whatever the text says.
        let login = "<a href=\"https://evil.example/login\">https://steamcommunity.com/login</a>";
        assert_eq!(
            html_to_rich(login),
            "steamcommunity.com/login (https://evil.example/login)"
        );
        assert_eq!(rich_from(login, false), "https://evil.example/login");
        let site = "<a href=\"https://evil.example/\">steamcommunity.com</a>";
        assert_eq!(
            html_to_rich(site),
            "steamcommunity.com (https://evil.example/)"
        );
        assert_eq!(rich_from(site, false), "https://evil.example/");
        let text =
            html_to_rich("<p><a href=\"https://x.example/\">a<figure>b</figure></p><p>c</a></p>");
        assert!(
            !text.contains(['\u{E012}', '\u{E013}', '\u{E014}']),
            "{text:?}"
        );
    }

    #[test]
    fn addresses_do_not_count_as_text() {
        let link = |n: usize| format!("[{n:04}](https://example.com/{})", "x".repeat(80));
        let list = |count: usize| (0..count).map(link).collect::<Vec<_>>().join(" and ");
        let links = |text: &str| text.matches("](http").count();
        // Eleven characters are seen of each, of 113.
        let text = list(100);
        let cut = cut_shown(&text, 300, 3500);
        assert!(cut.ends_with('…'));
        assert_eq!((links(&cut), links(&cut_text(&text, 300))), (27, 2));
        assert_eq!(cut_shown(&text, 300, 1000), cut_text(&text, 1000));
        // All of it is seen.
        let text = list(20);
        assert_eq!(cut_shown(&text, 300, 3500), text);
        // Without links, or with an address that never ends, as before.
        let plain = "word ".repeat(200);
        assert_eq!(cut_shown(&plain, 300, 3500), cut_text(&plain, 300));
        let open = format!("[a](https://example.com/{}", "x ".repeat(500));
        assert_eq!(cut_shown(&open, 300, 3500), cut_text(&open, 300));
    }

    #[test]
    fn cut_text_ends_at_a_line() {
        let text = "line one\nline two\nline three is longer";
        assert_eq!(cut_text(text, 100), text);
        assert_eq!(cut_text(text, 24), "line one\nline two\n…");
        assert_eq!(
            cut_text("one two three four five six", 15),
            "one two three…"
        );
    }

    #[test]
    fn a_cut_text_does_not_end_with_an_announcement() {
        let body =
            "Text of the post that goes on for a while, more than sixty characters. ".repeat(3);
        let rest = format!("\n{}", "Cut off. ".repeat(40));
        let cut = |last: &str| cut_text(&format!("{body}\n{last}{rest}"), 340);
        let without = format!("{}\n…", body.trim_end());
        for last in [
            "LESS BORDERS, MORE LANDS",
            "This update includes:",
            "• **Weapons**:",
            "> **Credits**",
            "02",
            "💡",
            "Weekly Clear Rewards",
            "[Felipe](https://thisweek.gnome.org/x) reports",
            "PAP: Gdybyśmy przy jednym stole posadzili Polaka i Litwina, wszyscy czuliby się jak u siebie?",
        ] {
            assert_eq!(cut(last), without, "{last}");
        }
        for last in [
            "• Fixed a crash",
            "• Who sets the limit?",
            "The final line.",
            "[YouTube video](https://youtu.be/x)",
            "https://a.example/x",
            "99 zł",
        ] {
            assert_eq!(cut(last), format!("{body}\n{last}\n…"), "{last}");
        }
        // One of several short lines, not a heading.
        let names = format!("{body}\nMatterhorn Raceway\nSilver Lake{rest}");
        assert!(cut_text(&names, 360).ends_with("Raceway\nSilver Lake\n…"));
    }

    #[test]
    fn the_text_of_a_link_has_no_escapes() {
        for (text, shown) in [
            (
                "by [j\\_asava](https://x.example/a) \\_ and",
                "by [j_asava](https://x.example/a) \\_ and",
            ),
            (
                "[Starship \\| Flight 16](https://x.example)",
                "[Starship | Flight 16](https://x.example)",
            ),
            (
                "[5\\* hotel](https://x.example)",
                "[5* hotel](https://x.example)",
            ),
            (
                "[\\~10,000+ pages](https://x.example)",
                "[~10,000+ pages](https://x.example)",
            ),
            (
                "[C:\\\\dir](https://x.example)",
                "[C:\\dir](https://x.example)",
            ),
            // What would format is a sign that looks like it.
            (
                "[C\\*\\*\\*p](https://x.example)",
                "[C∗∗∗p](https://x.example)",
            ),
            (
                "[**new** 5\\*](https://x.example)",
                "[**new** 5∗](https://x.example)",
            ),
            (
                "[\\_a\\_ \\_\\_init\\_\\_ b\\_c](https://x.example)",
                "[＿a＿ ＿＿init＿＿ b_c](https://x.example)",
            ),
            (
                "[\\~\\~old\\~\\~ \\|\\|a\\|\\|](https://x.example)",
                "[∼∼old∼∼ ∣∣a∣∣](https://x.example)",
            ),
            (
                "[\\`a\\` \\[b\\] \\<@1>](https://x.example)",
                "[ˋaˋ (b) ‹@1>](https://x.example)",
            ),
            // An address in it would leave the reader with the brackets.
            (
                "[www.mesa3d.org](https://www.mesa3d.org)",
                "[mesa3d.org](https://www.mesa3d.org)",
            ),
            (
                "[See https://www.x.example/a now](https://x.example)",
                "[See x.example/a now](https://x.example)",
            ),
            (
                "[and www](https://x.example)",
                "[and www](https://x.example)",
            ),
            // Not links: escaped, in code, or without an address.
            (
                "\\[a\\_b](https://x.example)",
                "\\[a\\_b](https://x.example)",
            ),
            (
                "`[a\\_b](https://x.example)` [a\\_b](https://x.example)",
                "`[a\\_b](https://x.example)` [a_b](https://x.example)",
            ),
            (
                "```\n[a\\_b](https://x.example)\n```",
                "```\n[a\\_b](https://x.example)\n```",
            ),
            ("[a\\_b](c) a\\_b", "[a\\_b](c) a\\_b"),
        ] {
            assert_eq!(link_labels(text), shown);
        }
    }

    #[test]
    fn a_space_at_a_links_end_stays() {
        for (html, expected) in [
            (
                r#"można <a href="https://x.example/a">głosować </a>tradycyjnie"#,
                "można [głosować](https://x.example/a) tradycyjnie",
            ),
            (
                r#"see<a href="https://x.example/a">&nbsp;this</a>, or <a href="https://x.example/b">that </a>."#,
                "see [this](https://x.example/a), or [that](https://x.example/b).",
            ),
            (
                r#"<p><a href="https://x.example/a"> One </a><a href="https://x.example/b">Two</a></p>"#,
                "[One](https://x.example/a) [Two](https://x.example/b)",
            ),
            (
                r#"pre<a href="https://x.example/a">fix</a>es"#,
                "pre[fix](https://x.example/a)es",
            ),
        ] {
            assert_eq!(rich_from(html, true), expected);
        }
    }

    #[test]
    fn a_tag_that_was_cut_off_is_no_text() {
        for (html, expected) in [
            ("weg zu dem Preis...</str...", "weg zu dem Preis..."),
            ("für <strong>24,99€</stron...", "für 24,99€…"),
            ("Deal<...", "Deal…"),
            (r#"mehr <a href="https://www.example.com/a?b=c..."#, "mehr…"),
            ("a <b>b</b> c...", "a b c..."),
            ("5 < 6...", "5 < 6..."),
        ] {
            assert_eq!(rich_from(html, true), expected, "{html}");
        }
        assert_eq!(without_cut_tag("the end <br"), "the end <br", "not cut");
    }

    #[test]
    fn lists_of_a_few_words_share_a_line() {
        let e = '\u{2003}';
        let list = |mark: &str, items: &[&str]| -> String {
            items.iter().map(|i| format!("{mark}{i}\n")).collect()
        };
        let names = ["Deadpool", "Venom", "Morbius", "Storm", "Magik", "Hulk"];
        assert_eq!(
            compact_lists(&format!("Heroes:\n{}The end.", list("-", &names))),
            "Heroes:\n- Deadpool · Venom · Morbius · Storm · Magik · Hulk\nThe end."
        );
        // The languages under an item, with commas; the item stays.
        let sub = list(
            &format!("{e}◦ "),
            &[
                "German,", "French,", "Italian,", "Polish,", "Czech,", "and Thai",
            ],
        );
        assert_eq!(
            compact_lists(&format!("• One\n• New languages\n{sub}• Two")),
            format!(
                "• One\n• New languages\n{e}◦ German · French · Italian · Polish · Czech · and Thai\n• Two"
            )
        );
        for kept in [
            // Too few, sentences, too long, numbers with a minus, code.
            list("• ", &names[..5]),
            list("• ", &["Fixed a crash."; 8]),
            list("• ", &["Fixed an issue where the list was not shown"; 8]),
            list("-", &["10% damage"; 8]),
            format!("```\n{}```", list("- ", &names)),
            // A list under each item.
            list("• ", &["A\n\u{2003}◦ B"; 8]),
        ] {
            assert_eq!(compact_lists(&kept), kept);
        }
        // Cut after a whole item.
        assert_eq!(
            cut_text(&format!("Heroes:\n• {}", ["Deadpool"; 20].join(" · ")), 40),
            "Heroes:\n• Deadpool · Deadpool · …"
        );
        let links = ["[Archive](https://science.nasa.gov/apod/archive/)"; 6];
        assert_eq!(
            compact_lists(list("• ", &links).trim_end()),
            format!("• {}", links.join(" · "))
        );
    }

    #[test]
    fn a_cut_code_block_has_an_end() {
        let code = "Run this:\n```\nfirst line\nsecond line\nthird line\n```\nand that is all.";
        for max in 20..js::len16(code) {
            let cut = cut_text(code, max);
            assert!(js::len16(&cut) <= max, "{max}: {cut}");
            assert_eq!(cut.matches("```").count() % 2, 0, "{max}: {cut}");
            assert!(!cut.contains("```\n…\n```"), "{max}: {cut}");
        }
        assert_eq!(
            cut_text(code, 45),
            "Run this:\n```\nfirst line\nsecond line\n…\n```"
        );
        assert_eq!(cut_text(code, 24), "Run this:\n…");
        // A block that is whole stays as it is.
        let more = format!("{code}\n{}", "More text. ".repeat(20));
        assert!(cut_text(&more, 120).starts_with(code));
    }
    use serde_json::json;

    #[test]
    fn link_normalization() {
        assert_eq!(
            normalize_link("https://a.pl/x?utm_source=rss&id=5#top"),
            "https://a.pl/x?id=5"
        );
        assert_eq!(
            normalize_link("https://a.pl/x?utm_medium=a&fbclid=1"),
            "https://a.pl/x"
        );
        assert_eq!(normalize_link("https://a.pl/x?id=5"), "https://a.pl/x?id=5");
        assert_eq!(normalize_link("not a url"), "not a url");
        assert_eq!(
            normalize_link("https://www.youtube.com/watch?v=Z7BLIwA17jM"),
            "https://www.youtube.com/watch?v=Z7BLIwA17jM"
        );
    }

    #[test]
    fn identity_fallback_hash() {
        let entry = json!({ "title": "T", "isoDate": "2024-01-01T00:00:00.000Z" });
        let id = entry_identity(&entry, false);
        assert!(id.starts_with("hash:") && id.len() == 25);
        assert_eq!(entry_identity(&json!({ "guid": "abc" }), false), "abc");
    }

    #[test]
    fn dates() {
        assert_eq!(
            parse_date(&json!("Mon, 02 Jan 2024 03:04:05 GMT")).as_deref(),
            Some("2024-01-02T03:04:05.000Z")
        );
        assert_eq!(
            parse_date(&json!("2024-01-02T03:04:05+01:00")).as_deref(),
            Some("2024-01-02T02:04:05.000Z")
        );
        assert_eq!(
            parse_date(&json!("2024-01-02")).as_deref(),
            Some("2024-01-02T00:00:00.000Z")
        );
        assert_eq!(
            parse_date(&json!(1_700_000_000)).as_deref(),
            Some("2023-11-14T22:13:20.000Z")
        );
        assert_eq!(
            parse_date(&json!("Tue, 10 Jun 2025 12:00:00 CEST")).as_deref(),
            Some("2025-06-10T10:00:00.000Z")
        );
        assert_eq!(parse_date(&json!("garbage")), None);
    }

    #[test]
    fn html_stripping() {
        assert_eq!(
            strip_html("<p>Hello <b>big</b> world</p><script>x()</script>"),
            "Hello big world"
        );
        assert_eq!(strip_html("a &amp; b"), "a & b");
        assert_eq!(strip_html("line1<br/>line2"), "line1\nline2");
        assert_eq!(
            first_image_in_html(r#"<p><img class="x" src="https://i/1.png"></p>"#).as_deref(),
            Some("https://i/1.png")
        );
        // A line break in the address, the author's face before it.
        assert_eq!(
            first_image_in_html(
                "<img class=\"avatar__photo\" src=\"https://i/me.png\"><img src=\"https://i/\n2.png \">"
            )
            .as_deref(),
            Some("https://i/2.png")
        );
    }

    #[test]
    fn html_to_text_keeps_paragraphs_and_list_items() {
        let html = r#"<p class="bb_paragraph">\[ MAPS ]</p><ul><li><p>Fixed ledges</p></li><li>Fixed&nbsp;gaps</li></ul><p>A"#.to_string() + "\u{2060}" + "B   C</p>";
        assert_eq!(
            html_to_text(&html),
            "[ MAPS ]\n• Fixed ledges\n• Fixed gaps\nAB C"
        );
    }

    #[test]
    fn a_list_item_ends_where_it_ends() {
        // One word in the last item, then text and a heading.
        let html = "<ul><li>Done</li><li>Duplicate</li></ul><p>Automated updates.</p><ul><li>FAQs</li></ul><b>Next</b><br>Text.";
        assert_eq!(
            html_to_rich(html),
            "• Done\n• Duplicate\nAutomated updates.\n• FAQs\n\n**Next**\nText."
        );
        // An item that is only an icon has no bullet to give away.
        assert_eq!(
            html_to_text("<ul><li>22 Dec</li><li><img src=\"c.png\"></li></ul><p>Sompo said.</p>"),
            "• 22 Dec\nSompo said."
        );
        // Text after an inner list belongs to the item, without a bullet.
        assert_eq!(
            html_to_text("<ul><li>A b<ul><li>c d</li></ul>e f</li><li>g h</ul><p>i</p>"),
            "• A b\n\u{2003}◦ c d\ne f\n• g h\ni"
        );
    }

    #[test]
    fn small_images_get_larger_versions() {
        assert_eq!(
            upgrade_image("https://avatars.githubusercontent.com/u/1?s=30&v=4").as_deref(),
            Some("https://avatars.githubusercontent.com/u/1?v=4&s=460")
        );
        assert_eq!(
            upgrade_image("https://0.gravatar.com/avatar/ab?d=x&r=g&s=30").as_deref(),
            Some("https://0.gravatar.com/avatar/ab?d=x&r=g&s=460")
        );
        assert_eq!(
            upgrade_image("https://i4.ytimg.com/vi/GOUuN2Zivys/hqdefault.jpg").as_deref(),
            Some("https://i.ytimg.com/vi/GOUuN2Zivys/maxresdefault.jpg")
        );
        assert_eq!(
            upgrade_image("https://a.pl/wp-content/uploads/2026/01/x_miniaturka-224x224.jpg")
                .as_deref(),
            Some("https://a.pl/wp-content/uploads/2026/01/x_miniaturka.jpg")
        );
        assert_eq!(upgrade_image("https://a.pl/wp-content/uploads/x.jpg"), None);
        // Sizes in the address (each large one was loaded on 23.12.2026).
        for (small, large) in [
            (
                "https://static.pepper.pl/threads/raw/3WN23/1420587_1/re/150x150/qt/55/1420587_1.jpg",
                "https://static.pepper.pl/threads/raw/3WN23/1420587_1/re/1024x1024/qt/60/1420587_1.jpg",
            ),
            (
                "https://i.wpimg.pl/308x/filerepo.grupawp.pl/api/v1/display/embed/0a62",
                "https://i.wpimg.pl/1280x/filerepo.grupawp.pl/api/v1/display/embed/0a62",
            ),
            (
                "https://ithardware.pl/artykuly/min/57520_1.jpg",
                "https://ithardware.pl/artykuly/max/57520_1.jpg",
            ),
            (
                "https://thumb.wikimedia.org/wikipedia/commons/thumb/1/1e/A%2C_B.jpg/120px-A%2C_B.jpg?utm_source=pl.wikipedia.org",
                "https://thumb.wikimedia.org/wikipedia/commons/thumb/1/1e/A%2C_B.jpg/960px-A%2C_B.jpg",
            ),
            (
                "https://static.slickdealscdn.com/attachment/3/1/300x300/22974918.thumb",
                "https://static.slickdealscdn.com/attachment/3/1/600x600/22974918.thumb",
            ),
            (
                "https://lh3.googleusercontent.com/ZhM8=w528-h297-n-nu-rw-lo",
                "https://lh3.googleusercontent.com/ZhM8=w1440",
            ),
            (
                "https://s.site.example/uploads/2026/08/a-150x150.png",
                "https://s.site.example/uploads/2026/08/a.png",
            ),
            (
                "https://github.com/someone.png?size=40",
                "https://github.com/someone.png?size=460",
            ),
            (
                "https://www.humblebundle.com/_next/image?url=https%3A%2F%2Fhb-prd.imgix.net%2Fproduct-media%2Ff5a1.jpg&w=640&q=75",
                "https://hb-prd.imgix.net/product-media/f5a1.jpg",
            ),
            (
                "https://a.example/_next/image?url=%2Fimages%2Fcover.png&w=256&q=75",
                "https://a.example/images/cover.png",
            ),
            (
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/162664aa5da85f418105350c5d67ca565f6c3713/header.jpg?t=1",
                "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/162664aa5da85f418105350c5d67ca565f6c3713/header_2x.jpg?t=1",
            ),
        ] {
            assert_eq!(upgrade_image(small).as_deref(), Some(large));
            assert_eq!(upgrade_image(large), None, "{large}");
        }
        for as_it_is in [
            "https://a.example/_next/image?w=256&q=75",
            "https://a.example/_next/image?url=javascript%3Aalert(1)&w=256",
            "https://i.wpimg.pl/1280x/x",
            "https://site.example/images/card-1200x630.png",
            "https://blog.example/assets/avatar.jpeg",
            "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/440/header.jpg",
            "https://upload.wikimedia.org/wikipedia/commons/1/1e/A.jpg",
        ] {
            assert_eq!(upgrade_image(as_it_is), None);
        }
        assert_eq!(
            upgrade_image("https://i.ytimg.com/vi/GOUuN2Zivys/maxresdefault.jpg"),
            None
        );
        assert_eq!(upgrade_image("https://img.boop.pl/a.jpg?class=1200"), None);
        assert!(is_avatar(&json!(
            "https://avatars.githubusercontent.com/u/1?s=30"
        )));
        assert!(!is_avatar(&json!("https://steamdb.info/patchnotes/1.png")));
        assert!(is_avatar(&json!("https://blog.example/assets/avatar.jpeg")));
        assert!(is_avatar(&json!("https://github.com/someone.png?size=40")));
        assert!(!is_avatar(&json!("https://github.com/o/r/raw/x.png")));
        assert!(!is_avatar(&json!(
            "https://site.example/avatar-2-review.jpg"
        )));
    }

    #[test]
    fn relative_links_resolve_and_keep_identity() {
        assert_eq!(
            resolve_url("https://git.example/o/r.rss", "/o/r/commit/1").as_deref(),
            Some("https://git.example/o/r/commit/1")
        );
        assert_eq!(resolve_url("https://a/feed", "https://b/x"), None);
        let before = json!({ "link": "/o/r/commit/1" });
        let after =
            json!({ "link": "https://git.example/o/r/commit/1", "sourceLink": "/o/r/commit/1" });
        assert_eq!(
            entry_identity(&before, false),
            entry_identity(&after, false)
        );
    }

    #[test]
    fn html_source_line_breaks_are_spaces_except_in_pre() {
        let html = "<div>yhymid\n  deleted\n branch <a>3.0-alpha</a></div><ul><li><code><a>7f3a037</a></code>\n<div>docs: crop</div></li></ul><pre>line one\nline two</pre>";
        assert_eq!(
            html_to_text(html),
            "yhymid deleted branch 3.0-alpha\n• 7f3a037 docs: crop\nline one\nline two"
        );
        assert_eq!(html_to_text("plain\ntext"), "plain\ntext");
    }

    #[test]
    fn github_activity_dates_parse() {
        assert_eq!(
            parse_date(&json!("2026-11-19 12:58:18 UTC")).as_deref(),
            Some("2026-11-19T12:58:18.000Z")
        );
    }

    #[test]
    fn discord_timestamps() {
        assert_eq!(discord_time("2026-11-19T12:58:18.000Z"), "<t:1795093098:f>");
        assert_eq!(discord_time("nonsense"), "");
        // Only the day is known: 19 November from Honolulu to Auckland.
        assert_eq!(discord_time("2026-11-19T00:00:00.000Z"), "<t:1795082400:D>");
        for (zone, day) in [(-10, 19), (-5, 19), (1, 19), (9, 19), (13, 19)] {
            let zone = chrono::FixedOffset::east_opt(zone * 3600).unwrap();
            let date = DateTime::from_timestamp(1_795_082_400, 0).unwrap();
            assert_eq!(
                date.with_timezone(&zone).format("%d").to_string(),
                day.to_string()
            );
        }
    }

    #[test]
    fn processing_instructions_are_dropped() {
        let text =
            html_to_text(r#"<?xml encoding="utf-8"?><html><body><p>Blender 5.3</p></body></html>"#);
        assert_eq!(text.trim(), "Blender 5.3");
    }

    /// Random text from pieces, with runs whose lengths sit around the
    /// bounds being checked; `{}` in a piece is such a run, or a word
    /// (deterministic: xorshift64*).
    pub(crate) fn random_text(seed: &mut u64, pieces: &[&str], bounds: &[usize]) -> String {
        let mut next = || {
            *seed ^= *seed >> 12;
            *seed ^= *seed << 25;
            *seed ^= *seed >> 27;
            seed.wrapping_mul(0x2545_f491_4f6c_dd1d)
        };
        let run = |next: &mut dyn FnMut() -> u64| -> String {
            if next().is_multiple_of(3) {
                return ["x", "a b", " x", "x ", "é"][(next() % 5) as usize].to_string();
            }
            let bound = bounds[(next() % bounds.len() as u64) as usize];
            let n = (bound + (next() % 7) as usize).saturating_sub(3);
            let unit = ["a", "é", "a b", "ż "][(next() % 4) as usize];
            let mut text: String = std::iter::repeat_n(unit, n / unit.chars().count()).collect();
            text.extend(std::iter::repeat_n('a', n % unit.chars().count()));
            text
        };
        let mut out = String::new();
        for _ in 0..(next() % 10) {
            let piece = if next().is_multiple_of(5) {
                "{}"
            } else {
                pieces[(next() % pieces.len() as u64) as usize]
            };
            let mut parts = piece.split("{}");
            out.push_str(parts.next().unwrap_or(""));
            for part in parts {
                out.push_str(&run(&mut next));
                out.push_str(part);
            }
        }
        out
    }

    #[test]
    fn unbounded_patterns_match_as_the_bounded_ones() {
        // The patterns as they were, compiled here only.
        let old_keep = Regex::new(r"\*\*[^*\s](?:[^*\n]{0,98}[^*\s])?\*\*|`[^`\n]{1,80}`").unwrap();
        let old_bold = Regex::new(r"\*\*[^*\s][^*]{0,300}?[^*\s]\*\*|\*\*[^*\s]\*\*").unwrap();
        let old_line = Regex::new(r"(?is)(^|<br\s*/?>|<p(?-u:\b)[^>]*>|</p>|\n)\s*<(?:b|strong)>([^<]{1,100})</(?:b|strong)>\s*(<br\s*/?>|</p>|\n|$)").unwrap();
        static KEEP: OnceLock<Regex> = OnceLock::new();
        static BOLD: OnceLock<Regex> = OnceLock::new();
        static LINE: OnceLock<Regex> = OnceLock::new();
        let keep = re(&KEEP, r"\*\*[^*\s](?:[^*\n]*[^*\s])?\*\*|`[^`\n]+`");
        let bold = re(&BOLD, r"\*\*[^*\s](?:[^*]*[^*\s])?\*\*");
        let line = re(
            &LINE,
            r"(?is)(^|<br\s*/?>|<p(?-u:\b)[^>]*>|</p>|\n)\s*<(?:b|strong)>([^<]+)</(?:b|strong)>\s*(<br\s*/?>|</p>|\n|$)",
        );
        let spans = |it: &mut dyn Iterator<Item = regex::Match>| -> Vec<(usize, usize)> {
            it.map(|m| (m.start(), m.end())).collect()
        };
        let pieces = [
            "**",
            "*",
            "***",
            "`",
            "``",
            " ",
            "\n",
            "x",
            "é",
            "\\",
            "a**b",
            "** ",
            " **",
            "<b>",
            "</b>",
            "<strong>",
            "</STRONG>",
            "<br>",
            "<br />",
            "<p>",
            "<p class=x>",
            "</p>",
            "<i>",
            "\t",
            "**{}**",
            "`{}`",
            "**{}**{}**",
            "<b>{}</b>",
            "\n<b>{}</b>\n",
            "<p><b>{}</b></p>",
            "<br><strong>{}</strong><br>",
            "<B>{}</B>\n",
        ];
        let mut seed = 0x9e37_79b9_7f4a_7c15;
        let mut checked = 0;
        for _ in 0..30_000 {
            let text = random_text(&mut seed, &pieces, &[80, 100, 300, 302]);
            let fits_keep = |span: &str| match span.strip_prefix('`') {
                Some(code) => at_most_chars(&code[..code.len() - 1], 80),
                None => at_most_chars(&span[2..span.len() - 2], 100),
            };
            assert_eq!(
                spans(&mut old_keep.find_iter(&text)),
                spans(&mut bounded_matches(keep, &text, fits_keep)),
                "keep: {text:?}"
            );
            assert_eq!(
                spans(&mut old_bold.find_iter(&text)),
                spans(&mut bounded_matches(bold, &text, |m| at_most_chars(
                    &m[2..m.len() - 2],
                    302
                ))),
                "bold: {text:?}"
            );
            let old = old_line
                .replace_all(&text, |c: &regex::Captures| {
                    format!("{}{HEAD_OPEN}{}{HEAD_CLOSE}{}", &c[1], &c[2], &c[3])
                })
                .into_owned();
            assert_eq!(
                old,
                bold_lines(line, &text).unwrap_or(text.clone()),
                "line: {text:?}"
            );
            checked += usize::from(old != text);
        }
        // The generator reaches the rule (not only texts it leaves alone).
        assert!(checked > 1_000, "{checked}");
    }

    #[test]
    fn line_starts_are_escaped_as_by_the_old_pattern() {
        let old = Regex::new(r"^(?:(#{1,3}) |(-#) |(>{1,3}) |([0-9]{1,4})([.)]) )").unwrap();
        let old_escape = |line: &str| -> String {
            let Some(c) = old.captures(line) else {
                return line.to_string();
            };
            let end = c.get(0).map_or(0, |m| m.end());
            let head = if let Some(h) = c.get(1) {
                format!("\\{} ", h.as_str())
            } else if c.get(2).is_some() {
                "\\-# ".to_string()
            } else if let Some(q) = c.get(3) {
                format!("\\{} ", q.as_str())
            } else {
                format!("{}\\{} ", &c[4], &c[5])
            };
            format!("{head}{}", &line[end..])
        };
        let pieces = [
            "#", "##", "###", "####", "-", "-#", "- #", ">", ">>>", ">>>>", "1", "12", "1234",
            "12345", "١", "٣٤", "Ⅻ", "½", "٣", " ", ".", ")", "x", "é", "\t",
        ];
        let mut seed = 0x5151_2b2b_7777_0001;
        let mut changed = 0;
        let seps = [" ", ".", ")", ". ", ") ", "", "  ", ".x"];
        for i in 0..30_000 {
            let rest = random_text(&mut seed, &pieces, &[1, 3, 5]);
            let line = format!(
                "{}{}{rest}",
                pieces[i % pieces.len()],
                seps[(i / pieces.len()) % seps.len()]
            );
            let old = old_escape(&line);
            assert_eq!(old, escape_line_start(line.clone()), "{line:?}");
            changed += usize::from(old != line);
        }
        assert!(changed > 2_500, "{changed}");
    }

    #[test]
    fn escaping_in_runs_matches_the_char_by_char_escaping() {
        fn old_plain(part: &str, brackets: bool, out: &mut String) {
            let mut chars = part.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '\\' | '*' | '_' | '~' | '|' | '`' => {
                        out.push('\\');
                        out.push(c);
                    }
                    '[' | ']' if brackets => {
                        out.push('\\');
                        out.push(c);
                    }
                    '<' if chars
                        .peek()
                        .is_some_and(|n| matches!(n, '@' | '#' | ':' | 't' | 'a' | '/')) =>
                    {
                        out.push_str("\\<");
                    }
                    _ => out.push(c),
                }
            }
            if out.contains("@everyone") || out.contains("@here") {
                let fixed = out
                    .replace("@everyone", "@\u{200B}everyone")
                    .replace("@here", "@\u{200B}here");
                *out = fixed;
            }
        }
        let old_escape = |text: &str| -> String {
            static URL: OnceLock<Regex> = OnceLock::new();
            static KEEP: OnceLock<Regex> = OnceLock::new();
            let url = re(&URL, r"https?://[^\s<>]+[^\s<>.,;:!?)\]]");
            let keep = re(&KEEP, r"\*\*[^*\s](?:[^*\n]*[^*\s])?\*\*|`[^`\n]+`");
            let fits = |span: &str| match span.strip_prefix('`') {
                Some(code) => at_most_chars(&code[..code.len() - 1], 80),
                None => at_most_chars(&span[2..span.len() - 2], 100),
            };
            let fake_link = text.contains("](");
            let mut out = String::new();
            let mut last = 0;
            let plain = |part: &str, out: &mut String| {
                let mut kept = 0;
                let edge = |c: Option<char>| {
                    c.is_none_or(|c| !c.is_alphanumeric() && c != '*' && c != '\\')
                };
                for span in bounded_matches(keep, part, fits).filter(|m| {
                    edge(part[..m.start()].chars().next_back())
                        && edge(part[m.end()..].chars().next())
                }) {
                    old_plain(&part[kept..span.start()], fake_link, out);
                    out.push_str(span.as_str());
                    kept = span.end();
                }
                old_plain(&part[kept..], fake_link, out);
            };
            for found in url.find_iter(text) {
                plain(&text[last..found.start()], &mut out);
                out.push_str(found.as_str());
                last = found.end();
            }
            plain(&text[last..], &mut out);
            out
        };
        let pieces = [
            "@everyone",
            "@here",
            "@every",
            "one",
            "@",
            "here",
            "`@everyone`",
            "**@here**",
            "https://x.com/@everyone",
            "https://a.b/c_d*e",
            "\\",
            "*",
            "_",
            "~",
            "|",
            "`",
            "[",
            "]",
            "](",
            "<@1>",
            "<#2>",
            "<:x:3>",
            "<t:4>",
            "<a:5>",
            "</",
            "<b",
            "<",
            "ż",
            "é",
            " ",
            "\n",
            "**{}**",
            "`{}`",
            "x",
        ];
        let mut seed = 0x1357_9bdf_0246_8ace;
        let mut escaped = 0;
        for _ in 0..30_000 {
            let text = random_text(&mut seed, &pieces, &[5, 80, 100]);
            let old = old_escape(&text);
            assert_eq!(old, escape_markdown(&text), "{text:?}");
            escaped += usize::from(old != text);
        }
        assert!(escaped > 10_000, "{escaped}");
    }

    #[test]
    fn invisible_characters_are_found_on_bytes() {
        let old = |text: &str| {
            text.contains(|c: char| {
                matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
            })
        };
        let pieces = [
            "\u{200a}", "\u{200b}", "\u{200c}", "\u{200d}", "\u{200e}", "\u{200f}", "\u{2010}",
            "\u{2029}", "\u{202a}", "\u{202e}", "\u{202f}", "\u{205f}", "\u{2060}", "\u{2061}",
            "\u{2065}", "\u{2066}", "\u{2069}", "\u{206a}", "\u{feff}", "\u{fefe}", "\u{ff00}",
            "’", "…", "a", "ż", "€", " ",
        ];
        let mut seed = 0x2468_ace0_1357_9bdf;
        let mut found = 0;
        for _ in 0..30_000 {
            let text = random_text(&mut seed, &pieces, &[2]);
            assert_eq!(old(&text), has_invisible(&text), "{text:?}");
            found += usize::from(old(&text));
        }
        assert!(found > 5_000, "{found}");
    }

    #[test]
    fn capture_groups_come_by_position() {
        // Each pattern whose groups are now taken from the match by position:
        // the groups a capture search finds, and the parts by position.
        type Parts = fn(&str) -> Vec<String>;
        let inner: Parts = |m| vec![tag_parts(m).1.to_string()];
        let pre: Parts = |m| {
            let (open, inner) = tag_parts(m);
            vec![open[4..open.len() - 1].to_string(), inner.to_string()]
        };
        let entity: Parts = |m| vec![m[1..m.len() - 1].to_string()];
        let list: Parts = |m| {
            let close = m.as_bytes()[1] == b'/';
            let at = usize::from(close);
            vec![
                if close { "/" } else { "" }.to_string(),
                m[1 + at..3 + at].to_string(),
                m[3 + at..m.len() - 1].to_string(),
            ]
        };
        let link: Parts = |m| {
            let mid = m.find(LINK_MID).unwrap();
            vec![m[3..mid].to_string(), m[mid + 3..m.len() - 3].to_string()]
        };
        let cases: [(&str, Parts); 8] = [
            (r"(?is)<pre(?-u:\b)([^>]*)>(.*?)</pre\s*>", pre),
            (
                r"(?is)<blockquote(?-u:\b)[^>]*>(.*?)</blockquote\s*>",
                inner,
            ),
            (
                r#"(?is)<h[1-6](?-u:\b)[^>]*>(.*?)</h[1-6]\s*>|<div\s+class=["']bb_h[1-6]["'][^>]*>([^<]*(?:<(?:[^d/]|/[^d])[^<]*)*?)</div\s*>"#,
                inner,
            ),
            (
                r#"(?is)<span\s+class=["']bb_spoiler["'][^>]*>(.*?)</span\s*>"#,
                inner,
            ),
            (r"(?is)<(?:s|strike|del)>(.*?)</(?:s|strike|del)\s*>", inner),
            (r"(?i)<(/?)(ul|ol|li)(?-u:\b)([^>]*)>", list),
            (
                r"&(#[0-9]{1,7}|#[xX][0-9a-fA-F]{1,6}|[a-zA-Z][a-zA-Z0-9]{1,15});",
                entity,
            ),
            ("\u{E012}([^\u{E013}]*)\u{E013}([^\u{E014}]*)\u{E014}", link),
        ];
        let pieces = [
            "<pre>",
            "<PRE class=\"x\">",
            "<pre style=\"white-space:pre-wrap\">",
            "</pre>",
            "</pre >",
            "<pre a=\"</\">",
            "<pre a=\">\">",
            "<blockquote>",
            "<blockquote cite=x>",
            "</blockquote>",
            "<h1>",
            "<H2 id=a>",
            "</h2>",
            "</h7>",
            "<div class=\"bb_h1\">",
            "<div class='bb_h3' x>",
            "</div>",
            "</del>",
            "<b>",
            "</b>",
            "<span class=\"bb_spoiler\">",
            "</span>",
            "</SPAN >",
            "<s>",
            "<S>",
            "<ſ>",
            "</ſ>",
            "<strike>",
            "</strike>",
            "<del>",
            "</del>",
            "<ul>",
            "<UL>",
            "</ul>",
            "<ol start=3>",
            "</OL>",
            "<li>",
            "<LI class=a>",
            "</li>",
            "<lİ>",
            "<lı>",
            "<lin>",
            "&amp;",
            "&#38;",
            "&#x26;",
            "&#X1F600;",
            "&nbsp;",
            "&a1234567890123456;",
            "&;",
            "\u{E012}",
            "\u{E013}",
            "\u{E014}",
            "x",
            " ",
            "\n",
            "<",
            ">",
            "/",
            "é",
            "{}",
            "<pre>{}</pre>",
            "<pre a=\">\">{}</pre >",
            "<Pre x>{}</b>{}</PRE>",
            "<blockquote>{}</blockquote>",
            "<h2>{}</h2>",
            "<h3 a>{}</h7>{}</h3>",
            "<div class=\"bb_h1\">{}</div>",
            "<div class='bb_h2'>{}<b>{}</b></div>",
            "<span class=\"bb_spoiler\">{}</span>",
            "<s>{}</s>",
            "<del>{}</strike>",
            "<ol start=\"7\">{}<li>{}</li></ol>",
            "\u{E012}{}\u{E013}{}\u{E014}",
        ];
        let mut seed = 0x0ddb_a11c_afe0_1234;
        for (pattern, parts) in cases {
            let regex = Regex::new(pattern).unwrap();
            let mut seen = 0;
            for _ in 0..8_000 {
                let text = random_text(&mut seed, &pieces, &[3]);
                let found: Vec<(usize, usize)> = regex
                    .find_iter(&text)
                    .map(|m| (m.start(), m.end()))
                    .collect();
                let captured: Vec<(usize, usize)> = regex
                    .captures_iter(&text)
                    .map(|c| {
                        let m = c.get(0).unwrap();
                        let groups: Vec<String> = c
                            .iter()
                            .skip(1)
                            .flatten()
                            .map(|g| g.as_str().to_string())
                            .collect();
                        assert_eq!(groups, parts(m.as_str()), "{pattern} on {text:?}");
                        seen += 1;
                        (m.start(), m.end())
                    })
                    .collect();
                assert_eq!(found, captured, "{pattern} on {text:?}");
            }
            assert!(seen > 300, "{pattern}: {seen}");
        }
    }

    #[test]
    fn an_apostrophe_escaped_twice() {
        let text = |html: &str| rich_from(html, true);
        assert_eq!(
            text("<p>Fani Killzone&amp;apos;a i Alien&amp;#39;a</p>"),
            "Fani Killzone'a i Alien'a"
        );
        for (html, kept) in [
            (
                "<p>Escape &amp;lt;, &amp;amp; and &amp;apos;.</p>",
                "Escape &lt;, &amp; and &apos;.",
            ),
            ("<pre>it&amp;#39;s</pre>", "```\nit&#39;s\n```"),
            (
                "<p>A tag ends with &amp;gt; and 1 &amp;gt; 0, a-&amp;gt;b.</p>",
                "A tag ends with &gt; and 1 &gt; 0, a-&gt;b.",
            ),
        ] {
            assert_eq!(text(html), kept, "{html}");
        }
        assert_eq!(
            rich_from("<p>Killzone&amp;apos;a</p>", false),
            "Killzone&apos;a"
        );
        assert_eq!(text("<p>5:1 -&amp;gt; 5:7</p>"), "5:1 -> 5:7");
    }

    #[test]
    fn a_table_copied_with_the_script_of_its_page() {
        let html = "<ul><li>Note: 4,2 sur 5 (1 456) var dpAcrHasRegistered; P.when('A', 'ready')\
                    .execute(function(A) { if (dpAcrHasRegistered !== true) { A.declarative('a', \
                    function (event) { if (window.ue) { ue.count(\"a\", 1); } } ); } }); \
                    P.when('A', 'cf').execute(function(A) { A.b('c', function(e){ }); }); \
                    4,2 sur 5 étoiles</li><li>Poids: 358 g</li></ul>";
        let said = rich_from(html, true);
        assert_eq!(
            said,
            "• Note: 4,2 sur 5 (1 456) 4,2 sur 5 étoiles\n• Poids: 358 g"
        );
        assert!(rich_from(html, false).contains("P.when("));
        assert_eq!(without_script("It is P.when( that does it"), None);
    }

    #[test]
    fn menus_buttons_and_drawings_are_no_text() {
        let text = |html: &str| rich_from(html, true);
        assert_eq!(
            text(
                "<div><button type=\"button\"><span>Curiosity Navigation</span></button>\
                 <NAV><ul><li><button>Home</button><ul><li><a href=\"https://a.example/1\">\
                 Mission</a></li></ul></li></ul></nav></div><p>The rover drove on.</p>"
            ),
            "The rover drove on."
        );
        assert_eq!(
            text(
                "<p>Before.</p><svg viewBox=\"0 0 1 1\"><title>S</title><g><svg><text>t</text>\
                 </svg><text>o</text></g></svg><p>After <svg/>it.</p>"
            ),
            "Before.\nAfter it."
        );
        // Part of a sentence, and links.
        for (html, kept) in [
            (
                "<p>Drive it with the <button>obvious loop</button>. Done.</p>",
                "Drive it with the obvious loop. Done.",
            ),
            (
                "<p><a href=\"https://a.example/x.zip\"><button>Download</button></a></p>",
                "[Download](https://a.example/x.zip)",
            ),
            (
                "<button><a href=\"https://a.example/x.zip\">Download</a></button>",
                "[Download](https://a.example/x.zip)",
            ),
            // Never closed.
            ("<p>One.</p><nav><p>Two.</p>", "One.\nTwo."),
            (
                "<p>The &lt;nav&gt; element &lt;/nav&gt;</p>",
                "The <nav> element \\</nav>",
            ),
        ] {
            assert_eq!(text(html), kept, "{html}");
        }
        assert!(rich_from("<p>One.</p><button>Copy</button>", false).contains("Copy"));
    }

    #[test]
    fn links_lists_and_tags_by_hand_match_the_patterns() {
        let link = |value: &str| {
            Regex::new(&format!(
                r#"(?is)<a(?-u:\b)[^>]*?(?-u:\b)href\s*=\s*["']([^"']{value})["'][^>]*>(.*?)</a\s*>"#
            ))
            .unwrap()
        };
        let links_with = [(false, link("+")), (true, link("*"))];
        let list = Regex::new(r"(?i)<(/?)(ul|ol|li)(?-u:\b)([^>]*)>").unwrap();
        let marked = Regex::new("\u{E012}([^\u{E013}]*)\u{E013}([^\u{E014}]*)\u{E014}").unwrap();
        let drop = Regex::new(
            r"(?is)<!--.*?-->|<script(?-u:\b)[^>]*>.*?</script\s*>|<style(?-u:\b)[^>]*>.*?</style\s*>",
        )
        .unwrap();
        let tag = Regex::new(r"(?s)</?([A-Za-z][A-Za-z0-9:-]*)(?:\s[^>]*)?/?>|<![^>]*>").unwrap();
        let block = Regex::new(
            "(?i)^(?:br|p|div|li|ul|ol|h[1-6]|tr|td|th|table|blockquote|section|article|header|footer|hr|img|pre)$",
        )
        .unwrap();
        let parts = |found: regex::Captures| Link {
            whole: found.get(0).unwrap().range(),
            href: found.get(1).unwrap().range(),
            inner: found.get(2).unwrap().range(),
        };
        let pieces = [
            "<a href=\"https://a.example/x\">{}</a>",
            "<A HREF='/rel' x>{}</A >",
            "<a class=\"x\" href = \"#top\">{}</a\u{a0}>",
            "<a\u{a0}href\u{3000}=\"/n\">",
            "<a data-href=\"/no\" href=\"/yes\">",
            "<a data_href=\"/no\">",
            "<a href=\"\">",
            "<a href=\"\" href='x'>",
            "<a href=x>",
            "<a name=\"x\">",
            "<a href=\"x",
            "<a href=\"x>y\">",
            "<a <b>",
            "<a",
            "<abbr href=\"/x\">",
            "</a>",
            "</a",
            "</abbr>",
            "\"",
            "'",
            ">",
            "<",
            "</",
            "<ul>",
            "<UL class=x>",
            "</ul>",
            "<ol start=3>",
            "</Ol >",
            "<li>",
            "<li",
            "</li\n>",
            "<link>",
            "<li_x>",
            "<ul <li>",
            "<!-- {} -->",
            "<!--",
            "-->",
            "<!-->",
            "<!x>",
            "<script>{}</script>",
            "<SCRIPT src=x>",
            "<script-x>",
            "</script >",
            "<style>",
            "</STYLE>",
            "<ſcript>",
            "</ſcript>",
            "<scr>",
            "<strong>",
            "<i title=\"<!-- x -->\">",
            "<p>",
            "</P>",
            "<BLOCKQUOTE>",
            "<blockquotes>",
            "<h6/>",
            "<h7>",
            "<img x>",
            "\u{E012}{}\u{E013}{}\u{E014}",
            "\u{E012}",
            "\u{E013}",
            "\u{E014}",
            "x",
            " ",
            "\n",
            "&nbsp;",
            "&amp;",
            "ż",
        ];
        let mut seed = 0x1e57_ab1e_c0de_0001;
        let mut by_hand = 0;
        for _ in 0..if cfg!(debug_assertions) {
            20_000
        } else {
            400_000
        } {
            let text =
                random_text(&mut seed, &pieces, &[2]) + &random_text(&mut seed, &pieces, &[2]);
            for (empty, pattern) in &links_with {
                let old: Vec<Link> = pattern.captures_iter(&text).map(parts).collect();
                by_hand += usize::from(!old.is_empty() && links_by_hand(&text, *empty).is_some());
                assert_eq!(links(&text, *empty), old, "{text:?}");
            }
            let mut from = 0;
            for found in marked.captures_iter(&text) {
                let new = marked_link(&text, from).unwrap();
                from = new.whole.end;
                let old = Link {
                    whole: found.get(0).unwrap().range(),
                    href: found.get(2).unwrap().range(),
                    inner: found.get(1).unwrap().range(),
                };
                assert_eq!(new, old, "{text:?}");
            }
            assert_eq!(marked_link(&text, from), None, "{text:?}");
            let old: Vec<usize> = list
                .find_iter(&text)
                .flat_map(|found| [found.start(), found.end()])
                .collect();
            let mut new = Vec::new();
            while let Some((start, ..)) = next_list_tag(&text, new.last().copied().unwrap_or(0))
                && let Some(end) = text[start..].find('>')
            {
                new.extend([start, start + end + 1]);
            }
            assert_eq!(new, old, "{text:?}");
            let old = drop.replace_all(&text, " ");
            let old = tag.replace_all(&old, |found: &regex::Captures| {
                let name = found.get(1).map_or("", |name| name.as_str());
                if block.is_match(name) { "\n" } else { "" }
            });
            // (A text without a tag keeps its line breaks.)
            let old = match text.contains('<') {
                true => newline_runs(&old),
                false => text.as_str().into(),
            };
            let old = js::trim(&decode_entities(&old)).to_string();
            assert_eq!(strip_html(&text), old, "{text:?}");
        }
        assert!(by_hand > 1_000, "{by_hand}");
    }

    #[test]
    fn elements_by_hand_match_the_patterns() {
        type Named = fn(&[u8]) -> bool;
        type Opens = fn(&str) -> bool;
        let cases: [(&str, Named, Opens); 5] = [
            (
                r"(?is)<(?:code|kbd|samp|tt)(?:\s[^>]*)?>(.*?)</(?:code|kbd|samp|tt)\s*>",
                |name| matches!(name, b"code" | b"kbd" | b"samp" | b"tt"),
                has_attributes,
            ),
            (
                r"(?is)<h[1-6](?-u:\b)[^>]*>(.*?)</h[1-6]\s*>",
                |name| matches!(name, [b'h', b'1'..=b'6']),
                |_| true,
            ),
            (
                r"(?is)<blockquote(?-u:\b)[^>]*>(.*?)</blockquote\s*>",
                |name| name == b"blockquote",
                |_| true,
            ),
            (
                r"(?is)<pre(?-u:\b)[^>]*>(.*?)</pre\s*>",
                |name| name == b"pre",
                |_| true,
            ),
            (
                r"(?is)<(?:s|strike|del)>(.*?)</(?:s|strike|del)\s*>",
                |name| matches!(name, b"s" | b"strike" | b"del"),
                str::is_empty,
            ),
        ];
        let bold = Regex::new(r"(?i)</?(?:b|strong)(?:\s[^>]*)?>").unwrap();
        let pieces = [
            "<code>",
            "<CODE class=\"x\">",
            "<code/>",
            "<code\u{a0}x>",
            "</code>",
            "</kbd >",
            "</code x>",
            "<kbd>{}</kbd>",
            "<tt>",
            "<ttx>",
            "<h1>",
            "<H2 id=a>",
            "<h3/>",
            "<h2-x>",
            "<h2_x>",
            "<h7>",
            "</h1>",
            "</H6\n>",
            "</h2 <x>",
            "<blockquote>",
            "<BLOCKQUOTE cite=\"</blockquote>\">",
            "</blockquote>",
            "<blockquotes>",
            "<pre>",
            "<pre-wrap>",
            "<pre title=\"<pre>\">",
            "</pre>",
            "</pre",
            "<s>",
            "<S >",
            "<strike>",
            "<del>",
            "<del x>",
            "</s>",
            "</DEL>",
            "<b>",
            "<B style=\"x\">",
            "<br>",
            "<strong>",
            "</strong>",
            "</b y>",
            "<",
            "</",
            ">",
            "/",
            "x",
            " ",
            "\n",
            "ż",
        ];
        let mut seed = 0x0dd5_eed5_0f1e_1d5a;
        let mut seen = [0; 5];
        for _ in 0..if cfg!(debug_assertions) {
            20_000
        } else {
            400_000
        } {
            let text =
                random_text(&mut seed, &pieces, &[2]) + &random_text(&mut seed, &pieces, &[2]);
            for (at, (pattern, named, opens)) in cases.iter().enumerate() {
                static PATTERNS: [OnceLock<Regex>; 5] = [const { OnceLock::new() }; 5];
                let mut finder = TagFinder::new(&text);
                for old in re(&PATTERNS[at], pattern).captures_iter(&text) {
                    let new = finder.element(named, opens).expect(&text);
                    assert_eq!(new.whole, old.get(0).unwrap().range(), "{text:?}");
                    assert_eq!(new.inner, &old[1], "{text:?}");
                    seen[at] += 1;
                }
                assert!(finder.element(named, opens).is_none(), "{text:?}");
            }
            let mut finder = TagFinder::new(&text);
            let named = |name: &[u8]| matches!(name, b"b" | b"strong");
            for old in bold.find_iter(&text) {
                let new = finder.next(None, named, has_attributes);
                assert_eq!(new, Some(old.range()), "{text:?}");
            }
            assert_eq!(finder.next(None, named, has_attributes), None, "{text:?}");
        }
        assert!(seen.iter().all(|seen| *seen > 500), "{seen:?}");
        // One far end is looked for once.
        let started = std::time::Instant::now();
        for (piece, end) in [
            ("<code", ">"),
            ("</code x", ">"),
            ("<code>", ""),
            ("<b ", ""),
        ] {
            let html = piece.repeat(1_000_000 / piece.len()) + end;
            let named = |name: &[u8]| matches!(name, b"b" | b"code");
            let mut finder = TagFinder::new(&html);
            while finder.element(named, has_attributes).is_some() {}
        }
        assert!(started.elapsed().as_secs() < 20, "{:?}", started.elapsed());
    }

    #[test]
    fn hand_written_scanners_match_the_old_patterns() {
        let ws = Regex::new(r"\s{2,}|[\s&&[^ ]]").unwrap();
        let breaks = Regex::new(r"[ \t\u{a0}]+\n[ \t\n\u{a0}]*|\n[ \t\n\u{a0}]+").unwrap();
        let tags = Regex::new(r"(?s)</?[A-Za-z][A-Za-z0-9:-]*(?:\s[^>]*)?/?>|<![^>]*>").unwrap();
        let pieces = [
            " ",
            "  ",
            "\t",
            "\n",
            "\r",
            "\r\n",
            "\u{0b}",
            "\u{0c}",
            "\u{85}",
            "\u{a0}",
            "\u{1680}",
            "\u{2003}",
            "\u{200b}",
            "\u{200a}",
            "\u{2010}",
            "\u{2028}",
            "\u{202e}",
            "\u{202f}",
            "\u{205f}",
            "\u{2060}",
            "\u{2061}",
            "\u{2069}",
            "\u{feff}",
            "\u{fefe}",
            "\u{3000}",
            "\u{1c}",
            "x",
            "é",
            "ż",
            "<",
            ">",
            "/",
            "!",
            "<p>",
            "</p>",
            "<br/>",
            "<br />",
            "<br/x>",
            "<a href=\"x\">",
            "<a\u{a0}b>",
            "<a\u{3000}>",
            "<A-b:c>",
            "<1>",
            "</!x>",
            "<!-- c -->",
            "<!DOCTYPE x>",
            "<!>",
            "<!",
            "</",
            "<p",
            "<x\n>",
            "<x/",
            "<x />",
            "<{}>",
            "<p {}>",
        ];
        let mut seed = 0xfeed_beef_cafe_f00d;
        for _ in 0..40_000 {
            let text = random_text(&mut seed, &pieces, &[2, 4]);
            assert_eq!(
                ws.replace_all(&text, " "),
                collapse_ws(&text),
                "ws {text:?}"
            );
            assert_eq!(
                breaks.replace_all(&text, "\n"),
                newline_runs(&text),
                "breaks {text:?}"
            );
            let shown = |c: char| !matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{feff}');
            assert_eq!(!text.chars().all(shown), has_invisible(&text), "{text:?}");
            let old: Vec<(usize, usize)> = tags
                .find_iter(&text)
                .map(|m| (m.start(), m.end()))
                .collect();
            let mut new = Vec::new();
            let mut from = 0;
            while let Some(at) = text[from..].find('<').map(|i| from + i) {
                match tag_at(&text, at) {
                    Some((end, ..)) => {
                        new.push((at, end));
                        from = end;
                    }
                    None => from = at + 1,
                }
            }
            assert_eq!(old, new, "tags {text:?}");
        }
    }
}
