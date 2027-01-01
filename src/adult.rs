//! Pictures that a feed marks as not for everybody
//! (`Settings.HideAdultPictures`).
//!
//! Media RSS rates what it lists, `<media:rating scheme="urn:simple">adult</…>`:
//! Mastodon at every picture of a post whose author called it sensitive,
//! DeviantArt at mature works, PeerTube at its films. In a post such pictures
//! and videos are blurred until somebody presses them (the spoilers of Discord
//! and Telegram); Slack and Mattermost know none, so there they are left out.
//! The entry has the category `Sensitive`, as those of Bluesky with a label
//! have, for `Filters`.

use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::js::{self, get};
use crate::text::node_text;
use crate::xmltree::as_list;

static ON: AtomicBool = AtomicBool::new(true);

/// `Settings.HideAdultPictures` (on unless `false`).
fn is_wanted(root: &Value) -> bool {
    get(get(root, "Settings"), "HideAdultPictures") != &json!(false)
}

pub fn set(root: &Value) {
    ON.store(is_wanted(root), Ordering::Relaxed);
}

/// Whether the elements of an entry have that rating: the entry itself, a
/// group, or one of their files.
fn is_rated(e: &Value) -> bool {
    let says = |node: &Value| {
        let is = |name: &str, value: &str| {
            let mut said = as_list(get(node, name)).into_iter().map(node_text);
            said.any(|said| said.trim().eq_ignore_ascii_case(value))
        };
        is("media:rating", "adult") || is("media:adult", "true")
    };
    let with_files =
        |node: &Value| says(node) || as_list(get(node, "media:content")).into_iter().any(says);
    with_files(e) || as_list(get(e, "media:group")).into_iter().any(with_files)
}

/// Notes the rating of an entry's elements at the entry.
pub fn attach_elements(entry: &mut Value, e: &Value) {
    if !is_rated(e) {
        return;
    }
    entry["adult"] = json!(true);
    let categories = get(entry, "categories").as_array();
    let mut categories = categories.cloned().unwrap_or_default();
    categories.push(json!("Sensitive"));
    entry["categories"] = json!(categories);
}

/// Whether the pictures of an entry are shown only to who asks for them.
pub fn hides(entry: &Value) -> bool {
    js::truthy(get(entry, "adult")) && ON.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The entry that XFeeder makes of an RSS item with these elements.
    fn entry(elements: &str) -> Value {
        let feed = format!(
            r#"<?xml version="1.0"?><rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel><title>A</title><link>https://a.example/@a</link><item><guid>https://a.example/@a/1</guid><link>https://a.example/@a/1</link><pubDate>Fri, 01 Jan 2027 10:00:00 +0000</pubDate><description>&lt;p&gt;Look&lt;/p&gt;</description>{elements}<category>art</category></item></channel></rss>"#
        );
        let body = crate::parsers::Body::new(feed);
        let items = crate::parsers::parse_xml("https://a.example/@a.rss", &body);
        items.into_iter().next().expect("an entry")
    }

    #[test]
    fn a_rating_is_read_wherever_it_stands() {
        let file = |inside: &str| {
            format!(
                r#"<media:content url="https://files.example/1.jpg" type="image/jpeg" medium="image">{inside}</media:content>"#
            )
        };
        let mastodon = |rating: &str| {
            file(&format!(
                r#"<media:rating scheme="urn:simple">{rating}</media:rating><media:description type="plain">A picture</media:description>"#
            ))
        };
        for elements in [
            mastodon("adult"),
            format!("{}{}", mastodon("nonadult"), mastodon("adult")),
            format!("<media:group>{}</media:group>", mastodon("Adult")),
            format!("<media:rating>adult</media:rating>{}", file("")),
            format!("<media:adult>true</media:adult>{}", file("")),
        ] {
            let entry = entry(&elements);
            assert!(hides(&entry), "{elements}");
            assert_eq!(entry["categories"], json!(["art", "Sensitive"]));
            assert_eq!(entry["enclosure"], "https://files.example/1.jpg");
        }
        for elements in [
            mastodon("nonadult"),
            file(""),
            String::new(),
            r#"<media:rating scheme="urn:mpaa">r adult</media:rating>"#.into(),
            "<media:adult>false</media:adult>".into(),
        ] {
            let entry = entry(&elements);
            assert!(!hides(&entry), "{elements}");
            assert!(entry.get("adult").is_none());
            assert_eq!(entry["categories"], json!(["art"]));
        }
        assert!(is_wanted(&json!({ "Settings": {} })));
        let off = json!({ "Settings": { "HideAdultPictures": false } });
        assert!(!is_wanted(&off));
    }
}
