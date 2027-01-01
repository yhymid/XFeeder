//! A feed of several channels is asked once (`Settings.ShareFeeds`).
//!
//! Each channel checks its feeds on its own. A feed that stands in two, in the
//! one that posts its articles and in the one that lists them once a day, was
//! asked twice, often within two minutes: on 26 December 2026 the live run
//! asked the 61 feeds of two channels half as often again as the others. What
//! one check has read and saved now does for the next channel too, as after an
//! answer "not modified", and a channel whose feed has something new by the
//! check of another is checked at once (`AdaptivePolling`). One that comes
//! while another is still asking waits for that answer: two at once were two
//! requests, and when they brought two states of the feed, the older one could
//! be saved last.
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::js;
use crate::state::BodyKey;

/// What was read this long ago does for a channel that posts at once.
const FRESH: u64 = 120_000;

/// The last read of a feed, by whichever channel.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    pub at: u64,
    /// The body that its saved entries are from, when that is known.
    pub body: Option<BodyKey>,
    /// The feed that the page led to.
    pub source: Option<String>,
}

/// What a read says about the one before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum News {
    /// There was none since the worker runs.
    First,
    Same,
    New,
}

#[derive(Default)]
pub struct Reads {
    last: Mutex<HashMap<String, Read>>,
    /// Held by the channel that asks for a feed.
    asked: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    /// Feeds whose last read failed: when, and how.
    failed: Mutex<HashMap<String, (u64, String)>>,
}

fn locked<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub fn enabled(root: &Value) -> bool {
    js::get(js::get(root, "Settings"), "ShareFeeds") != &Value::Bool(false)
}

/// How old a read may be for a channel that is checked every `every` ms. One
/// that only collects (`DigestAt`, `QuietHours.Collect`) is in no hurry.
pub fn fresh_for(every: u64, collects: bool) -> u64 {
    match collects {
        true => every / 2,
        false => (every / 4).min(FRESH),
    }
}

impl Reads {
    fn of(&self) -> std::sync::MutexGuard<'_, HashMap<String, Read>> {
        locked(&self.last)
    }

    /// Waits until no other channel asks for the feed. Who has this asks for
    /// it, notes what was read and lets go; nothing else may be waited for
    /// meanwhile.
    pub async fn alone(&self, url: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let asked = locked(&self.asked)
            .entry(url.to_string())
            .or_default()
            .clone();
        asked.lock_owned().await
    }

    /// The last read of a feed, when it is not older than `fresh` ms.
    pub fn fresh(&self, url: &str, now: u64, fresh: u64) -> Option<Read> {
        let read = self.of().get(url).cloned()?;
        // (A clock that was set back says nothing.)
        let age = now.checked_sub(read.at)?;
        (age <= fresh).then(|| {
            crate::diag::expert("feed.shared", json!({ "url": url, "ageMs": age }));
            read
        })
    }

    /// Whether a feed was read since the worker runs.
    pub fn has(&self, url: &str) -> bool {
        self.of().contains_key(url)
    }

    /// Notes what was read just now. `same`: the site says that it is what it
    /// was before.
    pub fn note(&self, url: &str, read: Read, same: bool) -> News {
        locked(&self.failed).remove(url);
        let body = read.body;
        match self.of().insert(url.to_string(), read) {
            None => News::First,
            // (An answer whose entries depend on the time has no known body.)
            Some(before) if !same && (body.is_none() || before.body != body) => News::New,
            Some(_) => News::Same,
        }
    }

    /// The feed is asked again (what it gave is not saved, or somebody wants
    /// to know).
    pub fn forget(&self, url: &str) {
        self.of().remove(url);
        locked(&self.failed).remove(url);
    }

    /// The feed could not be read.
    pub fn fail(&self, url: &str, at: u64, failure: &str) {
        self.forget(url);
        locked(&self.failed).insert(url.to_string(), (at, failure.to_string()));
    }

    /// Why the feed could not be read since then. Who has waited for another
    /// channel meanwhile would wait as long again for the same.
    pub fn failure_since(&self, url: &str, since: u64) -> Option<String> {
        let failed = locked(&self.failed);
        let (at, failure) = failed.get(url)?;
        (*at >= since).then(|| failure.clone())
    }

    /// Feeds that are no longer in several channels go.
    pub fn keep(&self, feeds: &HashSet<String>) {
        self.of().retain(|url, _| feeds.contains(url));
        locked(&self.asked).retain(|url, _| feeds.contains(url));
        locked(&self.failed).retain(|url, _| feeds.contains(url));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_read_does_for_a_while() {
        let reads = Reads::default();
        let read = |at: u64, body: BodyKey| Read {
            at,
            body: Some(body),
            source: None,
        };
        let url = "https://a.example/feed";
        assert_eq!(reads.fresh(url, 1_000, FRESH), None);
        assert_eq!(reads.note(url, read(1_000, 1), true), News::First);
        assert_eq!(reads.fresh(url, 1_000 + FRESH, FRESH), Some(read(1_000, 1)));
        assert_eq!(reads.fresh(url, 1_001 + FRESH, FRESH), None);
        assert_eq!(reads.fresh(url, 999, FRESH), None);
        assert_eq!(reads.note(url, read(200_000, 1), false), News::Same);
        assert_eq!(reads.note(url, read(300_000, 2), false), News::New);
        let unknown = |at: u64| Read {
            at,
            body: None,
            source: None,
        };
        assert_eq!(reads.note(url, unknown(300_000), true), News::Same);
        assert_eq!(reads.note(url, unknown(300_000), false), News::New);
        reads.keep(&HashSet::from([url.to_string()]));
        assert!(reads.fresh(url, 300_000, FRESH).is_some());
        reads.fail(url, 400_000, "no answer");
        assert_eq!(reads.fresh(url, 300_000, FRESH), None);
        let why = Some("no answer".to_string());
        assert_eq!(reads.failure_since(url, 400_000), why);
        assert_eq!(reads.failure_since(url, 400_001), None);
        reads.note(url, unknown(500_000), false);
        assert_eq!(reads.failure_since(url, 0), None);
    }

    #[tokio::test]
    async fn one_channel_at_a_time_asks_for_a_feed() {
        let (reads, url) = (Reads::default(), "https://a.example/feed");
        let asking = reads.alone(url).await;
        // Another feed is not held up, this one is.
        let other = std::time::Duration::from_millis(20);
        let soon = |url: &'static str| tokio::time::timeout(other, reads.alone(url));
        assert!(soon("https://b.example/feed").await.is_ok());
        assert!(soon(url).await.is_err());
        drop(asking);
        assert!(soon(url).await.is_ok());
        // One whose check is stopped lets go as well.
        let asking = tokio::spawn({
            let asking = reads.alone(url).await;
            async move {
                let _asking = asking;
                std::future::pending::<()>().await;
            }
        });
        assert!(soon(url).await.is_err());
        asking.abort();
        assert!(soon(url).await.is_ok());
        reads.keep(&HashSet::new());
        assert!(locked(&reads.asked).is_empty());
    }

    #[test]
    fn how_old_it_may_be() {
        let minutes = |n: u64| n * 60_000;
        assert_eq!(fresh_for(minutes(5), false), 75_000);
        assert_eq!(fresh_for(minutes(30), false), FRESH);
        assert_eq!(fresh_for(minutes(30), true), minutes(15));
    }

    #[test]
    fn it_is_on() {
        assert!(enabled(&json!({})));
        assert!(!enabled(&json!({ "Settings": { "ShareFeeds": false } })));
    }
}
