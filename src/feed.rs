//! Feed pipeline: conditional download → challenge detection → snapshot
//! replay → Scrapling fallback → parser chain, guarded by a per-feed,
//! persisted circuit breaker.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::config::Config;
use crate::diag::{expert, sanitize_url};
use crate::http::{self, HttpError};
use crate::parsers::{self, Body};
use crate::scrapling::{self, ScraplingConfig, Signals};
use crate::state::{BodyKey, FoundFeed, StateStore, UnsafeState};

#[derive(Debug)]
pub enum Stop {
    Unsafe(UnsafeState),
    Cancelled,
}

impl From<UnsafeState> for Stop {
    fn from(error: UnsafeState) -> Self {
        Self::Unsafe(error)
    }
}

/// What is new in a list since the one of the last check (that list, what was
/// read now, the time).
type Since = fn(&[Value], Vec<Value>, &str) -> Vec<Value>;

/// Items plus an optional failure that marks the channel run as failed
/// (backoff) without stopping other feeds of the channel.
#[derive(Default)]
pub struct Outcome {
    pub items: Vec<Value>,
    pub failure: Option<String>,
    /// Feed URL discovered on the configured web page, if one was used.
    /// Delivery history is kept under this URL.
    pub source: Option<String>,
    /// The body the items were read from, now or at an earlier check (only
    /// with `SkipUnchangedBody`).
    pub body: Option<BodyKey>,
    /// It is the body the caller is done with: `items` was not read.
    pub settled: bool,
    /// The feed was read and lists nothing.
    pub empty: bool,
    /// Nobody asked: another channel had just read it (`shared`).
    pub shared: bool,
    /// What the feed lists now is what is saved.
    pub saved: bool,
    /// And that is what it had before: "not modified", or the same body.
    pub same: bool,
}

#[derive(Debug, Default)]
struct Download {
    ok: bool,
    status: Option<u16>,
    headers: Map<String, Value>,
    data: String,
    not_modified: bool,
    /// `data` passed the block-page check (with these headers): it is not
    /// asked again, which for a web page means parsing it again.
    checked: bool,
    /// `body_key` of `data`, once computed (only with `SkipUnchangedBody`).
    body_key: Option<BodyKey>,
    /// The feed's saved entries were parsed from this body (`body_key`).
    unchanged: bool,
    scrapling: bool,
    reason: Option<&'static str>,
    error: Option<String>,
    /// Where the request ended, when it was redirected.
    address: Option<String>,
    /// The same, when every redirect was permanent.
    moved: Option<String>,
}

impl Download {
    /// The answer to a request for a feed is one: the feed, or that nothing
    /// changed.
    fn is_feed(&self) -> bool {
        self.ok
            && (self.not_modified
                || self.unchanged
                || looks_like_feed(&self.data)
                || crate::calendar::is_calendar(&self.data))
    }

    /// There is no feed at this address: it is gone, or a page stands there.
    fn is_no_feed(&self) -> bool {
        matches!(self.status, Some(404 | 410)) || (self.ok && !self.is_feed())
    }

    /// Whether the answer is a challenge or error page instead of content.
    fn blocked_page(&self) -> bool {
        self.ok
            && !self.not_modified
            && !self.checked
            && parsers::is_blocked_page(&self.data, self.status.unwrap_or(200), &self.headers)
    }
}

/// Key of a downloaded body. The same key means the same entries: the same
/// feed, the same bytes where entries come from (`essence`) and the same
/// config (filters and parser options live there), read by the same build
/// (`StateStore::load_body_keys`).
fn body_key(config: &Config, url: &str, body: &str) -> BodyKey {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(&config.fingerprint);
    hash.write(url.as_bytes());
    hash.write_u8(0);
    crate::essence::parts(url, body, &mut |part| {
        hash.write(part.as_bytes());
        hash.write_u8(0xff);
    });
    hash.finish()
}

fn accept_auto() -> String {
    http::ACCEPT_AUTO.to_string()
}

fn looks_like_feed(body: &str) -> bool {
    let start = body.trim_start_matches('\u{feff}').trim_start();
    let lower = start
        .get(..200.min(start.len()))
        .unwrap_or(start)
        .to_ascii_lowercase();
    // (`<ns0:feed xmlns:ns0=…>`: a prefix of any name.)
    let root = lower.strip_prefix('<').and_then(|tag| {
        let name = tag.split(|c: char| c.is_whitespace() || c == '>').next()?;
        Some(name.rsplit(':').next().unwrap_or(name))
    });
    start.starts_with('{')
        || start.starts_with('[')
        || lower.starts_with("<?xml")
        || root.is_some_and(|name| matches!(name, "rss" | "feed" | "rdf"))
}

struct Ctx<'a> {
    config: &'a Config,
    base: &'a Path,
    cancel: &'a CancellationToken,
    /// The configured feed and the store with its saved entries, when a body
    /// they were parsed from need not be read again (`SkipUnchangedBody`).
    known: Option<(&'a StateStore, &'a str)>,
    browser: OneBrowser<'a>,
}

/// The place for a browser (Scrapling, a solver): a channel starts one at a
/// time, however many of its feeds are read at once.
pub type OneBrowser<'a> = Option<&'a tokio::sync::Mutex<()>>;

async fn browser_turn(browser: OneBrowser<'_>) -> Option<tokio::sync::MutexGuard<'_, ()>> {
    match browser {
        Some(turn) => Some(turn.lock().await),
        None => None,
    }
}

impl Ctx<'_> {
    /// The feed that a page led to. The address comes from the page, not the
    /// config: public addresses only, and no browser or solver for it.
    async fn feed_of_page(&self, url: &str, known: Option<&FoundFeed>) -> Result<Download, Stop> {
        let validators = known.map(|found| (found.etag.clone(), found.last_modified.clone()));
        http::public(self.download(url, validators.as_ref(), false)).await
    }

    /// The key of `body`, and whether the saved entries come from it.
    fn recognise(&self, body: &str) -> (Option<BodyKey>, bool) {
        let Some((state, url)) = self.known else {
            return (None, false);
        };
        let key = body_key(self.config, url, body);
        (Some(key), state.saved_body(url) == Some(key))
    }

    fn scrapling(&self) -> (ScraplingConfig<'_>, Option<&'static scrapling::Runtime>) {
        let cfg = ScraplingConfig::new(&self.config.root);
        let runtime = if cfg.enabled() {
            scrapling::detect(self.base)
        } else {
            None
        };
        (cfg, runtime)
    }

    fn evaluate(
        &self,
        url: &str,
        status: Option<u16>,
        headers: &Map<String, Value>,
        body: &str,
        blocked_page: bool,
        unchanged: bool,
    ) -> Option<Signals> {
        let (cfg, runtime) = self.scrapling();
        runtime?;
        if cfg.url_config(url).get("enabled") == Some(&Value::Bool(false)) {
            return None;
        }
        // Entries were read from this very page before.
        if unchanged && !cfg.should_use(url, status) {
            return None;
        }
        let anti = cfg.antibot(url);
        let ok_feed = status.is_some_and(|s| (200..300).contains(&s)) && looks_like_feed(body);
        // A healthy XML/JSON feed may mention "captcha" in an article; only
        // documents (or error statuses) are scanned for challenge text.
        let mut signals =
            scrapling::analyze(status, headers, if ok_feed { "" } else { body }, &anti);
        if ok_feed {
            signals.blocked = signals.status_blocked || signals.header_blocked;
        }
        // A plain error (404, 410, 500, 502, …) is not a challenge: it must
        // not start the browser and its 30-minute cooldown. Bot protection
        // answers 401/403/429/503, or a page the checks below recognise.
        let plain_error = status.is_some_and(|s| s >= 400 && !matches!(s, 401 | 403 | 429 | 503));
        if !plain_error {
            signals.blocked |= blocked_page;
        }
        if cfg.should_use(url, status)
            || ((cfg.auto_fallback() || cfg.url_fallback(url)) && anti.enabled && signals.blocked)
        {
            if anti.log_decisions && signals.blocked {
                crate::warn!(
                    "Scrapling AntiBot",
                    "HTTP challenge detected for {}: score={} reasons={}",
                    sanitize_url(url),
                    signals.score,
                    signals.reasons.join(", ")
                );
            }
            return Some(signals);
        }
        None
    }

    async fn with_scrapling(&self, url: &str, seed: Option<&Signals>) -> Result<Download, Stop> {
        let (cfg, runtime) = self.scrapling();
        let Some(runtime) = runtime else {
            return Ok(Download {
                reason: Some("SCRAPLING_NO_RESULT"),
                ..Default::default()
            });
        };
        let anti = cfg.antibot(url);
        let mut modes = cfg.mode_sequence(url);
        if anti.prefer_stealth
            && let Some(seed) = seed
            && (seed.cloudflare
                || seed.status_blocked
                || seed.header_blocked
                || seed.body_blocked
                || seed.title_blocked)
        {
            let mut ordered: Vec<String> = ["stealthy-fetch", "fetch"]
                .iter()
                .filter(|m| modes.iter().any(|x| x == *m))
                .map(|m| m.to_string())
                .collect();
            let rest: Vec<String> = modes
                .iter()
                .filter(|m| !ordered.contains(m))
                .cloned()
                .collect();
            ordered.extend(rest);
            modes = ordered;
        }
        let saving = self.config.network.scrapling_resource_saving;
        let mut last_error = None;
        let mut last_blocked = false;
        for mode in modes.iter().take(anti.max_attempts.max(1)) {
            let started = Instant::now();
            expert(
                "scrapling.attempt.begin",
                json!({ "url": url, "mode": mode }),
            );
            let options = scrapling::request_options(&cfg, url, mode, saving);
            let timeout_ms = options
                .get("timeoutMs")
                .map(crate::js::to_number)
                .filter(|n| n.is_finite() && *n > 0.0);
            let timeout = Duration::from_millis(
                timeout_ms.map_or(120_000.0, |t| (t + 30_000.0).clamp(10_000.0, 300_000.0)) as u64,
            );
            let _turn = browser_turn(self.browser).await;
            let _permit = http::net()
                .acquire(true, self.cancel)
                .await
                .map_err(|_| Stop::Cancelled)?;
            match scrapling::fetch(runtime, url, mode, options, timeout, self.cancel).await {
                Ok(fetched) => {
                    if self.cancel.is_cancelled() {
                        return Err(Stop::Cancelled);
                    }
                    let signals =
                        scrapling::analyze(fetched.status, &fetched.headers, &fetched.html, &anti);
                    // A real feed document is the content itself: the headers
                    // of a solved Cloudflare page still say "cloudflare" or
                    // carry `cf-mitigated` from the challenge response.
                    let feed_body = fetched.status.is_none_or(|s| (200..300).contains(&s))
                        && looks_like_feed(&fetched.html);
                    if (signals.blocked && !feed_body)
                        || parsers::is_blocked_page(
                            &fetched.html,
                            fetched.status.unwrap_or(200),
                            &fetched.headers,
                        )
                    {
                        last_blocked = true;
                        expert(
                            "scrapling.attempt.blocked",
                            json!({ "url": url, "mode": mode, "status": fetched.status, "score": signals.score, "reasons": signals.reasons, "durationMs": started.elapsed().as_millis() as u64 }),
                        );
                        if anti.log_decisions {
                            crate::warn!(
                                "Scrapling AntiBot",
                                "Mode {mode} looks blocked for {}: score={}",
                                sanitize_url(url),
                                signals.score
                            );
                        }
                        continue;
                    }
                    expert(
                        "scrapling.attempt.complete",
                        json!({ "url": url, "mode": mode, "status": fetched.status, "bodyBytes": fetched.html.len(), "durationMs": started.elapsed().as_millis() as u64 }),
                    );
                    if crate::clearance::enabled(&self.config.root) {
                        crate::clearance::save_from_browser(
                            url,
                            &fetched.cookies,
                            fetched.user_agent.as_deref(),
                        );
                    }
                    return Ok(Download {
                        ok: true,
                        status: fetched.status,
                        headers: fetched.headers,
                        data: fetched.html,
                        checked: true,
                        scrapling: true,
                        ..Default::default()
                    });
                }
                Err(error) => {
                    if self.cancel.is_cancelled() {
                        return Err(Stop::Cancelled);
                    }
                    expert(
                        "scrapling.attempt.failed",
                        json!({ "url": url, "mode": mode, "durationMs": started.elapsed().as_millis() as u64, "error": { "message": error } }),
                    );
                    if anti.log_decisions {
                        crate::warn!(
                            "Scrapling AntiBot",
                            "Mode {mode} failed for {}: {error}",
                            sanitize_url(url)
                        );
                    }
                    last_error = Some(error);
                }
            }
        }
        let reason = if last_error.is_some() {
            "SCRAPLING_ERROR"
        } else if last_blocked {
            "SCRAPLING_BLOCKED"
        } else {
            "SCRAPLING_NO_RESULT"
        };
        Ok(Download {
            reason: Some(reason),
            error: last_error,
            ..Default::default()
        })
    }

    /// Direct/Scrapling download, then the optional `Solver` backend when the
    /// feed is listed in `Solver.Feeds` or (with `Solver.Auto`) the result is
    /// a challenge or a configured error status.
    /// An answer that takes two questions (`steam_new::halves`), as one.
    async fn download_halves(&self, [one, two]: &[String; 2]) -> Result<Download, Stop> {
        let mut dl = self.download_direct(one, None, false).await?;
        if !dl.ok {
            return Ok(dl);
        }
        let rest = self.download_direct(two, None, false).await?;
        if !rest.ok {
            return Ok(rest);
        }
        if let Some(all) = crate::steam_new::joined(&dl.data, &rest.data) {
            dl.data = all;
            (dl.body_key, dl.unchanged) = self.recognise(&dl.data);
        }
        Ok(dl)
    }

    /// GOG's catalog of free games and what its front page gives away, as one
    /// answer. Without the front page the catalog is one, too.
    async fn download_gog(&self, ask: &crate::gog::Ask) -> Result<Download, Stop> {
        let mut catalog = None;
        if let Some(url) = &ask.catalog {
            let answer = self.download_direct(url, None, false).await?;
            if !answer.ok {
                return Ok(answer);
            }
            catalog = Some(answer);
        }
        let mut page = self.download_direct(&ask.sections, None, false).await?;
        let mut given = None;
        if let Some(url) = ask.giveaway(&page.data).filter(|_| page.ok) {
            let section = self.download_direct(&url, None, false).await?;
            match section.ok {
                true => given = Some(section.data),
                false => page = section,
            }
        }
        if !page.ok {
            if catalog.is_none() {
                return Ok(page);
            }
            crate::info!(
                "Feed pipeline",
                "GOG's front page did not say what it gives away (HTTP {}); its catalog answered",
                page.status.unwrap_or(0)
            );
        }
        let (mut dl, of_catalog) = match catalog {
            Some(catalog) => (catalog, true),
            None => (page, false),
        };
        let products = of_catalog.then_some(dl.data.as_str());
        if let Some(all) = crate::gog::joined(products, given.as_deref()) {
            dl.data = all;
            (dl.body_key, dl.unchanged) = self.recognise(&dl.data);
        }
        Ok(dl)
    }

    async fn download(
        &self,
        url: &str,
        validator: Option<&(String, String)>,
        allow_browser: bool,
    ) -> Result<Download, Stop> {
        let solver = crate::solver::SolverConfig::from_root(&self.config.root)
            .filter(|_| !self.config.network.public_only() && !crate::http::forced_public());
        let forced = solver.as_ref().is_some_and(|s| s.forced(url));
        if let Some(halves) = crate::steam_new::halves(url) {
            return self.download_halves(&halves).await;
        }
        if let Some(ask) = crate::gog::ask(url) {
            return self.download_gog(&ask).await;
        }
        if !forced {
            let dl = self.download_direct(url, validator, allow_browser).await?;
            let Some(solver) = solver.as_ref().filter(|_| allow_browser) else {
                return Ok(dl);
            };
            let challenge =
                matches!(dl.reason, Some("ANTIBOT_CHALLENGE_UNRESOLVED")) || dl.blocked_page();
            if (dl.ok && !challenge) || !solver.retry(dl.status, challenge) {
                return Ok(dl);
            }
        }
        let Some(solver) = solver else {
            unreachable!("forced implies a solver")
        };
        if !allow_browser {
            return Ok(Download {
                reason: Some("SOLVER_COOLDOWN"),
                ..Default::default()
            });
        }
        let started = Instant::now();
        let _turn = browser_turn(self.browser).await;
        let _permit = http::net()
            .acquire(true, self.cancel)
            .await
            .map_err(|_| Stop::Cancelled)?;
        let result = solver.fetch(url, self.cancel).await;
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        match result {
            Ok(solved)
                if (200..300).contains(&solved.status)
                    && !parsers::is_blocked_page(&solved.body, solved.status, &solved.headers) =>
            {
                crate::info!(
                    "Solver",
                    "Fetched {} through the solver ({} bytes, {}ms)",
                    sanitize_url(url),
                    solved.body.len(),
                    started.elapsed().as_millis()
                );
                Ok(Download {
                    ok: true,
                    status: Some(solved.status),
                    headers: solved.headers,
                    data: solved.body,
                    checked: true,
                    ..Default::default()
                })
            }
            Ok(solved) => {
                crate::warn!(
                    "Solver",
                    "Solver could not get {} (HTTP {})",
                    sanitize_url(url),
                    solved.status
                );
                Ok(Download {
                    status: Some(solved.status),
                    reason: Some("SOLVER_BLOCKED"),
                    error: Some(format!("solver returned HTTP {}", solved.status)),
                    ..Default::default()
                })
            }
            Err(error) => {
                crate::warn!(
                    "Solver",
                    "Solver failed for {}: {}",
                    sanitize_url(url),
                    crate::diag::sanitize_text(&error)
                );
                Ok(Download {
                    reason: Some("SOLVER_ERROR"),
                    error: Some(error),
                    ..Default::default()
                })
            }
        }
    }

    /// Plain HTTP with a saved Cloudflare clearance (see `clearance.rs`).
    /// `None` when the site rejected it: the clearance is dropped and the
    /// normal path (browser) runs.
    async fn with_clearance(
        &self,
        url: &str,
        validator: Option<&(String, String)>,
        clearance: &crate::clearance::Clearance,
    ) -> Result<Option<Download>, Stop> {
        let started = Instant::now();
        let mut headers = vec![
            ("accept".to_string(), accept_auto()),
            ("user-agent".to_string(), clearance.user_agent.clone()),
            ("cookie".to_string(), clearance.cookie.clone()),
        ];
        if let Some((etag, modified)) = validator {
            if !etag.is_empty() {
                headers.push(("if-none-match".into(), etag.clone()));
            }
            if !modified.is_empty() {
                headers.push(("if-modified-since".into(), modified.clone()));
            }
        }
        let result = http::get(http::Get {
            url,
            headers,
            cancel: self.cancel,
            timeout_ms: None,
            first: None,
        })
        .await;
        let status = match &result {
            Ok(r) => Some(r.status),
            Err(HttpError::Cancelled) => return Err(Stop::Cancelled),
            Err(e) => e.status(),
        };
        let accepted = result.as_ref().ok().filter(|r| {
            r.status == 304
                || ((200..300).contains(&r.status)
                    && looks_like_feed(&r.body)
                    && !parsers::is_blocked_page(&r.body, r.status, &r.headers))
        });
        let Some(response) = accepted else {
            crate::clearance::forget(url, status);
            return Ok(None);
        };
        expert(
            "clearance.reused",
            json!({ "url": url, "status": response.status, "ageMinutes": crate::clearance::age_minutes(clearance), "durationMs": started.elapsed().as_millis() as u64 }),
        );
        let response = result.expect("accepted response");
        Ok(Some(if response.status == 304 {
            Download {
                ok: true,
                status: Some(304),
                headers: response.headers,
                not_modified: true,
                ..Default::default()
            }
        } else {
            Download {
                ok: true,
                status: Some(response.status),
                headers: response.headers,
                data: response.body,
                checked: true,
                ..Default::default()
            }
        }))
    }

    async fn with_github_api(
        &self,
        url: &str,
        validator: Option<&(String, String)>,
    ) -> Result<Download, Stop> {
        // GitHub asks clients to wait out a used-up or secondary rate limit
        // instead of retrying (it can block the integration): one shared
        // "blocked until" for every api.github.com URL.
        let now_s = chrono::Utc::now().timestamp().max(0) as u64;
        let until = GITHUB_BLOCKED_UNTIL.load(std::sync::atomic::Ordering::Relaxed);
        if now_s < until {
            return Ok(Download {
                reason: Some("HTTP_RATE_LIMITED"),
                error: Some(format!(
                    "GitHub API limit reached; waiting {} more s before asking again",
                    until - now_s
                )),
                ..Default::default()
            });
        }
        let mut headers = crate::github_api::headers(&self.config.root);
        if let Some((etag, modified)) = validator {
            if !etag.is_empty() {
                headers.push(("if-none-match".into(), etag.clone()));
            }
            if !modified.is_empty() {
                headers.push(("if-modified-since".into(), modified.clone()));
            }
        }
        let result = http::get(http::Get {
            url,
            headers,
            cancel: self.cancel,
            timeout_ms: None,
            first: None,
        })
        .await;
        match result {
            Ok(response) => {
                let left = header(&response.headers, "x-ratelimit-remaining");
                if let (Ok(remaining), Ok(limit)) = (
                    left.parse::<u64>(),
                    header(&response.headers, "x-ratelimit-limit").parse::<u64>(),
                ) {
                    crate::telemetry::github_rate(
                        remaining,
                        limit,
                        header(&response.headers, "x-ratelimit-reset")
                            .parse()
                            .unwrap_or(0),
                    );
                }
                expert(
                    "github.api",
                    json!({ "url": url, "status": response.status, "rateRemaining": left }),
                );
                let reset = header(&response.headers, "x-ratelimit-reset")
                    .parse::<u64>()
                    .unwrap_or(0);
                if let (Ok(remaining), Ok(limit)) = (
                    left.parse::<u64>(),
                    header(&response.headers, "x-ratelimit-limit").parse::<u64>(),
                ) {
                    if remaining == 0 && reset > now_s {
                        GITHUB_BLOCKED_UNTIL.store(reset, std::sync::atomic::Ordering::Relaxed);
                    }
                    // Below 10 % of the limit, once per limit window.
                    let last = GITHUB_WARNED_RESET.load(std::sync::atomic::Ordering::Relaxed);
                    if remaining * 10 < limit && last != reset {
                        GITHUB_WARNED_RESET.store(reset, std::sync::atomic::Ordering::Relaxed);
                        crate::warn!(
                            "GitHub",
                            "API limit almost used up ({remaining} of {limit} requests left this hour); set Auth.GitHubToken or check fewer URLs"
                        );
                    }
                }
                Ok(Download {
                    ok: true,
                    status: Some(response.status),
                    not_modified: response.status == 304,
                    data: if response.status == 304 {
                        String::new()
                    } else {
                        response.body
                    },
                    headers: response.headers,
                    ..Default::default()
                })
            }
            Err(HttpError::Cancelled) => Err(Stop::Cancelled),
            Err(error) => {
                let status = error.status();
                // Primary limit: remaining 0, wait until x-ratelimit-reset.
                // Secondary limit: Retry-After (or one minute, per GitHub).
                let wait = error.response().and_then(|r| {
                    if !matches!(r.status, 403 | 429) {
                        return None;
                    }
                    let reset = header(&r.headers, "x-ratelimit-reset").parse::<u64>().ok();
                    let retry = crate::http::retry_after_ms(&r.headers).map(|ms| now_s + ms / 1000);
                    if header(&r.headers, "x-ratelimit-remaining") == "0" {
                        reset.or(retry).or(Some(now_s + 60))
                    } else if r.status == 429 {
                        retry.or(Some(now_s + 60))
                    } else {
                        // 403 without these is a permission error, not a limit.
                        retry
                    }
                });
                if let Some(until) = wait {
                    GITHUB_BLOCKED_UNTIL.store(until, std::sync::atomic::Ordering::Relaxed);
                }
                let limited = wait.is_some();
                Ok(Download {
                    status,
                    reason: Some(if limited {
                        "HTTP_RATE_LIMITED"
                    } else {
                        "HTTP_ERROR"
                    }),
                    error: Some(crate::diag::sanitize_text(&error.to_string())),
                    ..Default::default()
                })
            }
        }
    }

    async fn download_direct(
        &self,
        url: &str,
        validator: Option<&(String, String)>,
        allow_scrapling: bool,
    ) -> Result<Download, Stop> {
        match url::Url::parse(url) {
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => {}
            Ok(_) => {
                return Ok(Download {
                    reason: Some("UNSUPPORTED_PROTOCOL"),
                    ..Default::default()
                });
            }
            Err(_) => {
                return Ok(Download {
                    reason: Some("INVALID_URL"),
                    ..Default::default()
                });
            }
        }
        // GitHub API: own headers and token, never through a browser.
        if crate::github_api::is_api(url) {
            return self.with_github_api(url, validator).await;
        }
        let public_only = self.config.network.public_only();
        let (cfg, runtime) = self.scrapling();
        let per = cfg.url_config(url);
        let forced = runtime.is_some()
            && per.get("enabled") != Some(&Value::Bool(false))
            && (cfg.force_global() || per.get("enabled") == Some(&Value::Bool(true)));
        expert(
            "download.begin",
            json!({ "url": url, "forcedScrapling": forced, "scraplingEnabled": runtime.is_some() }),
        );
        if forced && public_only {
            return Ok(Download {
                reason: Some("SCRAPLING_DISALLOWED_BY_PUBLIC_ONLY"),
                ..Default::default()
            });
        }
        if !public_only
            && crate::clearance::enabled(&self.config.root)
            && let Some(clearance) = crate::clearance::get(url)
            && let Some(dl) = self.with_clearance(url, validator, &clearance).await?
        {
            return Ok(dl);
        }
        if forced && !allow_scrapling {
            return Ok(Download {
                reason: Some("SCRAPLING_COOLDOWN"),
                ..Default::default()
            });
        }
        if forced {
            let mut result = self.with_scrapling(url, None).await?;
            if !result.ok {
                result.reason = Some(if result.reason == Some("SCRAPLING_BLOCKED") {
                    "ANTIBOT_CHALLENGE_UNRESOLVED"
                } else {
                    "SCRAPLING_FORCED_FAILED"
                });
            }
            return Ok(result);
        }
        let mut headers = vec![("accept".to_string(), accept_auto())];
        // Registries ask programs to say who they are, and so do we where a
        // file is asked for every few minutes.
        let status = crate::service_status::is_status(url) || crate::alarms::is_warnings(url);
        if status || crate::registries::only_json(url) {
            // (Xbox has it as XML, too.)
            headers[0].1 = "application/json".into();
        }
        if status || crate::registries::is_api(url) {
            headers.push(("user-agent".into(), http::OWN_UA.into()));
        }
        // `Settings.RequestHeaders`: this URL's User-Agent / Accept.
        for (name, value) in http::profile_headers(&self.config.root, url) {
            if name == "accept" {
                headers[0].1 = value;
            } else {
                headers.push((name, value));
            }
        }
        if let Some((etag, modified)) = validator {
            if !etag.is_empty() {
                headers.push(("if-none-match".into(), etag.clone()));
            }
            if !modified.is_empty() {
                headers.push(("if-modified-since".into(), modified.clone()));
            }
        }
        let mut result = http::get(http::Get {
            url,
            headers: headers.clone(),
            cancel: self.cancel,
            timeout_ms: None,
            first: None,
        })
        .await;
        // Some servers reject feed-specific Accept headers (406/415).
        if let Err(HttpError::Status(response)) = &result
            && matches!(response.status, 406 | 415)
        {
            headers[0].1 = "*/*".into();
            result = http::get(http::Get {
                url,
                headers,
                cancel: self.cancel,
                timeout_ms: None,
                first: None,
            })
            .await;
        }
        let allow = !public_only && allow_scrapling;
        let end = result.as_ref().ok().and_then(|r| r.redirect.as_ref());
        let moved = end
            .filter(|end| end.permanent)
            .map(|end| without_visitor(&end.to))
            .filter(|to| to != url);
        if let Some(to) = moved.as_deref().filter(|_| !http::guessing()) {
            moved_permanently(url, to);
        }
        match result {
            Ok(response) => {
                if response.status == 304 {
                    return Ok(Download {
                        ok: true,
                        status: Some(304),
                        headers: response.headers,
                        not_modified: true,
                        moved,
                        ..Default::default()
                    });
                }
                let (body_key, unchanged) = self.recognise(&response.body);
                let blocked_page = !unchanged
                    && parsers::is_blocked_page(&response.body, response.status, &response.headers);
                if allow
                    && let Some(signals) = self.evaluate(
                        url,
                        Some(response.status),
                        &response.headers,
                        &response.body,
                        blocked_page,
                        unchanged,
                    )
                {
                    expert(
                        "download.scrapling.fallback",
                        json!({ "url": url, "status": response.status, "score": signals.score, "reasons": signals.reasons }),
                    );
                    let fallback = self.with_scrapling(url, Some(&signals)).await?;
                    if fallback.ok {
                        return Ok(fallback);
                    }
                    if signals.blocked {
                        return Ok(Download {
                            status: Some(response.status),
                            reason: Some("ANTIBOT_CHALLENGE_UNRESOLVED"),
                            error: fallback.error,
                            ..Default::default()
                        });
                    }
                }
                if blocked_page {
                    return Ok(Download {
                        status: Some(response.status),
                        reason: Some("ANTIBOT_CHALLENGE_UNRESOLVED"),
                        ..Default::default()
                    });
                }
                Ok(Download {
                    ok: true,
                    status: Some(response.status),
                    address: response.redirect.map(|end| end.to),
                    moved,
                    headers: response.headers,
                    data: response.body,
                    checked: true,
                    body_key,
                    unchanged,
                    ..Default::default()
                })
            }
            Err(HttpError::Cancelled) => Err(Stop::Cancelled),
            Err(error) => {
                if error.status() == Some(429) {
                    let response = error.response().cloned();
                    return Ok(Download {
                        status: Some(429),
                        headers: response.map(|r| r.headers).unwrap_or_default(),
                        reason: Some("HTTP_RATE_LIMITED"),
                        error: Some(error.to_string()),
                        ..Default::default()
                    });
                }
                if allow
                    && let Some(response) = error.response()
                    && let Some(signals) = self.evaluate(
                        url,
                        Some(response.status),
                        &response.headers,
                        &response.body,
                        parsers::is_blocked_page(
                            &response.body,
                            response.status,
                            &response.headers,
                        ),
                        false,
                    )
                {
                    let fallback = self.with_scrapling(url, Some(&signals)).await?;
                    if fallback.ok {
                        return Ok(fallback);
                    }
                    if signals.blocked {
                        return Ok(Download {
                            status: Some(response.status),
                            reason: Some("ANTIBOT_CHALLENGE_UNRESOLVED"),
                            error: fallback.error.or(Some(error.to_string())),
                            ..Default::default()
                        });
                    }
                }
                let reason = match error {
                    HttpError::InvalidUrl(_) => "INVALID_URL",
                    HttpError::UnsupportedProtocol(_) => "UNSUPPORTED_PROTOCOL",
                    _ => "HTTP_ERROR",
                };
                Ok(Download {
                    status: error.status(),
                    reason: Some(reason),
                    error: Some(format!("{}:{}", error.code(), error)),
                    ..Default::default()
                })
            }
        }
    }
}

// --------------------------------------------------------- circuit breaker --

const FAILURE_THRESHOLD: u64 = 3;
const BROWSER_THRESHOLD: u64 = 2;
const BASE_DELAY_MS: u64 = 5 * 60 * 1000;
const MAX_DELAY_MS: u64 = 6 * 60 * 60 * 1000;
const BROWSER_COOLDOWN_MS: u64 = 30 * 60 * 1000;

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis() as u64
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Health {
    pub consecutive_failures: u64,
    pub browser_failures: u64,
    pub next_retry_at: u64,
    pub scrapling_cooldown_until: u64,
    pub last_failure_at: u64,
    pub last_success_at: u64,
    /// When `Settings.DisableAfterFailures` disabled the feed (0 = never):
    /// it is not fetched until it is enabled on the dashboard.
    pub disabled_at: u64,
    /// The first of the failures in a row (0 = not failing, or a state
    /// saved before this was kept).
    pub failing_since: u64,
}

/// A web page that was searched for its feed in vain (`Settings.FindFeeds`).
pub fn is_feedless(saved: &Value) -> bool {
    let feed = &saved["feed"];
    feed["url"].as_str().unwrap_or("").is_empty() && feed["searchAt"].as_u64().unwrap_or(0) > 0
}

fn health_of(state: &Value) -> Health {
    let field = |key: &str| {
        state
            .get("health")
            .and_then(|h| h.get(key))
            .and_then(Value::as_u64)
            .unwrap_or(0)
    };
    Health {
        consecutive_failures: field("consecutiveFailures").min(1000),
        browser_failures: field("browserFailures").min(1000),
        next_retry_at: field("nextRetryAt"),
        scrapling_cooldown_until: field("scraplingCooldownUntil"),
        last_failure_at: field("lastFailureAt"),
        last_success_at: field("lastSuccessAt"),
        disabled_at: field("disabledAt"),
        failing_since: field("failingSince"),
    }
}

/// `Settings.DisableAfterFailures`: failures in a row after which a feed is
/// no longer fetched (off when absent or 0).
pub fn disable_after(root: &Value) -> Option<u64> {
    crate::js::get(crate::js::get(root, "Settings"), "DisableAfterFailures")
        .as_u64()
        .filter(|n| *n > 0)
}

pub fn poll_delay_ms(streak: u64) -> u64 {
    if streak < FAILURE_THRESHOLD {
        return 0;
    }
    (BASE_DELAY_MS << (streak - FAILURE_THRESHOLD).min(16)).min(MAX_DELAY_MS)
}

/// `Settings.QuickRecovery` (on unless `false`): a feed that fails only for
/// some hours is noticed soon after it is back. YouTube's feeds answer 404
/// or 500 for hours at night, and with the doubling pause alone a feed back
/// after 8 hours waited up to 5 more.
///
/// - the pause is at most a quarter of how long the feed has been failing,
///   and at least 30 minutes;
/// - a feed that is back ends the pauses of the other feeds of its host
///   that began to fail with it.
fn quick_recovery(root: &Value) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "QuickRecovery") != &Value::Bool(false)
}

/// The address to read for a page whose own address tells it: a YouTube
/// channel or playlist, a Telegram channel, a package (`pages`). Its history
/// is kept under it.
pub fn page_feed(url: &str) -> Option<String> {
    channel_feed(url).or_else(|| crate::pages::feed_url(url))
}

fn channel_feed(url: &str) -> Option<String> {
    crate::youtube::feed_url(url).or_else(|| crate::telegram_channel::feed_url(url))
}

const SHORTEST_CAP_MS: u64 = 30 * 60 * 1000;

/// [`poll_delay_ms`], but at most a quarter of `failing_for`.
fn quick_delay_ms(streak: u64, failing_for: u64) -> u64 {
    poll_delay_ms(streak).min((failing_for / 4).max(SHORTEST_CAP_MS))
}

/// Feeds of one host that began to fail this close together share an outage.
const SAME_OUTAGE_MS: u64 = 60 * 60 * 1000;

fn host_of(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(str::to_string)
}

pub struct Circuit {
    probes: Mutex<HashSet<String>>,
}

impl Circuit {
    pub fn new() -> Self {
        Self {
            probes: Mutex::new(HashSet::new()),
        }
    }

    fn store(state: &StateStore, url: &str, health: Health) {
        Self::store_with(state, url, health, None);
    }

    /// `problem`: what the last failure said (`trouble`).
    fn store_with(state: &StateStore, url: &str, health: Health, problem: Option<&str>) {
        let mut record = state
            .feed_state(url)
            .as_object()
            .cloned()
            .unwrap_or_default();
        record.insert(
            "health".into(),
            serde_json::to_value(health).unwrap_or_default(),
        );
        match problem {
            Some(problem) => _ = record.insert("problem".into(), json!(problem)),
            None if health.consecutive_failures == 0 => _ = record.remove("problem"),
            None => {}
        }
        state.set_feed_state(url, Value::Object(record));
    }

    fn succeeded(state: &StateStore, url: &str, quick: bool) {
        let health = state.with_feed_state(url, health_of);
        if health.consecutive_failures == 0
            && health.browser_failures == 0
            && health.next_retry_at == 0
            && health.scrapling_cooldown_until == 0
            && health.disabled_at == 0
        {
            return;
        }
        let updated = Health {
            consecutive_failures: 0,
            browser_failures: 0,
            next_retry_at: 0,
            scrapling_cooldown_until: 0,
            disabled_at: 0,
            failing_since: 0,
            last_success_at: now_ms(),
            last_failure_at: health.last_failure_at,
        };
        Self::store(state, url, updated);
        expert(
            "feed.circuit.recovered",
            json!({ "url": url, "status": "Healthy" }),
        );
        if quick && health.failing_since > 0 {
            Self::wake_host(state, url, health.failing_since);
        }
    }

    /// End the pauses of `url`'s host for the feeds whose failures began
    /// with this one's: the outage is over. Their failures stay counted, so
    /// one that is really gone pauses again after its next failure.
    fn wake_host(state: &StateStore, url: &str, since: u64) {
        let Some(host) = host_of(url) else {
            return;
        };
        let now = now_ms();
        let paused = state.feeds_where(|other, saved| {
            let health = health_of(saved);
            health.next_retry_at > now
                && health.failing_since.abs_diff(since) <= SAME_OUTAGE_MS
                && other != url
                && host_of(other).as_deref() == Some(host.as_str())
        });
        for other in &paused {
            let health = Health {
                next_retry_at: 0,
                ..state.with_feed_state(other, health_of)
            };
            Self::store(state, other, health);
        }
        if !paused.is_empty() {
            crate::info!(
                "Feed pipeline",
                "{host} answers again: {} more of its feeds are fetched at their next check",
                paused.len()
            );
            expert(
                "feed.circuit.host_recovered",
                json!({ "host": host, "feeds": paused.len() }),
            );
        }
    }

    /// Not fetched before `until`.
    pub fn leave_alone(state: &StateStore, url: &str, until: u64) {
        let health = state.with_feed_state(url, health_of);
        if health.next_retry_at < until {
            let paused = Health {
                next_retry_at: until,
                ..health
            };
            Self::store(state, url, paused);
        }
    }

    /// Fetched again from the next check on: a disabled feed is enabled, a
    /// paused one retried. `false` when it was neither.
    pub fn enable(state: &StateStore, url: &str) -> bool {
        let health = state.with_feed_state(url, health_of);
        if health.disabled_at == 0 && health.next_retry_at == 0 {
            return false;
        }
        let updated = Health {
            consecutive_failures: 0,
            next_retry_at: 0,
            disabled_at: 0,
            failing_since: 0,
            ..health
        };
        Self::store(state, url, updated);
        expert("feed.circuit.enabled", json!({ "url": url }));
        true
    }

    /// `reason`: a word of ours, `problem`: what was answered.
    fn failed(
        state: &StateStore,
        url: &str,
        reason: &str,
        problem: Option<&str>,
        scrapling: bool,
        root: &Value,
    ) {
        let health = state.with_feed_state(url, health_of);
        let at = now_ms();
        let disable_after = disable_after(root);
        let streak = (health.consecutive_failures + 1).min(1000);
        // A state saved before this was kept: failing since its last failure.
        let failing_since = match health.failing_since {
            0 if health.consecutive_failures > 0 && health.last_failure_at > 0 => {
                health.last_failure_at
            }
            0 => at,
            since => since,
        };
        let browser = scrapling
            || [
                "SCRAPLING",
                "SOLVER",
                "ANTIBOT",
                "CHALLENGE",
                "BLOCKED_PAGE",
            ]
            .iter()
            .any(|k| reason.to_uppercase().contains(k));
        let browser_failures = if browser {
            (health.browser_failures + 1).min(1000)
        } else {
            health.browser_failures
        };
        let delay = if quick_recovery(root) {
            quick_delay_ms(streak, at.saturating_sub(failing_since))
        } else {
            poll_delay_ms(streak)
        };
        let cooldown = if browser_failures >= BROWSER_THRESHOLD {
            at + BROWSER_COOLDOWN_MS
        } else {
            0
        };
        let disabled_now = health.disabled_at == 0 && disable_after.is_some_and(|n| streak >= n);
        let updated = Health {
            consecutive_failures: streak,
            browser_failures,
            next_retry_at: if delay > 0 { at + delay } else { 0 },
            scrapling_cooldown_until: health.scrapling_cooldown_until.max(cooldown),
            last_failure_at: at,
            disabled_at: if disabled_now { at } else { health.disabled_at },
            failing_since,
            ..health
        };
        let problem = crate::diag::sanitize_text(problem.unwrap_or(reason));
        let problem = crate::js::prefix16(&problem, 300);
        Self::store_with(state, url, updated, Some(problem));
        if disabled_now {
            crate::warn!(
                "Feed pipeline",
                "{} failed {streak} times in a row and is disabled (Settings.DisableAfterFailures); enable it on its page in the dashboard",
                sanitize_url(url)
            );
            expert(
                "feed.circuit.disabled",
                json!({ "url": url, "streak": streak }),
            );
        }
        if delay > 0 {
            expert(
                "retry.scheduled",
                json!({ "url": url, "delayMs": delay, "retryAt": updated.next_retry_at }),
            );
        }
        expert(
            "feed.circuit.failed",
            json!({ "url": url, "streak": streak }),
        );
    }
}

/// The one try of a feed that kept failing. It ends with the future, also
/// when that is dropped.
struct Probe<'a> {
    probes: &'a Mutex<HashSet<String>>,
    url: &'a str,
}

impl Drop for Probe<'_> {
    fn drop(&mut self) {
        self.probes.lock().expect("lock").remove(self.url);
    }
}

// ---------------------------------------------------------------- pipeline --

pub struct Pipeline<'a> {
    pub config: &'a Config,
    pub state: &'a StateStore,
    pub circuit: &'a Circuit,
    pub base: &'a Path,
    pub cancel: &'a CancellationToken,
    pub browser: OneBrowser<'a>,
}

/// A page is asked again for its feed once a day; until then the feed it led
/// to is read without it.
const PAGE_AGAIN_MS: u64 = 24 * 60 * 60 * 1000;

/// A page without a feed is searched again after a week.
const NO_FEED_AGAIN_MS: u64 = 7 * PAGE_AGAIN_MS;

/// Addresses asked for in one search.
const SEARCH_MAX: usize = 14;

/// What a search for a page's feed came across.
#[derive(Default)]
struct Tried {
    /// At most [`SEARCH_MAX`].
    asked: Vec<String>,
    /// Feeds that a page at such an address lists (`/rss` of a news site).
    others: Vec<String>,
    /// Whether any of them was answered, be it with a 404, or is a private
    /// address, which no page can have XFeeder ask. None: the network is away.
    answered: bool,
}

impl Tried {
    fn note(&mut self, answer: &Download) {
        let error = answer.error.as_deref().unwrap_or_default();
        self.answered |=
            answer.status.is_some() || error.starts_with(HttpError::Blocked(String::new()).code());
    }
}

fn header(headers: &Map<String, Value>, name: &str) -> String {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| crate::js::to_string(v))
        .unwrap_or_default()
}

impl Pipeline<'_> {
    /// `settled`: the body whose entries the caller is done with; when the
    /// feed still answers with it, its saved entries are not even read.
    pub async fn fetch(&self, url: &str, settled: Option<BodyKey>) -> Result<Outcome, Stop> {
        let health = self.state.with_feed_state(url, health_of);
        let at = now_ms();
        let disable_after = disable_after(&self.config.root);
        // Without the setting a disabled mark is ignored (the old behaviour);
        // the next success clears it.
        if disable_after.is_some() && health.disabled_at > 0 {
            expert(
                "feed.circuit.suppressed",
                json!({ "url": url, "status": "Disabled", "disabledAt": health.disabled_at }),
            );
            return Ok(Outcome {
                ..Default::default()
            });
        }
        // The last failure is yet to come: the pause was counted from a
        // clock that has been set back since.
        let clock_was_ahead = health.last_failure_at > at + 5_000;
        let mut probe = None;
        {
            let mut probes = self.circuit.probes.lock().expect("lock");
            if (health.next_retry_at > at && !clock_was_ahead) || probes.contains(url) {
                expert(
                    "feed.circuit.suppressed",
                    json!({ "url": url, "status": "Paused", "retryAt": health.next_retry_at }),
                );
                return Ok(Outcome {
                    items: Vec::new(),
                    ..Default::default()
                });
            }
            if health.consecutive_failures >= FAILURE_THRESHOLD {
                probes.insert(url.to_string());
                probe = Some(Probe {
                    probes: &self.circuit.probes,
                    url,
                });
            }
        }
        let allow_scrapling = health.scrapling_cooldown_until <= at || clock_was_ahead;
        let mut discovered = None;
        let result = self
            .fetch_core(url, allow_scrapling, settled, &mut discovered, true)
            .await;
        drop(probe);
        let (mut outcome, report) = result?;
        outcome.source = discovered;
        match report {
            Some((reason, scrapling)) => {
                let problem = outcome.failure.as_deref();
                let root = &self.config.root;
                Circuit::failed(self.state, url, &reason, problem, scrapling, root)
            }
            None => {
                let quick = quick_recovery(&self.config.root);
                Circuit::succeeded(self.state, url, quick)
            }
        }
        Ok(outcome)
    }

    /// What another channel's check has just read and saved (`shared`), as
    /// after an answer "not modified". `None`: nothing is saved.
    pub fn read_before(
        &self,
        url: &str,
        read: crate::shared::Read,
        settled: Option<BodyKey>,
    ) -> Option<Outcome> {
        let body = self.state.saved_body(url);
        let settled = body.is_some() && body == settled;
        let mut source = read.source;
        let items = match settled {
            true => Vec::new(),
            false => self.saved_entries(url, &mut source),
        };
        if items.is_empty() && !settled {
            return None;
        }
        Some(Outcome {
            items,
            body,
            settled,
            source,
            shared: true,
            ..Default::default()
        })
    }

    /// Whether the config has the page itself read as entries: a feed that a
    /// search finds is then not what is wanted. (Nor for a studio that Steam's
    /// store has no page of.)
    fn reads_page(&self, url: &str) -> bool {
        crate::html_list::options(&self.config.root, url).is_some()
            || crate::json_list::options(&self.config.root, url).is_some()
            || parsers::html_fallback_for(url)
            || crate::steam_new::is_studio(url)
    }

    /// Looks for the feed of the page `ended` (configured as `url`), which
    /// shows no entries and names no feed that can be read (`find_feed`).
    /// `listed`: how many its links would be, without one.
    async fn search(
        &self,
        ctx: &Ctx<'_>,
        url: &str,
        ended: &str,
        html: &str,
        listed: Option<usize>,
    ) -> Result<Option<FoundFeed>, Stop> {
        let before = self.state.feed_search(url).unwrap_or_default();
        let again = if before.url.is_empty() {
            NO_FEED_AGAIN_MS
        } else {
            PAGE_AGAIN_MS
        };
        // A page that has shown entries of its own is broken in another way.
        let own_entries = before.url.is_empty() && self.state.has_feed_items(url);
        if own_entries || now_ms().saturating_sub(before.search_at) < again {
            return Ok(None);
        }
        let plan = crate::find_feed::plan(ended, html);
        let mut tried = Tried {
            others: plan.others,
            ..Default::default()
        };
        let mut lists = vec![plan.named, plan.linked];
        if plan.wordpress {
            lists.push(plan.usual.clone());
        }
        let mut found = self.first_feed(ctx, lists.concat(), &mut tried).await?;
        if found.is_none()
            && let Some(blog) = &plan.blog
        {
            let page = http::guess(ctx.feed_of_page(blog, None)).await?;
            tried.note(&page);
            if page.ok && !page.is_feed() {
                let ended = page.address.as_deref().unwrap_or(blog);
                let inner = crate::find_feed::plan(ended, &page.data);
                let mut list = parsers::discover_feed(blog, ended, &page.data);
                list.extend([inner.named, inner.linked, inner.usual].concat());
                found = self.first_feed(ctx, list, &mut tried).await?;
            }
        }
        if found.is_none() && !plan.wordpress {
            found = self.first_feed(ctx, plan.usual, &mut tried).await?;
        }
        expert(
            "feed.search",
            json!({ "url": url, "found": found, "asked": tried.asked, "others": tried.others }),
        );
        // Noted at the end: a search that a stop cut short, or a network that
        // went away, is made up for at the next check.
        let search_at = now_ms();
        let Some(address) = found else {
            if !tried.answered && !tried.asked.is_empty() {
                return Ok(None);
            }
            self.state.set_found_feed(
                url,
                &FoundFeed {
                    search_at,
                    ..before
                },
            );
            if let Some(count) = listed {
                crate::info!(
                    "Feed pipeline",
                    "{} is a web page that names no feed, and none of {} likely addresses is its feed: read by its links from now on, {count} of them (Settings.PageLists)",
                    sanitize_url(url),
                    tried.asked.len()
                );
                return Ok(None);
            }
            let others = tried
                .others
                .iter()
                .take(5)
                .map(|other| sanitize_url(other))
                .collect::<Vec<_>>()
                .join(", ");
            crate::warn!(
                "Feed pipeline",
                "{} is a web page {}, and none of {} likely addresses is its feed. Put the address of a feed in config.json{}. Looked for again in a week",
                sanitize_url(url),
                if html.is_empty() {
                    "that refuses XFeeder"
                } else {
                    "without entries"
                },
                tried.asked.len(),
                if others.is_empty() {
                    String::new()
                } else {
                    format!(" (the site has {others})")
                }
            );
            return Ok(None);
        };
        crate::info!(
            "Feed pipeline",
            "{} is a web page that names no feed; found {}, read from now on (put that URL in config.json to be certain)",
            sanitize_url(url),
            sanitize_url(&address)
        );
        Ok(Some(FoundFeed {
            url: address,
            at: now_ms(),
            searched: true,
            search_at,
            ..Default::default()
        }))
    }

    /// The first of `addresses` that is a feed with entries.
    async fn first_feed(
        &self,
        ctx: &Ctx<'_>,
        addresses: Vec<String>,
        tried: &mut Tried,
    ) -> Result<Option<String>, Stop> {
        for address in addresses {
            if tried.asked.len() >= SEARCH_MAX || tried.asked.contains(&address) {
                continue;
            }
            tried.asked.push(address.clone());
            let answer = http::guess(ctx.feed_of_page(&address, None)).await?;
            tried.note(&answer);
            if !answer.ok {
                continue;
            }
            if !answer.is_feed() {
                let ended = answer.address.as_deref().unwrap_or(&address);
                let listed = crate::find_feed::plan(ended, &answer.data);
                for feed in [listed.linked, listed.others].concat() {
                    if !tried.others.contains(&feed) && !tried.asked.contains(&feed) {
                        tried.others.push(feed);
                    }
                }
            } else if crate::find_feed::holds_entries(&address, &Body::new(answer.data)) {
                return Ok(Some(address));
            }
        }
        Ok(None)
    }

    /// The entries saved for `url`. When it is a page, they are those of the
    /// feed it led to, and that feed's history knows which were sent: under
    /// the page's own address they would all look new.
    fn saved_entries(&self, url: &str, source: &mut Option<String>) -> Vec<Value> {
        if source.is_none() {
            *source = self.state.found_feed(url).map(|found| found.url);
        }
        self.state.feed_items(url)
    }

    /// Saves what the feed lists now and returns it, with the entries marked
    /// that the last list had at another address (`moved`). `found`: the feed
    /// that the page `url` led to, when `items` are its.
    async fn save(
        &self,
        url: &str,
        found: Option<&FoundFeed>,
        dl: &Download,
        mut items: Vec<Value>,
    ) -> Result<Vec<Value>, Stop> {
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        // A warning that is like the one before it is another one: they have
        // numbers. So have the entries of an API, when the config says so.
        let numbered = crate::alarms::is_warnings(url)
            || crate::service_status::is_status(url)
            || crate::twitch::channel(url).is_some()
            || crate::calendar::is_known(url)
            || crate::json_list::has_ids(&self.config.root, url)
            || crate::page_list::are_read(&items)
            || crate::page_links::are(&items);
        let (moves, skips) = (
            !numbered && crate::moved::enabled(&self.config.root),
            !numbered && crate::moved::skips_old(&self.config.root, url),
        );
        let compared: Option<Since> = if crate::steam_lists::is_compared(url) {
            Some(crate::achievements::since)
        } else if crate::service_status::is_status(url) {
            Some(crate::service_status::since)
        } else if crate::twitch::channel(url).is_some() {
            Some(crate::twitch::since)
        } else if crate::calendar::is_known(url) {
            Some(crate::calendar::since)
        } else if crate::page_links::are(&items) {
            Some(crate::page_links::since)
        } else if crate::json_list::options(&self.config.root, url).is_some()
            || crate::page_list::are_read(&items)
        {
            Some(crate::json_list::since)
        } else {
            None
        };
        let before = match moves || skips || compared.is_some() {
            true => self.state.feed_items(url),
            false => Vec::new(),
        };
        crate::page_list::slipped(&before, &mut items);
        // (Also when `JsonLists` no longer has it.)
        let left = crate::json_list::has_way(&before).then_some(crate::json_list::since as Since);
        if let Some(since) = compared.or(left) {
            let now = crate::text::iso(chrono::Utc::now());
            items = since(&before, items, &now);
        }
        if skips {
            let old = crate::moved::mark_old(&before, &mut items, chrono::Utc::now());
            if old > 0 {
                crate::info!(
                    "Feed pipeline",
                    "{}: {old} of its {} entries are older than all it had before and count as seen (it got longer, or this is an old version of it; Settings.SkipOldEntries)",
                    sanitize_url(url),
                    items.len()
                );
                expert(
                    "feed.old_entries",
                    json!({ "url": url, "old": old, "itemCount": items.len() }),
                );
            }
        }
        if moves {
            let source = found.map_or(url, |found| &found.url);
            let moved = crate::moved::mark(source, &before, &mut items);
            if moved > 0 {
                crate::info!(
                    "Feed pipeline",
                    "{}: {moved} of {} entries have another address than before and count as the same ones (Settings.MovedEntries)",
                    sanitize_url(url),
                    items.len()
                );
                expert(
                    "feed.moved_entries",
                    json!({ "url": url, "moved": moved, "itemCount": items.len() }),
                );
            }
        }
        let lost = crate::moved::lost(&before, &items);
        if !lost.is_empty() {
            crate::warn!(
                "Feed pipeline",
                "{}: none of its {} entries has {} now, and most of the last ones had. The site may have changed its format",
                sanitize_url(url),
                items.len(),
                lost.join(" or ")
            );
            expert(
                "feed.lost_parts",
                json!({ "url": url, "lost": lost, "itemCount": items.len() }),
            );
        }
        if dl.ok && dl.status != Some(304) && self.state.persist {
            // A price that waits (`price::told`) has to be read again when the
            // page is the same: what is said of it depends on the time. So do
            // the events of a calendar.
            let waits = items.iter().any(|item| item.get("held").is_some())
                || crate::calendar::is_known(url);
            let kept = |name: &str| match waits {
                true => String::new(),
                false => header(&dl.headers, name),
            };
            self.state.set_feed_snapshot(
                url,
                &kept("etag"),
                &kept("last-modified"),
                &items,
                dl.body_key.filter(|_| !waits),
                found,
            );
            self.note_language(url);
        }
        // (Dry runs never persist snapshots.)
        Ok(items)
    }

    /// In which language of Steam the last answer was asked for.
    fn note_language(&self, url: &str) {
        let language = crate::words::steam_news(url).map(|_| crate::words::steam());
        if !self.state.is_asked_in(url, language) {
            self.state.set_asked_in(url, language);
        }
    }

    /// `Settings.SkipUnchangedBody` (on unless `false`): a 200 whose body is
    /// the one the saved snapshot was parsed from, but for what no entry is
    /// made of (`essence`), replays that snapshot like a 304 instead of
    /// parsing again. Not in dry runs (no snapshots) and not
    /// for the free-game APIs and calendars, whose entries also depend on the
    /// time (an upcoming Epic offer becomes a current one with the same answer).
    fn skip_unchanged(&self, url: &str) -> bool {
        self.state.persist
            && !crate::free_games::is_api(url)
            && !crate::steam_calendar::is_page(url)
            && !crate::calendar::is_known(url)
            && crate::js::get(
                crate::js::get(&self.config.root, "Settings"),
                "SkipUnchangedBody",
            ) != &json!(false)
    }

    /// Returns the outcome and, when the feed failed, the circuit reason.
    async fn fetch_core(
        &self,
        url: &str,
        allow_scrapling: bool,
        settled: Option<BodyKey>,
        discovered: &mut Option<String>,
        may_search: bool,
    ) -> Result<(Outcome, Option<(String, bool)>), Stop> {
        if crate::trouble::is_url(url) {
            let items = crate::trouble::list(url, self.config, self.state, chrono::Utc::now());
            let outcome = Outcome {
                empty: items.is_empty(),
                items,
                ..Default::default()
            };
            return Ok((outcome, None));
        }
        if crate::steam_pics::is_url(url) {
            let got = crate::steam_pics::fetch(
                &self.config.root,
                self.base,
                url,
                self.state.persist,
                self.cancel,
            )
            .await;
            if got.cancelled {
                return Err(Stop::Cancelled);
            }
            let report = got
                .failure
                .as_ref()
                .map(|_| ("STEAMPICS_FAILED".to_string(), false));
            return Ok((
                Outcome {
                    items: got.items,
                    failure: got.failure,
                    ..Default::default()
                },
                report,
            ));
        }
        // A Game Pass list: the list, then names from Microsoft's catalog.
        if crate::gamepass::is_list(url) {
            let got = crate::gamepass::fetch(self.base, url, self.state.persist, self.cancel).await;
            if got.cancelled {
                return Err(Stop::Cancelled);
            }
            let report = got
                .failure
                .as_ref()
                .map(|_| ("GAMEPASS_FAILED".to_string(), false));
            return Ok((
                Outcome {
                    items: got.items,
                    failure: got.failure,
                    ..Default::default()
                },
                report,
            ));
        }
        // A wishlist takes some questions to Steam.
        if crate::steam_wishlist::is_url(url) {
            let got = crate::steam_wishlist::fetch(url, self.cancel).await;
            if got.cancelled {
                return Err(Stop::Cancelled);
            }
            if let Some(problem) = &got.failure {
                told_once(url, problem);
            }
            let failed = |_: &String| ("STEAM_WISHLIST_FAILED".to_string(), false);
            let report = got.failure.as_ref().map(failed);
            return Ok((
                Outcome {
                    items: got.items,
                    failure: got.failure,
                    ..Default::default()
                },
                report,
            ));
        }
        // `rsshub://<route>`: fetched from Settings.RssHub, known everywhere
        // else by its own address.
        let fetch_url = match crate::rsshub::expand(&self.config.root, url) {
            Some(Ok(expanded)) => expanded,
            Some(Err(problem)) => {
                told_once(url, &problem);
                return Ok((
                    Outcome {
                        items: Vec::new(),
                        failure: Some(problem),
                        ..Default::default()
                    },
                    Some(("RSSHUB_NOT_SET".to_string(), false)),
                ));
            }
            None => crate::free_games::sale_page(url)
                .or_else(|| crate::steam_lists::chart_page(url))
                .or_else(|| crate::steam_new::api_address(url))
                .or_else(|| crate::service_status::api(url))
                .or_else(|| crate::alarms::api(url))
                .or_else(|| crate::json_list::api(url))
                .or_else(|| crate::registries::in_language(url))
                .or_else(|| crate::words::steam_news(url))
                .or_else(|| crate::github_api::count_comments(url))
                .or_else(|| crate::calendar::address(url))
                .unwrap_or_else(|| url.to_string()),
        };
        // The page itself is asked for (`#links`, `#prices`), whatever feed
        // it names or led to.
        let page_only = crate::page_list::enabled(&self.config.root)
            && crate::page_list::asked(url)
            && !self.reads_page(url);
        // The feed that this page led to at an earlier check.
        let finds = !page_only && crate::find_feed::enabled(&self.config.root);
        let named_page = crate::youtube::is_named_page(&fetch_url);
        let known_page = (finds && !self.reads_page(url))
            .then(|| crate::pages::feed_url(&fetch_url))
            .flatten();
        let found = finds.then(|| self.state.found_feed(url)).flatten();
        // The page led to another feed before it was a known one.
        let another = found.as_ref().map(|found| &found.url) != known_page.as_ref();
        let earlier = found
            .filter(|found| found.at > 0 && !(found.searched && self.reads_page(url)))
            .filter(|_| known_page.is_none());
        let fresh = |found: &FoundFeed| {
            // A YouTube name does not come to mean another channel.
            named_page || now_ms().saturating_sub(found.at) < PAGE_AGAIN_MS
        };
        // The found feed that `dl` is the answer of.
        let mut via: Option<FoundFeed> = None;
        // The answer in another language is not the one that is saved.
        let language = crate::words::steam_news(url).map(|_| crate::words::steam());
        let other_language = !self.state.is_asked_in(url, language);
        // A page whose address tells the feed: kept in the history under the
        // feed's own address, like a feed found on its page.
        let validators = (known_page.is_none() || !another) && !other_language;
        let fetch_url = match known_page.or_else(|| channel_feed(&fetch_url)) {
            Some(feed) if earlier.is_none() => {
                *discovered = Some(feed.clone());
                via = Some(FoundFeed {
                    url: feed.clone(),
                    ..Default::default()
                });
                feed
            }
            _ => fetch_url,
        };
        let started = Instant::now();
        // What is saved for a named YouTube page belongs to the feed it led
        // to. When the page itself is fetched (after a restart), it is asked
        // without them: a "not modified" would mean nothing.
        // (Nor is the first of many comments what the saved entries are from.)
        let counted = crate::github_api::count_comments(url).is_some();
        let validator = (validators && !counted && !crate::youtube::is_named_page(&fetch_url))
            .then(|| self.state.validator(url))
            .flatten();
        expert(
            "feed.begin",
            json!({ "url": url, "hasEtag": validator.as_ref().is_some_and(|v| !v.0.is_empty()), "hasLastModified": validator.as_ref().is_some_and(|v| !v.1.is_empty()) }),
        );
        let known = self.skip_unchanged(url).then_some((self.state, url));
        let ctx = Ctx {
            config: self.config,
            base: self.base,
            cancel: self.cancel,
            known,
            browser: self.browser,
        };
        let mut answered = None;
        if let Some(found) = earlier.as_ref().filter(|found| fresh(found)) {
            let answer = ctx.feed_of_page(&found.url, Some(found)).await?;
            // No feed there any more: the page may name another.
            if named_page || !answer.is_no_feed() {
                via = Some(found.clone());
                answered = Some(answer);
            }
        }
        let mut dl = match answered {
            Some(answer) => answer,
            None => {
                ctx.download(&fetch_url, validator.as_ref(), allow_scrapling)
                    .await?
            }
        };
        let link = dl.headers.get("link").unwrap_or(&Value::Null);
        if dl.ok
            && let Some(newest) = crate::github_api::newest_comments(&fetch_url, link)
        {
            dl = ctx.download(&newest, None, allow_scrapling).await?;
        }
        if dl.ok && crate::twitch::is_bare(&fetch_url, &dl.data) {
            tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(2)) => {}
                () = self.cancel.cancelled() => return Err(Stop::Cancelled),
            }
            dl = ctx.download(&fetch_url, None, allow_scrapling).await?;
        }
        // The page cannot be read today; the feed it led to may still be.
        if via.is_none()
            && !dl.ok
            && let Some(found) = earlier.as_ref().filter(|found| !fresh(found))
        {
            let answer = ctx.feed_of_page(&found.url, Some(found)).await?;
            if answer.is_feed() {
                dl = answer;
                via = Some(FoundFeed {
                    at: now_ms(),
                    ..found.clone()
                });
            }
        }
        // A web page instead of a feed: follow the feed it advertises.
        let mut unread_feed = false;
        // The page is a section's, whose feed fails today: the whole site's
        // is no stand-in for it.
        let mut section_fails = false;
        if via.is_none() && dl.ok && !page_only && !dl.is_feed() {
            let ended = dl.address.as_deref().unwrap_or(&fetch_url);
            let own = finds
                .then(|| parsers::section_feed(&fetch_url, ended, &dl.data))
                .flatten();
            let mut named = parsers::discover_feed(&fetch_url, ended, &dl.data);
            if let Some(own) = &own {
                named.retain(|feed| feed != own);
                named.insert(0, own.clone());
            }
            // (A page that led to another feed before stays with it.)
            let calendar = finds
                .then(|| crate::find_feed::calendar_of(ended, &dl.data))
                .flatten();
            let before = earlier.as_ref().map(|found| &found.url);
            if let Some(calendar) = calendar
                && before.is_none_or(|before| *before == calendar)
            {
                named.insert(0, calendar);
            }
            if named.is_empty() {
                let known = || crate::pages::feed_in_page(&fetch_url, &dl.data);
                named.extend(
                    crate::youtube::feed_in_page(&fetch_url, &dl.data)
                        .or_else(|| finds.then(known).flatten()),
                );
            }
            for address in named {
                let same = earlier.as_ref().filter(|found| found.url == address);
                let next = ctx.feed_of_page(&address, same).await?;
                if next.is_feed() {
                    crate::info!(
                        "Feed pipeline",
                        "{} is a web page; using the feed it advertises: {} ({})",
                        sanitize_url(url),
                        sanitize_url(&address),
                        if !finds {
                            "put that URL in config.json to skip this step"
                        } else if named_page {
                            "remembered"
                        } else {
                            "remembered for a day; with that URL in config.json the page is not needed"
                        }
                    );
                    if finds {
                        dl = next;
                    } else {
                        // A YouTube channel page is not fetched again while XFeeder runs.
                        crate::youtube::remember(&fetch_url, &address);
                        // Validators of the discovered feed must not be sent to the page.
                        dl = Download {
                            headers: Map::new(),
                            ..next
                        };
                    }
                    via = Some(FoundFeed {
                        url: address,
                        at: if finds { now_ms() } else { 0 },
                        ..Default::default()
                    });
                    unread_feed = false;
                    break;
                }
                // Tried again at every check, so the page's own entries are
                // saved without the key that would skip it.
                unread_feed = true;
                section_fails = own.as_ref() == Some(&address) && !next.is_no_feed();
                if section_fails {
                    break;
                }
            }
        }
        if let Some(found) = &via {
            *discovered = Some(found.url.clone());
        } else if fetch_url == url && dl.ok {
            self.state.set_moved(url, dl.moved.as_deref());
        }
        // A site that shows its front page only to browsers often answers
        // for its feed (BleepingComputer, Raspberry Pi).
        let refused = !dl.ok
            && (matches!(dl.status, Some(401 | 403 | 405 | 406))
                || dl.reason == Some("ANTIBOT_CHALLENGE_UNRESOLVED"));
        if refused
            && finds
            && may_search
            && via.is_none()
            && earlier.is_none()
            && crate::find_feed::is_site(&fetch_url)
            && !self.reads_page(url)
            && let Some(found) = self.search(&ctx, url, &fetch_url, "", None).await?
        {
            self.state.set_found_feed(url, &found);
            return Box::pin(self.fetch_core(url, allow_scrapling, settled, discovered, false))
                .await;
        }
        expert(
            "feed.download.complete",
            json!({
                "url": url, "ok": dl.ok, "status": dl.status, "reason": dl.reason, "bodyBytes": dl.data.len(),
                "notModified": dl.not_modified, "scrapling": dl.scrapling, "elapsedMs": started.elapsed().as_millis() as u64,
                "cacheControl": header(&dl.headers, "cache-control"),
                "hasValidators": !header(&dl.headers, "etag").is_empty() || !header(&dl.headers, "last-modified").is_empty(),
                "sentValidator": validator.is_some(),
            }),
        );
        if dl.blocked_page()
            || matches!(
                dl.reason,
                Some("ANTIBOT_CHALLENGE_UNRESOLVED" | "SCRAPLING_BLOCKED")
            )
        {
            expert(
                "feed.blocked_page",
                json!({ "url": url, "status": dl.status, "reason": dl.reason }),
            );
            crate::warn!(
                "Feed pipeline",
                "{} returned a challenge/block page ({}); no entries this time",
                sanitize_url(url),
                dl.reason.unwrap_or("ANTIBOT_CHALLENGE_UNRESOLVED")
            );
            let reason = dl
                .reason
                .unwrap_or("ANTIBOT_CHALLENGE_UNRESOLVED")
                .to_string();
            return Ok((
                Outcome {
                    items: Vec::new(),
                    failure: Some("Challenge/error page rejected".into()),
                    ..Default::default()
                },
                Some((reason, dl.scrapling)),
            ));
        }
        // Nothing to save, but that the page was read today.
        if dl.ok
            && (dl.not_modified || dl.unchanged)
            && let Some(found) = via.as_ref().filter(|found| found.at > 0)
        {
            let same = earlier.as_ref().filter(|old| old.url == found.url);
            self.state.set_found_feed(
                url,
                &FoundFeed {
                    etag: same.map(|old| old.etag.clone()).unwrap_or_default(),
                    last_modified: same
                        .map(|old| old.last_modified.clone())
                        .unwrap_or_default(),
                    ..found.clone()
                },
            );
        }
        if dl.ok && dl.not_modified {
            let body = known.and_then(|_| self.state.saved_body(url));
            let settled = body.is_some() && body == settled;
            let items = if settled {
                Vec::new()
            } else {
                self.saved_entries(url, discovered)
            };
            expert(
                "feed.not_modified",
                json!({ "url": url, "replayedItems": items.len(), "settled": settled, "durationMs": started.elapsed().as_millis() as u64 }),
            );
            return Ok((
                Outcome {
                    items,
                    body,
                    settled,
                    saved: true,
                    same: true,
                    ..Default::default()
                },
                None,
            ));
        }
        if dl.ok && !unread_feed && dl.body_key.is_none() {
            (dl.body_key, dl.unchanged) = ctx.recognise(&dl.data);
        } else if unread_feed {
            dl.body_key = None;
        }
        if dl.ok && dl.unchanged {
            let settled = settled.is_some() && dl.body_key == settled;
            let items = if settled {
                Vec::new()
            } else {
                self.saved_entries(url, discovered)
            };
            if settled || !items.is_empty() {
                expert(
                    "feed.unchanged_body",
                    json!({ "url": url, "replayedItems": items.len(), "settled": settled, "bodyBytes": dl.data.len(), "durationMs": started.elapsed().as_millis() as u64 }),
                );
                if self.cancel.is_cancelled() {
                    return Err(Stop::Cancelled);
                }
                self.state.set_validators(
                    url,
                    &header(&dl.headers, "etag"),
                    &header(&dl.headers, "last-modified"),
                );
                self.note_language(url);
                return Ok((
                    Outcome {
                        items,
                        body: dl.body_key,
                        settled,
                        saved: true,
                        same: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
        }
        if !dl.ok && matches!(dl.reason, Some("INVALID_URL" | "UNSUPPORTED_PROTOCOL")) {
            crate::warn!(
                "Feed pipeline",
                "Unsupported feed source {} ({})",
                sanitize_url(url),
                dl.reason.unwrap_or_default()
            );
            return Ok((
                Outcome {
                    items: Vec::new(),
                    ..Default::default()
                },
                Some((dl.reason.unwrap_or_default().to_string(), false)),
            ));
        }
        if !dl.ok {
            let reason = dl.reason.unwrap_or("REQUEST_FAILED");
            let message = dl.error.clone().unwrap_or_else(|| reason.to_string());
            let items = self.saved_entries(url, discovered);
            crate::warn!(
                "Feed pipeline",
                "Feed download failed for {}; replaying {} saved entries ({})",
                match &via {
                    Some(found) => format!("{} ({})", sanitize_url(url), sanitize_url(&found.url)),
                    None => sanitize_url(url),
                },
                items.len(),
                crate::diag::sanitize_text(&message)
            );
            expert(
                "feed.skipped",
                json!({ "url": url, "reason": reason, "replayedItems": items.len(), "durationMs": started.elapsed().as_millis() as u64 }),
            );
            return Ok((
                Outcome {
                    items,
                    failure: Some(message),
                    ..Default::default()
                },
                Some((reason.to_string(), dl.scrapling)),
            ));
        }
        let parse_started = Instant::now();
        if dl.scrapling && scrapling::detect_format(&dl.data) == "html" {
            let cfg = ScraplingConfig::new(&self.config.root);
            let options = cfg
                .url_config(url)
                .get("htmlParseOptions")
                .cloned()
                .unwrap_or(Value::Null);
            let items = scrapling::html_to_items(&dl.data, &options);
            if !items.is_empty() {
                crate::info!(
                    "Feed pipeline",
                    "Scrapling HTML parsed {} entries from {}",
                    items.len(),
                    sanitize_url(url)
                );
                expert(
                    "feed.parsed",
                    json!({ "url": url, "parser": "scrapling-html", "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
                );
                let items = self.save(url, via.as_ref(), &dl, items).await?;
                return Ok((
                    Outcome {
                        items,
                        body: dl.body_key,
                        saved: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
        }
        // `Settings.HtmlLists`: a page without a feed, read as a list of
        // cards. Selectors that find nothing leave the page to the parsers.
        if let Some(options) = crate::html_list::options(&self.config.root, url)
            && scrapling::detect_format(&dl.data) == "html"
        {
            let items = crate::html_list::parse(&dl.data, &options);
            if !items.is_empty() {
                crate::info!(
                    "Feed pipeline",
                    "HTML list: {} entries from {}",
                    items.len(),
                    sanitize_url(url)
                );
                expert(
                    "feed.parsed",
                    json!({ "url": url, "parser": "html-list", "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
                );
                let items = self.save(url, via.as_ref(), &dl, items).await?;
                return Ok((
                    Outcome {
                        items,
                        body: dl.body_key,
                        saved: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
            crate::warn!(
                "Feed pipeline",
                "Settings.HtmlLists found no entries on {} (check the selectors)",
                sanitize_url(url)
            );
        }
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let body = Body::new(dl.data.clone());
        // `Settings.JsonLists`: an API whose entries the config describes.
        if let Some(options) = crate::json_list::options(&self.config.root, url)
            && let Some(json) = &body.json
        {
            if let Some(items) = crate::json_list::parse(url, json, &options) {
                crate::info!(
                    "Feed pipeline",
                    "JSON list: {} entries from {}",
                    items.len(),
                    sanitize_url(url)
                );
                expert(
                    "feed.parsed",
                    json!({ "url": url, "parser": "json-list", "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
                );
                // (A list without entries is one, too.)
                let empty = items.is_empty();
                let items = self.save(url, via.as_ref(), &dl, items).await?;
                return Ok((
                    Outcome {
                        items,
                        empty,
                        body: dl.body_key,
                        saved: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
            crate::warn!(
                "Feed pipeline",
                "Settings.JsonLists found no list in {} (check \"items\")",
                sanitize_url(url)
            );
        }
        // Parsed once: the empty check and parseSteamEvents share the result.
        let mut steam_items = crate::steam_events::answered(url, &body)
            .then(|| crate::steam_events::parse(url, &body));
        // GitHub answers `[]` for a repository without releases, tags, …:
        // an empty feed, not an unknown format.
        let empty_api = (crate::github_api::is_api(url)
            && matches!(&body.json, Some(Value::Array(items))
                if items.is_empty() || crate::github_api::is_events(url)
                    && crate::github_api::parse(url, &body).is_empty()))
            // Steam events with only broadcasts/streams: nothing to send, and
            // the generic JSON parser must not turn the answer into entries.
            || steam_items.as_ref().is_some_and(Vec::is_empty);
        // Free-game stores and Riot pages are read by their own parser only:
        // a store answer with no free game today is an empty feed, and the
        // generic parsers would turn its JSON or HTML into junk entries.
        // A package's page leads to the registry's answer, which is read by
        // the address it is from; a mod's page to its change notes, a studio's
        // to its games, a forum's tag to its posts.
        let read = via.as_ref().map(|found| found.url.as_str());
        let read = read.filter(|read| {
            crate::registries::is_api(read)
                || crate::workshop::is_page(read)
                || crate::steam_new::is_api(read)
                || crate::poe2::is_api(read)
        });
        let own = if crate::calendar::answered(&body) {
            Some("parseCalendar")
        } else if crate::free_games::is_api(url) {
            Some("parseFreeGames")
        } else if crate::steam_lists::is_api(url) {
            Some("parseSteamLists")
        } else if crate::steam_new::is_api(read.unwrap_or(url)) {
            Some("parseSteamNew")
        } else if crate::service_status::is_status(url) {
            Some("parseServiceStatus")
        } else if crate::alarms::is_warnings(url) {
            Some("parseWarnings")
        } else if crate::riot::is_page(url) {
            Some("parseRiot")
        } else if crate::blizzard::is_api(url) {
            Some("parseBlizzard")
        } else if crate::nvidia::is_api(url) {
            Some("parseNvidia")
        } else if crate::amd::is_page(url) {
            Some("parseAmd")
        } else if crate::hoyoverse::is_api(url) {
            Some("parseHoYoverse")
        } else if crate::unity::is_api(url) {
            Some("parseUnity")
        } else if crate::osu::is_page(url) {
            Some("parseOsu")
        } else if crate::kuro::is_api(url) {
            Some("parseKuro")
        } else if crate::md_changelog::is_doc(url) {
            Some("parseMarkdownChangelog")
        } else if crate::helpcenter::is_page(url) {
            Some("parseHelpCenter")
        } else if crate::overwatch::is_page(url) {
            Some("parseOverwatch")
        } else if crate::rockstar::is_api(url) {
            Some("parseRockstar")
        } else if crate::epic_news::is_page(url) {
            Some("parseEpicNews")
        } else if crate::bluesky::is_api(url) {
            Some("parseBluesky")
        } else if crate::runeterra::is_api(url) {
            Some("parseRuneterra")
        } else if crate::ea_news::is_page(url) {
            Some("parseEaNews")
        } else if crate::ubisoft_news::is_page(url) {
            Some("parseUbisoftNews")
        } else if crate::wordpress::is_api(url) {
            Some("parseWordPress")
        } else if crate::plaync::is_api(url) {
            Some("parsePlayNC")
        } else if crate::telegram_channel::is_page(url) {
            Some("parseTelegramChannel")
        } else if crate::registries::is_api(read.unwrap_or(url)) {
            Some("parseRegistry")
        } else if crate::workshop::is_page(read.unwrap_or(url)) {
            Some("parseWorkshop")
        } else if crate::steam_calendar::is_page(url) {
            Some("parseSteamCalendar")
        } else if crate::twitch::channel(url).is_some() {
            Some("parseTwitch")
        } else if crate::poe2::is_api(read.unwrap_or(url)) {
            Some("parsePathOfExile2")
        } else {
            None
        };
        // An own parser that can tell "nothing new" from "not understood"
        // reads the answer once: its entries go to the parser loop below,
        // and only an empty result asks whether the source answered at all
        // (three full reads of a 500 KB page became one).
        type Answered = fn(&str, &Body) -> bool;
        let checked: Option<(parsers::Parser, Answered)> = match own {
            Some("parseHoYoverse") => Some((crate::hoyoverse::parse, |_, b| {
                crate::hoyoverse::answered(b)
            })),
            Some("parseRockstar") => {
                Some((crate::rockstar::parse, |_, b| crate::rockstar::answered(b)))
            }
            Some("parseEpicNews") => Some((crate::epic_news::parse, |_, b| {
                crate::epic_news::answered(b)
            })),
            Some("parseBluesky") => {
                Some((crate::bluesky::parse, |_, b| crate::bluesky::answered(b)))
            }
            Some("parseRuneterra") => Some((crate::runeterra::parse, |_, b| {
                crate::runeterra::answered(b)
            })),
            Some("parseEaNews") => {
                Some((crate::ea_news::parse, |_, b| crate::ea_news::answered(b)))
            }
            Some("parseUbisoftNews") => Some((crate::ubisoft_news::parse, |_, b| {
                crate::ubisoft_news::answered(b)
            })),
            Some("parseWordPress") => Some((crate::wordpress::parse, |_, b| {
                crate::wordpress::answered(b)
            })),
            Some("parsePlayNC") => Some((crate::plaync::parse, |_, b| crate::plaync::answered(b))),
            Some("parseTelegramChannel") => Some((crate::telegram_channel::parse, |_, b| {
                crate::telegram_channel::answered(b)
            })),
            Some("parseFreeGames") => Some((crate::free_games::parse, crate::free_games::answered)),
            Some("parseSteamLists") => {
                Some((crate::steam_lists::parse, crate::steam_lists::answered))
            }
            Some("parseSteamNew") => Some((crate::steam_new::parse, |_, b| {
                crate::steam_new::answered(b)
            })),
            Some("parseServiceStatus") => Some((
                crate::service_status::parse,
                crate::service_status::answered,
            )),
            Some("parseWarnings") => Some((crate::alarms::parse, crate::alarms::answered)),
            Some("parseRegistry") => Some((crate::registries::parse, crate::registries::answered)),
            Some("parseWorkshop") => {
                Some((crate::workshop::parse, |_, b| crate::workshop::answered(b)))
            }
            Some("parseSteamCalendar") => Some((crate::steam_calendar::parse, |_, b| {
                crate::steam_calendar::answered(b)
            })),
            Some("parseTwitch") => Some((crate::twitch::parse, crate::twitch::answered)),
            Some("parseCalendar") => {
                Some((crate::calendar::parse, |_, b| crate::calendar::answered(b)))
            }
            Some("parsePathOfExile2") => {
                Some((crate::poe2::parse, |_, b| crate::poe2::answered(b)))
            }
            _ => None,
        };
        let mut own_items: Option<Vec<Value>> = None;
        let empty_api = empty_api
            // NVIDIA answers 200 with `"Success" : "0"` when nothing matches.
            || (own == Some("parseNvidia") && crate::nvidia::found_nothing(&body))
            || (own == Some("parseUnity") && crate::unity::empty(&body))
            || checked.is_some_and(|(parse, answered)| {
                let url = read.unwrap_or(url);
                let items = parse(url, &body);
                let empty = items.is_empty() && answered(url, &body);
                own_items = Some(items);
                empty
            });
        // A GitHub API answer is read by the GitHub parser only: what it does
        // not map (a draft release, `releases/latest`'s assets, an unknown
        // endpoint) must not become entries with API links (F04 M2).
        let github = crate::github_api::is_api(url);
        for (name, parser) in parsers::PARSERS
            .iter()
            .filter(|_| !empty_api)
            .filter(|(name, _)| !github || *name == "parseGitHubAPI")
            .filter(|(name, _)| own.is_none_or(|own| *name == own))
            // Another feed: the source-only parsers would only say no.
            .filter(|(name, _)| own.is_some() || !parsers::OWN_ONLY.contains(name))
        {
            expert("feed.parser.begin", json!({ "url": url, "parser": name }));
            let items = match (steam_items.take(), own_items.take()) {
                (Some(items), own_read) if *name == "parseSteamEvents" => {
                    own_items = own_read;
                    items
                }
                (steam_read, Some(items)) if own == Some(*name) => {
                    steam_items = steam_read;
                    items
                }
                (steam_read, own_read) => {
                    steam_items = steam_read;
                    own_items = own_read;
                    parser(&fetch_url, &body)
                }
            };
            if !items.is_empty() {
                crate::info!(
                    &format!("Parser:{name}"),
                    "Success ({}) → {}",
                    items.len(),
                    sanitize_url(url)
                );
                expert(
                    "feed.parsed",
                    json!({ "url": url, "parser": name, "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
                );
                let items = self.save(url, via.as_ref(), &dl, items).await?;
                return Ok((
                    Outcome {
                        items,
                        // (Tomorrow the same calendar has other entries.)
                        body: dl.body_key.filter(|_| *name != "parseCalendar"),
                        saved: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
            expert(
                "feed.parser.no_match",
                json!({ "url": url, "parser": name }),
            );
        }
        let items = if empty_api || github || own.is_some() {
            Vec::new()
        } else {
            parsers::regex_items(&dl.data)
        };
        if !items.is_empty() {
            expert(
                "feed.parsed",
                json!({ "url": url, "parser": "rss-regex", "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
            );
            let items = self.save(url, via.as_ref(), &dl, items).await?;
            return Ok((
                Outcome {
                    items,
                    body: dl.body_key,
                    saved: true,
                    ..Default::default()
                },
                None,
            ));
        }
        let empty = github || empty_api || parsers::is_feed_document(&body);
        // (A calendar behind a page has nothing now on most days.)
        if crate::calendar::is_known(url)
            && let Some(found) = via.as_ref().filter(|found| found.at > 0)
        {
            self.state.set_found_feed(url, found);
        }
        if github && !empty_api {
            crate::info!(
                "Feed pipeline",
                "GitHub answered with nothing to post (only drafts, or an endpoint XFeeder does not read): {}",
                sanitize_url(url)
            );
        } else if let Some(next) = crate::calendar::next(url) {
            crate::info!(
                "Feed pipeline",
                "Calendar: the next post is due {} ({}): {}",
                crate::calendar::local(next.at),
                next.title,
                sanitize_url(url)
            );
        } else if empty {
            crate::info!(
                "Feed pipeline",
                "Feed has no entries: {}",
                sanitize_url(url)
            );
        } else {
            // A page that says itself what it shows (`page_list.rs`): when that
            // is asked for, or when neither it nor an earlier check names a
            // feed. (That of a site has more to say than its front page.)
            let ended = dl.address.as_deref().unwrap_or(&fetch_url);
            let asked = crate::page_list::asked(url);
            let readable = crate::page_list::enabled(&self.config.root)
                && via.is_none()
                && own.is_none()
                && !self.reads_page(url)
                && !looks_like_feed(&dl.data);
            let before = match readable {
                true => self.state.feed_items(url),
                false => Vec::new(),
            };
            let by_links = crate::page_list::asks_links(url);
            let linked = crate::page_links::are(&before);
            let itself = || {
                (readable && !by_links)
                    .then(|| crate::page_list::parse(url, ended, &dl.data, &before))
                    .flatten()
            };
            // Its links, for a page that says nothing and has no feed. Not of
            // one that had a feed: it is gone, and nobody asked for the page.
            let links = || {
                let unread = before.is_empty() && !crate::find_feed::is_feed_address(url);
                let wanted = by_links || !asked && (unread || linked);
                (readable && wanted)
                    .then(|| crate::page_links::parse(ended, &dl.data, chrono::Utc::now()))
                    .flatten()
            };
            let mut listed = match asked || !finds {
                _ if linked || by_links => links(),
                true => itself(),
                false if earlier.is_some() || crate::find_feed::is_front_page(ended) => None,
                false => itself().filter(|_| !crate::find_feed::names_one(ended, &dl.data)),
            };
            // A page: the feed it led to before, or one it may have.
            if finds
                && !asked
                && listed.is_none()
                && may_search
                && via.is_none()
                && own.is_none()
                && !looks_like_feed(&dl.data)
                && !self.reads_page(url)
            {
                let kept = earlier
                    .filter(|found| !fresh(found))
                    .map(|found| FoundFeed {
                        at: now_ms(),
                        ..found
                    });
                let found = match kept {
                    Some(found) => Some(found),
                    None if section_fails => None,
                    None => {
                        let ended = dl.address.as_deref().unwrap_or(&fetch_url);
                        let listed = links().map(|items| items.len());
                        self.search(&ctx, url, ended, &dl.data, listed).await?
                    }
                };
                if let Some(found) = found {
                    self.state.set_found_feed(url, &found);
                    return Box::pin(self.fetch_core(
                        url,
                        allow_scrapling,
                        settled,
                        discovered,
                        false,
                    ))
                    .await;
                }
            }
            // (What it named was no feed.)
            listed = listed.or_else(itself).or_else(links);
            if let Some(items) = listed {
                let parser = match crate::page_links::are(&items) {
                    true => "page-links",
                    false => "page-list",
                };
                crate::info!(
                    "Feed pipeline",
                    "Read from the page itself: {} entries of {}",
                    items.len(),
                    sanitize_url(url)
                );
                expert(
                    "feed.parsed",
                    json!({ "url": url, "parser": parser, "itemCount": items.len(), "durationMs": started.elapsed().as_millis() as u64, "parseMs": parse_started.elapsed().as_millis() as u64 }),
                );
                let empty = items.is_empty();
                let items = self.save(url, via.as_ref(), &dl, items).await?;
                return Ok((
                    Outcome {
                        items,
                        empty,
                        body: dl.body_key,
                        saved: true,
                        ..Default::default()
                    },
                    None,
                ));
            }
            if own == Some("parseTelegramChannel") {
                crate::warn!(
                    "Feed pipeline",
                    "{} has no page with posts: a group, a private channel, a channel without a preview, or no such name",
                    sanitize_url(url)
                );
            } else if via.is_none() && crate::steam_new::is_studio(url) {
                // (The store answers with a search instead.)
                crate::warn!(
                    "Feed pipeline",
                    "Steam's store has no page at {}: open a game of the studio or the series there and take the address behind its name",
                    sanitize_url(url)
                );
            } else if asked {
                crate::warn!(
                    "Feed pipeline",
                    "{} says neither a list nor a price for search engines, so what stands after # finds nothing (Settings.HtmlLists reads a page by its layout)",
                    sanitize_url(url)
                );
            } else {
                crate::warn!("Feed pipeline", "No data from feed {}", sanitize_url(url));
            }
        }
        expert(
            "feed.empty",
            json!({ "url": url, "durationMs": started.elapsed().as_millis() as u64 }),
        );
        Ok((
            Outcome {
                empty,
                ..Default::default()
            },
            None,
        ))
    }
}

/// An `rsshub://` feed that cannot be fetched (no `Settings.RssHub`, no
/// route): said once per feed.
fn told_once(url: &str, problem: &str) {
    static TOLD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(Default::default);
    if TOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(url.to_string())
    {
        crate::warn!("Feed pipeline", "{}: {problem}", sanitize_url(url));
    }
}

/// A feed that answers through permanent redirects (301/308) costs a
/// request per hop on every check, and the old address may stop working:
/// say once per feed and address where it moved.
fn moved_permanently(url: &str, target: &str) {
    static TOLD: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(Default::default);
    if !TOLD
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(format!("{url} {target}"))
    {
        return;
    }
    crate::info!(
        "Feed pipeline",
        "{} has moved permanently to {}: put the new address in config.json (one request less per check)",
        sanitize_url(url),
        sanitize_url(target)
    );
    expert("feed.moved", json!({ "url": url, "movedTo": target }));
}

/// An address without the marks of one visitor. (The cache of intel.com gives
/// everybody a redirect with somebody's `_gl=1*6i9k6s*_ga*…`.)
fn without_visitor(address: &str) -> String {
    let Ok(mut url) = url::Url::parse(address) else {
        return address.to_string();
    };
    let is_mark = |key: &str| key.starts_with("utm_") || matches!(key, "_gl" | "_ga" | "gclid");
    let kept: Vec<&str> = url
        .query()
        .into_iter()
        .flat_map(|query| query.split('&'))
        .filter(|pair| !is_mark(pair.split('=').next().unwrap_or("")))
        .collect();
    let kept = kept.join("&");
    if url.query().is_some_and(|query| query != kept) {
        url.set_query(Some(kept.as_str()).filter(|kept| !kept.is_empty()));
    }
    url.into()
}

/// Unix seconds until which no api.github.com request is sent.
static GITHUB_BLOCKED_UNTIL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// The limit window (`x-ratelimit-reset`) last warned about.
static GITHUB_WARNED_RESET: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_a_feed_moved_without_somebodys_marks() {
        for (target, shown) in [
            (
                "https://www.intel.com/a/intel-arc-graphics-windows.html?_gl=1*6i9k6s*_ga*MTk0",
                "https://www.intel.com/a/intel-arc-graphics-windows.html",
            ),
            (
                "https://a.example/feed?id=5&utm_source=x&b=1%202",
                "https://a.example/feed?id=5&b=1%202",
            ),
            ("https://a.example/feed?x", "https://a.example/feed?x"),
            ("https://a.example/feed/", "https://a.example/feed/"),
        ] {
            assert_eq!(without_visitor(target), shown);
        }
    }

    /// Answers one request per body, in order, then stops.
    async fn serve(bodies: Vec<&'static str>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for body in bodies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = [0u8; 4096];
                let _ = socket.read(&mut request).await;
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        format!("http://{addr}/feed.xml")
    }

    #[tokio::test]
    async fn an_unchanged_body_replays_the_snapshot() {
        const ONE: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title><item><title>One</title><link>https://example.com/1</link></item></channel></rss>"#;
        const TWO: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title><item><title>Two</title><link>https://example.com/2</link></item></channel></rss>"#;
        let url = serve(vec![ONE, ONE, ONE, TWO]).await;
        let dir = std::env::temp_dir().join(format!("xfeeder-body-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = crate::config::Env::new();
        let config = crate::config::from_value(&json!({}), &env).unwrap();
        let off =
            crate::config::from_value(&json!({ "Settings": { "SkipUnchangedBody": false } }), &env)
                .unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let titles = |items: &[Value]| -> Vec<String> {
            items
                .iter()
                .map(|i| i["title"].as_str().unwrap_or_default().to_string())
                .collect()
        };
        let mut found = None;
        let (first, _) = pipeline
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        assert_eq!(titles(&first.items), ["One"]);
        // Mark the snapshot: a replay returns the mark, a parse does not.
        // Saved with the body's key, as `save` does; a snapshot saved
        // without one drops the key, and the next body is parsed.
        let mut marked = first.items.clone();
        marked[0]["title"] = json!("From the snapshot");
        state.set_feed_snapshot(&url, "", "", &marked, None, None);
        assert_ne!(state.saved_body(&url), Some(body_key(&config, &url, ONE)));
        state.set_feed_snapshot(
            &url,
            "",
            "",
            &marked,
            Some(body_key(&config, &url, ONE)),
            None,
        );
        let (second, _) = pipeline
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        assert_eq!(titles(&second.items), ["From the snapshot"]);
        // `"SkipUnchangedBody": false` parses the same body again.
        let parsing = Pipeline {
            config: &off,
            ..pipeline
        };
        let (third, _) = parsing
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        assert_eq!(titles(&third.items), ["One"]);
        // A changed body is parsed.
        let (fourth, _) = pipeline
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        assert_eq!(titles(&fourth.items), ["Two"]);
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A page fails: its saved entries come from the feed it led to, whose
    /// history knows them. Under the page's address they were all sent again.
    #[tokio::test]
    async fn saved_entries_of_a_page_belong_to_its_feed() {
        let gone = crate::http::tests::answers_not_found().await;
        let dir = std::env::temp_dir().join(format!("xfeeder-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let config = crate::config::from_value(&json!({}), &crate::config::Env::new()).unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let items = [json!({ "title": "One", "link": "https://example.com/1" })];
        let feed = FoundFeed {
            url: "https://example.com/feed.xml".into(),
            ..Default::default()
        };
        let dl = Download {
            ok: true,
            status: Some(200),
            ..Default::default()
        };
        pipeline
            .save(&gone, Some(&feed), &dl, items.to_vec())
            .await
            .unwrap();
        let failed = pipeline.fetch(&gone, None).await.unwrap();
        assert!(failed.failure.is_some());
        assert_eq!(
            (failed.items.len(), failed.source),
            (1, Some(feed.url.clone()))
        );
        // The address is a feed itself now: its entries are its own.
        pipeline
            .save(&gone, None, &dl, items.to_vec())
            .await
            .unwrap();
        assert_eq!(state.found_feed(&gone), None);
        assert!(state.feed_state(&gone).get("feed").is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_page_with_the_same_cards_is_not_read_again() {
        const PAGE: &str = r#"<!doctype html><html><head><title>News</title></head><body><ul>
            <li class="post"><a href="/notes/1"><h2>First</h2></a></li></ul></body></html>"#;
        // This one names a feed, which cannot be read (not a public address).
        const NAMES_A_FEED: &str = r#"<!doctype html><html><head><title>News</title>
            <link rel="alternate" type="application/rss+xml" href="/rss.xml"></head><body><ul>
            <li class="post"><a href="/notes/1"><h2>First</h2></a></li></ul></body></html>"#;
        for (page, kept) in [(PAGE, true), (NAMES_A_FEED, false)] {
            let url = serve(vec![page; 3]).await;
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-same-page-{kept}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let config = crate::config::from_value(
                &json!({ "Settings": { "HtmlLists": { url.clone(): { "itemSelector": "li.post" } } } }),
                &crate::config::Env::new(),
            )
            .unwrap();
            let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
            let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
            let pipeline = Pipeline {
                config: &config,
                state: &state,
                circuit: &circuit,
                base: &dir,
                cancel: &cancel,
                browser: None,
            };
            let first = pipeline.fetch(&url, None).await.unwrap();
            assert_eq!(first.items.len(), 1);
            assert_eq!(first.body.is_some(), kept);
            assert_eq!(state.saved_body(&url), first.body);
            // The same page: its saved entries, or none for a caller that is
            // done with them.
            let second = pipeline.fetch(&url, None).await.unwrap();
            assert_eq!((second.items.len(), second.settled), (1, false));
            let third = pipeline.fetch(&url, first.body).await.unwrap();
            assert_eq!(
                (third.items.len(), third.settled),
                (usize::from(!kept), kept)
            );
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    /// A page without a feed that says what it sells, and one that names a
    /// feed, with `#prices` behind its address.
    #[tokio::test]
    async fn a_page_of_a_shop_is_watched() {
        const FEED: &str = r#"<link rel="alternate" type="application/rss+xml" href="/rss.xml">"#;
        for (head, asked) in [("", ""), (FEED, "#prices")] {
            let page = |price: u32| -> &'static str {
                let data = json!({ "@type": "Product", "name": "Disk", "offers": { "price": price, "priceCurrency": "PLN" } });
                let page = format!(
                    "<!doctype html><html><head><title>Disk</title>{head}<script type=\"application/ld+json\">{data}</script></head><body></body></html>"
                );
                Box::leak(page.into_boxed_str())
            };
            let nothing = "<!doctype html><html><head><title>Closed</title><script type=\"application/ld+json\">{}</script></head><body></body></html>";
            let pages = vec![page(100), page(100), page(90), nothing, page(90)];
            let url = format!("{}{asked}", serve(pages).await);
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-shop-{}-{}",
                asked.len(),
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let config = crate::config::from_value(&json!({}), &crate::config::Env::new()).unwrap();
            let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
            let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
            let pipeline = Pipeline {
                config: &config,
                state: &state,
                circuit: &circuit,
                base: &dir,
                cancel: &cancel,
                browser: None,
            };
            let mut seen = Vec::new();
            for _ in 0..5 {
                let checked = pipeline.fetch(&url, None).await.unwrap();
                assert!(checked.failure.is_none());
                assert_eq!(checked.items.len(), 1);
                let entry = &checked.items[0];
                let text = |key: &str| crate::js::to_string_or_empty(&entry[key]);
                seen.push((text("title"), text("contentText"), text("identityKey")));
            }
            let titles: Vec<&str> = seen.iter().map(|(title, ..)| title.as_str()).collect();
            let (dear, cheap) = ("Disk: 100 zł", "Disk: 90 zł");
            assert_eq!(titles, [dear, dear, cheap, cheap, cheap]);
            assert_eq!(seen[2].1, "**Before:** 100 zł (−10%)");
            assert_eq!(seen[0].2, seen[1].2);
            assert_ne!(seen[1].2, seen[2].2);
            assert_eq!((&seen[2].2, &seen[3].2), (&seen[3].2, &seen[4].2));
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    /// A page that says nothing and has no feed: its links are its entries.
    #[tokio::test]
    async fn a_page_of_news_without_a_feed() {
        let page = |numbers: &[u32]| -> &'static str {
            let news = numbers.iter().map(|n| {
                format!("<li><h3><a href=\"/news/what-is-new-in-{n}\">What is new in version {n}.0</a></h3></li>")
            });
            let news = news.collect::<String>();
            let page = format!(
                "<!doctype html><html><head><title>News</title></head><body><ul>{news}</ul></body></html>"
            );
            Box::leak(page.into_boxed_str())
        };
        let on = json!({});
        let off = json!({ "Settings": { "PageLists": false } });
        for (settings, path, counts) in [
            (&on, "", [4, 5, 5]),
            (&off, "", [0, 0, 0]),
            // A feed that is gone, and the page of its site in its place.
            (&on, "/feed.xml", [0, 0, 0]),
        ] {
            let pages = vec![
                page(&[4, 3, 2, 1]),
                page(&[5, 4, 3, 2]),
                page(&[5, 4, 3, 2]),
            ];
            let url = serve(pages).await;
            let url = match path {
                "" => url.replace("/feed.xml", "/news"),
                _ => url,
            };
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-links-{}-{}-{}",
                counts[0],
                path.len(),
                std::process::id()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            let config = crate::config::from_value(settings, &crate::config::Env::new()).unwrap();
            let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
            let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
            let pipeline = Pipeline {
                config: &config,
                state: &state,
                circuit: &circuit,
                base: &dir,
                cancel: &cancel,
                browser: None,
            };
            for count in counts {
                let checked = pipeline.fetch(&url, None).await.unwrap();
                assert_eq!(checked.items.len(), count, "{url}");
                if count == 5 {
                    let newest = &checked.items[0];
                    assert_eq!(newest["title"], "What is new in version 5.0");
                    assert!(newest["isoDate"].is_string() && !crate::moved::is_old(newest));
                    assert_eq!(checked.items[4]["title"], "What is new in version 1.0");
                }
            }
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    /// A page that names a feed is read itself when that is asked for. The
    /// feed is not even tried, so the page is skipped while it stays the same.
    #[tokio::test]
    async fn the_page_itself_is_asked_for() {
        const PAGE: &str = r#"<!doctype html><html><head><title>News</title>
            <link rel="alternate" type="application/rss+xml" href="/rss.xml"></head><body><ul>
            <li><h3><a href="/news/what-is-new-in-1">What is new in version 1.0</a></h3></li>
            <li><h3><a href="/news/what-is-new-in-2">What is new in version 2.0</a></h3></li>
            <li><h3><a href="/news/what-is-new-in-3">What is new in version 3.0</a></h3></li>
            <li><h3><a href="/news/what-is-new-in-4">What is new in version 4.0</a></h3></li>
            </ul></body></html>"#;
        for (asked, settled) in [("", false), ("#links", true)] {
            let url = serve(vec![PAGE, PAGE, PAGE]).await;
            let url = url.replace("/feed.xml", &format!("/news{asked}"));
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-itself-{settled}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let config = crate::config::from_value(&json!({}), &crate::config::Env::new()).unwrap();
            let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
            let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
            let pipeline = Pipeline {
                config: &config,
                state: &state,
                circuit: &circuit,
                base: &dir,
                cancel: &cancel,
                browser: None,
            };
            let first = pipeline.fetch(&url, None).await.unwrap();
            let second = pipeline.fetch(&url, first.body).await.unwrap();
            assert_eq!((first.items.len(), second.settled), (4, settled), "{url}");
            std::fs::remove_dir_all(&dir).ok();
        }
    }

    #[tokio::test]
    async fn html_lists_read_a_page_as_cards() {
        const PAGE: &str = r#"<!doctype html><html><body><ul>
            <li class="post"><a href="/notes/2"><h2>Second</h2></a><time datetime="2026-12-02">2 Dec</time></li>
            <li class="post"><a href="/notes/1"><h2>First</h2></a><time datetime="2026-12-01">1 Dec</time></li>
            </ul></body></html>"#;
        let url = serve(vec![PAGE, PAGE]).await;
        let dir = std::env::temp_dir().join(format!("xfeeder-lists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = crate::config::Env::new();
        let config = crate::config::from_value(
            &json!({ "Settings": { "HtmlLists": { url.clone(): { "itemSelector": "li.post" } } } }),
            &env,
        )
        .unwrap();
        let other = crate::config::from_value(&json!({}), &env).unwrap();
        let state = StateStore::open(&dir.join("cache.json"), false).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let mut found = None;
        let (listed, _) = pipeline
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        let items = crate::parsers::finish(&url, listed.items);
        let links: Vec<&str> = items.iter().map(|i| i["link"].as_str().unwrap()).collect();
        let base = url.trim_end_matches("/feed.xml");
        assert_eq!(
            links,
            [format!("{base}/notes/2"), format!("{base}/notes/1")]
        );
        assert_eq!(items[1]["isoDate"], "2026-12-01T00:00:00.000Z");
        // Without the setting the page is not a list (no HtmlFallback: nothing).
        let plain = Pipeline {
            config: &other,
            ..pipeline
        };
        let (unlisted, _) = plain
            .fetch_core(&url, false, None, &mut found, true)
            .await
            .unwrap();
        assert!(unlisted.items.is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A list without entries is an answer: the first entry after it is new.
    #[tokio::test]
    async fn json_lists_read_an_api_by_its_names() {
        let two = r#"{"results":[{"id":2,"called":"Second","where":"/n/2"},{"id":1,"called":"First","where":"/n/1"}]}"#;
        let url = serve(vec![r#"{"results":[]}"#, two, r#"{"message":"gone"}"#]).await;
        let dir = std::env::temp_dir().join(format!("xfeeder-json-lists-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let how = json!({ "items": "results", "title": "called", "link": "where", "id": "id" });
        let config = crate::config::from_value(
            &json!({ "Settings": { "JsonLists": { url.clone(): how } } }),
            &crate::config::Env::new(),
        )
        .unwrap();
        let state = StateStore::open(&dir.join("cache.json"), false).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let mut found = None;
        let mut answers = Vec::new();
        for _ in 0..3 {
            let (outcome, _) = pipeline
                .fetch_core(&url, false, None, &mut found, true)
                .await
                .unwrap();
            let items = crate::parsers::finish(&url, outcome.items);
            answers.push((items, outcome.empty));
        }
        assert!(answers[0].0.is_empty() && answers[0].1);
        let base = url.trim_end_matches("/feed.xml");
        assert_eq!(answers[1].0[0]["title"], "Second");
        assert_eq!(answers[1].0[0]["link"], format!("{base}/n/2"));
        assert_eq!(answers[1].0[0]["identityKey"], format!("{url}#2"));
        assert_eq!((answers[1].0.len(), answers[1].1), (2, false));
        // No list: not an empty one.
        assert!(answers[2].0.is_empty() && !answers[2].1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_request_profile_sets_the_user_agent_and_accept() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        const FEED: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title><item><title>One</title><link>https://example.com/1</link></item></channel></rss>"#;
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0u8; 8192];
                let n = socket.read(&mut request).await.unwrap_or(0);
                log.lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&request[..n]).to_ascii_lowercase());
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/rss+xml\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{FEED}",
                    FEED.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let profiled = format!("http://{addr}/osu/changelog");
        let plain = format!("http://{addr}/other.xml");
        let dir = std::env::temp_dir().join(format!("xfeeder-profile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = crate::config::Env::new();
        let config = crate::config::from_value(
            &json!({ "Settings": { "RequestHeaders": { format!("http://{addr}/osu/"):
                { "User-Agent": "XFeeder-Test/1.0", "Accept": "application/json" } } } }),
            &env,
        )
        .unwrap();
        let state = StateStore::open(&dir.join("cache.json"), false).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let mut found = None;
        pipeline
            .fetch_core(&profiled, false, None, &mut found, true)
            .await
            .unwrap();
        pipeline
            .fetch_core(&plain, false, None, &mut found, true)
            .await
            .unwrap();
        let seen = seen.lock().unwrap().clone();
        assert_eq!(seen.len(), 2);
        assert!(
            seen[0].contains("user-agent: xfeeder-test/1.0"),
            "{}",
            seen[0]
        );
        assert!(
            seen[0].contains("accept: application/json\r\n"),
            "{}",
            seen[0]
        );
        // Another URL keeps the defaults.
        assert!(seen[1].contains("user-agent: mozilla/5.0"), "{}", seen[1]);
        assert!(
            seen[1].contains("accept: application/rss+xml"),
            "{}",
            seen[1]
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn an_rsshub_route_is_read_from_the_instance_and_kept_under_its_name() {
        const ONE: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title><item><title>One</title><link>https://example.com/1</link></item></channel></rss>"#;
        let served = serve(vec![ONE]).await;
        let instance = served.trim_end_matches("/feed.xml").to_string();
        let dir = std::env::temp_dir().join(format!("xfeeder-rsshub-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = crate::config::Env::new();
        let config =
            crate::config::from_value(&json!({ "Settings": { "RssHub": instance } }), &env)
                .unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        let pipeline = Pipeline {
            config: &config,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let feed = "rsshub://feed.xml";
        let outcome = pipeline.fetch(feed, None).await.unwrap();
        assert_eq!(outcome.items.len(), 1);
        assert_eq!(outcome.items[0]["title"], "One");
        assert_eq!(state.feed_items(feed).len(), 1, "saved under rsshub://");
        // No instance: a failure that says why, nothing fetched.
        let none = crate::config::from_value(&json!({}), &env).unwrap();
        let without = Pipeline {
            config: &none,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let outcome = without
            .fetch("rsshub://github/trending", None)
            .await
            .unwrap();
        assert!(outcome.failure.unwrap().contains("Settings.RssHub"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn a_host_that_answers_again_ends_the_pauses_of_its_feeds() {
        let dir = std::env::temp_dir().join(format!("xfeeder-host-wake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let root = json!({});
        let feed = |n: u32| format!("https://www.youtube.com/feeds/videos.xml?channel_id={n}");
        let elsewhere = "https://other.example/feed".to_string();
        let gone = feed(9);
        for url in [&feed(1), &feed(2), &feed(3), &elsewhere, &gone] {
            for _ in 0..3 {
                Circuit::failed(&state, url, "HTTP 404", None, false, &root);
            }
        }
        // This one has been gone for a month.
        let old = Health {
            failing_since: now_ms() - 30 * 86_400_000,
            ..health_of(&state.feed_state(&gone))
        };
        Circuit::store(&state, &gone, old);
        let paused = |url: &str| health_of(&state.feed_state(url)).next_retry_at > now_ms();
        assert!(paused(&feed(1)) && paused(&feed(2)) && paused(&elsewhere) && paused(&gone));
        // The old way: only the feed itself.
        Circuit::succeeded(&state, &feed(3), false);
        assert!(!paused(&feed(3)) && paused(&feed(2)));
        Circuit::succeeded(&state, &feed(1), true);
        assert!(!paused(&feed(1)) && !paused(&feed(2)));
        assert!(paused(&elsewhere) && paused(&gone));
        // Its failures stay counted: one more and it pauses again.
        assert_eq!(
            health_of(&state.feed_state(&feed(2))).consecutive_failures,
            3
        );
        Circuit::failed(&state, &feed(2), "HTTP 404", None, false, &root);
        assert!(paused(&feed(2)));
        assert_eq!(health_of(&state.feed_state(&feed(1))).failing_since, 0);
        assert!(!quick_recovery(
            &json!({ "Settings": { "QuickRecovery": false } })
        ));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_feed_failing_too_often_is_disabled_until_enabled() {
        const ONE: &str = r#"<?xml version="1.0"?><rss version="2.0"><channel><title>T</title><item><title>One</title><link>https://example.com/1</link></item></channel></rss>"#;
        let url = serve(vec![ONE]).await;
        let dir = std::env::temp_dir().join(format!("xfeeder-disable-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let env = crate::config::Env::new();
        let on =
            crate::config::from_value(&json!({ "Settings": { "DisableAfterFailures": 3 } }), &env)
                .unwrap();
        let off = crate::config::from_value(&json!({}), &env).unwrap();
        assert_eq!(disable_after(&on.root), Some(3));
        assert_eq!(disable_after(&off.root), None);
        assert_eq!(
            disable_after(&json!({ "Settings": { "DisableAfterFailures": 0 } })),
            None
        );
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let (circuit, cancel) = (Circuit::new(), CancellationToken::new());
        for _ in 0..2 {
            Circuit::failed(&state, &url, "HTTP 500", None, false, &on.root);
        }
        assert_eq!(health_of(&state.feed_state(&url)).disabled_at, 0);
        Circuit::failed(&state, &url, "HTTP 500", None, false, &on.root);
        let health = health_of(&state.feed_state(&url));
        assert!(health.disabled_at > 0);
        assert!(health.next_retry_at > 0, "the backoff still runs");
        // Disabled while the setting is on: not fetched, even with the pause
        // over.
        Circuit::store(
            &state,
            &url,
            Health {
                next_retry_at: 0,
                ..health
            },
        );
        let pipeline = Pipeline {
            config: &on,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let outcome = pipeline.fetch(&url, None).await.unwrap();
        assert!(outcome.items.is_empty() && outcome.failure.is_none());
        assert_eq!(health_of(&state.feed_state(&url)).consecutive_failures, 3);
        // Enabled from the dashboard: fetched again, and a success clears
        // the rest.
        assert!(Circuit::enable(&state, &url));
        assert!(!Circuit::enable(&state, &url));
        let health = health_of(&state.feed_state(&url));
        assert_eq!(
            (
                health.disabled_at,
                health.consecutive_failures,
                health.next_retry_at
            ),
            (0, 0, 0)
        );
        // Without the setting a mark left behind is ignored (the old way).
        Circuit::store(
            &state,
            &url,
            Health {
                disabled_at: 1,
                consecutive_failures: 1,
                ..health
            },
        );
        let plain = Pipeline {
            config: &off,
            state: &state,
            circuit: &circuit,
            base: &dir,
            cancel: &cancel,
            browser: None,
        };
        let outcome = plain.fetch(&url, None).await.unwrap();
        assert_eq!(outcome.items.len(), 1);
        let health = health_of(&state.feed_state(&url));
        assert_eq!((health.disabled_at, health.consecutive_failures), (0, 0));
        // Never disabled without the setting.
        for _ in 0..5 {
            Circuit::failed(&state, &url, "HTTP 500", None, false, &off.root);
        }
        assert_eq!(health_of(&state.feed_state(&url)).disabled_at, 0);
        // Paused; and paused by a clock that was an hour ahead.
        let now = now_ms();
        for (failed, items) in [(now - 1_000, 0), (now + 3_600_000, 1)] {
            let health = Health {
                consecutive_failures: 5,
                last_failure_at: failed,
                next_retry_at: failed + 1_800_000,
                ..Default::default()
            };
            Circuit::store(&state, &url, health);
            let outcome = plain.fetch(&url, None).await.unwrap();
            assert_eq!(outcome.items.len(), items);
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn backoff_schedule() {
        assert_eq!(poll_delay_ms(2), 0);
        assert_eq!(poll_delay_ms(3), BASE_DELAY_MS);
        assert_eq!(poll_delay_ms(4), BASE_DELAY_MS * 2);
        assert_eq!(poll_delay_ms(40), MAX_DELAY_MS);
        // A channel checked every 30 minutes, a feed down for `outage`
        // minutes: how long after that it is fetched, and in how many tries.
        let after = |outage: u64, quick: bool| {
            let (mut now, mut streak, mut retry_at, mut tries) = (0, 0, 0, 0);
            loop {
                if now >= retry_at {
                    tries += 1;
                    if now >= outage {
                        return (now - outage, tries);
                    }
                    streak += 1;
                    let delay = if quick {
                        quick_delay_ms(streak, now * 60_000)
                    } else {
                        poll_delay_ms(streak)
                    };
                    retry_at = now + delay / 60_000;
                }
                now += 30;
            }
        };
        assert_eq!(after(45, false), (15, 3));
        assert_eq!(after(45, true), (15, 3));
        // 5 h 10 min and 8 h 10 min.
        assert_eq!(after(310, false), (170, 9));
        assert_eq!(after(310, true), (50, 9));
        assert_eq!(after(490, false), (320, 10));
        assert_eq!(after(490, true), (80, 11));
        // A feed gone for good costs a few more requests on the first day,
        // then as many as before.
        assert_eq!(quick_delay_ms(40, 24 * 3_600_000), MAX_DELAY_MS);
        assert!(after(3 * 1440, true).1 <= after(3 * 1440, false).1 + 8);
    }
}
