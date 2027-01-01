//! Bounded, sanitized activity events and metrics. The worker publishes them
//! every two seconds next to the config file; the dashboard (a separate
//! process) only reads these files: the activity file with the last 2,000
//! events, written once a minute, and the small network file with what came
//! after it.

use std::collections::{HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::http::net;

const CAPACITY: usize = 2000;
const BUCKETS: [u64; 5] = [100, 500, 1000, 5000, 30000];
pub const COUNTERS: [&str; 5] = [
    "feed_fetch_total",
    "feed_fetch_error_total",
    "feed_not_modified_total",
    "items_parsed_total",
    "scrapling_fallback_total",
];
pub const DURATIONS: [&str; 3] = [
    "feed_fetch_duration_ms",
    "channel_run_duration_ms",
    "delivery_duration_ms",
];

static ENABLED: AtomicBool = AtomicBool::new(false);

#[derive(Default)]
struct Series {
    count: u64,
    sum: u64,
    min: Option<u64>,
    max: Option<u64>,
    buckets: [u64; 6],
}

#[derive(Default)]
struct State {
    /// Each event as its JSON text: the activity file is written every two
    /// seconds, and cloning and serializing 2,000 events each time was 43 %
    /// of a worker's CPU (callgrind, 106 feeds, 18.12).
    events: VecDeque<String>,
    sequence: u64,
    counters: [u64; 5],
    delivery: [[u64; 2]; 2],
    durations: [Series; 3],
    failing: HashSet<String>,
    active_jobs: u64,
    due_channels: u64,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

/// Last GitHub API rate limit seen: (remaining, limit, reset unix seconds).
static GITHUB: Mutex<Option<(u64, u64, i64)>> = Mutex::new(None);

pub fn github_rate(remaining: u64, limit: u64, reset: i64) {
    *GITHUB.lock().expect("lock") = Some((remaining, limit, reset));
}

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
    *STATE.lock().expect("lock") = Some(State::default());
}

fn pseudonym(value: &Value) -> Value {
    match value.as_str().filter(|s| !s.is_empty()) {
        Some(text) => json!(hex::encode(Sha256::digest(text.as_bytes()))[..16].to_string()),
        None => Value::Null,
    }
}

fn mapped(name: &str, details: &Value) -> Option<&'static str> {
    if name == "feed.download.complete" && details.get("ok") == Some(&Value::Bool(false)) {
        return Some("feed.failed");
    }
    Some(match name {
        "app.start" => "worker.started",
        "app.shutdown" => "worker.stopped",
        "queue.channel.selected" | "channel.process.begin" => "channel.started",
        "queue.channel.complete" | "channel.process.complete" => "channel.completed",
        "queue.channel.failed" => "channel.failed",
        "channel.feed.failed" => "feed.processing.failed",
        "feed.begin" => "feed.fetch.started",
        "feed.download.complete" => "feed.fetch.completed",
        "feed.not_modified" => "feed.not_modified",
        "feed.parsed" => "feed.parse.completed",
        "delivery.complete" => "delivery.sent",
        "delivery.failed" => "delivery.failed",
        "scrapling.attempt.begin" => "scrapling.used",
        "config.loaded" => "config.reloaded",
        "retry.scheduled" => "retry.scheduled",
        _ => return None,
    })
}

fn observe_duration(series: &mut Series, value: Option<u64>) {
    let Some(ms) = value else { return };
    let ms = ms.min(86_400_000);
    series.count += 1;
    series.sum += ms;
    series.min = Some(series.min.map_or(ms, |m| m.min(ms)));
    series.max = Some(series.max.map_or(ms, |m| m.max(ms)));
    let index = BUCKETS.iter().position(|b| ms <= *b).unwrap_or(5);
    series.buckets[index] += 1;
}

/// Called for every expert diagnostic; never fails, never blocks delivery.
pub fn observe(name: &str, details: &Value) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    let Some(kind) = mapped(name, details) else {
        return;
    };
    let mut guard = STATE.lock().expect("lock");
    let Some(state) = guard.as_mut() else { return };
    state.sequence += 1;
    let duration = details
        .get("durationMs")
        .or_else(|| details.get("elapsedMs"))
        .and_then(Value::as_u64);
    let target = details
        .get("target")
        .and_then(Value::as_str)
        .filter(|t| matches!(*t, "webhook" | "telegram"));
    let status = details
        .get("status")
        .and_then(Value::as_u64)
        .filter(|s| (100..=599).contains(s));
    let source = pseudonym(
        details
            .get("url")
            .or_else(|| details.get("source"))
            .unwrap_or(&Value::Null),
    );
    let origin = if name.starts_with("queue.channel.") {
        "queue"
    } else if name.starts_with("channel.") {
        "channel"
    } else {
        ""
    };
    let level = if kind.ends_with(".failed") {
        "error"
    } else if kind == "scrapling.used" {
        "warn"
    } else {
        "info"
    };
    let event = json!({
        "id": state.sequence,
        "time": crate::text::now_iso(),
        "level": level,
        "type": kind,
        "channelId": pseudonym(details.get("channel").unwrap_or(&Value::Null)),
        "sourceId": source,
        "destination": target,
        "durationMs": duration,
        "httpStatus": status,
        "itemCount": details.get("itemCount").and_then(Value::as_u64),
        "errorCode": details.get("error").and_then(|e| e.get("code")).and_then(Value::as_str).filter(|c| c.len() <= 48 && c.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_' || b == b'-')),
        "dryRun": details.get("dryRun") == Some(&Value::Bool(true)),
        "origin": if origin.is_empty() { Value::Null } else { json!(origin) },
    });
    if state.events.len() >= CAPACITY {
        state.events.pop_front();
    }
    state.events.push_back(event_text(event));
    let source_id = source.as_str().map(str::to_string);
    match kind {
        "feed.fetch.completed" => {
            state.counters[0] += 1;
            observe_duration(&mut state.durations[0], duration);
            if let Some(id) = source_id {
                state.failing.remove(&id);
            }
        }
        "feed.failed" => {
            state.counters[0] += 1;
            state.counters[1] += 1;
            observe_duration(&mut state.durations[0], duration);
            if let Some(id) = source_id
                && state.failing.len() < 256
            {
                state.failing.insert(id);
            }
        }
        "feed.not_modified" => state.counters[2] += 1,
        "feed.parse.completed" => {
            state.counters[3] += details
                .get("itemCount")
                .and_then(Value::as_u64)
                .unwrap_or(0)
        }
        "scrapling.used" => state.counters[4] += 1,
        "delivery.sent" | "delivery.failed" => {
            if let Some(target) = target {
                let index = usize::from(target == "telegram");
                state.delivery[index][usize::from(kind == "delivery.failed")] += 1;
            }
            observe_duration(&mut state.durations[2], duration);
        }
        "channel.completed" | "channel.failed" if origin != "queue" => {
            observe_duration(&mut state.durations[1], duration)
        }
        _ => {}
    }
}

pub fn set_gauges(active_jobs: u64, due_channels: u64) {
    if let Some(state) = STATE.lock().expect("lock").as_mut() {
        state.active_jobs = active_jobs;
        state.due_channels = due_channels;
    }
}

/// How many channels are being checked, and a line about the worker since its
/// start (`alive.rs`).
pub fn status() -> (u64, String) {
    let guard = STATE.lock().expect("lock");
    let Some(state) = guard.as_ref() else {
        return (0, String::new());
    };
    let [fetched, failed, ..] = state.counters;
    let posts: u64 = state.delivery.iter().map(|[sent, _]| sent).sum();
    let lost: u64 = state.delivery.iter().map(|[_, failed]| failed).sum();
    let line = format!(
        "{} channels being checked, {} due. Since the start: {fetched} feed checks ({failed} failed), {posts} posts ({lost} failed)",
        state.active_jobs, state.due_channels
    );
    (state.active_jobs, line)
}

pub fn network_metrics(stopping: bool) -> Value {
    let net = net();
    let config = net.config();
    let (down, up) = net.rates();
    let load = |a: &std::sync::atomic::AtomicU64| a.load(Ordering::Relaxed);
    json!({
        "downloadedBytes": load(&net.downloaded),
        "uploadedBytes": load(&net.uploaded),
        "unshapedUploadBytes": load(&net.uploaded),
        "downloadBytesPerSecond": down,
        "uploadBytesPerSecond": up,
        "rateWindowSeconds": 5,
        "activeHttpRequests": load(&net.active_http),
        "waitingHttpRequests": load(&net.waiting_http),
        "activeScraplingTasks": load(&net.active_scrapling),
        "waitingScraplingTasks": load(&net.waiting_scrapling),
        "waitingDownload": 0,
        "waitingUpload": 0,
        "profile": config.bandwidth_profile,
        "downloadLimitBytesPerSecond": config.download_bytes_per_second,
        "uploadLimitBytesPerSecond": config.upload_bytes_per_second,
        "friendlyMode": config.network_friendly_mode,
        "policy": { "httpConcurrency": config.http_concurrency(), "scraplingConcurrency": config.scrapling_concurrency() },
        "scraplingBytes": { "status": "unavailable", "downloadedBytes": null, "uploadedBytes": null },
        "accounting": "decoded HTTP body bytes read / request body bytes sent; excludes headers, TLS and redirects",
        "uploadEnforcement": "uploads are not shaped",
        "stopping": stopping,
    })
}

pub fn metrics_snapshot() -> Value {
    let guard = STATE.lock().expect("lock");
    let Some(state) = guard.as_ref() else {
        return Value::Null;
    };
    let mut counters: Map<String, Value> = COUNTERS
        .iter()
        .zip(state.counters)
        .map(|(k, v)| (k.to_string(), json!(v)))
        .collect();
    counters.insert(
        "delivery_total".into(),
        json!({
            "webhook": { "success": state.delivery[0][0], "error": state.delivery[0][1] },
            "telegram": { "success": state.delivery[1][0], "error": state.delivery[1][1] },
        }),
    );
    let durations: Map<String, Value> = DURATIONS
        .iter()
        .zip(&state.durations)
        .map(|(name, s)| {
            let mut buckets: Map<String, Value> = BUCKETS.iter().zip(s.buckets).map(|(b, c)| (b.to_string(), json!(c))).collect();
            buckets.insert("+Inf".into(), json!(s.buckets[5]));
            (name.to_string(), json!({ "count": s.count, "sum": s.sum, "min": s.min, "max": s.max, "buckets": buckets }))
        })
        .collect();
    let mut network = network_metrics(false);
    network["available"] = json!(true);
    json!({
        "counters": counters,
        "gauges": { "active_jobs": state.active_jobs, "failing_feeds": state.failing.len(), "queue_due_channels": state.due_channels },
        "network": network,
        "durations": durations,
    })
}

/// An event as kept and written: without its empty fields (null, and
/// `dryRun: false`). Readers index the event, so a missing field reads as the
/// null it was; this nearly halves the activity file (968 events: 242,594 →
/// 131,028 bytes).
pub(crate) fn event_text(mut event: Value) -> String {
    if let Value::Object(map) = &mut event {
        map.retain(|_, value| !value.is_null() && *value != Value::Bool(false));
    }
    event.to_string()
}

/// The activity file: what `json!({ "schemaVersion": 1, "updatedAt",
/// "events", "metrics" }).to_string()` wrote, with the events joined from
/// their saved texts.
fn activity_payload(events: &VecDeque<String>, updated_at: &str, metrics: &str) -> String {
    let size: usize = events.iter().map(|e| e.len() + 1).sum();
    let mut out = String::with_capacity(size + 256);
    out.push_str("{\"schemaVersion\":1,\"updatedAt\":");
    out.push_str(&json!(updated_at).to_string());
    out.push_str(",\"events\":[");
    for (i, event) in events.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(event);
    }
    out.push_str("],\"metrics\":");
    out.push_str(metrics);
    out.push('}');
    out
}

pub fn runtime_path(config_path: &Path) -> PathBuf {
    PathBuf::from(format!(
        "{}.network-runtime.json",
        crate::config::absolute(config_path).display()
    ))
}

pub fn activity_path(config_path: &Path) -> PathBuf {
    PathBuf::from(format!(
        "{}.activity-runtime.json",
        crate::config::absolute(config_path).display()
    ))
}

pub fn network_signature(config: &crate::config::NetworkConfig) -> String {
    let text = serde_json::to_string(config).unwrap_or_default();
    hex::encode(Sha256::digest(
        hex::encode(Sha256::digest(text.as_bytes())).as_bytes(),
    ))
}

/// With `Settings.SkipUnchangedTelemetry`, a file whose content did not change
/// is rewritten (with a new `updatedAt`) only once it is this old: the
/// dashboard counts a file older than 6.5 s as stale, and with the 2 s tick an
/// idle worker writes every 4 s instead of every 2 s.
const UNCHANGED_EVERY: Duration = Duration::from_secs(3);

/// With that setting, the activity file (300 KB when full) is written at most
/// this often, or after so many new events. Until then they are in the
/// network file, with the metrics (`news`): both files whole every two
/// seconds were 3 MB a minute for 100 feeds.
const ACTIVITY_EVERY: Duration = Duration::from_secs(60);
const NEWS_MAX: u64 = 500;

pub struct Publisher {
    pub config_path: PathBuf,
    pub worker_id: String,
    /// What each file last got, without its `updatedAt`, and when.
    pub written: Mutex<Written>,
}

#[derive(Default)]
pub struct Written {
    runtime: Option<(String, Instant)>,
    activity: Option<Activity>,
}

/// The activity file as last written.
struct Activity {
    /// The number of its last event.
    sequence: u64,
    /// Its `updatedAt`.
    stamp: String,
    metrics: Value,
    at: Instant,
}

impl Publisher {
    pub fn new(config_path: PathBuf, worker_id: String) -> Self {
        Self {
            config_path,
            worker_id,
            written: Mutex::new(Written::default()),
        }
    }

    /// Writes the network and activity files. `skip_unchanged`: a file whose
    /// content is what it last got is left alone until it is
    /// `UNCHANGED_EVERY` old, and the activity file for `ACTIVITY_EVERY`
    /// (never when `stopping`).
    pub fn publish(&self, ready: bool, stopping: bool, skip_unchanged: bool) {
        let config = net().config();
        let snapshot = json!({
            "schemaVersion": 1,
            "workerId": self.worker_id,
            "pid": std::process::id(),
            "build": crate::update::Build::own(),
            "updatedAt": null,
            "configSignature": network_signature(&config),
            "workerReady": ready,
            "status": status().1,
            "problem": crate::alive::problem(),
            "refused": crate::trouble::refused(),
            "metrics": network_metrics(stopping),
            "github": GITHUB.lock().expect("lock").map(|(remaining, limit, reset)| {
                json!({ "remaining": remaining, "limit": limit, "reset": reset })
            }),
        });
        self.write(snapshot, metrics_snapshot(), stopping, skip_unchanged);
    }

    /// `snapshot`: the network file with `updatedAt: null`.
    fn write(&self, mut snapshot: Value, metrics: Value, stopping: bool, skip_unchanged: bool) {
        let mut written = self.written.lock().expect("lock");
        let fresh = |at: &Instant| skip_unchanged && !stopping && at.elapsed() < UNCHANGED_EVERY;
        let put = |path: PathBuf, text: &str| {
            crate::state::replace(&path, 0o600, false, |file| {
                std::io::Write::write_all(file, text.as_bytes())
            })
            .is_ok()
        };
        let whole = {
            let guard = STATE.lock().expect("lock");
            let none = VecDeque::new();
            let (sequence, events) =
                (guard.as_ref()).map_or((0, &none), |state| (state.sequence, &state.events));
            let news = (written.activity.as_ref())
                .filter(|last| {
                    skip_unchanged
                        && !stopping
                        && last.at.elapsed() < ACTIVITY_EVERY
                        && sequence - last.sequence <= NEWS_MAX
                })
                .map(|last| (last.stamp.clone(), (sequence - last.sequence) as usize));
            if let Some((since, count)) = news {
                let news = events.range(events.len().saturating_sub(count)..);
                let news = news.map(|event| serde_json::from_str(event).unwrap_or(Value::Null));
                snapshot["news"] = json!({
                    "since": since,
                    "events": news.collect::<Vec<_>>(),
                    "metrics": metrics,
                });
                None
            } else {
                let kept = (written.activity.as_ref()).is_some_and(|last| {
                    last.sequence == sequence && last.metrics == metrics && fresh(&last.at)
                });
                let stamp = crate::text::now_iso();
                (!kept).then(|| {
                    let text = activity_payload(events, &stamp, &metrics.to_string());
                    (sequence, text, stamp)
                })
            }
        };
        if let Some((sequence, payload, stamp)) = whole
            && payload.len() <= 2 * 1024 * 1024
            && put(activity_path(&self.config_path), &payload)
        {
            written.activity = Some(Activity {
                sequence,
                stamp,
                metrics,
                at: Instant::now(),
            });
        }
        let content = snapshot.to_string();
        let kept =
            (written.runtime.as_ref()).is_some_and(|(last, at)| *last == content && fresh(at));
        if !kept {
            snapshot["updatedAt"] = json!(crate::text::now_iso());
            if put(runtime_path(&self.config_path), &snapshot.to_string()) {
                written.runtime = Some((content, Instant::now()));
            }
        }
    }

    /// Remove our runtime record (only if it is still ours).
    pub fn retire(&self) {
        let path = runtime_path(&self.config_path);
        let ours = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .is_some_and(|v| v["workerId"] == json!(self.worker_id));
        if ours {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The activity file with what came after it, from the network file. `None`:
/// no file that can be read. (An older worker writes no `news`, and nor does
/// one with `SkipUnchangedTelemetry: false`: then the file has everything.)
pub fn read_activity(config_path: &Path) -> Option<Value> {
    let read = |path: PathBuf| -> Option<Value> {
        let text = std::fs::read_to_string(path).ok()?;
        (text.len() <= 2 * 1024 * 1024).then(|| serde_json::from_str(&text).ok())?
    };
    let mut tries = 0;
    loop {
        let mut data = read(activity_path(config_path))
            .filter(|data| data["schemaVersion"] == json!(1) && data["events"].is_array())?;
        let mut runtime = read(runtime_path(config_path)).unwrap_or_default();
        let news = runtime.get_mut("news").map(Value::take);
        let Some(mut news) = news.filter(Value::is_object) else {
            return Some(data);
        };
        if news["since"] == data["updatedAt"] {
            data["updatedAt"] = runtime["updatedAt"].take();
            data["metrics"] = news["metrics"].take();
            if let (Value::Array(events), Value::Array(more)) =
                (&mut data["events"], news["events"].take())
            {
                events.extend(more);
                let excess = events.len().saturating_sub(CAPACITY);
                events.drain(..excess);
            }
            return Some(data);
        }
        // The worker wrote one of them between the two reads.
        tries += 1;
        if tries == 3 {
            return Some(data);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_activity_file_is_written_as_before() {
        let events = vec![
            json!({ "id": 1, "time": "2026-12-18T12:00:00.000Z", "level": "info", "type": "feed.fetch.started",
                    "channelId": "0123456789abcdef", "sourceId": null, "destination": null, "durationMs": null,
                    "httpStatus": 200, "itemCount": 3, "errorCode": "E_\"x\"", "dryRun": false, "origin": "queue" }),
            json!({ "id": 2, "time": "2026-12-18T12:00:01.000Z", "level": "error", "type": "feed.failed",
                    "note": "zażółć \u{1F600} \\ \n", "durationMs": 18446744073709551615u64 }),
        ];
        let texts: VecDeque<String> = events.iter().map(Value::to_string).collect();
        let metrics = json!({ "counters": { "feed_fetch_total": 2 }, "gauges": { "active_jobs": 0 }, "network": null });
        let old = json!({ "schemaVersion": 1, "updatedAt": "2026-12-18T12:00:02.000Z", "events": events, "metrics": metrics })
            .to_string();
        assert_eq!(
            activity_payload(&texts, "2026-12-18T12:00:02.000Z", &metrics.to_string()),
            old
        );
        let empty = json!({ "schemaVersion": 1, "updatedAt": "t", "events": [], "metrics": null })
            .to_string();
        assert_eq!(activity_payload(&VecDeque::new(), "t", "null"), empty);
    }

    #[test]
    fn events_are_kept_without_their_empty_fields() {
        let event = json!({ "id": 7, "time": "2026-12-18T12:00:00.000Z", "level": "info", "type": "feed.parse.completed",
            "channelId": null, "sourceId": "316e68010bfe0a65", "destination": null, "durationMs": 98,
            "httpStatus": null, "itemCount": 5, "errorCode": null, "dryRun": false, "origin": null });
        assert_eq!(
            event_text(event),
            r#"{"id":7,"time":"2026-12-18T12:00:00.000Z","level":"info","type":"feed.parse.completed","sourceId":"316e68010bfe0a65","durationMs":98,"itemCount":5}"#
        );
        let dry = json!({ "id": 8, "dryRun": true, "httpStatus": 0 });
        assert_eq!(event_text(dry), r#"{"id":8,"dryRun":true,"httpStatus":0}"#);
    }

    #[test]
    fn the_files_are_written_as_seldom_as_they_can_be() {
        let dir = std::env::temp_dir().join(format!("xfeeder-publish-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        let publisher = Publisher::new(config.clone(), "w".into());
        let read = || {
            [runtime_path(&config), activity_path(&config)].map(|path| {
                let text = std::fs::read_to_string(path).unwrap();
                serde_json::from_str::<Value>(&text).unwrap()["updatedAt"].clone()
            })
        };
        let age = |seconds| {
            Instant::now()
                .checked_sub(Duration::from_secs(seconds))
                .unwrap()
        };
        // (Nothing else in the tests keeps events.)
        *STATE.lock().unwrap() = Some(State::default());
        let events = |count: u64| {
            let mut guard = STATE.lock().unwrap();
            let state = guard.as_mut().unwrap();
            for _ in 0..count {
                state.sequence += 1;
                let event =
                    event_text(json!({ "id": state.sequence, "type": "feed.not_modified" }));
                state.events.push_back(event);
            }
        };
        let mut stamps = read_none();
        // What is written, and what a reader finds: the last event, how many,
        // and the metrics.
        let mut step = |ready: bool, stopping: bool, skip: bool, older: u64, new: u64| {
            if let Some((_, at)) = &mut publisher.written.lock().unwrap().runtime {
                *at = age(older);
            }
            if let Some(last) = &mut publisher.written.lock().unwrap().activity {
                last.at = age(older);
            }
            events(new);
            std::thread::sleep(Duration::from_millis(5));
            let count = STATE.lock().unwrap().as_ref().unwrap().sequence;
            let snapshot = json!({ "schemaVersion": 1, "updatedAt": null, "workerReady": ready });
            publisher.write(snapshot, json!({ "count": count }), stopping, skip);
            let now = read();
            let written = [now[0] != stamps[0], now[1] != stamps[1]];
            stamps = now;
            let seen = read_activity(&config).unwrap();
            let list = seen["events"].as_array().unwrap();
            assert_eq!(seen["metrics"]["count"], json!(count));
            assert_eq!(list.len() as u64, count.min(CAPACITY as u64));
            assert_eq!(
                list.last().map_or(json!(0), |last| last["id"].clone()),
                json!(count)
            );
            assert!(seen["updatedAt"] == stamps[0] || seen["updatedAt"] == stamps[1]);
            written
        };
        assert_eq!(
            step(true, false, true, 0, 2),
            [true, true],
            "the first time"
        );
        // From the next time on the network file has a list of news.
        assert_eq!(step(true, false, true, 0, 0), [true, false]);
        assert_eq!(step(true, false, true, 0, 0), [false, false], "unchanged");
        assert_eq!(
            step(true, false, true, 4, 0),
            [true, false],
            "a sign of life"
        );
        assert_eq!(step(true, false, true, 0, 3), [true, false], "new events");
        assert_eq!(step(false, false, true, 0, 0), [true, false], "not ready");
        assert_eq!(step(true, false, true, 61, 1), [true, true], "a minute old");
        assert_eq!(step(true, false, true, 0, NEWS_MAX), [true, false]);
        assert_eq!(step(true, false, true, 0, 1), [true, true], "too much news");
        assert_eq!(step(true, false, true, 0, 1), [true, false]);
        assert_eq!(step(true, true, true, 0, 0), [true, true], "stopping");
        assert_eq!(
            step(true, false, false, 0, 0),
            [true, true],
            "the switch off"
        );
        assert_eq!(step(true, false, false, 0, 1), [true, true]);
        *STATE.lock().unwrap() = None;

        // Files that do not belong together: the activity file alone.
        let news = json!({ "updatedAt": "u", "news": { "since": "other", "events": [{ "id": 9 }], "metrics": 1 } });
        let file = json!({ "schemaVersion": 1, "updatedAt": "t", "events": [], "metrics": 0 });
        std::fs::write(activity_path(&config), file.to_string()).unwrap();
        for (runtime, expected) in [
            (news.to_string(), "t"),
            (news.to_string().replace("other", "t"), "u"),
            ("[]".into(), "t"),
            ("{".into(), "t"),
        ] {
            std::fs::write(runtime_path(&config), &runtime).unwrap();
            let seen = read_activity(&config).unwrap();
            assert_eq!(seen["updatedAt"], json!(expected), "{runtime}");
        }
        std::fs::remove_file(runtime_path(&config)).unwrap();
        assert_eq!(read_activity(&config), Some(file));
        std::fs::write(activity_path(&config), "{}").unwrap();
        assert_eq!(read_activity(&config), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn read_none() -> [Value; 2] {
        [Value::Null, Value::Null]
    }
}
