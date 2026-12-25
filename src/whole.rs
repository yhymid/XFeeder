//! Whether an entry has all there is to read, for `FullText`. Its field
//! `whole`, from XFeeder's own parsers, says
//!
//! - `true`: it has. Its page says no more, or something else: a package's
//!   page is its README, a driver's asks to accept the license.
//! - `false`: it has a summary, however long that is (the lists of news of
//!   game publishers).
//! - `https://site.example/26-4.json#article/body`: the text is this field of
//!   a JSON file, as HTML; the page needs JavaScript.
//!
//! Without it the length of the text decides, and whether the entry has a
//! page of its own: the versions of a changelog often share one, and its
//! text begins with the newest of them.
use std::borrow::Cow;

use serde_json::Value;

use crate::js::get;

#[derive(Debug, PartialEq)]
pub enum Text<'e> {
    /// The entry has all of it.
    Whole,
    /// Its page has more.
    Summary,
    /// A field of a file has it.
    At(&'e str),
    /// As its length says.
    AsLong,
}

/// What the text of `entry` is, one of the `entries` of `source`.
pub fn of<'e, 'l>(
    source: &str,
    entry: &'e Value,
    entries: impl Iterator<Item = &'l Value>,
) -> Text<'e> {
    /// Two entries at one page can be an article that is listed twice.
    const AT_ONE: usize = 3;
    match get(entry, "whole") {
        Value::Bool(true) => return Text::Whole,
        Value::Bool(false) => return Text::Summary,
        Value::String(place) => return Text::At(place),
        _ => {}
    }
    let Some(link) = address(entry) else {
        return Text::AsLong;
    };
    let own = page(link);
    // GitHub's own feeds have the notes and messages of its pages; a video's
    // page is a program.
    let from = |site: &str| is_on(link, site);
    if own == page(source)
        || !may_ask(link)
        || from("youtube.com")
        || from("youtu.be")
        || from("github.com") && is_on(source, "github.com")
    {
        return Text::Whole;
    }
    // (Of another page `full_text::part_of` finds the part.)
    if link.contains('#') {
        return Text::AsLong;
    }
    let (mut all, mut here) = (0, 0);
    for link in entries.filter_map(address) {
        all += 1;
        here += usize::from(page(link) == own);
    }
    match here >= AT_ONE && here * 2 >= all {
        true => Text::Whole,
        false => Text::AsLong,
    }
}

/// Whether the page of an entry is asked for at all. SteamDB does not want
/// programs on its pages; posts on Steam builds link to them.
pub fn may_ask(link: &str) -> bool {
    !is_on(link, "steamdb.info")
}

fn is_on(address: &str, site: &str) -> bool {
    let Some((_, rest)) = address.split_once("://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#', ':']).next().unwrap_or(rest);
    let host = host.to_ascii_lowercase();
    host.strip_suffix(site)
        .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
}

fn address(entry: &Value) -> Option<&str> {
    let link = get(entry, "link").as_str()?.trim();
    link.starts_with("http").then_some(link)
}

/// An address without its fragment and what leads to the same page:
/// documentation has `/release-notes` also as `/release-notes.md`.
fn page(address: &str) -> Cow<'_, str> {
    let address = address.split('#').next().unwrap_or(address);
    let address = address.trim_end_matches('/');
    let address = address.strip_suffix(".md").unwrap_or(address);
    match address.strip_prefix("http://") {
        Some(rest) => format!("https://{rest}").into(),
        None => address.into(),
    }
}

/// The address of a file and the way to the field with the text.
pub fn place(at: &str) -> Option<(&str, &str)> {
    at.split_once('#')
        .filter(|(address, field)| address.starts_with("https://") && !field.is_empty())
}

/// A text without the words before it on what a warranty does not cover:
/// 1,900 characters above the notes of AMD's RAID driver. `None`: it has none.
pub fn without_warranty(text: &str) -> Option<&str> {
    if !text.starts_with("WARNING:") {
        return None;
    }
    let notes = text.find("\n**")?;
    text[..notes]
        .contains("WARRANTY")
        .then_some(text[notes..].trim_start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn all(source: &str, links: &[&str]) -> Vec<bool> {
        let items: Vec<Value> = links.iter().map(|link| json!({ "link": link })).collect();
        let whole = |item| of(source, item, items.iter()) == Text::Whole;
        items.iter().map(whole).collect()
    }

    #[test]
    fn what_a_warranty_does_not_cover_is_no_news() {
        let warning = "WARNING: AMD processors are to be used as they are.\nDAMAGES ARE NOT COVERED UNDER ANY AMD PRODUCT WARRANTY.";
        let notes = "**Release Highlights**\n• Added security fixes.";
        let text = format!("{warning}\n\n{notes}");
        assert_eq!(without_warranty(&text), Some(notes));
        assert_eq!(without_warranty(warning), None);
        assert_eq!(without_warranty(notes), None);
        assert_eq!(
            without_warranty("WARNING: back up first.\n\n**Steps**\n• One"),
            None
        );
    }

    #[test]
    fn entries_of_one_page() {
        // The list's own page, with parts of it or without.
        let page = "https://a.example/changelog";
        let part = "https://a.example/changelog/#v2";
        assert_eq!(
            all(page, &[part, "https://a.example/blog/x"]),
            [true, false]
        );
        assert_eq!(all("http://a.example/changelog.md", &[page]), [true]);
        // Pages that say no more, or do not want to be asked.
        let build = "https://steamdb.info/patchnotes/1/";
        let video = "https://www.youtube.com/watch?v=1";
        let release = "https://github.com/a/b/releases/tag/v1";
        let some = [build, video, release];
        assert_eq!(all("https://a.example/rss", &some), [true, true, false]);
        assert!(all("https://github.com/a/b/releases.atom", &[release])[0]);
        assert!(may_ask("https://notsteamdb.info/1") && !may_ask("https://SteamDB.info"));
        // Another page with most of them.
        let feed = "https://a.example/feed.xml";
        let kernel = "https://www.kernel.example/";
        assert_eq!(all(feed, &[kernel; 4]), [true; 4]);
        // One that is listed twice, parts of another page, and none.
        let (one, two) = ("https://a.example/1", "https://a.example/2");
        assert_eq!(all(feed, &[one, one, two]), [false; 3]);
        assert_eq!(
            all(feed, &[one, one, one, two, two, two, "https://a.example/3"]),
            [false; 7]
        );
        let parts = [
            "https://b.example/l#1",
            "https://b.example/l#2",
            "https://b.example/l#3",
        ];
        assert_eq!(all(feed, &parts), [false; 3]);
        assert_eq!(all(feed, &["", ""]), [false; 2]);
    }

    #[test]
    fn what_a_source_says() {
        let feed = "https://a.example/x";
        let text = |whole: Value| -> String {
            let entry = json!({ "link": feed, "whole": whole });
            format!("{:?}", of(feed, &entry, std::iter::once(&entry)))
        };
        assert_eq!(text(json!(true)), "Whole");
        assert_eq!(text(json!(false)), "Summary");
        let file = "https://a.example/1.json#a/b";
        assert_eq!(text(json!(file)), format!("At({file:?})"));
        assert_eq!(text(Value::Null), "Whole");
        assert_eq!(place(file), Some(("https://a.example/1.json", "a/b")));
        assert_eq!(place("https://a.example/1.json"), None);
        assert_eq!(place("file:///etc/passwd#a"), None);
    }
}
