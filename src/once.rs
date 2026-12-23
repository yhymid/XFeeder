//! An entry that two feeds of a channel have is posted once
//! (`Settings.OncePerChannel`): a site's feed and its section's, a deal in
//! "hot" and in its group, a commit on two branches, a planet and the blog it
//! collects. An entry is known by its identity per feed, so the second feed's
//! copy was new.
//!
//! Which feed posted what is remembered while the worker runs; for Discord
//! `sent.json` knows it longer (its newest 2,000 messages).

use std::collections::VecDeque;
use std::sync::Mutex;

use serde_json::{Value, json};

/// Posts remembered here.
const LIMIT: usize = 2_000;

struct Post {
    channel: String,
    target: &'static str,
    source: String,
    identity: String,
    title: String,
}

#[derive(Default)]
pub struct Posted(Mutex<VecDeque<Post>>);

/// On unless `false`.
pub fn enabled(root: &Value) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "OncePerChannel") != &json!(false)
}

impl Posted {
    /// The entry of the feed `source` went to `target`.
    pub fn note(
        &self,
        channel: &str,
        target: &'static str,
        source: &str,
        identity: &str,
        title: &str,
    ) {
        if identity.is_empty() {
            return;
        }
        let mut posts = self.0.lock().expect("lock");
        if posts.len() >= LIMIT {
            posts.pop_front();
        }
        posts.push_back(Post {
            channel: channel.to_string(),
            target,
            source: source.to_string(),
            identity: identity.to_string(),
            title: title.to_string(),
        });
    }

    /// The other feed of the channel this entry was posted from, if one did.
    pub fn by_another(
        &self,
        channel: &str,
        target: &'static str,
        source: &str,
        identity: &str,
        title: &str,
    ) -> Option<String> {
        if identity.is_empty() {
            return None;
        }
        let known = self.0.lock().expect("lock").iter().rev().find_map(|post| {
            (post.identity == identity
                && post.source != source
                && post.channel == channel
                && post.target == target
                && same_title(&post.title, title))
            .then(|| post.source.clone())
        });
        if known.is_some() || target != "webhook" {
            return known;
        }
        let messages = crate::sent::select(|record| {
            record.identity == identity && record.source != source && record.channel == channel
        });
        messages.into_iter().rev().find_map(|record| {
            let other = crate::js::to_string_or_empty(crate::js::get(&record.entry, "title"));
            same_title(&other, title).then_some(record.source)
        })
    }
}

/// A feed may add its own to a title ("KDE Blogs: This Week in Plasma").
/// Entries with one address and other titles are not the same: a page that
/// tells one thing after another.
fn same_title(a: &str, b: &str) -> bool {
    let plain = |title: &str| {
        let words = title.split(|c: char| !c.is_alphanumeric());
        let words: Vec<String> = words
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect();
        format!(" {} ", words.join(" "))
    };
    let (a, b) = (plain(a), plain(b));
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long || short.len() >= 12 && long.contains(&short)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_that_are_the_same() {
        assert!(same_title("SteamOS 3.9.10", "SteamOS 3.9.10"));
        assert!(same_title(
            "This Week in Plasma: better *tiling*",
            "KDE Blogs: This week in Plasma — better tiling"
        ));
        assert!(!same_title("All systems operational", "Elevated errors"));
        assert!(!same_title("Update 1.2", "Update 1.21"), "whole words");
        assert!(!same_title("New", "New York"), "too short to tell");
        assert!(same_title("", ""));
    }

    #[test]
    fn the_other_feed_is_found() {
        let posted = Posted::default();
        let ask = |channel: &str, target, source: &str, title: &str| {
            posted.by_another(channel, target, source, "https://a.example/1", title)
        };
        posted.note("news", "telegram", "hot", "https://a.example/1", "A deal");
        assert_eq!(
            ask("news", "telegram", "games", "A deal"),
            Some("hot".into())
        );
        assert_eq!(ask("news", "telegram", "hot", "A deal"), None, "its own");
        assert_eq!(ask("news", "slack", "games", "A deal"), None);
        assert_eq!(ask("other", "telegram", "games", "A deal"), None);
        assert_eq!(ask("news", "telegram", "games", "Something else"), None);
        for i in 0..LIMIT {
            posted.note("news", "telegram", "hot", &format!("{i}"), "x");
        }
        assert_eq!(
            ask("news", "telegram", "games", "A deal"),
            None,
            "forgotten"
        );
        assert_eq!(posted.0.lock().unwrap().len(), LIMIT);
        posted.note("news", "telegram", "hot", "", "A deal");
        assert_eq!(
            posted.by_another("news", "telegram", "games", "", "A deal"),
            None
        );
    }

    #[test]
    fn on_unless_false() {
        assert!(enabled(&json!({})));
        assert!(!enabled(
            &json!({ "Settings": { "OncePerChannel": false } })
        ));
    }
}
