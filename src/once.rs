//! An entry that two feeds of a channel have is posted once
//! (`Settings.OncePerChannel`): a site's feed and its section's, a deal in
//! "hot" and in its group, a commit on two branches, a planet and the blog it
//! collects. An entry is known by its identity per feed, so the second feed's
//! copy was new.
//!
//! What was posted is remembered while the worker runs. The newest of it is
//! written into `cache.json` with every post (`__xfeeder.posted`), and for
//! Discord `sent.json` knows its last 2,000 messages.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};

/// Posts remembered while the worker runs, and those kept in `cache.json`,
/// which is written after every post.
const LIMIT: usize = 2_000;
const KEPT: usize = 100;
/// Characters of a title that are compared.
const TITLE: usize = 160;

struct Post {
    /// The channel and the kind of target, the feed, and the entry: hashes.
    place: String,
    feed: String,
    entry: String,
    /// `words` of the title.
    title: String,
}

impl Post {
    fn new(channel: &str, target: &str, source: &str, identity: &str, title: &str) -> Self {
        Self {
            place: place(channel, target),
            feed: short(source),
            entry: short(identity),
            title: words(title),
        }
    }

    fn read(text: &str) -> Option<Self> {
        let mut parts = text.splitn(4, ' ').map(str::to_string);
        Some(Self {
            place: parts.next()?,
            feed: parts.next()?,
            entry: parts.next()?,
            title: parts.next()?,
        })
    }

    fn text(&self) -> String {
        format!("{} {} {} {}", self.place, self.feed, self.entry, self.title)
    }
}

fn short(text: &str) -> String {
    hex::encode(&Sha1::digest(text.as_bytes())[..6])
}

fn place(channel: &str, target: &str) -> String {
    short(&format!("{channel}\n{target}"))
}

#[derive(Default)]
pub struct Posted(Mutex<VecDeque<Post>>);

/// On unless `false`.
pub fn enabled(root: &Value) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "OncePerChannel") != &json!(false)
}

impl Posted {
    /// What an earlier run noted (`kept`).
    pub fn from_kept(kept: &Value) -> Self {
        let posts = kept.as_array().into_iter().flatten();
        let posts = posts
            .filter_map(|post| Post::read(post.as_str()?))
            .collect();
        Self(Mutex::new(posts))
    }

    /// The newest posts, for `cache.json`.
    pub fn kept(&self) -> Value {
        let posts = self.0.lock().expect("lock");
        let skip = posts.len().saturating_sub(KEPT);
        posts.iter().skip(skip).map(Post::text).collect()
    }

    /// The entry of the feed `source` went to `target`.
    pub fn note(&self, channel: &str, target: &str, source: &str, identity: &str, title: &str) {
        if identity.is_empty() {
            return;
        }
        let post = Post::new(channel, target, source, identity, title);
        let mut posts = self.0.lock().expect("lock");
        if posts.len() >= LIMIT {
            posts.pop_front();
        }
        posts.push_back(post);
    }

    /// Whether the entry was posted to `target` from another feed of the
    /// channel.
    pub fn by_another(
        &self,
        channel: &str,
        target: &str,
        source: &str,
        identity: &str,
        title: &str,
    ) -> bool {
        if identity.is_empty() {
            return false;
        }
        let this = Post::new(channel, target, source, identity, title);
        let known = self.0.lock().expect("lock").iter().any(|post| {
            post.entry == this.entry
                && post.feed != this.feed
                && post.place == this.place
                && same(&post.title, &this.title)
        });
        known
            || target == "webhook"
                && crate::sent::select(|record| {
                    record.identity == identity
                        && record.source != source
                        && record.channel == channel
                })
                .iter()
                .any(|record| {
                    let other = crate::js::get(&record.entry, "title");
                    same(&words(&crate::js::to_string_or_empty(other)), &this.title)
                })
    }

    /// Channels got other keys: from → to, all at once. `feeds`: only what
    /// was posted from these.
    pub fn rename(
        &self,
        keys: &HashMap<String, String>,
        targets: &[&str],
        feeds: Option<&HashSet<String>>,
    ) {
        let places: HashMap<String, String> = keys
            .iter()
            .flat_map(|(from, to)| targets.iter().map(move |t| (place(from, t), place(to, t))))
            .collect();
        let feeds: Option<HashSet<String>> = feeds.map(|f| f.iter().map(|f| short(f)).collect());
        for post in self.0.lock().expect("lock").iter_mut() {
            if let Some(to) = places.get(&post.place)
                && feeds
                    .as_ref()
                    .is_none_or(|feeds| feeds.contains(&post.feed))
            {
                post.place.clone_from(to);
            }
        }
    }
}

/// The words of a title, small and with one space between them.
fn words(title: &str) -> String {
    let words = title.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join(" ").chars().take(TITLE).collect()
}

/// A feed may add its own to a title ("KDE Blogs: This Week in Plasma").
/// Entries with one address and other titles are not the same: a page that
/// tells one thing after another.
fn same(a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    short == long || short.len() >= 10 && format!(" {long} ").contains(&format!(" {short} "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_that_are_the_same() {
        let same = |a: &str, b: &str| same(&words(a), &words(b));
        assert!(same("SteamOS 3.9.10", "SteamOS 3.9.10"));
        assert!(same(
            "This Week in Plasma: better *tiling*",
            "KDE Blogs: This week in Plasma — better tiling"
        ));
        assert!(!same("All systems operational", "Elevated errors"));
        assert!(!same("Update 1.2.3.4", "Update 1.2.3.45"), "whole words");
        assert!(!same("New", "New York"), "too short to tell");
        assert!(same("", ""));
    }

    #[test]
    fn the_other_feed_is_found() {
        let posted = Posted::default();
        let ask = |posted: &Posted, channel: &str, target: &str, source: &str, title: &str| {
            posted.by_another(channel, target, source, "https://a.example/1", title)
        };
        let note = |id: &str| posted.note("news", "telegram", "hot", id, "A deal, 9 zł");
        note("https://a.example/1");
        note("");
        assert!(ask(&posted, "news", "telegram", "games", "A deal, 9 zł"));
        assert!(
            !ask(&posted, "news", "telegram", "hot", "A deal, 9 zł"),
            "its own"
        );
        assert!(!ask(&posted, "news", "slack", "games", "A deal, 9 zł"));
        assert!(!ask(&posted, "other", "telegram", "games", "A deal, 9 zł"));
        assert!(!ask(&posted, "news", "telegram", "games", "Something else"));
        assert!(!posted.by_another("news", "telegram", "games", "", "A deal, 9 zł"));
        // In the next run, and under the channel's new name.
        let next = Posted::from_kept(&posted.kept());
        assert!(ask(&next, "news", "telegram", "games", "A deal, 9 zł"));
        let keys = |a: &str, b: &str| (a.to_string(), b.to_string());
        next.rename(
            &[keys("news", "deals"), keys("deals", "news")].into(),
            &["slack", "telegram"],
            None,
        );
        assert!(!ask(&next, "news", "telegram", "games", "A deal, 9 zł"));
        assert!(ask(&next, "deals", "telegram", "games", "A deal, 9 zł"));
        for i in 0..LIMIT {
            note(&format!("{i}"));
        }
        assert!(
            !ask(&posted, "news", "telegram", "games", "A deal, 9 zł"),
            "forgotten"
        );
        assert_eq!(posted.0.lock().unwrap().len(), LIMIT);
        let kept = posted.kept();
        assert_eq!(kept.as_array().unwrap().len(), KEPT);
        assert!(kept.to_string().len() < 8_000, "{}", kept.to_string().len());
        assert!(
            Posted::from_kept(&json!(["odd", 1, "a b c d e"]))
                .0
                .lock()
                .unwrap()
                .len()
                == 1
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
