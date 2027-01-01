//! Requests from the dashboard to the running worker.
//!
//! The worker keeps `cache.json` in memory and rewrites it after every
//! send, so the dashboard must not edit it. Instead it drops one small JSON
//! file per request into `requests/` next to `config.json`; the worker picks
//! them up on its next scheduler tick, applies them to its own state and
//! deletes them. One file per request means no read-modify-write races, and
//! all kinds of request are idempotent.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Request {
    /// Run the channel (`cache_key`) now, all its feeds included.
    Check { channel: String },
    /// Drop one remembered entry so it can be posted again:
    /// `bucket` is the channel's key in cache.json, `feed` the
    /// `url::target` list, `id` the remembered value.
    Forget {
        bucket: String,
        feed: String,
        id: String,
    },
    /// Somebody has just added a feed: its channel looks at it now, not at its
    /// next check. With `post` its newest entry is posted although the channel
    /// sees the feed for the first time, whatever its `FirstRunSend` is, to
    /// show that it works. Written before `config.json` is, and kept until a
    /// channel has the feed.
    Added { feed: String, post: bool },
    /// Fetch the feed (`url`) again: clears what
    /// `Settings.DisableAfterFailures` or the retry pause set.
    Enable { feed: String },
}

/// Whether a worker runs: it holds the lock of its `cache.json` as long as it
/// lives, also while it is too busy to say how it goes.
pub fn worker_runs(cache: &Path) -> bool {
    use std::os::fd::AsRawFd as _;
    let lock = format!("{}.lock", cache.display());
    std::fs::File::open(lock).is_ok_and(|file| {
        // (Given back when the file is closed, at once.)
        let free = unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } == 0;
        !free && std::io::Error::last_os_error().kind() == std::io::ErrorKind::WouldBlock
    })
}

const MAX_FILE: u64 = 64 * 1024;
const MAX_PER_TICK: usize = 100;

pub fn dir_for(config_path: &Path) -> PathBuf {
    crate::config::absolute(config_path)
        .parent()
        .map_or_else(|| PathBuf::from("requests"), |d| d.join("requests"))
}

/// Queue a request (dashboard side).
pub fn submit(dir: &Path, request: &Request) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let name = format!(
        "{}-{}.json",
        chrono::Utc::now().timestamp_millis(),
        hex::encode(rand::random::<[u8; 4]>())
    );
    let text = serde_json::to_vec(request).map_err(std::io::Error::other)?;
    crate::state::write_atomic(&dir.join(name), &text, 0o600)
}

/// Waiting requests, oldest first (both sides). Unreadable or invalid files
/// are removed so they cannot block the queue.
pub fn pending(dir: &Path) -> Vec<(PathBuf, Request)> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    files
        .into_iter()
        .take(MAX_PER_TICK)
        .filter_map(|path| {
            // One that cannot be read just now is no invalid one.
            let about = std::fs::metadata(&path).ok()?;
            let parsed = match about.is_file() && about.len() <= MAX_FILE {
                true => serde_json::from_slice::<Request>(&std::fs::read(&path).ok()?).ok(),
                false => None,
            };
            match parsed {
                Some(request) => Some((path, request)),
                None => {
                    crate::warn!(
                        "Requests",
                        "Ignoring invalid request file {}",
                        path.display()
                    );
                    let _ = std::fs::remove_file(&path);
                    None
                }
            }
        })
        .collect()
}

/// Whether a request has waited for longer than this.
pub fn is_older(path: &Path, than: std::time::Duration) -> bool {
    let written = std::fs::metadata(path).and_then(|file| file.modified());
    written.is_ok_and(|at| at.elapsed().is_ok_and(|age| age > than))
}

pub fn done(path: &Path) {
    let _ = std::fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn submit_then_pending_in_order_and_invalid_files_dropped() {
        let dir = std::env::temp_dir().join(format!("xf-requests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let check = Request::Check {
            channel: "channels:abc".into(),
        };
        let forget = Request::Forget {
            bucket: "channels:abc".into(),
            feed: "https://a.example/feed::webhook".into(),
            id: "https://a.example/1".into(),
        };
        submit(&dir, &check).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        submit(&dir, &forget).unwrap();
        std::fs::write(dir.join("0-bad.json"), "{nope").unwrap();
        let got = pending(&dir);
        assert_eq!(
            got.iter().map(|(_, r)| r.clone()).collect::<Vec<_>>(),
            [check, forget]
        );
        assert!(!dir.join("0-bad.json").exists(), "invalid request removed");
        for (path, _) in got {
            done(&path);
        }
        assert!(pending(&dir).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
