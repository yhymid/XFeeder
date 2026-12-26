//! Tags of HTML and what stands in them, for the few that say something of a
//! whole page: its feeds, its picture for previews, its own address. No tree
//! of the page is made for it, and no patterns are used: compiled and run,
//! those of six tags took 0.9 MB of memory per thread.
//!
//! Read as a browser does: a `>` within quotes does not end a tag, and a
//! quote is one only behind `=`.

use memchr::{memchr, memchr2};

/// A tag that begins something, with its attributes.
#[derive(Clone, Copy)]
pub struct Tag<'a> {
    /// As written: `a`, `LINK`.
    pub name: &'a str,
    /// Its `<`, and where the page goes on behind its `>`.
    pub start: usize,
    pub end: usize,
    inside: &'a str,
}

impl<'a> Tag<'a> {
    /// Its attributes, entities as they are; the value of one without `=` is
    /// empty.
    pub fn attributes(&self) -> Attributes<'a> {
        Attributes(self.inside)
    }

    /// An attribute as text; empty when there is none.
    pub fn get(&self, name: &str) -> String {
        self.attributes().get(name)
    }
}

pub struct Attributes<'a>(&'a str);

impl<'a> Attributes<'a> {
    /// Of the tag that `text` begins with.
    pub fn of(text: &'a str) -> Self {
        let name = text.find(|c: char| c.is_ascii_whitespace() || matches!(c, '/' | '>'));
        Self(name.map_or("", |end| &text[end..]))
    }

    pub fn get(mut self, name: &str) -> String {
        let found = self.find(|(key, _)| key.eq_ignore_ascii_case(name));
        found.map_or_else(String::new, |(_, value)| {
            crate::text::decode_entities(value).trim().to_string()
        })
    }
}

impl<'a> Iterator for Attributes<'a> {
    type Item = (&'a str, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let space = |b: &u8| b.is_ascii_whitespace();
        let text = self
            .0
            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
        if text.is_empty() || text.starts_with('>') {
            self.0 = text;
            return None;
        }
        // The first character belongs to the name whatever it is.
        let ends = |b: &u8| space(b) || matches!(b, b'/' | b'>' | b'=');
        let end = text.bytes().skip(1).position(|b| ends(&b));
        let (name, rest) = text.split_at(end.map_or(text.len(), |at| at + 1));
        let Some(value) = rest.trim_ascii_start().strip_prefix('=') else {
            self.0 = rest;
            return Some((name, ""));
        };
        let value = value.trim_ascii_start();
        let quote = value.bytes().next().filter(|b| matches!(b, b'"' | b'\''));
        let (value, rest) = if let Some(quote) = quote {
            let value = &value[1..];
            let end = memchr(quote, value.as_bytes());
            end.map_or((value, ""), |at| (&value[..at], &value[at + 1..]))
        } else {
            let end = value.bytes().position(|b| space(&b) || b == b'>');
            value.split_at(end.unwrap_or(value.len()))
        };
        self.0 = rest;
        Some((name, value))
    }
}

/// The tags of these names in the order of the page. One that never ends is
/// none.
pub fn tags<'a>(html: &'a str, names: &'a [&'a str]) -> impl Iterator<Item = Tag<'a>> {
    let mut at = 0;
    std::iter::from_fn(move || {
        loop {
            at += memchr(b'<', html.as_bytes().get(at..)?)? + 1;
            let rest = &html[at..];
            let is = |name: &&&str| {
                let behind = rest.as_bytes().get(name.len());
                behind.is_some_and(|b| b.is_ascii_whitespace() || matches!(b, b'/' | b'>'))
                    && rest.as_bytes()[..name.len()].eq_ignore_ascii_case(name.as_bytes())
            };
            let Some(length) = names.iter().find(is).map(|name| name.len()) else {
                continue;
            };
            let (name, inside) = rest.split_at(length);
            let mut attributes = Attributes(inside);
            attributes.by_ref().for_each(drop);
            // It ends at a `>` or with the page.
            if attributes.0.is_empty() {
                return None;
            }
            let start = at - 1;
            at = html.len() - attributes.0.len() + 1;
            return Some(Tag {
                name,
                start,
                end: at,
                inside,
            });
        }
    })
}

/// Where `needle`, ASCII letters of any case, stands first.
pub fn find_ignore_case(text: &str, needle: &str) -> Option<usize> {
    let needle = needle.as_bytes();
    let first = *needle.first()?;
    let (low, high) = (first.to_ascii_lowercase(), first.to_ascii_uppercase());
    let bytes = text.as_bytes();
    let mut from = 0;
    loop {
        let at = from + memchr2(low, high, bytes.get(from..)?)?;
        if bytes
            .get(at..at + needle.len())?
            .eq_ignore_ascii_case(needle)
        {
            return Some(at);
        }
        from = at + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(html: &str) -> Vec<String> {
        tags(html, &["a", "link"])
            .map(|tag| {
                let attributes = tag
                    .attributes()
                    .map(|(name, value)| format!("{name}={value}"));
                let attributes: Vec<_> = attributes.collect();
                format!(
                    "{} [{}] {}",
                    tag.name,
                    attributes.join("|"),
                    html[tag.end..].chars().take(3).collect::<String>()
                )
            })
            .collect()
    }

    #[test]
    fn tags_as_a_browser_reads_them() {
        for (html, expected) in [
            (
                r#"<a href="/x" class='b c'>one"#,
                &["a [href=/x|class=b c] one"][..],
            ),
            (
                r"<LINK rel=alternate href=/a/b.xml />two",
                &["LINK [rel=alternate|href=/a/b.xml] two"],
            ),
            // A tag's end in quotes, a quote that is none, nothing behind it.
            (
                r#"<a title="a > b" href="/x">1"#,
                &["a [title=a > b|href=/x] 1"],
            ),
            (
                r#"<a title=it"s href = "/x" disabled>1"#,
                &["a [title=it\"s|href=/x|disabled=] 1"],
            ),
            ("<a\nhref='/x'\n>1<a>2", &["a [href=/x] 1<a", "a [] 2"]),
            // No tag of these names, and one that does not end.
            ("<abbr title=x>1</a><article>", &[]),
            (r#"<a href="/x"#, &[]),
            ("<a href", &[]),
            ("< a href=/x><", &[]),
            ("<a =x y=ż>ż", &["a [=x=|y=ż] ż"]),
        ] {
            assert_eq!(read(html), expected, "{html}");
        }
        let html = r#"<a HREF=" /a?b=1&amp;c=2 " href="/second">"#;
        assert_eq!(tags(html, &["a"]).next().unwrap().get("href"), "/a?b=1&c=2");
        assert_eq!(tags(html, &["a"]).next().unwrap().get("title"), "");
    }

    #[test]
    fn letters_of_any_case() {
        assert_eq!(find_ignore_case("żx </HEAD>", "</head>"), Some(4));
        assert_eq!(find_ignore_case("Hhead", "head"), Some(1));
        assert_eq!(find_ignore_case("hea", "head"), None);
        assert_eq!(find_ignore_case("", "head"), None);
    }

    /// Tags that never end are looked at once, not each to the end of the page.
    #[test]
    fn hostile_pages_cost_little() {
        let start = std::time::Instant::now();
        for part in ["<a ", "<a b=\"", "<a b='", "<a =", "<", "<a><a b=\"c>"] {
            let html = part.repeat(2_000_000 / part.len());
            tags(&html, &["a", "link"]).for_each(drop);
        }
        assert!(start.elapsed().as_secs() < 20, "{:?}", start.elapsed());
    }
}
