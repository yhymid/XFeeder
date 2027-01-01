//! Web dashboard (`xfeeder dashboard`): authenticated UI/API for editing the
//! config, `.env` secrets and network settings, viewing activity, metrics and
//! diagnostics, and controlling a dashboard-owned worker. The UI is rendered
//! on the server (`ui.rs`) as plain HTML forms: no JavaScript.

#![allow(clippy::result_large_err)]

mod base_path;
mod i18n;
mod simple;
mod ui;

use std::collections::{HashMap, HashSet};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use axum::body::{Body, to_bytes};
use axum::http::{HeaderMap, HeaderValue, Method, Request, StatusCode, header};
use axum::response::Response;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::config::{self, Env};
use crate::config_check;
use crate::diag::sanitize_text;
use crate::js;
use crate::telemetry::{self, COUNTERS, DURATIONS, read_activity};

const MAX_BODY: usize = 2 * 1024 * 1024;
/// What somebody who has not logged in may send: a password.
const MAX_LOGIN: usize = 16 * 1024;
const COOKIE: &str = "xfeeder_session";
/// A browser that has logged in has this one for half a year.
const KNOWN: &str = "xfeeder_known";
const KNOWN_FOR: u64 = 180 * 24 * 60 * 60;
/// Passwords that can be tried within a minute: by each browser with
/// [`KNOWN`], and by all others together.
const TRIES: u32 = 10;
const VERSION: &str = env!("CARGO_PKG_VERSION");

pub struct Options {
    pub host: String,
    pub port: u16,
    pub data_dir: PathBuf,
    pub public_origin: String,
    /// `XFEEDER_DASHBOARD_BASE_PATH`: below this path of the public address.
    pub base_path: String,
    pub password: String,
    pub session_ttl_hours: Option<f64>,
    /// Start/stop/restart buttons; off when the worker runs elsewhere
    /// (its own systemd service or container).
    pub worker_control: bool,
    /// Only the pages that everybody saw before the simple ones
    /// (`XFEEDER_DASHBOARD_LAYOUT=classic`).
    pub classic: bool,
}

struct Paths {
    config: PathBuf,
    env: PathBuf,
    cache: PathBuf,
}

struct Auth {
    password: String,
    ttl: Duration,
    secure: bool,
    sessions: Mutex<HashMap<String, Instant>>,
    tries: Mutex<Tries>,
    /// Signs [`KNOWN`].
    key: OnceLock<[u8; 32]>,
}

/// The passwords tried in this minute.
struct Tries {
    since: Instant,
    others: u32,
    known: HashMap<String, u32>,
}

impl Tries {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            others: 0,
            known: HashMap::new(),
        }
    }
}

struct Worker {
    child: Option<tokio::process::Child>,
    busy: bool,
}

struct Server {
    host: String,
    port: u16,
    public_origin: String,
    base_path: base_path::BasePath,
    paths: Paths,
    auth: Auth,
    worker: tokio::sync::Mutex<Worker>,
    worker_control: bool,
    classic: bool,
    health: simple::Health,
    /// Held while config.json is written.
    writing: std::sync::Mutex<()>,
    /// What GitHub said about updates.
    news: simple::News,
}

fn is_loopback(host: &str) -> bool {
    matches!(
        host.trim().to_lowercase().as_str(),
        "127.0.0.1" | "localhost" | "::1"
    )
}

pub fn revision(text: &str) -> String {
    hex::encode(Sha256::digest(text.as_bytes()))
}

fn read_text(path: &Path) -> String {
    config_check::read_text(path).unwrap_or_default()
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&read_text(path)).unwrap_or_else(|_| json!({}))
}

fn reply(status: StatusCode, body: &Value, extra: &[(&str, String)]) -> Response {
    let mut response = Response::new(Body::from(
        serde_json::to_string_pretty(body).unwrap_or_default(),
    ));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json; charset=utf-8"),
    );
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    for (name, value) in extra {
        if let (Ok(name), Ok(value)) = (
            header::HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            match name {
                header::SET_COOKIE => _ = headers.append(name, value),
                _ => _ = headers.insert(name, value),
            }
        }
    }
    response
}

fn err(status: StatusCode, message: &str) -> Response {
    reply(status, &json!({ "error": message }), &[])
}

fn etag(rev: &str) -> (&'static str, String) {
    ("ETag", format!("\"{rev}\""))
}

impl Auth {
    fn new(
        public_origin: &str,
        host: &str,
        password: String,
        ttl_hours: Option<f64>,
    ) -> Result<Self, String> {
        let public_host = url::Url::parse(public_origin)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.trim_matches(['[', ']']).to_string()))
            .unwrap_or_default();
        if !is_loopback(host) && password.is_empty() {
            return Err("Dashboard is binding to a non-loopback host. Set XFEEDER_DASHBOARD_PASSWORD before exposing it outside localhost.".into());
        }
        if !public_host.is_empty() && !is_loopback(&public_host) && password.is_empty() {
            return Err("Dashboard public origin is non-loopback. Set XFEEDER_DASHBOARD_PASSWORD before exposing it through a reverse proxy.".into());
        }
        let hours = ttl_hours
            .filter(|h| h.is_finite() && *h > 0.0)
            .unwrap_or(12.0);
        Ok(Self {
            password,
            ttl: Duration::from_secs_f64(hours * 3600.0),
            secure: public_origin.starts_with("https://"),
            sessions: Mutex::new(HashMap::new()),
            tries: Mutex::new(Tries::new()),
            key: OnceLock::new(),
        })
    }

    fn required(&self) -> bool {
        !self.password.is_empty()
    }

    fn sent(headers: &HeaderMap, cookie: &str) -> String {
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|c| c.split_once('='))
            .find(|(k, _)| k.trim() == cookie)
            .map(|(_, v)| v.trim().to_string())
            .unwrap_or_default()
    }

    fn session_id(headers: &HeaderMap) -> String {
        Self::sent(headers, COOKIE)
    }

    /// What shows that a cookie [`KNOWN`] is from here. It is made of the
    /// password: it holds after a restart, and not with another password.
    /// Slow on purpose, so that nobody finds the password in such a cookie.
    fn sign(&self, id: &str) -> String {
        const ROUNDS: u32 = if cfg!(debug_assertions) { 10 } else { 200_000 };
        let key = self.key.get_or_init(|| {
            let first = Sha256::digest(format!("xfeeder: a known browser\n{}", self.password));
            (0..ROUNDS).fold(first.into(), |key: [u8; 32], _| Sha256::digest(key).into())
        });
        hex::encode(Sha256::digest([key, id.as_bytes()].concat()))
    }

    /// The browser, if it has logged in before.
    fn known(&self, headers: &HeaderMap) -> Option<String> {
        let sent = Self::sent(headers, KNOWN);
        let (id, sign) = sent.split_once('.')?;
        let whole = id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit());
        (whole && equal(sign, &self.sign(id))).then(|| id.to_string())
    }

    fn state(&self, headers: &HeaderMap) -> Value {
        if !self.required() {
            return json!({ "required": false, "authenticated": true, "mode": "local-open" });
        }
        let mut sessions = self.sessions.lock().expect("lock");
        let now = Instant::now();
        sessions.retain(|_, expires| *expires > now);
        let id = Self::session_id(headers);
        let authenticated = match sessions.get_mut(&id) {
            Some(expires) => {
                *expires = now + self.ttl;
                true
            }
            None => false,
        };
        json!({ "required": true, "authenticated": authenticated, "mode": "password" })
    }

    /// Who is logged in, and for how many seconds: for the program that this
    /// process goes on as.
    fn sessions(&self) -> HashMap<String, u64> {
        let now = Instant::now();
        let sessions = self.sessions.lock().expect("lock");
        let left = sessions.iter().filter_map(|(id, until)| {
            let left = until.checked_duration_since(now)?;
            Some((id.clone(), left.as_secs()))
        });
        left.collect()
    }

    fn take_sessions(&self, sessions: HashMap<String, u64>) {
        let now = Instant::now();
        let until = |left: u64| now + Duration::from_secs(left).min(self.ttl);
        self.sessions
            .lock()
            .expect("lock")
            .extend(sessions.into_iter().map(|(id, left)| (id, until(left))));
    }

    /// Notes that a password is tried. Returns the seconds to wait when there
    /// were too many. A browser that was let in before is counted on its own:
    /// the guesses of strangers do not keep its owner out.
    fn reserve_login(&self, headers: &HeaderMap) -> u64 {
        if !self.required() {
            return 0;
        }
        let known = self.known(headers);
        let mut tries = self.tries.lock().expect("lock");
        if tries.since.elapsed() >= Duration::from_secs(60) {
            *tries = Tries::new();
        }
        let wait = (60 - tries.since.elapsed().as_secs()).max(1);
        let count = match known {
            Some(id) => tries.known.entry(id).or_default(),
            None => &mut tries.others,
        };
        if *count >= TRIES {
            return wait;
        }
        *count += 1;
        0
    }

    fn cookie(&self, name: &str, value: &str, max_age: u64) -> String {
        let mut parts = vec![
            format!("{name}={value}"),
            "Path=/".into(),
            "HttpOnly".into(),
            "SameSite=Strict".into(),
        ];
        if self.secure {
            parts.push("Secure".into());
        }
        parts.push(format!("Max-Age={max_age}"));
        parts.join("; ")
    }

    /// The cookies for the right password, the session's first.
    fn login(&self, candidate: &str, headers: &HeaderMap) -> Option<Vec<String>> {
        if !self.required() {
            return Some(Vec::new());
        }
        if !equal(candidate, &self.password) {
            return None;
        }
        let mut sessions = self.sessions.lock().expect("lock");
        if sessions.len() >= 256
            && let Some(oldest) = sessions
                .iter()
                .min_by_key(|(_, e)| **e)
                .map(|(k, _)| k.clone())
        {
            sessions.remove(&oldest);
        }
        let id = hex::encode(rand::random::<[u8; 16]>());
        sessions.insert(id.clone(), Instant::now() + self.ttl);
        let known = self
            .known(headers)
            .unwrap_or_else(|| hex::encode(rand::random::<[u8; 16]>()));
        let known = format!("{known}.{}", self.sign(&known));
        Some(vec![
            self.cookie(COOKIE, &id, self.ttl.as_secs()),
            self.cookie(KNOWN, &known, KNOWN_FOR),
        ])
    }

    fn logout(&self, headers: &HeaderMap) -> String {
        self.sessions
            .lock()
            .expect("lock")
            .remove(&Self::session_id(headers));
        self.cookie(COOKIE, "", 0)
    }
}

/// Whether two secrets are equal, in a time that says nothing about them.
fn equal(a: &str, b: &str) -> bool {
    let (x, y) = (Sha256::digest(a), Sha256::digest(b));
    let differ = x.iter().zip(y.iter()).fold(0, |all, (x, y)| all | (x ^ y));
    a.len() == b.len() && differ == 0
}

fn write_private(path: &Path, content: &str) -> std::io::Result<()> {
    crate::state::write_atomic(path, content.as_bytes(), 0o600)
}

fn validation(config: &Value, env_path: &Path) -> Value {
    let mut env: Env = config::load_dotenv(env_path);
    env.extend(std::env::vars());
    let version = config::schema_version(config).ok();
    let (errors, warnings, issues) = config::validate(config, &env);
    json!({
        "errors": errors, "warnings": warnings, "issues": issues,
        "schemaVersion": version, "runtimeSupported": issues.is_empty(),
    })
}

/// The warnings of a config that is to be saved (`validation`) but for those
/// that the one on the disk (`original`) has as well: nobody has to agree to
/// them again at every save.
fn new_warnings(result: &Value, original: &str, env_path: &Path) -> Vec<Value> {
    let warnings = result["warnings"].as_array().cloned().unwrap_or_default();
    if warnings.is_empty() {
        return warnings;
    }
    let known = serde_json::from_str::<Value>(original)
        .map(|config| validation(&config, env_path)["warnings"].take())
        .unwrap_or_default();
    let known = known.as_array().map_or(&[][..], Vec::as_slice);
    let new = warnings.into_iter().filter(|text| !known.contains(text));
    new.collect()
}

fn env_refs(config: &Value) -> Vec<String> {
    let mut refs = HashSet::new();
    config::collect_env_refs(config, &mut refs);
    let mut list: Vec<String> = refs.into_iter().collect();
    list.sort();
    list
}

fn cache_summary(cache: &Value) -> Value {
    let mut preview = Vec::new();
    let (mut buckets, mut items) = (0usize, 0usize);
    for (channel, bucket) in cache.as_object().into_iter().flatten() {
        for (name, values) in bucket.as_object().into_iter().flatten() {
            if let Some(list) = values.as_array() {
                buckets += 1;
                items += list.len();
                preview.push(json!({ "channel": channel, "bucket": name, "count": list.len() }));
            }
        }
    }
    preview.sort_by_key(|p| std::cmp::Reverse(p["count"].as_u64().unwrap_or(0)));
    preview.truncate(24);
    json!({ "channelBuckets": cache.as_object().map_or(0, Map::len), "totalBuckets": buckets, "totalItems": items, "preview": preview })
}

fn runtime_channels(config: &Value) -> Vec<config::Channel> {
    config::runtime_shape(config)
        .map(|shape| config::collect_channels(&shape))
        .unwrap_or_default()
}

fn secret_status(config: &Value, env_text: &str) -> Map<String, Value> {
    let parsed = config::parse_dotenv(env_text);
    let mut names: Vec<String> = env_refs(config)
        .into_iter()
        .chain(parsed.keys().cloned())
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    names.sort();
    names
        .into_iter()
        .map(|name| {
            let set = std::env::var(&name)
                .ok()
                .or_else(|| parsed.get(&name).cloned())
                .is_some_and(|v| !v.is_empty());
            let status = if set { "Configured" } else { "Missing" };
            (name, json!(status))
        })
        .collect()
}

fn reserved_secret(name: &str) -> bool {
    let upper = name.to_uppercase();
    [
        "NODE_",
        "LD_",
        "DYLD_",
        "XFEEDER_DASHBOARD_",
        "XFEEDER_UPDATE",
        "NPM_",
    ]
        .iter()
        .any(|p| upper.starts_with(p))
        || matches!(
            upper.as_str(),
            "BASH_ENV" | "ENV" | "PATH" | "HOME" | "SHELL"
        )
        // An account password, not a webhook: set it in the terminal only.
        || upper == "STEAMCMD_PASSWORD"
}

fn replace_secret(env_text: &str, name: &str, value: &str) -> Result<String, &'static str> {
    if value.is_empty()
        || value.len() > 8192
        || value.chars().any(|c| c.is_control())
        || value.trim() != value
        || ((value.starts_with('"') && value.ends_with('"'))
            || (value.starts_with('\'') && value.ends_with('\'')))
    {
        return Err("Secret value must be a nonempty single line");
    }
    let ending = if env_text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let mut lines: Vec<String> = env_text
        .split('\n')
        .map(|l| l.trim_end_matches('\r').to_string())
        .collect();
    let mut matches = 0;
    for line in &mut lines {
        let trimmed = line.trim_start();
        if let Some((key, _)) = trimmed.split_once('=')
            && key.trim_end() == name
        {
            let prefix_len = line.len() - trimmed.len() + trimmed.find('=').unwrap_or(0) + 1;
            let spaces = line[prefix_len..].len() - line[prefix_len..].trim_start().len();
            *line = format!("{}{value}", &line[..prefix_len + spaces]);
            matches += 1;
        }
    }
    if matches > 1 {
        return Err("Duplicate environment key must be resolved first");
    }
    if matches == 0 {
        if lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.push(format!("{name}={value}"));
    }
    Ok(format!(
        "{}{ending}",
        lines.join(ending).trim_end_matches(['\r', '\n'])
    ))
}

fn network_runtime(config_path: &Path, network: &Value) -> Value {
    let stale = |reason: &str| json!({ "available": false, "applied": false, "reason": reason });
    let path = telemetry::runtime_path(config_path);
    let Ok(text) = std::fs::read_to_string(&path) else {
        return stale("Worker metrics unavailable");
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return stale("Worker metrics unavailable");
    };
    let updated = value["updatedAt"]
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
    let Some(updated) =
        updated.filter(|_| value["schemaVersion"] == json!(1) && value["metrics"].is_object())
    else {
        return stale("Worker metrics unavailable");
    };
    let age = chrono::Utc::now().timestamp_millis() - updated.timestamp_millis();
    if !(-1000..=6500).contains(&age) {
        return json!({ "available": false, "applied": false, "reason": "Worker metrics are stale", "updatedAt": value["updatedAt"] });
    }
    let applied = config::normalize_network(network)
        .map(|n| telemetry::network_signature(&n))
        .ok()
        == value["configSignature"].as_str().map(str::to_string);
    json!({ "available": true, "applied": applied, "updatedAt": value["updatedAt"], "metrics": value["metrics"], "workerReady": value["workerReady"] == json!(true) })
}

fn worker_ready(config_path: &Path) -> bool {
    let config = read_json(config_path);
    if config::normalize_network(js::get(&config, "network")).is_err() {
        return false;
    }
    let runtime = network_runtime(config_path, js::get(&config, "network"));
    runtime["available"] == json!(true)
        && runtime["applied"] == json!(true)
        && runtime["workerReady"] == json!(true)
        && runtime["metrics"]["stopping"] == json!(false)
}

/// Does a worker run?
fn worker_runs(paths: &Paths) -> bool {
    crate::requests::worker_runs(&paths.cache) || worker_ready(&paths.config)
}

fn network_settings(config_path: &Path) -> (Value, Value) {
    let text = read_text(config_path);
    let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
    let raw = js::get(&config, "network");
    let payload = match config::normalize_network(raw) {
        Ok(net) => json!({
            "settings": {
                "bandwidthProfile": net.bandwidth_profile,
                "downloadLimitMbps": js::get(raw, "downloadLimitMbps"),
                "uploadLimitMbps": js::get(raw, "uploadLimitMbps"),
                "networkFriendlyMode": net.network_friendly_mode,
                "maxConcurrentRequests": net.max_concurrent_requests,
                "maxConcurrentScraplingRequests": net.max_concurrent_scrapling_requests,
                "scraplingResourceSaving": net.scrapling_resource_saving,
                "setupTimeoutMs": net.setup_timeout_ms,
                "idleTimeoutMs": net.idle_timeout_ms,
                "requestDeadlineMs": net.request_deadline_ms,
                "shutdownGraceMs": net.shutdown_grace_ms,
            },
            "revision": revision(&text),
            "errors": [],
            "effective": {
                "downloadLimitBytesPerSecond": net.download_bytes_per_second,
                "uploadLimitBytesPerSecond": net.upload_bytes_per_second,
                "httpConcurrency": net.http_concurrency(),
                "scraplingConcurrency": net.scrapling_concurrency(),
            },
            "runtime": network_runtime(config_path, raw),
        }),
        Err(errors) => json!({
            "settings": null, "revision": revision(&text), "errors": errors, "effective": null,
            "runtime": { "available": false, "applied": false, "reason": "Invalid network configuration" },
        }),
    };
    (config, payload)
}

fn channel_projection(config: &Value) -> Vec<Value> {
    runtime_channels(config)
        .iter()
        .enumerate()
        .map(|(index, channel)| {
            let id_input = json!([channel.source_key, channel.name.as_ref().map_or(json!(index), |n| json!(n))]).to_string();
            json!({
                "id": &revision(&id_input)[..24],
                "label": channel.display.as_ref().or(channel.name.as_ref()).map_or_else(|| format!("Channel {}", index + 1), |n| js::prefix16(&sanitize_text(n), 80).to_string()),
                "intervalMinutes": channel.time_checker,
                "maxEntriesPerCycle": channel.request_send,
                "sources": { "feedCount": channel.feeds.len(), "discord": channel.discord.is_some() },
                "destinations": { "webhook": channel.has_webhook(), "telegram": channel.has_telegram(),
                                  "slack": channel.slack.is_some(), "mattermost": channel.mattermost.is_some(),
                                  "json": channel.json_webhook.is_some() },
            })
        })
        .collect()
}

fn settings_projection(config: &Value, network: Value) -> Value {
    let v2 = config["schemaVersion"] == json!(2);
    let settings = if v2 {
        js::get(config, "settings")
    } else {
        js::get(config, "Settings")
    };
    let ints = js::get(config, "integrations");
    let pick = |v2_key: &str, v1_key: &str| {
        if v2 {
            js::get(settings, v2_key)
        } else {
            js::get(settings, v1_key)
        }
    };
    json!({
        "schemaVersion": if v2 { 2 } else { 1 },
        "general": {
            "logs": pick("logs", "Logs") == &json!(true),
            "expertDiagnostics": pick("debugExpert", "DebugExpert") == &json!(true),
            "maxConcurrentChannels": js::or_else(&[pick("maxConcurrentChannels", "MaxConcurrentChannels")], json!(1)),
        },
        "integrations": {
            "proxyEnabled": if v2 { js::path(ints, &["proxy", "enabled"]) } else { js::path(config, &["Proxy", "Enabled"]) } == &json!(true),
            "scraplingEnabled": if v2 { js::path(ints, &["scrapling", "enabled"]) } else { js::path(config, &["Scrapling", "Enabled"]) } == &json!(true),
        },
        "network": network,
    })
}

fn public_event(raw: &Value) -> Option<Value> {
    const TYPES: [&str; 16] = [
        "worker.started",
        "worker.stopped",
        "channel.started",
        "channel.completed",
        "channel.failed",
        "feed.fetch.started",
        "feed.fetch.completed",
        "feed.not_modified",
        "feed.parse.completed",
        "feed.failed",
        "feed.processing.failed",
        "delivery.sent",
        "delivery.failed",
        "retry.scheduled",
        "scrapling.used",
        "config.reloaded",
    ];
    let kind = raw["type"].as_str().filter(|t| TYPES.contains(t))?;
    let time = raw["time"]
        .as_str()
        .filter(|t| chrono::DateTime::parse_from_rfc3339(t).is_ok())?;
    let fail = kind.ends_with(".failed") || raw["level"] == json!("error");
    let warn = kind == "scrapling.used";
    let source = if kind.starts_with("delivery.") {
        "delivery"
    } else if kind.starts_with("feed.") || warn {
        "fetch"
    } else {
        "worker"
    };
    let channel = raw["channelId"]
        .as_str()
        .filter(|c| c.len() == 16 && c.bytes().all(|b| b.is_ascii_hexdigit()))
        .map_or(String::new(), |c| format!("channel:{c}"));
    Some(json!({
        "id": raw["id"].as_u64().unwrap_or(0), "time": time, "event": kind, "type": source,
        "status": if fail { "error" } else if warn { "warning" } else { "success" },
        "channel": channel,
        "source": raw["sourceId"].as_str().filter(|c| c.len() == 16 && c.bytes().all(|b| b.is_ascii_hexdigit())).map_or(String::new(), |c| format!("feed:{c}")),
        "target": raw["destination"].as_str().unwrap_or(""),
        "durationMs": raw["durationMs"].as_u64(), "message": kind.replace('.', " "), "dryRun": raw["dryRun"] == json!(true),
        "details": { "event": kind, "httpStatus": raw["httpStatus"].as_u64(), "itemCount": raw["itemCount"].as_u64(), "errorCode": raw["errorCode"] },
    }))
}

fn structured_activity(config_path: &Path, limit: usize) -> Value {
    let Some(data) = read_activity(config_path) else {
        return json!({ "available": false, "items": [], "channels": {}, "summary": { "lastActivityAt": null, "deliveries24h": null, "errors24h": null, "health": "unknown", "observedSince": null, "truncated": false, "partialWindow": true } });
    };
    let items: Vec<Value> = data["events"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(public_event)
        .collect();
    let now = chrono::Utc::now().timestamp_millis();
    let at = |item: &Value| {
        item["time"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map_or(0, |d| d.timestamp_millis())
    };
    let mut channels = Map::new();
    let mut last = Value::Null;
    for item in items.iter().filter(|i| i["dryRun"] != json!(true)) {
        last = item["time"].clone();
        if let Some(channel) = item["channel"].as_str().filter(|c| !c.is_empty()) {
            let state = channels.entry(channel.to_string()).or_insert_with(
                || json!({ "status": "unknown", "lastCheck": null, "deliveries": 0 }),
            );
            if item["status"] == json!("error") {
                state["status"] = json!("error");
            } else if state["status"] == json!("unknown") {
                state["status"] = json!("healthy");
            }
            let event = item["event"].as_str().unwrap_or("");
            if event.starts_with("channel.")
                && (event.ends_with(".completed") || event.ends_with(".failed"))
            {
                state["lastCheck"] = item["time"].clone();
            }
            if event == "delivery.sent" {
                state["deliveries"] = json!(state["deliveries"].as_u64().unwrap_or(0) + 1);
            }
        }
    }
    let recent: Vec<&Value> = items
        .iter()
        .filter(|i| i["dryRun"] != json!(true) && now - at(i) <= 86_400_000)
        .collect();
    let errors = recent
        .iter()
        .filter(|i| i["status"] == json!("error"))
        .count();
    let stale = last
        .as_str()
        .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
        .is_none_or(|t| now - t.timestamp_millis() > 180_000);
    let count = data["events"].as_array().map_or(0, Vec::len);
    let observed = items.first().map_or(Value::Null, |i| i["time"].clone());
    let partial = items.is_empty()
        || items.first().is_some_and(|i| now - at(i) < 86_400_000)
        || count >= 2000;
    let shown: Vec<Value> = items
        .iter()
        .rev()
        .take(limit.clamp(1, 2000))
        .cloned()
        .collect();
    json!({
        "available": true, "items": shown, "channels": channels,
        "summary": {
            "lastActivityAt": last,
            "deliveries24h": recent.iter().filter(|i| i["event"] == json!("delivery.sent")).count(),
            "errors24h": errors,
            "health": if errors > 0 { "warning" } else if stale { "unknown" } else { "healthy" },
            "observedSince": observed, "truncated": count >= 2000, "partialWindow": partial,
        },
        "source": "structured",
    })
}

fn public_metrics(input: &Value) -> Value {
    let num = |v: &Value| {
        v.as_f64()
            .filter(|n| n.is_finite() && *n >= 0.0)
            .map_or(json!(0), js::number)
    };
    let counters: Map<String, Value> = COUNTERS
        .iter()
        .map(|n| (n.to_string(), num(&input["counters"][n])))
        .collect();
    let mut counters = counters;
    counters.insert("delivery_total".into(), json!({
        "webhook": { "success": num(&input["counters"]["delivery_total"]["webhook"]["success"]), "error": num(&input["counters"]["delivery_total"]["webhook"]["error"]) },
        "telegram": { "success": num(&input["counters"]["delivery_total"]["telegram"]["success"]), "error": num(&input["counters"]["delivery_total"]["telegram"]["error"]) },
    }));
    let durations: Map<String, Value> = DURATIONS
        .iter()
        .map(|n| {
            let s = &input["durations"][n];
            let buckets: Map<String, Value> = ["100", "500", "1000", "5000", "30000", "+Inf"].iter().map(|b| (b.to_string(), num(&s["buckets"][b]))).collect();
            (n.to_string(), json!({ "count": num(&s["count"]), "sum": num(&s["sum"]), "min": if s["min"].is_null() { Value::Null } else { num(&s["min"]) }, "max": if s["max"].is_null() { Value::Null } else { num(&s["max"]) }, "buckets": buckets }))
        })
        .collect();
    json!({
        "counters": counters,
        "network": if input["network"]["available"] == json!(true) { input["network"].clone() } else { json!({ "available": false }) },
        "gauges": { "active_jobs": num(&input["gauges"]["active_jobs"]), "failing_feeds": num(&input["gauges"]["failing_feeds"]), "queue_due_channels": num(&input["gauges"]["queue_due_channels"]) },
        "durations": durations,
    })
}

impl Server {
    fn state_payload(&self, auth: Value) -> Value {
        let text = read_text(&self.paths.config);
        let config: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({}));
        let cache = read_json(&self.paths.cache);
        let env_values = config::load_dotenv(&self.paths.env);
        let validation = validation(&config, &self.paths.env);
        let shape = config::runtime_shape(&config).unwrap_or_else(|_| json!({}));
        let groups: Vec<Value> = config::channel_groups(&shape)
            .into_iter()
            .map(|(key, value)| json!({ "key": key, "mode": if value.is_array() { "array" } else { "object" }, "count": value.as_array().map_or_else(|| value.as_object().map_or(0, Map::len), Vec::len) }))
            .collect();
        let channels = runtime_channels(&config);
        let refs = env_refs(&config);
        let mut names: Vec<String> = env_values
            .keys()
            .cloned()
            .chain(refs.iter().cloned())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        names.sort();
        let env_status: Map<String, Value> = names
            .into_iter()
            .map(|name| {
                let set = std::env::var(&name)
                    .ok()
                    .or_else(|| env_values.get(&name).cloned())
                    .is_some_and(|v| !v.is_empty());
                let status = if set { "configured" } else { "missing" };
                (name, json!(status))
            })
            .collect();
        json!({
            "config": config,
            "revision": revision(&text),
            "warnings": validation["warnings"],
            "errors": validation["errors"],
            "envStatus": env_status,
            "envExample": read_text(&self.paths.config.with_file_name(".env.example")),
            "cacheSummary": cache_summary(&cache),
            "stats": {
                "groups": groups, "totalChannelGroups": groups.len(), "totalChannels": channels.len(),
                "totalFeeds": channels.iter().map(|c| c.feeds.len()).sum::<usize>(), "envRefs": refs,
            },
            "auth": auth,
            "meta": {
                "host": self.host, "port": self.port,
                "configPath": self.paths.config, "envPath": self.paths.env, "cachePath": self.paths.cache,
                "appVersion": VERSION,
                "configReload": "worker picks up config and .env changes from disk on the next cycle",
                "security": { "authMode": auth["mode"], "passwordRequired": auth["required"] == json!(true) },
            },
        })
    }

    fn external_worker(&self) -> bool {
        let config = read_json(&self.paths.config);
        if network_runtime(&self.paths.config, js::get(&config, "network"))["available"]
            == json!(true)
        {
            return true;
        }
        let record = read_json(&telemetry::runtime_path(&self.paths.config));
        match record["pid"].as_i64().filter(|p| *p > 1) {
            Some(pid) => {
                let alive = unsafe { libc::kill(pid as i32, 0) } == 0;
                alive || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
            }
            None => false,
        }
    }

    async fn worker_status(&self, worker: &mut Worker) -> Value {
        if let Some(child) = worker.child.as_mut()
            && child.try_wait().ok().flatten().is_some()
        {
            worker.child = None;
        }
        let managed = worker.child.is_some();
        json!({ "running": managed, "externalWorker": !managed && self.external_worker(), "busy": worker.busy, "managed": managed, "control": self.worker_control })
    }

    /// What the program that this process goes on as should find: who is
    /// logged in, and whether there was a worker of this dashboard's own.
    async fn leave_to_next(&self, updates: &crate::update::Updates) {
        // The update itself ends right after it has said what is to run.
        for _ in 0..50 {
            if !updates.busy() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if self.worker.lock().await.child.is_some() && self.worker_run("stop").await.is_ok() {
            crate::update::leave_to_next(crate::update::HAD_WORKER, "1".into());
        }
        updates.leave_sessions(&self.auth.sessions());
    }

    async fn worker_action(&self, action: &str) -> Response {
        match self.worker_run(action).await {
            Ok(status) => reply(StatusCode::OK, &status, &[]),
            Err((status, message)) => err(status, &message),
        }
    }

    async fn worker_run(&self, action: &str) -> Result<Value, (StatusCode, String)> {
        if !self.worker_control {
            return Err((
                StatusCode::CONFLICT,
                "Worker control is off (XFEEDER_DASHBOARD_WORKER_CONTROL=off): the worker runs as its own service or container; start and stop it there".into(),
            ));
        }
        let mut worker = self.worker.lock().await;
        if worker.busy {
            return Err((StatusCode::CONFLICT, "Worker operation in progress".into()));
        }
        let _ = self.worker_status(&mut worker).await;
        if matches!(action, "stop" | "restart") {
            let Some(mut child) = worker.child.take() else {
                return Err((
                    StatusCode::CONFLICT,
                    "Only dashboard-managed workers can be stopped here".into(),
                ));
            };
            worker.busy = true;
            if let Some(pid) = child.id() {
                unsafe {
                    libc::kill(pid as i32, libc::SIGTERM);
                }
            }
            let stopped = tokio::time::timeout(Duration::from_secs(15), child.wait())
                .await
                .is_ok();
            worker.busy = false;
            if !stopped {
                worker.child = Some(child);
                return Err((
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Worker shutdown still in progress; do not start another worker".into(),
                ));
            }
            if action == "stop" {
                let mut status = self.worker_status(&mut worker).await;
                status["action"] = json!("stop");
                return Ok(status);
            }
        }
        if worker.child.is_some() || self.external_worker() {
            return Err((
                StatusCode::CONFLICT,
                "Worker is already running or managed externally".into(),
            ));
        }
        // (The installed program, which lets that of an update take over.)
        let spawned = tokio::process::Command::new(crate::update::installed())
            .args(["run", "--config"])
            .arg(&self.paths.config)
            .arg("--cache")
            .arg(&self.paths.cache)
            .current_dir(self.paths.config.parent().unwrap_or(Path::new(".")))
            .env("XFEEDER_RUN_ONCE", "0")
            .env("XFEEDER_DRY_RUN", "0")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn();
        match spawned {
            Ok(child) => {
                worker.child = Some(child);
                let mut status = self.worker_status(&mut worker).await;
                status["action"] = json!(action);
                Ok(status)
            }
            Err(e) => Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Worker control failed: {e}"),
            )),
        }
    }

    async fn handle(self: Arc<Self>, request: Request<Body>) -> Response {
        let response = self.route(request).await;
        let mut response = self.base_path.outside(response).await;
        let headers = response.headers_mut();
        headers.insert(
            "x-content-type-options",
            HeaderValue::from_static("nosniff"),
        );
        // same-origin (not no-referrer): browsers then send a real Origin
        // header on form posts, which the CSRF check relies on.
        headers.insert("referrer-policy", HeaderValue::from_static("same-origin"));
        // A dashboard on a public address is nothing to be found by a search.
        headers.insert(
            "x-robots-tag",
            HeaderValue::from_static("noindex, nofollow"),
        );
        headers.insert(
            "content-security-policy",
            HeaderValue::from_static("default-src 'none'; style-src 'self'; img-src 'self' data:; manifest-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'"),
        );
        response
    }

    async fn route(&self, request: Request<Body>) -> Response {
        let (parts, body) = request.into_parts();
        let method = parts.method.clone();
        let headers = parts.headers;
        let path = self.base_path.inside(parts.uri.path()).to_string();
        let query: HashMap<String, String> = parts
            .uri
            .query()
            .map(|q| {
                url::form_urlencoded::parse(q.as_bytes())
                    .into_owned()
                    .collect()
            })
            .unwrap_or_default();
        let host_header = headers
            .get(header::HOST)
            .and_then(|h| h.to_str().ok())
            .unwrap_or("")
            .to_lowercase();
        let locals: Vec<String> = if is_loopback(&self.host) {
            vec!["127.0.0.1".into(), "localhost".into(), "[::1]".into()]
        } else if self.host.contains(':') {
            vec![format!("[{}]", self.host)]
        } else {
            vec![self.host.clone()]
        };
        let mut authorities: Vec<String> = locals
            .iter()
            .map(|h| format!("{h}:{}", self.port).to_lowercase())
            .collect();
        let public = url::Url::parse(&self.public_origin).ok();
        if let Some(public) = &public {
            authorities.push(
                public
                    .host_str()
                    .map(|h| match public.port() {
                        Some(p) => format!("{h}:{p}"),
                        None => h.to_string(),
                    })
                    .unwrap_or_default()
                    .to_lowercase(),
            );
        }
        // Bound to loopback, a loopback name with another port is an SSH
        // tunnel (local port ≠ server port). Only literal loopback names are
        // accepted, so DNS rebinding through a foreign host name still fails.
        if is_loopback(&self.host)
            && !authorities.contains(&host_header)
            && host_header
                .rsplit_once(':')
                .is_some_and(|(h, p)| locals.iter().any(|l| l == h) && p.parse::<u16>().is_ok())
        {
            authorities.push(host_header.clone());
        }
        let expected_origin: Vec<String> = if self.public_origin.is_empty() {
            authorities.iter().map(|a| format!("http://{a}")).collect()
        } else {
            vec![self.public_origin.clone()]
        };
        if !authorities.contains(&host_header) {
            return err(StatusCode::FORBIDDEN, "Untrusted Host.");
        }
        let origin = headers
            .get(header::ORIGIN)
            .and_then(|o| o.to_str().ok())
            .map(str::trim)
            .filter(|o| *o != "null")
            .unwrap_or("")
            .to_string();
        let same_origin = !origin.is_empty() && expected_origin.contains(&origin);
        let fetch_same_origin =
            headers.get("sec-fetch-site").and_then(|v| v.to_str().ok()) == Some("same-origin");
        if !origin.is_empty() && !same_origin {
            return err(StatusCode::FORBIDDEN, "Origin mismatch.");
        }
        let auth = self.auth.state(&headers);
        let authorized = auth["authenticated"] == json!(true);
        let denied = || {
            reply(
                StatusCode::UNAUTHORIZED,
                &json!({ "error": "Dashboard password required.", "auth": auth }),
                &[],
            )
        };
        let mutating = !matches!(method, Method::GET | Method::HEAD);
        if mutating && !same_origin && path.starts_with("/api/") {
            return err(StatusCode::FORBIDDEN, "Origin mismatch.");
        }
        let most = if authorized { MAX_BODY } else { MAX_LOGIN };
        let body = match to_bytes(body, most).await {
            Ok(bytes) => String::from_utf8_lossy(&bytes).into_owned(),
            Err(_) => return err(StatusCode::PAYLOAD_TOO_LARGE, "Payload too large"),
        };
        let parse = |text: &str| -> Result<Value, Response> {
            let text = if text.trim().is_empty() { "{}" } else { text };
            serde_json::from_str(text).map_err(|_| err(StatusCode::BAD_REQUEST, "Invalid JSON."))
        };
        let if_match = headers
            .get(header::IF_MATCH)
            .and_then(|h| h.to_str().ok())
            .map(str::to_string);
        let accept_warnings = headers
            .get("x-xfeeder-accept-warnings")
            .and_then(|h| h.to_str().ok())
            == Some("true");
        let config_text = read_text(&self.paths.config);
        let current_rev = revision(&config_text);

        match (method.clone(), path.as_str()) {
            (Method::GET, "/api/live" | "/api/health/live") => reply(
                StatusCode::OK,
                &json!({ "ok": true, "service": "xfeeder-dashboard", "status": "live" }),
                &[],
            ),
            (Method::GET, "/api/ready" | "/api/health/ready") => {
                let ready = worker_ready(&self.paths.config);
                reply(
                    if ready {
                        StatusCode::OK
                    } else {
                        StatusCode::SERVICE_UNAVAILABLE
                    },
                    &json!({ "ok": ready, "service": "xfeeder-worker", "status": if ready { "ready" } else { "not-ready" } }),
                    &[],
                )
            }
            (Method::GET, "/api/health") => reply(
                StatusCode::OK,
                &json!({ "ok": true, "name": "xfeeder-dashboard", "version": VERSION, "authRequired": self.auth.required(), "time": crate::text::now_iso() }),
                &[],
            ),
            (Method::GET, "/api/auth-state") => {
                reply(StatusCode::OK, &json!({ "auth": auth }), &[])
            }
            (Method::POST, "/api/login") => {
                let retry = self.auth.reserve_login(&headers);
                if retry > 0 {
                    return reply(
                        StatusCode::TOO_MANY_REQUESTS,
                        &json!({ "error": "Too many login attempts. Try again later." }),
                        &[("Retry-After", retry.to_string())],
                    );
                }
                let payload = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                let password = payload["password"].as_str().unwrap_or("");
                match self.auth.login(password, &headers) {
                    None => reply(
                        StatusCode::UNAUTHORIZED,
                        &json!({ "error": "Invalid dashboard password.", "auth": auth }),
                        &[],
                    ),
                    Some(cookies) => {
                        let extra: Vec<(&str, String)> =
                            cookies.into_iter().map(|c| ("Set-Cookie", c)).collect();
                        let mode = if self.auth.required() {
                            "password"
                        } else {
                            "local-open"
                        };
                        reply(
                            StatusCode::OK,
                            &json!({ "ok": true, "auth": { "required": self.auth.required(), "authenticated": true, "mode": mode } }),
                            &extra,
                        )
                    }
                }
            }
            (Method::POST, "/api/logout") => reply(
                StatusCode::OK,
                &json!({ "ok": true }),
                &[("Set-Cookie", self.auth.logout(&headers))],
            ),
            (_, p) if p.starts_with("/api/") && !authorized => denied(),
            (Method::GET, "/api/worker/control") => {
                let mut worker = self.worker.lock().await;
                let status = self.worker_status(&mut worker).await;
                reply(StatusCode::OK, &status, &[])
            }
            (Method::POST, "/api/worker/control") => {
                let payload = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                match payload["action"].as_str() {
                    Some(action @ ("start" | "stop" | "restart")) => {
                        self.worker_action(action).await
                    }
                    _ => err(StatusCode::BAD_REQUEST, "Invalid worker action."),
                }
            }
            (Method::GET, "/api/state") => reply(
                StatusCode::OK,
                &self.state_payload(auth),
                &[
                    ("Deprecation", "true".into()),
                    (
                        "Link",
                        "</api/advanced/config>; rel=\"successor-version\"".into(),
                    ),
                ],
            ),
            (Method::POST, "/api/validate") => match parse(&body) {
                Ok(config) => reply(StatusCode::OK, &validation(&config, &self.paths.env), &[]),
                Err(r) => r,
            },
            (Method::PUT, "/api/config") => {
                let config = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                if !config.is_object() {
                    return err(
                        StatusCode::BAD_REQUEST,
                        "Config root must be a JSON object.",
                    );
                }
                let Some(tag) = if_match else {
                    return err(
                        StatusCode::PRECONDITION_REQUIRED,
                        "Configuration revision required. Reload settings first.",
                    );
                };
                if tag != format!("\"{current_rev}\"") {
                    return err(
                        StatusCode::PRECONDITION_FAILED,
                        "Configuration changed elsewhere. Refresh before saving.",
                    );
                }
                let mut result = validation(&config, &self.paths.env);
                if result["schemaVersion"] == json!(2)
                    && result["errors"].as_array().is_some_and(Vec::is_empty)
                {
                    return reply(
                        StatusCode::CONFLICT,
                        &json!({ "error": "Schema v2 runs in the worker but cannot yet be saved by the legacy dashboard editor.", "code": "CONFIG_EDITOR_V2_UNSUPPORTED" }),
                        &[],
                    );
                }
                if result["errors"].as_array().is_some_and(|e| !e.is_empty()) {
                    result["error"] = json!("Configuration validation failed.");
                    return reply(StatusCode::BAD_REQUEST, &result, &[]);
                }
                if !accept_warnings
                    && !new_warnings(&result, &config_text, &self.paths.env).is_empty()
                {
                    result["error"] = json!("Review configuration warnings before saving.");
                    return reply(StatusCode::UNPROCESSABLE_ENTITY, &result, &[]);
                }
                if let Err(e) = write_private(
                    &self.paths.config,
                    &format!(
                        "{}\n",
                        serde_json::to_string_pretty(&config).unwrap_or_default()
                    ),
                ) {
                    return err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &sanitize_text(&e.to_string()),
                    );
                }
                reply(StatusCode::OK, &self.state_payload(auth), &[])
            }
            (Method::PUT, "/api/env") => {
                let payload = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                let Some(content) = payload["content"].as_str() else {
                    return err(
                        StatusCode::BAD_REQUEST,
                        "Environment content must be a string.",
                    );
                };
                let content = if content.ends_with('\n') {
                    content.to_string()
                } else {
                    format!("{content}\n")
                };
                if let Err(e) = write_private(&self.paths.env, &content) {
                    return err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &sanitize_text(&e.to_string()),
                    );
                }
                reply(StatusCode::OK, &self.state_payload(auth), &[])
            }
            (Method::GET, "/api/secrets/status") => {
                let env_text = read_text(&self.paths.env);
                reply(
                    StatusCode::OK,
                    &json!({ "secrets": secret_status(&read_json(&self.paths.config), &env_text), "revision": revision(&env_text) }),
                    &[],
                )
            }
            (Method::PUT, p) if p.starts_with("/api/secrets/") => {
                let name = percent_decode(&p["/api/secrets/".len()..]).unwrap_or_default();
                let valid = !name.is_empty()
                    && name.len() <= 128
                    && name
                        .chars()
                        .next()
                        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
                    && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
                if !valid || reserved_secret(&name) {
                    return err(StatusCode::BAD_REQUEST, "Invalid or reserved secret name");
                }
                let config = read_json(&self.paths.config);
                let existing = read_text(&self.paths.env);
                if !secret_status(&config, &existing).contains_key(&name) {
                    return err(
                        StatusCode::NOT_FOUND,
                        "Secret must be referenced by config or declared in .env",
                    );
                }
                let Some(tag) = if_match else {
                    return err(
                        StatusCode::PRECONDITION_REQUIRED,
                        "Environment revision required",
                    );
                };
                if tag != format!("\"{}\"", revision(&existing)) {
                    return err(
                        StatusCode::PRECONDITION_FAILED,
                        "Environment changed since last refresh",
                    );
                }
                let payload = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                let Some(value) = payload["value"].as_str() else {
                    return err(
                        StatusCode::BAD_REQUEST,
                        "Replacement secret must be a string",
                    );
                };
                let Ok(updated) = replace_secret(&existing, &name, value) else {
                    return err(StatusCode::BAD_REQUEST, "Unsafe or invalid secret value");
                };
                if let Err(e) = write_private(&self.paths.env, &updated) {
                    return err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &sanitize_text(&e.to_string()),
                    );
                }
                reply(
                    StatusCode::OK,
                    &json!({ "ok": true, "secrets": secret_status(&config, &updated), "revision": revision(&updated) }),
                    &[],
                )
            }
            (Method::GET, "/api/settings/network" | "/api/network/metrics") => {
                let (_, payload) = network_settings(&self.paths.config);
                let body = if path == "/api/network/metrics" {
                    payload["runtime"].clone()
                } else {
                    payload.clone()
                };
                reply(
                    StatusCode::OK,
                    &body,
                    &[(
                        "ETag",
                        format!("\"{}\"", js::to_string(&payload["revision"])),
                    )],
                )
            }
            (Method::PUT, "/api/settings/network") => {
                let settings = match parse(&body) {
                    Ok(v) => v,
                    Err(r) => return r,
                };
                if let Err(errors) = config::normalize_network(&settings) {
                    return reply(
                        StatusCode::BAD_REQUEST,
                        &json!({ "error": "Invalid network settings.", "errors": errors }),
                        &[],
                    );
                }
                let (mut config, payload) = network_settings(&self.paths.config);
                let Some(tag) = if_match else {
                    return err(
                        StatusCode::PRECONDITION_REQUIRED,
                        "Configuration revision required. Reload settings first.",
                    );
                };
                if tag != format!("\"{}\"", js::to_string(&payload["revision"])) {
                    return err(
                        StatusCode::PRECONDITION_FAILED,
                        "Configuration changed elsewhere. Refresh before saving.",
                    );
                }
                config["network"] = settings;
                if let Err(e) = write_private(
                    &self.paths.config,
                    &format!(
                        "{}\n",
                        serde_json::to_string_pretty(&config).unwrap_or_default()
                    ),
                ) {
                    return err(
                        StatusCode::INTERNAL_SERVER_ERROR,
                        &sanitize_text(&e.to_string()),
                    );
                }
                let (_, payload) = network_settings(&self.paths.config);
                reply(
                    StatusCode::OK,
                    &payload,
                    &[(
                        "ETag",
                        format!("\"{}\"", js::to_string(&payload["revision"])),
                    )],
                )
            }
            (Method::GET, "/api/activity") => {
                let limit = query
                    .get("limit")
                    .and_then(|l| l.parse().ok())
                    .unwrap_or(100);
                reply(
                    StatusCode::OK,
                    &structured_activity(&self.paths.config, limit),
                    &[],
                )
            }
            (Method::GET, "/api/metrics") => {
                let data = read_activity(&self.paths.config);
                let fresh = data
                    .as_ref()
                    .and_then(|d| d["updatedAt"].as_str())
                    .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
                    .is_some_and(|t| {
                        let age = chrono::Utc::now().timestamp_millis() - t.timestamp_millis();
                        (-1000..=6500).contains(&age)
                    });
                match data.filter(|_| fresh) {
                    Some(data) => reply(
                        StatusCode::OK,
                        &json!({ "available": true, "updatedAt": data["updatedAt"], "metrics": public_metrics(&data["metrics"]) }),
                        &[],
                    ),
                    None => reply(
                        StatusCode::SERVICE_UNAVAILABLE,
                        &json!({ "available": false, "error": "Worker metrics unavailable or stale" }),
                        &[],
                    ),
                }
            }
            (_, p)
                if p.starts_with("/api/channels/")
                    || matches!(
                        p,
                        "/api/overview"
                            | "/api/channels"
                            | "/api/settings"
                            | "/api/system/info"
                            | "/api/advanced/config"
                    ) =>
            {
                self.projections(
                    &method,
                    p,
                    &body,
                    &config_text,
                    &current_rev,
                    if_match,
                    accept_warnings,
                )
            }
            (Method::GET | Method::POST, p) if !p.starts_with("/api/") => {
                let request = ui::Req {
                    method: &method,
                    path: p,
                    query: &query,
                    form: if method == Method::POST {
                        ui::parse_form(&body)
                    } else {
                        HashMap::new()
                    },
                    headers: &headers,
                    authorized,
                    auth_required: self.auth.required(),
                    // (The second format of config.json is only read here.)
                    classic: self.classic || ui::is_second_format(&self.paths.config),
                    can_post: same_origin || (origin.is_empty() && fetch_same_origin),
                };
                ui::handle(self, &request).await
            }
            _ => err(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed."),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn projections(
        &self,
        method: &Method,
        path: &str,
        body: &str,
        text: &str,
        rev: &str,
        if_match: Option<String>,
        accept_warnings: bool,
    ) -> Response {
        let writable =
            *method == Method::PUT && matches!(path, "/api/advanced/config" | "/api/settings");
        if *method != Method::GET && !writable {
            return err(StatusCode::METHOD_NOT_ALLOWED, "Method not allowed.");
        }
        let Ok(mut config) = serde_json::from_str::<Value>(text) else {
            return err(StatusCode::INTERNAL_SERVER_ERROR, "Invalid config.json");
        };
        let tag = etag(rev);
        let save = |next: &Value| -> Result<String, Response> {
            let result = validation(next, &self.paths.env);
            if result["errors"].as_array().is_some_and(|e| !e.is_empty())
                || result["runtimeSupported"] == json!(false)
            {
                return Err(reply(
                    StatusCode::BAD_REQUEST,
                    &json!({ "error": "Configuration validation failed.", "issues": result["issues"], "errorCount": result["errors"].as_array().map_or(0, Vec::len) }),
                    &[],
                ));
            }
            if !accept_warnings && !new_warnings(&result, text, &self.paths.env).is_empty() {
                return Err(reply(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    &json!({ "error": "Review configuration warnings before saving.", "warningCount": result["warnings"].as_array().map_or(0, Vec::len) }),
                    &[],
                ));
            }
            write_private(
                &self.paths.config,
                &format!(
                    "{}\n",
                    serde_json::to_string_pretty(next).unwrap_or_default()
                ),
            )
            .map_err(|e| {
                err(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    &sanitize_text(&e.to_string()),
                )
            })?;
            Ok(revision(&read_text(&self.paths.config)))
        };
        if writable {
            let Some(given) = if_match else {
                return err(
                    StatusCode::PRECONDITION_REQUIRED,
                    "Configuration revision required.",
                );
            };
            if given != format!("\"{rev}\"") {
                return err(
                    StatusCode::PRECONDITION_FAILED,
                    "Configuration changed elsewhere. Refresh before saving.",
                );
            }
        }
        match (method.clone(), path) {
            (Method::GET, "/api/advanced/config") => reply(
                StatusCode::OK,
                &json!({ "config": config, "revision": rev, "warning": "Advanced config may contain inline secrets. Keep this response private." }),
                &[tag],
            ),
            (Method::PUT, "/api/advanced/config") => {
                let next: Value =
                    match serde_json::from_str(if body.trim().is_empty() { "{}" } else { body }) {
                        Ok(v) => v,
                        Err(_) => return err(StatusCode::BAD_REQUEST, "Invalid JSON."),
                    };
                if !next.is_object() {
                    return err(StatusCode::BAD_REQUEST, "Config root must be an object.");
                }
                match save(&next) {
                    Ok(written) => reply(
                        StatusCode::OK,
                        &json!({ "ok": true, "revision": written }),
                        &[etag(&written)],
                    ),
                    Err(response) => response,
                }
            }
            (Method::PUT, "/api/settings") => {
                let patch: Value =
                    serde_json::from_str(if body.trim().is_empty() { "{}" } else { body })
                        .unwrap_or(Value::Null);
                let general = &patch["general"];
                let valid = patch.as_object().is_some_and(|m| m.len() == 1)
                    && general.as_object().is_some_and(|g| {
                        !g.is_empty()
                            && g.keys().all(|k| {
                                matches!(
                                    k.as_str(),
                                    "logs" | "expertDiagnostics" | "maxConcurrentChannels"
                                )
                            })
                    })
                    && (general["logs"].is_null() || general["logs"].is_boolean())
                    && (general["expertDiagnostics"].is_null()
                        || general["expertDiagnostics"].is_boolean())
                    && (general["maxConcurrentChannels"].is_null()
                        || general["maxConcurrentChannels"]
                            .as_u64()
                            .is_some_and(|n| (1..=8).contains(&n)));
                if !valid {
                    return err(StatusCode::BAD_REQUEST, "Invalid settings patch.");
                }
                let v2 = config["schemaVersion"] == json!(2);
                let section = if v2 { "settings" } else { "Settings" };
                if !config[section].is_object() {
                    config[section] = json!({});
                }
                for (key, value) in general.as_object().into_iter().flatten() {
                    let field = match (v2, key.as_str()) {
                        (true, "expertDiagnostics") => "debugExpert",
                        (false, "logs") => "Logs",
                        (false, "expertDiagnostics") => "DebugExpert",
                        (false, "maxConcurrentChannels") => "MaxConcurrentChannels",
                        (_, other) => other,
                    };
                    config[section][field] = value.clone();
                }
                match save(&config) {
                    Ok(written) => {
                        let (_, network) = network_settings(&self.paths.config);
                        let mut body = settings_projection(&config, network["settings"].clone());
                        body["revision"] = json!(written);
                        reply(StatusCode::OK, &body, &[etag(&written)])
                    }
                    Err(response) => response,
                }
            }
            (_, "/api/overview") => {
                let channels = channel_projection(&config);
                reply(
                    StatusCode::OK,
                    &json!({
                        "workerReady": worker_ready(&self.paths.config),
                        "totalChannels": channels.len(),
                        "totalFeeds": channels.iter().map(|c| c["sources"]["feedCount"].as_u64().unwrap_or(0)).sum::<u64>(),
                        "destinations": {
                            "webhook": channels.iter().filter(|c| c["destinations"]["webhook"] == json!(true)).count(),
                            "telegram": channels.iter().filter(|c| c["destinations"]["telegram"] == json!(true)).count(),
                        },
                        "revision": rev,
                    }),
                    &[tag],
                )
            }
            (_, "/api/channels") => reply(
                StatusCode::OK,
                &json!({ "channels": channel_projection(&config), "revision": rev }),
                &[tag],
            ),
            (_, "/api/settings") => {
                let (_, network) = network_settings(&self.paths.config);
                let mut body = settings_projection(&config, network["settings"].clone());
                body["revision"] = json!(rev);
                reply(StatusCode::OK, &body, &[tag])
            }
            (_, "/api/system/info") => reply(
                StatusCode::OK,
                &json!({ "version": VERSION, "schemaVersion": if config["schemaVersion"] == json!(2) { 2 } else { 1 }, "workerReady": worker_ready(&self.paths.config), "revision": rev }),
                &[tag],
            ),
            (_, p) => {
                let id = &p["/api/channels/".len()..];
                if id.len() != 24
                    || !id
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                {
                    return err(StatusCode::BAD_REQUEST, "Invalid channel ID.");
                }
                match channel_projection(&config)
                    .into_iter()
                    .find(|c| c["id"] == json!(id))
                {
                    Some(channel) => reply(
                        StatusCode::OK,
                        &json!({ "channel": channel, "revision": rev }),
                        &[tag],
                    ),
                    None => err(StatusCode::NOT_FOUND, "Channel not found."),
                }
            }
        }
    }
}

fn percent_decode(text: &str) -> Option<String> {
    let mut bytes = Vec::with_capacity(text.len());
    let raw = text.as_bytes();
    let mut i = 0;
    while i < raw.len() {
        if raw[i] == b'%' {
            let hex = std::str::from_utf8(raw.get(i + 1..i + 3)?).ok()?;
            bytes.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            bytes.push(raw[i]);
            i += 1;
        }
    }
    String::from_utf8(bytes).ok()
}

pub async fn serve(options: Options) -> Result<(), String> {
    if !options.public_origin.is_empty() {
        let parsed = url::Url::parse(&options.public_origin).map_err(|e| e.to_string())?;
        if !matches!(parsed.scheme(), "http" | "https")
            || parsed.origin().ascii_serialization() != options.public_origin
        {
            return Err("XFEEDER_DASHBOARD_PUBLIC_ORIGIN must be an exact http(s) origin without a path or trailing slash.".into());
        }
    }
    let base_path = base_path::BasePath::new(&options.base_path)?;
    let auth = Auth::new(
        &options.public_origin,
        &options.host,
        options.password.clone(),
        options.session_ttl_hours,
    )?;
    let updates = crate::update::Updates::of(&options.data_dir);
    if let Some(sessions) = updates.take_sessions() {
        auth.take_sessions(sessions);
    }
    let addr: SocketAddr = format!(
        "{}:{}",
        if options.host.contains(':') {
            format!("[{}]", options.host)
        } else {
            options.host.clone()
        },
        options.port
    )
    .parse()
    .map_err(|e| format!("Invalid dashboard address: {e}"))?;
    let listener = match listener_from_before(addr) {
        Some(listener) => tokio::net::TcpListener::from_std(listener),
        None => tokio::net::TcpListener::bind(addr).await,
    };
    let listener = listener.map_err(|e| format!("Cannot bind {addr}: {e}"))?;
    let port = listener.local_addr().map_or(options.port, |a| a.port());
    let server = Arc::new(Server {
        host: options.host.clone(),
        port,
        public_origin: options.public_origin,
        base_path,
        paths: Paths {
            config: options.data_dir.join("config.json"),
            env: options.data_dir.join(".env"),
            cache: options.data_dir.join("cache.json"),
        },
        auth,
        worker: tokio::sync::Mutex::new(Worker {
            child: None,
            busy: false,
        }),
        worker_control: options.worker_control,
        classic: options.classic,
        health: simple::Health::default(),
        writing: std::sync::Mutex::default(),
        news: simple::News::default(),
    });
    crate::out!(
        "[Dashboard] XFeeder dashboard running at http://{}:{port}{} ({})",
        options.host,
        server.base_path.as_str(),
        if server.auth.required() {
            "password"
        } else {
            "local-open"
        }
    );
    if crate::update::left_by_before(crate::update::HAD_WORKER).is_some() {
        let _ = server.worker_run("start").await;
    }
    // The same socket once more, for the program that this process goes on as.
    let socket = std::os::fd::AsFd::as_fd(&listener).try_clone_to_owned();
    let another = server.clone();
    let end = async move {
        tokio::select! {
            _ = crate::shutdown_signal() => {}
            () = crate::update::attend(options.data_dir, crate::update::Role::Dashboard) => {
                crate::out!("[Update] Another program is to run: starting again...");
                another.leave_to_next(&updates).await;
                crate::update::set_again();
            }
        }
    };
    let app = axum::Router::new().fallback(move |request: Request<Body>| {
        let server = server.clone();
        async move { server.handle(request).await }
    });
    // (A browser that keeps its connection does not hold this up for ever.)
    let long_enough = async {
        while !crate::update::again() {
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    };
    let served = tokio::select! {
        served = async { axum::serve(listener, app).with_graceful_shutdown(end).await } => served,
        () = long_enough => Ok(()),
    };
    if crate::update::again()
        && let Ok(socket) = socket
    {
        use std::os::fd::IntoRawFd as _;
        let socket = socket.into_raw_fd();
        // It stays open through the change of the program.
        unsafe { libc::fcntl(socket, libc::F_SETFD, 0) };
        crate::update::leave_to_next(crate::update::LISTENS, socket.to_string());
    }
    served.map_err(|e| e.to_string())
}

/// The socket that the program before this one listened on, if it left it and
/// it is for the same address.
fn listener_from_before(addr: SocketAddr) -> Option<std::net::TcpListener> {
    use std::os::fd::FromRawFd as _;
    let socket: i32 = crate::update::left_by_before(crate::update::LISTENS)?
        .parse()
        .ok()
        .filter(|socket| *socket > 2)?;
    let (mut listens, mut length) = (0i32, 4);
    let asked = unsafe {
        libc::getsockopt(
            socket,
            libc::SOL_SOCKET,
            libc::SO_ACCEPTCONN,
            (&raw mut listens).cast(),
            &raw mut length,
        )
    };
    if asked != 0 || listens != 1 {
        return None;
    }
    unsafe { libc::fcntl(socket, libc::F_SETFD, libc::FD_CLOEXEC) };
    let listener = unsafe { std::net::TcpListener::from_raw_fd(socket) };
    let same = listener.local_addr().is_ok_and(|own| own == addr);
    (same && listener.set_nonblocking(true).is_ok()).then_some(listener)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_replacement() {
        let updated = replace_secret("A=1\nB = old\n", "B", "new").unwrap();
        assert_eq!(updated, "A=1\nB = new\n");
        assert_eq!(replace_secret("A=1\n", "C", "x").unwrap(), "A=1\nC=x\n");
        assert!(replace_secret("", "C", "bad\nvalue").is_err());
        assert!(
            reserved_secret("PATH")
                && reserved_secret("XFEEDER_DASHBOARD_PASSWORD")
                && !reserved_secret("DISCORD_TOKEN")
        );
    }

    #[test]
    fn events_without_empty_fields_read_as_before() {
        let dir = std::env::temp_dir().join(format!("xfeeder-activity-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        let at = |s: i64| {
            (chrono::Utc::now() - chrono::Duration::seconds(s))
                .to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
        };
        let full = |id: u64, s: i64, kind: &str, level: &str, extra: Value| {
            let mut event = json!({ "id": id, "time": at(s), "level": level, "type": kind,
                "channelId": null, "sourceId": null, "destination": null, "durationMs": null,
                "httpStatus": null, "itemCount": null, "errorCode": null, "dryRun": false, "origin": null });
            for (k, v) in extra.as_object().unwrap() {
                event[k] = v.clone();
            }
            event
        };
        let events = vec![
            full(1, 90_000, "worker.started", "info", json!({})),
            full(
                2,
                80_000,
                "channel.started",
                "info",
                json!({ "channelId": "0123456789abcdef", "origin": "queue" }),
            ),
            full(
                3,
                70_000,
                "feed.fetch.completed",
                "info",
                json!({ "sourceId": "316e68010bfe0a65", "durationMs": 98, "httpStatus": 200 }),
            ),
            full(
                4,
                60_000,
                "feed.parse.completed",
                "info",
                json!({ "sourceId": "316e68010bfe0a65", "itemCount": 5 }),
            ),
            full(
                5,
                50_000,
                "delivery.sent",
                "info",
                json!({ "channelId": "0123456789abcdef", "destination": "webhook", "durationMs": 310 }),
            ),
            full(
                6,
                40_000,
                "delivery.failed",
                "error",
                json!({ "destination": "telegram", "httpStatus": 429, "errorCode": "RATE_LIMITED" }),
            ),
            full(
                7,
                30_000,
                "delivery.sent",
                "info",
                json!({ "destination": "webhook", "dryRun": true }),
            ),
            full(
                8,
                20_000,
                "feed.failed",
                "error",
                json!({ "sourceId": "0123456789abcdef", "httpStatus": 0, "itemCount": 0 }),
            ),
            full(9, 10_000, "scrapling.used", "warn", json!({})),
        ];
        let compact: Vec<Value> = events
            .iter()
            .map(|e| serde_json::from_str(&crate::telemetry::event_text(e.clone())).unwrap())
            .collect();
        assert!(compact[0].get("sourceId").is_none() && compact[6]["dryRun"] == json!(true));
        let metrics = json!({ "counters": {}, "gauges": {}, "durations": {} });
        let mut results = Vec::new();
        for list in [&events, &compact] {
            for e in list.iter() {
                assert!(public_event(e).is_some());
            }
            let file = json!({ "schemaVersion": 1, "updatedAt": at(0), "events": list, "metrics": metrics });
            std::fs::write(telemetry::activity_path(&config), file.to_string()).unwrap();
            let activity = structured_activity(&config, 100);
            assert_eq!(activity["items"].as_array().map(Vec::len), Some(9));
            results.push((
                activity,
                list.iter()
                    .map(|e| public_event(e).unwrap())
                    .collect::<Vec<_>>(),
            ));
        }
        assert_eq!(results[0], results[1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    pub(super) fn test_server(dir: &Path, password: &str) -> Arc<Server> {
        Arc::new(Server {
            host: "127.0.0.1".into(),
            port: 3000,
            public_origin: String::new(),
            base_path: base_path::BasePath::default(),
            paths: Paths {
                config: dir.join("config.json"),
                env: dir.join(".env"),
                cache: dir.join("cache.json"),
            },
            auth: Auth::new("", "127.0.0.1", password.into(), None).unwrap(),
            worker: tokio::sync::Mutex::new(Worker {
                child: None,
                busy: false,
            }),
            worker_control: true,
            classic: true,
            health: simple::Health::default(),
            writing: std::sync::Mutex::default(),
            news: simple::News::default(),
        })
    }

    /// Every page that a link leads to, from the first one on, below a path and
    /// without one: no address stands there without the path, and each of them
    /// is a page. Then a login, whose cookie the rest of the site does not get.
    #[tokio::test]
    async fn all_of_it_works_below_a_path() {
        let dir = std::env::temp_dir().join(format!("xfeeder-below-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let hook = "https://discord.com/api/webhooks/1/x";
        let config = json!({ "channels": { "News": { "Webhook": hook,
            "RSS": ["https://a.example/feed", "https://b.example/feed"] } } });
        std::fs::write(dir.join("config.json"), config.to_string()).unwrap();
        for (path, classic) in [("", false), ("/xfeeder/dashboard", false), ("/x", true)] {
            let mut server = test_server(&dir, "");
            let own = Arc::get_mut(&mut server).unwrap();
            own.base_path = base_path::BasePath::new(path).unwrap();
            own.classic = classic;
            for name in ["", "xf_developer=1"] {
                let mut left = vec![format!("{path}/")];
                let mut seen = std::collections::HashSet::from([left[0].clone()]);
                while let Some(page) = left.pop() {
                    let cookie = [("cookie", name)];
                    let (status, headers, body) =
                        call(&server, Method::GET, &page, "", &cookie).await;
                    assert!(
                        status.is_success() || status.is_redirection(),
                        "{page} {status}"
                    );
                    let to = headers.get(header::LOCATION).map(|to| to.to_str().unwrap());
                    let found = ["href=\"", "action=\"", "src=\"", "_url\":\""].map(|sign| {
                        let after = body.split(sign).skip(1);
                        after.map(|rest| rest.split('"').next().unwrap().to_string())
                    });
                    let found = found.into_iter().flatten().chain(to.map(str::to_string));
                    for address in found.filter(|to| to.starts_with('/')) {
                        assert!(
                            address.starts_with(&format!("{path}/")),
                            "{page}: {address}"
                        );
                        let address = address.replace("&amp;", "&");
                        // (A form is sent, not looked at, and a file is loaded.)
                        let page =
                            body.contains(&format!("href=\"{}\"", address.replace('&', "&amp;")));
                        if page && !address.contains("undo=") && seen.insert(address.clone()) {
                            left.push(address);
                        }
                    }
                }
                assert!(seen.len() > 12, "{path} {name}: {seen:?}");
            }
        }

        let mut server = test_server(&dir, "pw");
        let own = Arc::get_mut(&mut server).unwrap();
        own.base_path = base_path::BasePath::new("/xfeeder/dashboard").unwrap();
        own.public_origin = "https://a.example".into();
        let from = [("host", "a.example"), ("origin", "https://a.example")];
        let login = "/xfeeder/dashboard/login";
        let (status, headers, _) = call(
            &server,
            Method::GET,
            "/xfeeder/dashboard/channels",
            "",
            &from,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], login);
        let (status, headers, _) = call(&server, Method::POST, login, "password=no", &from).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(!headers.contains_key(header::SET_COOKIE));
        let (status, headers, _) = call(&server, Method::POST, login, "password=pw", &from).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], "/xfeeder/dashboard/");
        let cookie = headers[header::SET_COOKIE].to_str().unwrap();
        assert!(cookie.contains("; Path=/xfeeder/dashboard; "), "{cookie}");
        let cookie = cookie.split(';').next().unwrap();
        let from = [("host", "a.example"), ("cookie", cookie)];
        let (status, _, body) = call(
            &server,
            Method::GET,
            "/xfeeder/dashboard/channels",
            "",
            &from,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("href=\"/xfeeder/dashboard/posts\""));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    pub(super) async fn call(
        server: &Arc<Server>,
        method: Method,
        path: &str,
        body: &str,
        extra: &[(&str, &str)],
    ) -> (StatusCode, HeaderMap, String) {
        let mut builder = Request::builder()
            .method(method)
            .uri(path)
            .header(
                header::HOST,
                extra
                    .iter()
                    .find(|(k, _)| *k == "host")
                    .map_or("127.0.0.1:3000", |(_, v)| *v),
            )
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        for (k, v) in extra.iter().filter(|(k, _)| *k != "host") {
            builder = builder.header(*k, *v);
        }
        let response = server
            .clone()
            .handle(builder.body(Body::from(body.to_string())).unwrap())
            .await;
        let status = response.status();
        let headers = response.headers().clone();
        let bytes = to_bytes(response.into_body(), MAX_BODY).await.unwrap();
        (
            status,
            headers,
            String::from_utf8_lossy(&bytes).into_owned(),
        )
    }

    #[tokio::test]
    async fn overview_shows_steam_status() {
        let dir = std::env::temp_dir().join(format!("xfeeder-steam-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{\"channels\": []}").unwrap();
        let state_file = json!({ "version": 1,
            "status": { "savedAt": crate::text::now_iso(), "mode": "login", "loginBlockedForS": 600,
                        "live": { "connected": true, "wakes": 3, "lastPollAt": crate::text::now_iso() } },
            "apps": {
                "1422450": { "name": "Deadlock", "mode": "login", "flat": { "depots/1/manifests/public/gid": "1" } },
                "632360": { "name": "Risk of Rain 2", "mode": "login", "flat": { "common/name": "Risk of Rain 2" } }
            } });
        std::fs::write(dir.join("steam_pics.json"), state_file.to_string()).unwrap();
        let server = test_server(&dir, "");
        let origin = [("origin", "http://127.0.0.1:3000")];
        let (status, _, page) = call(&server, Method::GET, "/", "", &origin).await;
        assert_eq!(status, StatusCode::OK);
        assert!(page.contains("Steam builds (steampics://)"), "{page}");
        assert!(page.contains("Steam account: 2, anonymous: 0"));
        assert!(page.contains("Risk of Rain 2 (632360)"));
        assert!(page.contains("Risk of Rain 2 (632360)") && !page.contains("Deadlock (1422450)"));
        assert!(page.contains("anonymous for 10 more min"));
        assert!(page.contains("live (changes within seconds) + SteamCMD"));
        assert!(page.contains("Checks started by live mode</th><td>3 "));
        // The Polish UI translates every fixed word of the section.
        let pl = [
            ("origin", "http://127.0.0.1:3000"),
            ("cookie", "xf_lang=pl"),
        ];
        let (_, _, page) = call(&server, Method::GET, "/", "", &pl).await;
        for text in [
            "Buildy Steama (steampics://)",
            "konto Steam: 2, anonimowo: 0",
            "Bez depotów",
            "nieudane; anonimowo jeszcze przez 10 min",
            "na żywo (zmiany w kilka sekund) + SteamCMD",
            "Sprawdzenia uruchomione przez tryb na żywo",
        ] {
            assert!(page.contains(text), "missing {text:?}");
        }
        for english in [
            "Read with",
            "Without depots",
            "Live mode",
            "Last SteamCMD run",
        ] {
            assert!(
                !page.contains(&format!(">{english}<")),
                "untranslated {english:?}"
            );
        }
        // Steam itself is asked, without SteamCMD.
        for (live, error, state, polish) in [
            (
                json!({ "connected": true }),
                Value::Null,
                "live (changes within seconds)",
                "na żywo (zmiany w kilka sekund)",
            ),
            (
                json!({ "connected": false }),
                Value::Null,
                "every few minutes (live mode not connected)",
                "co kilka minut (tryb na żywo bez połączenia)",
            ),
            (
                Value::Null,
                Value::Null,
                "Steam is asked every few minutes",
                "Steam jest pytany co kilka minut",
            ),
            (
                Value::Null,
                json!("cannot ask Steam: x"),
                "Steam does not answer",
                "Steam nie odpowiada",
            ),
        ] {
            let mut state_file = state_file.clone();
            state_file["status"] = json!({ "savedAt": crate::text::now_iso(), "mode": "steam",
                "live": live, "lastError": error });
            std::fs::write(dir.join("steam_pics.json"), state_file.to_string()).unwrap();
            let (_, _, page) = call(&server, Method::GET, "/", "", &origin).await;
            assert!(page.contains(&format!(">{state}<")), "{state}");
            assert!(page.contains("last answer") && !page.contains("SteamCMD"));
            let (_, _, page) = call(&server, Method::GET, "/", "", &pl).await;
            assert!(page.contains(&format!(">{polish}<")), "{polish}");
            assert!(page.contains("Ostatnia odpowiedź Steama"));
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn worker_control_off_refuses_start() {
        let dir = std::env::temp_dir().join(format!("xfeeder-wc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.json"), "{\"channels\": []}").unwrap();
        let mut server = test_server(&dir, "");
        Arc::get_mut(&mut server).unwrap().worker_control = false;
        let origin = [("origin", "http://127.0.0.1:3000")];
        let (status, _, body) = call(
            &server,
            Method::POST,
            "/api/worker/control",
            "{\"action\":\"start\"}",
            &origin,
        )
        .await;
        assert_eq!(status, StatusCode::CONFLICT, "{body}");
        assert!(body.contains("XFEEDER_DASHBOARD_WORKER_CONTROL"), "{body}");
        assert!(server.worker.lock().await.child.is_none());
        let (_, _, page) = call(&server, Method::GET, "/", "", &origin).await;
        assert!(page.contains("Worker control is off") && !page.contains(">Start</button>"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A web page in a channel: the page says which feed is read for it, and
    /// one without a feed is among the feeds with problems.
    #[tokio::test]
    async fn a_page_shows_the_feed_it_led_to() {
        let dir = std::env::temp_dir().join(format!("xfeeder-dash-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.json"),
            r#"{"channels":{"a":{"RSS":["https://a.example/","https://b.example/"],"Webhook":"https://discord.com/api/webhooks/1/x"}}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("cache.feeds.json"),
            r#"{"__xfeeder":{"feedSnapshots":{"https://a.example/":{"etag":"","lastModified":"","items":[],"feed":{"url":"https://a.example/rss.xml","at":1766000000000,"searched":true,"searchAt":1766000000000,"etag":"W/x1"}},"https://b.example/":{"feed":{"searchAt":1766000000000}},"https://gone.example/feed":{"health":{"consecutiveFailures":9}}}}}"#,
        )
        .unwrap();
        let server = test_server(&dir, "");
        let get = async |path: &str| call(&server, Method::GET, path, "", &[]).await.2;
        let found = get("/feed?url=https%3A%2F%2Fa.example%2F").await;
        assert!(
            found.contains("the feed read for it:") && found.contains("https://a.example/rss.xml")
        );
        assert!(
            found.contains("found by searching") && found.contains("W/x1"),
            "{found}"
        );
        let none = get("/feed?url=https%3A%2F%2Fb.example%2F").await;
        assert!(none.contains("no feed was found for it") && none.contains("Settings.HtmlLists"));
        let overview = get("/").await + &get("/channels").await + &get("/activity").await;
        let problems = overview
            .split("Feeds with problems")
            .nth(1)
            .and_then(|rest| rest.split("</section>").next())
            .expect("the list of problems");
        assert!(problems.contains("b.example") && !problems.contains("a.example"));
        // Failing when it was taken out of the config: no problem any more.
        assert!(!problems.contains("gone.example"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The page of a channel with `DigestAt`: what it has collected and not
    /// posted yet.
    #[tokio::test]
    async fn a_channel_page_says_what_waits() {
        let dir = std::env::temp_dir().join(format!("xfeeder-dash-waits-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        // (Not at eighteen sharp: then it is "just now".)
        let digest = chrono::Local::now() + chrono::TimeDelta::hours(3);
        std::fs::write(
            dir.join("config.json"),
            r#"{"channels":{"a":{"RSS":["https://a.example/"],"Webhook":"https://hook.example/x","DigestAt":"TIME","Filters":{"Exclude":["sponsored"]}},
                "b":{"RSS":["https://a.example/"],"Webhook":"https://hook.example/y"}}}"#
                .replace("TIME", &digest.format("%H:%M").to_string()),
        )
        .unwrap();
        std::fs::write(
            dir.join("cache.json"),
            r#"{"channels:a":{"https://a.example/rss.xml::webhook":["https://a.example/1"]}}"#,
        )
        .unwrap();
        std::fs::write(
            dir.join("cache.feeds.json"),
            r#"{"__xfeeder":{"feedSnapshots":{"https://a.example/":{"items":[],"feed":{"url":"https://a.example/rss.xml","at":1766000000000}},
                "digest:channels:a":{"at":1766000000000},"held:channels:a|https://a.example/":{"items":[{"title":"Entry one","link":"https://a.example/1"},{"title":"Entry two","link":"https://a.example/2"},
                {"title":"Entry three (sponsored)","link":"https://a.example/3"},{"title":"Entry four","link":"https://a.example/4","oldEntry":true}]}}}}"#,
        )
        .unwrap();
        let server = test_server(&dir, "");
        let get = async |path: &str| call(&server, Method::GET, path, "", &[]).await.2;
        let page = get("/channel?group=channels&key=a").await;
        let waits = page.split("Waits for the next message").nth(1);
        let waits = waits.and_then(|rest| rest.split("</section>").next());
        let waits = waits.expect("what waits");
        assert!(
            waits.contains(">in ") && waits.contains("1 entries") && waits.contains(" days ago"),
            "{waits}"
        );
        for (title, listed) in [
            ("one", false),
            ("two", true),
            ("three", false),
            ("four", false),
        ] {
            assert_eq!(
                waits.contains(&format!("Entry {title}")),
                listed,
                "{title}: {waits}"
            );
        }
        let other = get("/channel?group=channels&key=b").await;
        assert!(!other.contains("Waits for"));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A warning the config already has does not stop every save; a new one
    /// does, until it is accepted.
    #[tokio::test]
    async fn only_new_warnings_stop_a_save() {
        let dir = std::env::temp_dir().join(format!("xfeeder-dash-warn-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        std::fs::write(
            &path,
            "\u{feff}{\"Settings\":{\"Log\":true},\"channels\":{\"a\":{\"RSS\":[\"https://a.example/feed\"],\"Webhook\":\"https://discord.com/api/webhooks/1/x\"},\"b\":{},\"b\":{\"RSS\":[\"https://b.example/feed\"],\"Webhook\":\"${NOT_SET_ANYWHERE}\"}}}",
        )
        .unwrap();
        let server = test_server(&dir, "");
        let origin = [("origin", "http://127.0.0.1:3000")];
        let (_, _, page) = call(&server, Method::GET, "/", "", &[]).await;
        for text in [
            "channels.b.Webhook: ${NOT_SET_ANYWHERE} is not set",
            "Settings.Log is read nowhere: did you mean Logs?",
            "channels.b is there twice; only the last one counts.",
        ] {
            assert!(page.contains(text), "{text}");
        }
        let save = async |webhook: &str, more: &str| {
            let rev = revision(&read_text(&path));
            let feed = "https%3A%2F%2Fa.example%2Ffeed";
            let form = format!(
                "rev={rev}&orig_group=channels&orig_key=a&group=channels&name=a&webhook={webhook}&thread=&sources={feed}&time_checker=&request_send=&first_run_send=&include=&exclude=&fields=&max_age=&extra={more}"
            );
            let (status, _, body) =
                call(&server, Method::POST, "/channels/save", &form, &origin).await;
            (status, body)
        };
        let hook = "https%3A%2F%2Fdiscord.com%2Fapi%2Fwebhooks%2F2%2Fy";
        let (status, body) = save(hook, "").await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        assert!(read_text(&path).contains("webhooks/2/y"));
        let (status, body) = save("discord.com%2Fapi%2Fwebhooks%2F2%2Fy", "").await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(
            body.contains("a: Webhook is not an address") && !body.contains("NOT_SET_ANYWHERE")
        );
        let (status, _) = save("discord.com%2Fapi%2Fwebhooks%2F2%2Fy", "&accept=on").await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_channel_is_paused_and_goes_on() {
        let dir = std::env::temp_dir().join(format!("xfeeder-dash-pause-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let server = test_server(&dir, "");
        let origin = [("origin", "http://127.0.0.1:3000")];
        let hook = "https://discord.com/api/webhooks/1/x";
        for (defaults, resumed) in [(json!({}), None), (json!({ "Enabled": false }), Some(true))] {
            let config = json!({
                "ChannelDefaults": defaults,
                "channels": [
                    { "RSS": ["https://a.example/feed"], "Webhook": hook, "Enabled": true },
                    { "RSS": ["https://b.example/feed"], "Webhook": hook, "Label": "B" },
                ],
            });
            std::fs::write(&path, config.to_string()).unwrap();
            let keys = || -> Vec<_> {
                let channels = config::load(&path).unwrap().channels;
                channels.into_iter().map(|c| c.cache_key).collect()
            };
            let before = keys();
            let pause = async |pause: &str| {
                let rev = revision(&read_text(&path));
                let form = format!("rev={rev}&group=channels&key=1&pause={pause}");
                call(&server, Method::POST, "/channels/pause", &form, &origin).await
            };
            let (status, headers, _) = pause("1").await;
            assert_eq!(status, StatusCode::SEE_OTHER);
            let back = headers[header::LOCATION].to_str().unwrap();
            assert!(back.starts_with("/channel?group=channels&key=1") && back.contains("ok="));
            let saved = |at: usize| read_json(&path)["channels"][at].clone();
            assert_eq!(saved(1)["Enabled"], json!(false));
            assert_eq!(saved(0), config["channels"][0]);
            let (_, _, page) = call(&server, Method::GET, "/channels", "", &[]).await;
            assert_eq!(page.matches(">Paused<").count(), 1);
            let (_, _, page) = call(
                &server,
                Method::GET,
                "/channel?group=channels&key=1",
                "",
                &[],
            )
            .await;
            assert!(page.contains(">Resume</button>") && page.contains("This channel is paused"));
            assert_eq!(pause("0").await.0, StatusCode::SEE_OTHER);
            assert_eq!(
                saved(1).get("Enabled").cloned(),
                resumed.map(|on: bool| json!(on))
            );
            assert_eq!(keys(), before);
        }
        let form = "rev=old&group=channels&key=1&pause=1";
        let (_, headers, _) = call(&server, Method::POST, "/channels/pause", form, &origin).await;
        assert!(
            headers[header::LOCATION]
                .to_str()
                .unwrap()
                .contains("error=")
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn opml_export_and_import_keep_the_history_key() {
        let dir = std::env::temp_dir().join(format!("xfeeder-opml-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = r#"{ "channels": [ { "Label": "Games", "Webhook": "https://discord.com/api/webhooks/1/x",
            "RSS": ["https://a.example/feed"] } ] }"#;
        std::fs::write(dir.join("config.json"), config).unwrap();
        let before = config::collect_channels(&serde_json::from_str(config).unwrap())[0]
            .cache_key
            .clone();
        let server = test_server(&dir, "pw");
        let origin = [("origin", "http://127.0.0.1:3000")];
        let (_, headers, _) = call(&server, Method::POST, "/login", "password=pw", &origin).await;
        let cookie = headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let auth = [
            ("cookie", cookie.as_str()),
            ("origin", "http://127.0.0.1:3000"),
        ];
        let (status, headers, body) = call(&server, Method::GET, "/channels/opml", "", &auth).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/x-opml")
        );
        assert!(body.contains("<outline text=\"Games\""));
        assert!(body.contains("xmlUrl=\"https://a.example/feed\""));

        let (_, _, page) = call(&server, Method::GET, "/channels", "", &auth).await;
        assert!(page.contains("action=\"/channels/import-opml\""));
        let rev = page
            .split("name=\"rev\" value=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .to_string();
        let opml = r#"<opml version="2.0"><body><outline text="x">
            <outline xmlUrl="https://a.example/feed"/><outline xmlUrl="https://b.example/rss"/>
            <outline xmlUrl="ftp://c.example/feed"/></outline></body></opml>"#;
        let form = format!(
            "rev={}&channel=0&opml={}",
            url::form_urlencoded::byte_serialize(rev.as_bytes()).collect::<String>(),
            url::form_urlencoded::byte_serialize(opml.as_bytes()).collect::<String>()
        );
        let (status, headers, _) =
            call(&server, Method::POST, "/channels/import-opml", &form, &auth).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let location = headers[header::LOCATION].to_str().unwrap();
        assert!(location.contains("ok="), "{location}");
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        let channel = &saved["channels"][0];
        assert_eq!(
            channel["RSS"],
            json!(["https://a.example/feed", "https://b.example/rss"])
        );
        // The feeds key a list channel's history: the old key is kept.
        assert_eq!(channel["CacheKey"], json!(before));
        // Nothing new: refused with a notice, the file is unchanged.
        let (_, _, page) = call(&server, Method::GET, "/channels", "", &auth).await;
        let rev = page
            .split("name=\"rev\" value=\"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .unwrap()
            .to_string();
        let form = format!(
            "rev={}&channel=0&opml={}",
            url::form_urlencoded::byte_serialize(rev.as_bytes()).collect::<String>(),
            url::form_urlencoded::byte_serialize(opml.as_bytes()).collect::<String>()
        );
        let (_, headers, _) =
            call(&server, Method::POST, "/channels/import-opml", &form, &auth).await;
        assert!(
            headers[header::LOCATION]
                .to_str()
                .unwrap()
                .contains("error=")
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// DASHBOARD-004 of the audit of 31.12.2026: ten passwords a minute were
    /// for everybody together.
    #[tokio::test]
    async fn guesses_of_strangers_do_not_keep_the_owner_out() {
        let dir = std::env::temp_dir().join(format!("xfeeder-tries-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // The status of a try, and the cookie of a known browser that came.
        async fn asked(server: &Arc<Server>, password: &str, known: &str) -> (u16, String) {
            let from = [("origin", "http://127.0.0.1:3000"), ("cookie", known)];
            let form = format!("password={password}");
            let (status, headers, _) = call(server, Method::POST, "/login", &form, &from).await;
            let sent: Vec<&str> = headers
                .get_all(header::SET_COOKIE)
                .iter()
                .filter_map(|cookie| cookie.to_str().ok()?.split(';').next())
                .collect();
            assert!(sent.is_empty() || sent.len() == 2 && sent[0].starts_with(COOKIE));
            let known = sent.get(1).map_or(String::new(), |known| known.to_string());
            (status.as_u16(), known)
        }
        let server = test_server(&dir, "pw");
        let (status, known) = asked(&server, "pw", "").await;
        assert_eq!(status, 303);
        for _ in 1..TRIES {
            assert_eq!(asked(&server, "guess", "").await.0, 401);
        }
        // Nobody else gets in now, with the right password either,
        assert_eq!(asked(&server, "pw", "").await.0, 401);
        // nor with a cookie that is not from here.
        let (name, value) = known.split_once('=').unwrap();
        assert_eq!(name, KNOWN);
        let (id, sign) = value.split_once('.').unwrap();
        for made_up in [
            format!("{KNOWN}={id}"),
            format!("{KNOWN}={id}."),
            format!("{KNOWN}={}.{sign}", "0".repeat(32)),
            format!("{KNOWN}={id}0.{sign}"),
            format!("{KNOWN}={id}.{}", "0".repeat(64)),
        ] {
            assert_eq!(asked(&server, "pw", &made_up).await.0, 401, "{made_up}");
        }
        // The browser that was let in before is, and it keeps its cookie.
        assert_eq!(asked(&server, "pw", &known).await, (303, known.clone()));
        // It cannot guess for ever either.
        for _ in 1..TRIES {
            assert_eq!(asked(&server, "guess", &known).await.0, 401);
        }
        assert_eq!(asked(&server, "pw", &known).await.0, 401);
        // After a restart it is still known; with another password it is not.
        for (password, status) in [("pw", 303), ("new", 401)] {
            let server = test_server(&dir, password);
            for _ in 0..TRIES {
                asked(&server, "guess", "").await;
            }
            assert_eq!(asked(&server, password, &known).await.0, status);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[tokio::test]
    async fn html_ui_end_to_end() {
        let dir = std::env::temp_dir().join(format!("xfeeder-ui-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = "{\r\n  \"Settings\": {},\r\n  \"channels\": [\r\n    {\r\n      \"Webhook\": \"${HOOK}\",\r\n      \"RSS\": [\"https://a.example/feed\"]\r\n    }\r\n  ]\r\n}\r\n";
        std::fs::write(dir.join("config.json"), config).unwrap();
        std::fs::write(
            dir.join(".env"),
            "HOOK=https://discord.com/api/webhooks/1/S3cr3tXYZ\n",
        )
        .unwrap();
        let server = test_server(&dir, "pw");
        let origin = [("origin", "http://127.0.0.1:3000")];

        // Unauthenticated pages redirect to the login form; assets are public.
        let (status, headers, _) = call(&server, Method::GET, "/channels", "", &[]).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(headers[header::LOCATION], "/login");
        assert_eq!(headers["x-robots-tag"], "noindex, nofollow");
        let (status, headers, _) = call(&server, Method::GET, "/styles.css", "", &[]).await;
        assert_eq!(status, StatusCode::OK);
        assert!(
            headers["content-security-policy"]
                .to_str()
                .unwrap()
                .starts_with("default-src 'none'")
        );

        // Cross-site and header-less posts are refused.
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/login",
            "password=pw",
            &[("origin", "https://evil.example")],
        )
        .await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _, _) = call(&server, Method::POST, "/login", "password=pw", &[]).await;
        assert_eq!(status, StatusCode::FORBIDDEN);
        let (status, _, body) =
            call(&server, Method::POST, "/login", "password=bad", &origin).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
        assert!(body.contains("Invalid dashboard password"));
        // Who has not logged in cannot send much.
        let long = format!("password={}", "x".repeat(MAX_LOGIN));
        let (status, _, _) = call(&server, Method::POST, "/login", &long, &origin).await;
        assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE);
        // Origin: null (privacy mode) is accepted with Sec-Fetch-Site.
        let (status, headers, _) = call(
            &server,
            Method::POST,
            "/login",
            "password=pw",
            &[("origin", "null"), ("sec-fetch-site", "same-origin")],
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let cookie = headers[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_string();
        let auth = [
            ("cookie", cookie.as_str()),
            ("origin", "http://127.0.0.1:3000"),
        ];

        for page in [
            "/",
            "/channels",
            "/activity",
            "/diagnostics",
            "/settings",
            "/advanced",
            "/channels/edit?group=channels&key=0",
            "/posts",
            "/logs",
            "/channel?group=channels&key=0",
            "/posts?q=x&channel=nope",
            "/activity?q=feed&channel=channel%3Aabc&feed=feed%3Adef",
            "/feed?url=https%3A%2F%2Fa.example%2Ffeed",
        ] {
            let (status, _, body) = call(&server, Method::GET, page, "", &auth).await;
            assert_eq!(status, StatusCode::OK, "{page}");
            assert!(!body.contains("<script"), "{page}");
        }
        let (_, _, body) = call(&server, Method::GET, "/settings", "", &auth).await;
        assert!(
            body.contains("HOOK") && !body.contains("S3cr3tXYZ"),
            "secret values are never rendered"
        );

        // Through an SSH tunnel on another local port: loopback names only.
        let tunnel = [
            ("cookie", auth[0].1),
            ("host", "localhost:3930"),
            ("origin", "http://localhost:3930"),
        ];
        let (status, _, _) = call(&server, Method::GET, "/", "", &tunnel).await;
        assert_eq!(status, StatusCode::OK);
        let (status, _, _) = call(&server, Method::POST, "/lang", "to=pl", &tunnel).await;
        assert_ne!(status, StatusCode::FORBIDDEN);
        for (host, origin) in [
            ("evil.example:3930", "http://evil.example:3930"),
            (
                "127.0.0.1.evil.example:3000",
                "http://127.0.0.1.evil.example:3000",
            ),
            ("localhost:3930", "http://localhost:3931"),
        ] {
            let (status, _, _) = call(
                &server,
                Method::POST,
                "/settings/general",
                "rev=x",
                &[("cookie", auth[0].1), ("host", host), ("origin", origin)],
            )
            .await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{host} {origin}");
        }

        // General: an empty field is the default and leaves no key behind.
        let config_path = dir.join("config.json");
        let before = std::fs::read_to_string(&config_path).unwrap();
        for (feeds, saved) in [("8", json!(8)), ("", Value::Null), ("17", Value::Null)] {
            let rev = revision(&std::fs::read_to_string(&config_path).unwrap());
            let form = format!("rev={rev}&max_concurrent=2&feeds_at_once={feeds}&logs=on");
            let (status, _, _) =
                call(&server, Method::POST, "/settings/general", &form, &auth).await;
            assert_eq!(status, StatusCode::SEE_OTHER);
            let text = std::fs::read_to_string(&config_path).unwrap();
            let config: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(config["Settings"]["MaxConcurrentFeeds"], saved, "{feeds:?}");
        }
        std::fs::write(&config_path, before).unwrap();

        // .env in Advanced: reserved lines stay hidden and untouched.
        std::fs::write(
            dir.join(".env"),
            "HOOK=https://discord.com/api/webhooks/1/S3cr3tXYZ\nXFEEDER_DASHBOARD_PASSWORD=pw\n",
        )
        .unwrap();
        let (_, _, body) = call(&server, Method::GET, "/advanced", "", &auth).await;
        assert!(body.contains("HOOK=") && !body.contains("XFEEDER_DASHBOARD_PASSWORD=pw"));
        let env_rev = revision(&std::fs::read_to_string(dir.join(".env")).unwrap());
        let (status, _, body) = call(
            &server,
            Method::POST,
            "/advanced/env",
            &format!("env_rev={env_rev}&env=XFEEDER_DASHBOARD_PASSWORD%3Dx"),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body.contains("reserved"));
        let (status, _, body) = call(
            &server,
            Method::POST,
            "/advanced/env",
            &format!("env_rev={env_rev}&env=not+a+line"),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY, "{body}");
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/advanced/env",
            &format!("env_rev={env_rev}&env=HOOK%3Dhttps%3A%2F%2Fdiscord.com%2Fapi%2Fwebhooks%2F1%2FS3cr3tXYZ%0D%0A%23+note%0D%0ANEW_ONE%3D1"),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert_eq!(
            std::fs::read_to_string(dir.join(".env")).unwrap(),
            "HOOK=https://discord.com/api/webhooks/1/S3cr3tXYZ\n# note\nNEW_ONE=1\n\nXFEEDER_DASHBOARD_PASSWORD=pw\n"
        );
        assert!(
            !std::fs::read_to_string(dir.join(".env.bak"))
                .unwrap()
                .contains("NEW_ONE")
        );

        // Channel page, delivery history, forget and check go through requests/.
        let key_now = crate::config::load(&dir.join("config.json"))
            .unwrap()
            .channels[0]
            .cache_key
            .clone();
        std::fs::write(
            dir.join("cache.json"),
            format!(r#"{{"{key_now}":{{"https://a.example/feed::webhook":["https://a.example/1","https://a.example/2"]}}}}"#),
        )
        .unwrap();
        let (status, _, body) = call(
            &server,
            Method::GET,
            "/channel/history?group=channels&key=0",
            "",
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.contains("https://a.example/2"), "{body}");
        assert!(!body.contains("Show all"));
        let many: Vec<String> = (0..100).map(|i| format!("https://b.example/{i}")).collect();
        let few = json!({ "https://a.example/feed::webhook": ["https://a.example/1", "https://a.example/2"], "https://b.example/feed::webhook": many });
        let both = json!({ key_now.as_str(): few });
        std::fs::write(dir.join("cache.json"), both.to_string()).unwrap();
        let mut history = "/channel/history?group=channels&key=0".to_string();
        let (_, _, body) = call(&server, Method::GET, &history, "", &auth).await;
        assert!(body.contains("https://b.example/39<") && !body.contains("https://b.example/40<"));
        assert!(
            body.contains(
                "&amp;all=https%3A%2F%2Fb.example%2Ffeed%3A%3Awebhook\">Show all 100</a>"
            )
        );
        history.push_str("&all=https%3A%2F%2Fb.example%2Ffeed%3A%3Awebhook");
        let (_, _, body) = call(&server, Method::GET, &history, "", &auth).await;
        assert!(body.contains("https://b.example/99<") && !body.contains("Show all"));
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/channel/forget",
            "group=channels&key=0&feed=https%3A%2F%2Fa.example%2Ffeed%3A%3Awebhook&id=https%3A%2F%2Fa.example%2F2",
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let (status, headers, _) = call(
            &server,
            Method::POST,
            "/channel/forget",
            "group=channels&key=0&feed=https%3A%2F%2Fa.example%2Ffeed%3A%3Awebhook&id=https%3A%2F%2Fnot.remembered",
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        assert!(
            headers[header::LOCATION]
                .to_str()
                .unwrap()
                .contains("error=")
        );
        call(
            &server,
            Method::POST,
            "/channel/check",
            "group=channels&key=0",
            &auth,
        )
        .await;
        call(
            &server,
            Method::POST,
            "/feed/enable",
            "url=https%3A%2F%2Fa.example%2Ffeed",
            &auth,
        )
        .await;
        // Not an http(s) URL: nothing queued.
        call(
            &server,
            Method::POST,
            "/feed/enable",
            "url=file%3A%2F%2Fx",
            &auth,
        )
        .await;
        let queued: Vec<crate::requests::Request> = crate::requests::pending(&dir.join("requests"))
            .into_iter()
            .map(|(_, r)| r)
            .collect();
        // Files queued in the same millisecond sort by their random part.
        let expected = [
            crate::requests::Request::Forget {
                bucket: key_now.clone(),
                feed: "https://a.example/feed::webhook".into(),
                id: "https://a.example/2".into(),
            },
            crate::requests::Request::Check {
                channel: key_now.clone(),
            },
            crate::requests::Request::Enable {
                feed: "https://a.example/feed".into(),
            },
        ];
        assert_eq!(queued.len(), expected.len(), "{queued:?}");
        assert!(expected.iter().all(|r| queued.contains(r)), "{queued:?}");

        // Saved clearances: listed without the cookie, forgotten one by one.
        std::fs::write(
            dir.join("clearance.json"),
            r#"{"boop.pl":{"userAgent":"UA","cookie":"cf_clearance=S3cr3tCookie","expires":0,"savedAt":1},"x.example":{"userAgent":"UA","cookie":"c=1","expires":0,"savedAt":1}}"#,
        )
        .unwrap();
        let (_, _, body) = call(&server, Method::GET, "/settings", "", &auth).await;
        assert!(body.contains("boop.pl") && !body.contains("S3cr3tCookie"));
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/settings/clearance-forget",
            "host=boop.pl",
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let left = crate::clearance::list(&dir.join("clearance.json"));
        assert_eq!(left.keys().collect::<Vec<_>>(), ["x.example"]);
        call(
            &server,
            Method::POST,
            "/settings/clearance-forget",
            "host=%2A",
            &auth,
        )
        .await;
        assert!(crate::clearance::list(&dir.join("clearance.json")).is_empty());

        // Every page renders in Polish too.
        let polish = format!("{}; xf_lang=pl", auth[0].1);
        for page in [
            "/",
            "/channels",
            "/activity",
            "/settings",
            "/channels/edit?group=channels&key=0",
        ] {
            let (status, _, body) = call(
                &server,
                Method::GET,
                page,
                "",
                &[("cookie", polish.as_str())],
            )
            .await;
            assert_eq!(status, StatusCode::OK, "{page}");
            assert!(
                body.starts_with("<!doctype html><html lang=\"pl\">"),
                "{page}"
            );
        }

        // Edit a channel: interval + second source, keeping CRLF line endings.
        let key_before = crate::config::load(&dir.join("config.json"))
            .unwrap()
            .channels[0]
            .cache_key
            .clone();
        let original = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let rev = revision(&original);
        let form = format!(
            "rev={rev}&orig_group=channels&orig_key=0&group=channels&name=&webhook=%24%7BHOOK%7D&thread=&sources=https%3A%2F%2Fa.example%2Ffeed%0D%0Ahttps%3A%2F%2Fb.example%2Frss&time_checker=10&request_send=&first_run_send=&include=&exclude=&fields=&max_age=&extra="
        );
        let (status, headers, body) =
            call(&server, Method::POST, "/channels/save", &form, &auth).await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        assert!(headers[header::LOCATION].to_str().unwrap().contains("ok="));
        let written = std::fs::read_to_string(dir.join("config.json")).unwrap();
        assert!(
            written.contains("\r\n")
                && written.contains("https://b.example/rss")
                && written.contains("\"TimeChecker\": 10")
        );
        // The list channel keeps its delivery history: the old key is pinned.
        assert!(
            written.contains(&format!("\"CacheKey\": \"{key_before}\"")),
            "{written}"
        );
        assert_eq!(
            crate::config::load(&dir.join("config.json"))
                .unwrap()
                .channels[0]
                .cache_key,
            key_before
        );
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json.bak")).unwrap(),
            original
        );
        // The same (now stale) revision is rejected.
        let (status, _, body) = call(&server, Method::POST, "/channels/save", &form, &auth).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
        assert!(body.contains("changed on disk"));

        // Feature switches: on with values, then off keeping the values.
        let rev = revision(&written);
        let (status, _, body) = call(
            &server,
            Method::POST,
            "/settings/features",
            &format!("rev={rev}&adaptive=on&adaptive_min=4&adaptive_burst=&adaptive_divisor=8&merge=on&merge_hours=2.5&reuse_clearance=on&tg_token=&tg_chat=&tg_thread=&tg_timeout="),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(
            saved["Settings"]["AdaptivePolling"],
            json!({ "Enabled": true, "MinMinutes": 4, "Divisor": 8 })
        );
        assert_eq!(
            saved["Settings"]["SteamMerge"],
            json!({ "Enabled": true, "WindowHours": 2.5 })
        );
        assert_eq!(saved["Scrapling"]["ReuseClearance"], json!(true));
        assert!(
            saved.get("Telegram").is_none(),
            "Telegram not added when off"
        );
        let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/settings/features",
            &format!("rev={rev}&adaptive_min=4&adaptive_burst=&adaptive_divisor=8&merge_hours=2.5&tg_token=&tg_chat=&tg_thread=&tg_timeout="),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let saved: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(
            saved["Settings"]["AdaptivePolling"]["Enabled"],
            json!(false)
        );
        assert_eq!(saved["Settings"]["AdaptivePolling"]["MinMinutes"], json!(4));
        assert!(crate::adaptive::from_config(&json!({}), &saved).is_none());
        assert!(crate::steam_merge::from_config(&saved).is_none());
        assert_eq!(saved["Scrapling"]["ReuseClearance"], json!(false));

        // Switches: a form without them (an older page) changes none.
        assert!(saved["Settings"].get("DropBrokenImages").is_none());
        let switches = async |extra: &str| {
            let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
            let form = format!(
                "rev={rev}&merge_hours=2.5&switches=drop_broken+quick_recovery+retry_unconfirmed{extra}"
            );
            let (status, _, body) =
                call(&server, Method::POST, "/settings/features", &form, &auth).await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
            let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
            let saved: Value = serde_json::from_str(&text).unwrap();
            ["DropBrokenImages", "QuickRecovery", "RetryUnconfirmed"]
                .map(|key| saved["Settings"][key].clone())
        };
        let none = Value::Null;
        assert_eq!(
            switches("&drop_broken=1&quick_recovery=1").await,
            [none.clone(), none.clone(), none.clone()],
            "defaults are not written"
        );
        assert_eq!(
            switches("&quick_recovery=1&retry_unconfirmed=1").await,
            [json!(false), none.clone(), json!(true)]
        );
        assert_eq!(
            switches("&drop_broken=1&quick_recovery=1").await,
            [json!(true), none, json!(false)]
        );
        // One the form did not have stays as it was.
        let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
        let saved: Value = serde_json::from_str(&text).unwrap();
        assert!(saved["Settings"].get("HonestUserAgent").is_none());

        // The language of Steam: a form without it changes nothing.
        let mut steam = Vec::new();
        for extra in ["&steam_language=polish", "", "&steam_language=klingon"] {
            let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
            let form = format!("rev={rev}&merge_hours=2.5{extra}");
            call(&server, Method::POST, "/settings/features", &form, &auth).await;
            let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
            let saved: Value = serde_json::from_str(&text).unwrap();
            steam.push(saved["Settings"]["SteamLanguage"].clone());
        }
        assert_eq!(json!(steam), json!(["polish", "polish", null]));
        // The reminder of a free game: hours, or none.
        let mut hours = Vec::new();
        for extra in [
            "&giveaway_ends=3",
            "",
            "&giveaway_ends=300",
            "&giveaway_ends=",
        ] {
            let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
            let form = format!("rev={rev}&merge_hours=2.5{extra}");
            call(&server, Method::POST, "/settings/features", &form, &auth).await;
            let text = std::fs::read_to_string(dir.join("config.json")).unwrap();
            let saved: Value = serde_json::from_str(&text).unwrap();
            hours.push(saved["Settings"]["GiveawayEnds"].clone());
        }
        assert_eq!(json!(hours), json!([3, 3, 3, null]));

        // Telegram's long posts and albums: written once switched on.
        let save_telegram = async |extra: &str| {
            let rev = revision(&std::fs::read_to_string(dir.join("config.json")).unwrap());
            let (status, _, body) = call(
                &server,
                Method::POST,
                "/settings/features",
                &format!("rev={rev}&adaptive_min=4&adaptive_burst=&adaptive_divisor=8&merge_hours=2.5&tg_enabled=on&tg_token=123456%3AABCdef&tg_chat=%40news&tg_thread=&tg_timeout={extra}"),
                &auth,
            )
            .await;
            assert_eq!(status, StatusCode::SEE_OTHER, "{body}");
            serde_json::from_str::<Value>(
                &std::fs::read_to_string(dir.join("config.json")).unwrap(),
            )
            .unwrap()["Telegram"]
                .clone()
        };
        let telegram = save_telegram("&tg_long=on").await;
        assert_eq!(telegram["LongPosts"], json!(true));
        assert!(telegram.get("MediaGroups").is_none(), "{telegram}");
        let telegram = save_telegram("").await;
        assert_eq!(telegram["LongPosts"], json!(false));
        assert!(telegram.get("MediaGroups").is_none(), "{telegram}");
        let written = std::fs::read_to_string(dir.join("config.json")).unwrap();

        // Advanced editor rejects invalid JSON without touching the file.
        let rev = revision(&written);
        let (status, _, body) = call(
            &server,
            Method::POST,
            "/advanced",
            &format!("rev={rev}&config=%7Bnope"),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
        assert!(body.contains("Invalid JSON"));
        assert_eq!(
            std::fs::read_to_string(dir.join("config.json")).unwrap(),
            written
        );

        // Delete it.
        let (status, _, _) = call(
            &server,
            Method::POST,
            "/channels/delete",
            &format!("rev={rev}&group=channels&key=0"),
            &auth,
        )
        .await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let after: Value =
            serde_json::from_str(&std::fs::read_to_string(dir.join("config.json")).unwrap())
                .unwrap();
        assert_eq!(after["channels"], json!([]));

        // Log out ends the session.
        let (status, _, _) = call(&server, Method::POST, "/logout", "", &auth).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let (status, _, _) = call(&server, Method::GET, "/", "", &auth).await;
        assert_eq!(status, StatusCode::SEE_OTHER);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
