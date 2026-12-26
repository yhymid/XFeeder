//! A feed that makes XFeeder itself stop (`Settings.SkipCrashingFeeds`, on
//! unless `false`, read at start).
//!
//! An error in the program, a panic, ends it. systemd or Docker starts it
//! again a few seconds later, it reads the same feed and ends again: one feed
//! with something nobody thought of, and none of the others is posted any
//! more. Nor did the message say which one it was.
//!
//! So the work on a feed runs inside [`on`], a panic in there writes its
//! address to a small file next to `cache.json` (`cache.stopped.json`), and
//! the next worker leaves that feed alone: for 6 hours, for 12 when it does it
//! again, for a day from then on. The other feeds go on.
//!
//! (Panics that are caught, `panic = "unwind"`, would save the restart: 1.4 MB
//! more of program, 10 %, for something that should never happen.)
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::Value;

const HOUR_MS: u64 = 60 * 60 * 1000;
/// A feed that was fine for that long starts from 6 hours again.
const FORGET_MS: u64 = 30 * 24 * HOUR_MS;

tokio::task_local! {
    static FEED: String;
}

/// Where a panic is written (once per program).
static FILE: OnceLock<PathBuf> = OnceLock::new();

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stop {
    pub times: u32,
    /// The last time (ms).
    pub at: u64,
    /// `src/text.rs:2970: … overflowed`.
    pub error: String,
}

impl Stop {
    /// Until when the feed is left alone.
    pub fn until(&self) -> u64 {
        let hours = match self.times {
            0 | 1 => 6,
            2 => 12,
            _ => 24,
        };
        self.at.saturating_add(hours * HOUR_MS)
    }
}

pub fn enabled(root: &Value) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "SkipCrashingFeeds") != &Value::Bool(false)
}

/// Runs `work`, which is for the feed `url`.
pub async fn on<F: Future>(url: &str, work: F) -> F::Output {
    FEED.scope(url.to_string(), work).await
}

fn path_for(cache: &Path) -> PathBuf {
    let stem = cache.file_stem().and_then(|s| s.to_str());
    cache.with_file_name(format!("{}.stopped.json", stem.unwrap_or("cache")))
}

fn read(file: &Path) -> BTreeMap<String, Stop> {
    std::fs::read(file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default()
}

/// Notes that the work on `feed` ended the program.
fn note(file: &Path, feed: &str, error: String, now: u64) -> std::io::Result<Stop> {
    let mut stops = read(file);
    stops.retain(|_, stop| now.saturating_sub(stop.at) < FORGET_MS);
    let stop = stops.entry(feed.to_string()).or_default();
    *stop = Stop {
        times: stop.times.saturating_add(1),
        at: now,
        error,
    };
    let stop = stop.clone();
    let text = serde_json::to_vec_pretty(&stops)?;
    crate::state::write_atomic(file, &text, 0o600)?;
    Ok(stop)
}

/// The feeds that are left alone at `now`, from the worker that stopped.
pub fn left_alone(cache: &Path, now: u64) -> Vec<(String, Stop)> {
    // (A time to come is from a clock that was set back since.)
    let waits = |stop: &Stop| stop.at <= now && stop.until() > now;
    let stops = read(&path_for(cache)).into_iter();
    stops.filter(|(_, stop)| waits(stop)).collect()
}

/// All that XFeeder stopped at in the last month (`trouble`).
pub fn known() -> Vec<(String, Stop)> {
    let Some(file) = FILE.get() else {
        return Vec::new();
    };
    let now = chrono::Utc::now().timestamp_millis() as u64;
    let lately = |stop: &Stop| stop.at <= now && now - stop.at < FORGET_MS;
    let stops = read(file).into_iter();
    stops.filter(|(_, stop)| lately(stop)).collect()
}

/// The dashboard has the feed read again at once.
pub fn forget(feed: &str) {
    let Some(file) = FILE.get() else { return };
    let mut stops = read(file);
    if stops.remove(feed).is_some()
        && let Ok(text) = serde_json::to_vec_pretty(&stops)
    {
        let _ = crate::state::write_atomic(file, &text, 0o600);
    }
}

/// From now on a panic inside [`on`] is noted next to `cache`.
pub fn watch(cache: &Path) {
    if FILE.set(path_for(cache)).is_err() {
        return;
    }
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        // The usual message first: nothing below may keep it from the log.
        before(info);
        let (Ok(feed), Some(file)) = (FEED.try_with(Clone::clone), FILE.get()) else {
            return;
        };
        let place = info
            .location()
            .map(|at| format!("{}:{}: ", at.file(), at.line()))
            .unwrap_or_default();
        let payload = info.payload();
        let message = payload.downcast_ref::<&str>().copied();
        let message = message.or_else(|| payload.downcast_ref::<String>().map(String::as_str));
        let error = format!("{place}{}", message.unwrap_or("?"));
        let error = crate::js::prefix16(&crate::diag::sanitize_text(&error), 300).to_string();
        let now = chrono::Utc::now().timestamp_millis() as u64;
        let feed_shown = crate::diag::sanitize_url(&feed);
        let next = match note(file, &feed, error, now) {
            Ok(stop) => format!(
                "The next start leaves this feed alone for {} hours (Settings.SkipCrashingFeeds)",
                (stop.until() - now) / HOUR_MS
            ),
            Err(error) => format!("{} cannot be written: {error}", file.display()),
        };
        // (Not `crate::error!`: whoever panicked may hold its lock.)
        let _ = writeln!(
            std::io::stderr(),
            "[Crash] {feed_shown} made XFeeder stop. {next}."
        );
    }));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_feed_is_left_alone_for_longer_each_time() {
        let dir = std::env::temp_dir().join(format!("xf-stopper-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cache = dir.join("cache.json");
        let file = path_for(&cache);
        assert_eq!(file, dir.join("cache.stopped.json"));
        let (feed, other) = ("https://a.example/feed", "https://b.example/feed");
        let mut now = 1_797_000_000_000;
        assert!(left_alone(&cache, now).is_empty());
        for hours in [6, 12, 24, 24] {
            let stop = note(&file, feed, "src/x.rs:1: no".into(), now).unwrap();
            assert_eq!((stop.until() - now) / HOUR_MS, hours);
            let left = left_alone(&cache, now + hours * HOUR_MS - 1);
            assert_eq!(left, [(feed.to_string(), stop)]);
            now += hours * HOUR_MS;
            assert!(left_alone(&cache, now).is_empty());
        }
        // The clock was set back.
        assert!(left_alone(&cache, now - 48 * HOUR_MS).is_empty());
        // Another feed does not count for it, and a month makes it new.
        note(&file, other, "e".into(), now + 1).unwrap();
        assert_eq!(left_alone(&cache, now + 2).len(), 1);
        now += FORGET_MS;
        assert_eq!(note(&file, feed, "e".into(), now).unwrap().times, 1);
        assert_eq!(read(&file).len(), 2);
        // A damaged file holds nothing up.
        std::fs::write(&file, "{\"a\": 1").unwrap();
        assert!(left_alone(&cache, now).is_empty());
        assert_eq!(note(&file, feed, "e".into(), now).unwrap().times, 1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn a_panic_knows_whose_work_it_was() {
        let now = || FEED.try_with(Clone::clone).ok();
        let both = on("a", async {
            let inner = on("b", async { now() }).await;
            tokio::task::yield_now().await;
            (now(), inner)
        });
        let (after, other) = tokio::join!(both, on("c", async { now() }));
        assert_eq!(after, (Some("a".into()), Some("b".into())));
        assert_eq!(other, Some("c".into()));
        assert_eq!(now(), None);
    }
}
