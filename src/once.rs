//! An entry that two feeds of a channel have is posted once
//! (`Settings.OncePerChannel`): a site's feed and its section's, a deal in
//! "hot" and in its group, a commit on two branches, a planet and the blog it
//! collects. An entry is known by its identity per feed, so the second feed's
//! copy was new.
//!
//! A free game that two sources list (the store's own list and GamerPower)
//! has another address and title in each: there the store and the game's name
//! tell, for some weeks (`free_games::giveaway`).
//!
//! What was posted is remembered while the worker runs. The newest of it is
//! written into `cache.json` with every post (`__xfeeder.posted`), and for
//! Discord `sent.json` knows its last 2,000 messages.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Mutex;

use serde_json::{Value, json};
use sha1::{Digest, Sha1};

use crate::free_games::giveaway;

/// Posts remembered while the worker runs, and those kept in `cache.json`,
/// which is written after every post.
const LIMIT: usize = 2_000;
const KEPT: usize = 100;
/// Characters of a title that are compared.
const TITLE: usize = 160;
/// Days after which a game that is given away again is another giveaway.
const GIVEAWAY: i64 = 30;

struct Post {
    /// The channel and the kind of target, the feed, and the entry: hashes.
    place: String,
    feed: String,
    entry: String,
    /// `words` of the title. A giveaway is noted a second time, with its kind
    /// as the entry, and here the day and the game.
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

    /// The game, if this notes a giveaway of the last weeks.
    fn game(&self, today: i64) -> Option<&str> {
        let (day, game) = self.title.split_once(' ')?;
        let days = today - day.parse::<i64>().ok()?;
        (0..=GIVEAWAY).contains(&days).then_some(game)
    }
}

/// Days since 1970.
fn today() -> i64 {
    chrono::Utc::now().timestamp() / 86_400
}

fn title(entry: &Value) -> String {
    crate::js::to_string_or_empty(crate::js::get(entry, "title"))
}

/// Whether an entry of another feed is the same: one address and title, or
/// the same giveaway.
pub fn same_entry(a: (&str, &Value), b: (&str, &Value)) -> bool {
    let same_giveaway = || match (giveaway(a.1), giveaway(b.1)) {
        (Some((kind, one)), Some((other, two))) => kind == other && same_game(&kind, &one, &two),
        _ => false,
    };
    a.0 == b.0 && !a.0.is_empty() && same(&words(&title(a.1)), &words(&title(b.1)))
        || same_giveaway()
}

/// The stores leave the game out of an add-on's name, or add its subtitle:
/// one name has all words of the other, in their order.
fn same_game(kind: &str, a: &str, b: &str) -> bool {
    let (short, long) = if a.len() < b.len() { (a, b) } else { (b, a) };
    let mut rest = long.split(' ');
    short == long
        || kind.ends_with("dlc")
            && short.split(' ').count() >= 3
            && short.split(' ').all(|word| rest.any(|other| other == word))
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

    /// The newest posts and the latest giveaways, for `cache.json`.
    pub fn kept(&self) -> Value {
        let today = today();
        let posts = self.0.lock().expect("lock");
        let newest = posts.len().saturating_sub(KEPT);
        posts
            .iter()
            .enumerate()
            .filter(|(index, post)| *index >= newest || post.game(today).is_some())
            .map(|(_, post)| post.text())
            .collect()
    }

    /// The entry of the feed `source` went to `target`.
    pub fn note(&self, channel: &str, target: &str, source: &str, identity: &str, entry: &Value) {
        if identity.is_empty() {
            return;
        }
        let post = Post::new(channel, target, source, identity, &title(entry));
        let given = giveaway(entry).map(|(kind, game)| Post {
            title: format!("{} {game}", today()),
            ..Post::new(channel, target, source, &kind, "")
        });
        let mut posts = self.0.lock().expect("lock");
        posts.push_back(post);
        posts.extend(given);
        while posts.len() > LIMIT {
            posts.pop_front();
        }
    }

    /// Whether the entry was posted to `target` from another feed of the
    /// channel.
    pub fn by_another(
        &self,
        channel: &str,
        target: &str,
        source: &str,
        identity: &str,
        entry: &Value,
    ) -> bool {
        if identity.is_empty() {
            return false;
        }
        let this = Post::new(channel, target, source, identity, &title(entry));
        let given = giveaway(entry).map(|(kind, game)| (short(&kind), kind, game));
        let today = today();
        let same_post = |post: &Post| {
            post.entry == this.entry && same(&post.title, &this.title)
                || given.as_ref().is_some_and(|(entry, kind, game)| {
                    post.entry == *entry
                        && post
                            .game(today)
                            .is_some_and(|other| same_game(kind, other, game))
                })
        };
        let known = self
            .0
            .lock()
            .expect("lock")
            .iter()
            .any(|post| post.place == this.place && post.feed != this.feed && same_post(post));
        let since = (today - GIVEAWAY) * 86_400_000;
        known
            || target == "webhook"
                && crate::sent::select(|record| {
                    record.channel == channel
                        && record.source != source
                        && (record.identity == identity
                            || given.is_some() && record.sent_at >= since)
                })
                .iter()
                .any(|record| same_entry((&record.identity, &record.entry), (identity, entry)))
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
pub fn words(title: &str) -> String {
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
            let entry = json!({ "title": title });
            posted.by_another(channel, target, source, "https://a.example/1", &entry)
        };
        let deal = json!({ "title": "A deal, 9 zł" });
        let note = |id: &str| posted.note("news", "telegram", "hot", id, &deal);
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
        assert!(!posted.by_another("news", "telegram", "games", "", &deal));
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

    fn offer(title: &str, categories: &[&str]) -> Value {
        json!({ "title": title, "categories": categories, "offer": { "status": categories[0] } })
    }

    #[test]
    fn a_giveaway_of_two_sources() {
        let store = offer("Vampire Party™", &["Free now", "Steam"]);
        let copy = offer(
            "Vampire Party (Steam) Giveaway",
            &["Free now", "PC", "Steam"],
        );
        let posted = Posted::default();
        let ask = |posted: &Posted, channel: &str, source: &str, entry: &Value| {
            posted.by_another(channel, "telegram", source, "gamerpower/1", entry)
        };
        posted.note("games", "telegram", "steam", "steam/1", &store);
        assert!(ask(&posted, "games", "gamerpower", &copy));
        assert!(!ask(&posted, "other", "gamerpower", &copy));
        assert!(
            !ask(&posted, "games", "steam", &copy),
            "the store has it again"
        );
        let other = |title: &str, categories: &[&str]| {
            !ask(&posted, "games", "gamerpower", &offer(title, categories))
        };
        assert!(other(
            "Vampire Party (Epic Games) Giveaway",
            &["Free now", "Epic Games Store"]
        ));
        assert!(other(
            "Vampire Party 2 (Steam) Giveaway",
            &["Free now", "Steam"]
        ));
        assert!(other(
            "Vampire Party (Steam) DLC Giveaway",
            &["Free now", "Steam", "DLC"]
        ));
        assert!(other(
            "Vampire Party (Steam) Key Giveaway",
            &["Free now", "Steam"]
        ));
        assert!(other("Vampire Party", &["Sale", "Steam"]));

        // After a restart it is known longer than the last posts are.
        for i in 0..KEPT {
            posted.note("news", "telegram", "blog", &format!("{i}"), &json!({}));
        }
        let kept = posted.kept();
        assert_eq!(kept.as_array().unwrap().len(), KEPT + 1);
        let next = Posted::from_kept(&kept);
        assert!(ask(&next, "games", "gamerpower", &copy));
        assert!(!next.by_another("games", "telegram", "other", "steam/1", &json!({})));

        // Given away again after some weeks.
        let day = today();
        let later = kept
            .to_string()
            .replace(&format!("{day} vampire"), &format!("{} vampire", day - 31));
        let later = Posted::from_kept(&serde_json::from_str(&later).unwrap());
        assert!(!ask(&later, "games", "gamerpower", &copy));
        assert_eq!(later.kept().as_array().unwrap().len(), KEPT);
    }

    #[test]
    fn names_of_one_game() {
        let same = |a: &str, b: &str| {
            let entry = |title| offer(title, &["Free now", "Steam", "DLC"]);
            same_entry(("1", &entry(a)), ("2", &entry(b)))
        };
        // Steam and GamerPower on 2026-12-23.
        assert!(same(
            "Avatar Legends: The Fighting Game - Tagah Character Pack",
            "Avatar Legends: Tagah Character Pack (Steam) DLC Giveaway"
        ));
        assert!(same(
            "Train Sim World® 7: Metrolink Holiday Train Pack",
            "Train Sim World 7: Metrolink Holiday Train Pack (Steam) Giveaway"
        ));
        assert!(same(
            "The Holiday Express",
            "Train Simulator Classic: The Holiday Express (Steam) DLC Giveaway"
        ));
        assert!(!same("The Holiday Express", "The Express of the Holiday"));
        assert!(!same("Starter Pack", "World of Tanks: Starter Pack"));

        let game = |title| offer(title, &["Free now", "Steam"]);
        assert!(
            !same_entry(
                ("1", &game("Train Simulator Classic")),
                ("2", &game("Train Simulator Classic: The Holiday Express"))
            ),
            "a game's name must be the whole name"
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
