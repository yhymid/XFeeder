//! Live mode for `steampics://` (`Settings.SteamPics.Live`).
//!
//! An anonymous connection to Steam (`steam_net`) asks every ~10 s which apps
//! changed since the last change number. When one of the configured apps did:
//!
//! - where Steam is asked directly (`steam_pics`), the same connection asks
//!   for the app's info at once and the channel is checked: a new build is
//!   posted some seconds after Steam has it. Nothing is asked for that did
//!   not change;
//! - where SteamCMD reads the info, it runs now instead of after
//!   `MinIntervalMinutes`.
//!
//! The answer is compared with the saved one as always, so live mode cannot
//! post twice or post anything else. When the connection fails it is made
//! again after a growing pause, and the normal interval keeps working
//! meanwhile.
//!
//! Wakes are at least `LiveMinSeconds` apart (120 with SteamCMD, 0 without):
//! changes in between are collected and sent with the next one. When Steam
//! says the change number is too old (after some three hours), every app is
//! asked about.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::steam_net::{Steam, Stream};
use crate::steam_pics::{self, Watch};

const POLL: Duration = Duration::from_secs(10);
const MAX_BACKOFF_SECS: u64 = 60;

/// ±50 % jitter so several instances do not reconnect in step.
fn jitter(base: Duration) -> Duration {
    let factor = 0.5 + rand::random::<f64>();
    base.mul_f64(factor)
}

/// Poll pause: never below `POLL` (Steam silently drops faster polling).
fn poll_pause() -> Duration {
    POLL.mul_f64(1.0 + rand::random::<f64>() * 0.5)
}

/// Kept across connections: the last change number asked for and the apps
/// that changed but were not woken yet, so a reconnect loses nothing (an N
/// that is too old makes Steam answer that any app may have changed).
#[derive(Default)]
struct Progress {
    n: u32,
    waiting: BTreeSet<u32>,
    last_wake: Option<Instant>,
    /// Since `n` this connection reads the info: before that somebody else
    /// did, some time before `n`.
    reads: bool,
}

enum End {
    Stopped,
    TurnedOff,
    Lost(String),
}

async fn pause(duration: Duration, stop: &CancellationToken) -> bool {
    tokio::select! {
        () = tokio::time::sleep(duration) => true,
        () = stop.cancelled() => false,
    }
}

/// The sources, while live mode is on.
fn watched() -> Option<std::sync::Arc<Watch>> {
    steam_pics::watch().filter(|watch| watch.live())
}

/// Runs until `stop` is cancelled. Idle (no connection) while live mode is
/// off or no `steampics://` source has been checked yet.
pub async fn run(stop: CancellationToken) {
    let mut attempt: u32 = 0;
    let mut progress = Progress::default();
    loop {
        if stop.is_cancelled() {
            return;
        }
        if watched().is_none() {
            if !pause(POLL, &stop).await {
                return;
            }
            continue;
        }
        let started = Instant::now();
        match Steam::connect(&stop).await {
            Err(error) => {
                crate::warn!("SteamLive", "cannot connect to Steam: {error}");
                disconnected(&error);
                crate::diag::expert(
                    "pics_live.disconnected",
                    json!({ "error": error, "uptimeS": 0 }),
                );
            }
            Ok(mut steam) => {
                crate::info!(
                    "SteamLive",
                    "connected to Steam (anonymous); asking for changes every ~10 s"
                );
                steam_pics::set_live_status(|s| {
                    s.insert("connected".into(), json!(true));
                    s.insert("connectedAt".into(), json!(crate::text::now_iso()));
                    s.remove("error");
                });
                crate::diag::expert(
                    "pics_live.connected",
                    json!({ "logonMs": started.elapsed().as_millis() as u64 }),
                );
                let end = tokio::select! {
                    end = follow(&mut steam, &mut progress) => end,
                    () = stop.cancelled() => End::Stopped,
                };
                let uptime = started.elapsed().as_secs();
                if uptime > 300 {
                    attempt = 0;
                }
                match end {
                    End::Stopped => {
                        disconnected("stopped");
                        return;
                    }
                    // Off in the config: idle until it is turned on again.
                    End::TurnedOff => {
                        crate::info!("SteamLive", "live mode turned off; disconnecting");
                        disconnected("live mode turned off");
                        attempt = 0;
                        continue;
                    }
                    End::Lost(error) => {
                        crate::warn!(
                            "SteamLive",
                            "connection lost after {uptime} s: {error}; reconnecting"
                        );
                        disconnected(&error);
                        crate::diag::expert(
                            "pics_live.disconnected",
                            json!({ "error": error, "uptimeS": uptime }),
                        );
                    }
                }
            }
        }
        attempt = attempt.saturating_add(1);
        let delay = jitter(Duration::from_secs(
            (1u64 << attempt.min(6)).min(MAX_BACKOFF_SECS),
        ));
        crate::diag::expert(
            "pics_live.reconnect_backoff",
            json!({ "delayS": delay.as_secs(), "attempt": attempt }),
        );
        if !pause(delay, &stop).await {
            return;
        }
    }
}

fn disconnected(why: &str) {
    steam_pics::set_live_status(|s| {
        s.insert("connected".into(), json!(false));
        s.insert("error".into(), json!(why));
    });
}

/// Follows Steam on one connection until it fails or live mode is turned
/// off.
async fn follow<S: Stream>(steam: &mut Steam<S>, progress: &mut Progress) -> End {
    loop {
        let Some(watch) = watched() else {
            return End::TurnedOff;
        };
        if let Err(error) = look(steam, progress, &watch).await {
            return End::Lost(error);
        }
        if let Err(error) = steam.rest(poll_pause()).await {
            return End::Lost(error);
        }
    }
}

/// Asks once what changed, and for what did.
async fn look<S: Stream>(
    steam: &mut Steam<S>,
    progress: &mut Progress,
    watch: &Watch,
) -> Result<(), String> {
    steam_pics::look_for_offers(steam, watch).await?;
    if watch.apps.is_empty() {
        return Ok(());
    }
    let n = progress.n;
    let started = Instant::now();
    let changes = steam.changes(n, false).await?;
    let current = changes.now;
    let full = n > 0 && (changes.any_app || current < n);
    if full {
        crate::info!(
            "SteamLive",
            "Steam cannot list changes since {n} (now {current}); checking every app"
        );
        crate::diag::expert("pics_live.gap", json!({ "n": n, "current": current }));
    }
    if full || watch.asks_steam() && !progress.reads {
        progress.waiting.extend(&watch.apps);
    }
    progress.reads = watch.asks_steam();
    let changed = changes.apps.keys().filter(|id| watch.apps.contains(id));
    progress.waiting.extend(changed);
    progress.n = if n == 0 || full {
        current
    } else {
        current.max(n)
    };
    crate::diag::expert(
        "pics_live.poll",
        json!({ "latencyMs": started.elapsed().as_millis() as u64, "appChanges": changes.apps.len(),
                "waiting": progress.waiting.len(), "n": n, "current": current }),
    );
    steam_pics::set_live_status(|s| {
        s.insert("lastPollAt".into(), json!(crate::text::now_iso()));
        s.insert("changeNumber".into(), json!(progress.n));
    });
    if progress.waiting.is_empty() {
        if watch.asks_steam() {
            steam_pics::still_current(steam, watch).await?;
        }
        return Ok(());
    }
    if progress
        .last_wake
        .is_some_and(|at| at.elapsed() < watch.min_gap())
    {
        return Ok(());
    }
    let apps = &progress.waiting;
    crate::info!(
        "SteamLive",
        "asking about {} app(s) now ({})",
        apps.len(),
        apps.iter()
            .take(8)
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(", ")
    );
    crate::diag::expert("pics_live.wake", json!({ "apps": apps }));
    if watch.asks_steam() {
        steam_pics::read_live(steam, watch, apps).await?;
    } else {
        steam_pics::wake(apps);
    }
    steam_pics::set_live_status(|s| {
        s.insert("lastWakeAt".into(), json!(crate::text::now_iso()));
        let wakes = s
            .get("wakes")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        s.insert("wakes".into(), json!(wakes + 1));
    });
    progress.waiting.clear();
    progress.last_wake = Some(Instant::now());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::steam_net::tests::{World, steam_of};
    use crate::steam_pics::tests::{ONE_AT_A_TIME, game};
    use std::sync::{Arc, Mutex};

    /// The last check of two sources, with live mode on.
    async fn check(dir: &std::path::Path) -> Arc<Watch> {
        let root = json!({
            "Settings": { "SteamPics": { "Direct": true, "Live": true } },
            "channels12": [{ "RSS": ["steampics://730", "steampics://570"] }],
        });
        let cancel = CancellationToken::new();
        steam_pics::fetch(&root, dir, "steampics://730", true, &cancel).await;
        watched().expect("live mode is on")
    }

    #[tokio::test]
    async fn a_change_is_read_on_the_same_connection() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let world = Arc::new(Mutex::new(World::default()));
        let change = |app, name, build| {
            let info = game(name, build, "");
            world.lock().unwrap().change(app, &info);
        };
        world.lock().unwrap().now = 1000;
        change(730, "CS2", 1);
        change(570, "Dota 2", 1);
        crate::steam_net::tests::listen(&world).await;
        let dir = std::env::temp_dir().join(format!("xf-live-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let watch = check(&dir).await;
        let asked = || std::mem::take(&mut world.lock().unwrap().asked);
        assert_eq!(asked(), ["info of [570, 730]"]);

        // Between that and the connection something changed.
        change(730, "CS2", 2);
        let mut steam = steam_of(&world).await;
        let mut progress = Progress::default();
        look(&mut steam, &mut progress, &watch).await.unwrap();
        assert_eq!(asked(), ["changes since 0", "info of [570, 730]"]);
        assert_eq!(steam_pics::take_woken(), [730].into());

        // Nothing changed, or nothing of interest.
        look(&mut steam, &mut progress, &watch).await.unwrap();
        change(440, "TF2", 9);
        look(&mut steam, &mut progress, &watch).await.unwrap();
        assert_eq!(asked(), ["changes since 1003", "changes since 1003"]);
        assert!(steam_pics::take_woken().is_empty());

        change(570, "Dota 2", 2);
        look(&mut steam, &mut progress, &watch).await.unwrap();
        assert_eq!(asked(), ["changes since 1004", "info of [570]"]);
        assert_eq!(steam_pics::take_woken(), [570].into());
        // The channel's check asks for nothing more.
        let watch = check(&dir).await;
        assert!(asked().is_empty());

        // The connection breaks before the answer: asked again on the next.
        change(730, "CS2", 3);
        drop(steam);
        let mut steam = steam_of(&world).await;
        world.lock().unwrap().remembers = 5000;
        look(&mut steam, &mut progress, &watch).await.unwrap();
        assert_eq!(
            asked(),
            ["changes since 1005", "info of [570, 730]"],
            "too long ago: all of them"
        );
        assert_eq!(steam_pics::take_woken(), [730].into());

        // Not every change writes the file, but the end does.
        let saved = || -> serde_json::Value {
            let file = std::fs::read(steam_pics::state_path(&dir)).unwrap();
            serde_json::from_slice(&file).unwrap()
        };
        let build = "depots/branches/public/buildid";
        assert_eq!(saved()["apps"]["730"]["flat"][build], "1");
        steam_pics::flush().await;
        assert_eq!(saved()["apps"]["730"]["flat"][build], "3");
        assert_eq!(saved()["apps"]["570"]["flat"][build], "2");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_giveaway_wakes_its_channel() {
        let _alone = ONE_AT_A_TIME.lock().await;
        let world = Arc::new(Mutex::new(World::default()));
        world.lock().unwrap().now = 50_000;
        crate::steam_net::tests::listen(&world).await;
        let store = crate::http::tests::answers(crate::steam_free::tests::store()).await;
        *crate::steam_free::tests::STORE.lock().unwrap() = Some(store);
        let dir = std::env::temp_dir().join(format!("xf-live-free-{}", std::process::id()));
        std::fs::remove_dir_all(&dir).ok();
        std::fs::create_dir_all(&dir).unwrap();
        let root = json!({
            "Settings": { "SteamPics": { "Direct": true, "Live": true } },
            "channels12": [{ "RSS": ["steampics://free"] }],
        });
        let cancel = CancellationToken::new();
        let check = || steam_pics::fetch(&root, &dir, "steampics://free", true, &cancel);
        assert!(check().await.items.is_empty());
        let watch = watched().expect("live without any app");

        let mut steam = steam_of(&world).await;
        let mut progress = Progress::default();
        look(&mut steam, &mut progress, &watch).await.unwrap();
        assert!(steam_pics::take_woken().is_empty());
        let package = steam_pics::tests::giveaway(844_890);
        {
            let mut world = world.lock().unwrap();
            world.now += 1;
            let number = world.now;
            world.packages.insert(1_919_031, (number, package));
        }
        look(&mut steam, &mut progress, &watch).await.unwrap();
        let free = steam_pics::number("steampics://free").unwrap();
        assert_eq!(steam_pics::take_woken(), [free].into());
        let asked = std::mem::take(&mut world.lock().unwrap().asked);
        assert_eq!(check().await.items.len(), 1);
        assert!(world.lock().unwrap().asked.is_empty(), "not asked again");
        assert!(
            asked.iter().all(|question| !question.starts_with("info")
                && (question.contains("package") || question == "changes since 0")),
            "no app is asked about: {asked:?}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }
}
