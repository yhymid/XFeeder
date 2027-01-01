//! Managed HTTP: one shared reqwest client, bounded GET retries, setup/idle
//! timeouts, response size cap, optional bandwidth shaping, concurrency
//! limits, `public-only` SSRF policy and cooperative cancellation.

use std::net::{IpAddr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderName, HeaderValue};
use serde_json::{Map, Value};
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

use crate::config::NetworkConfig;
use crate::diag::{expert, sanitize_text, sanitize_url};

pub const UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/120.0.0.0 Safari/537.36";
/// XFeeder's own name, for sites that refuse the browser's ([`OwnName`]).
pub const OWN_UA: &str = concat!(
    "XFeeder/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/yhymid/XFeeder)"
);
pub const ACCEPT_AUTO: &str =
    "application/rss+xml,application/atom+xml,application/xml,application/json;q=0.9,*/*;q=0.8";
const RETRYABLE: [u16; 7] = [408, 425, 429, 500, 502, 503, 504];

/// Headers `Settings.RequestHeaders` may set: what a public read needs (a
/// site that wants a feed reader's or a bot's User-Agent, JSON instead of
/// HTML), never cookies or credentials.
const PROFILE_HEADERS: [&str; 3] = ["user-agent", "accept", "accept-language"];

/// `Settings.HonestUserAgent` (on unless `false`): a site that refuses the
/// browser's name [`UA`] is asked once more under XFeeder's own, [`OWN_UA`],
/// and gets that name from then on when it answers. Some sites see that this
/// is no Chrome, or find the version too old, and still let feed readers in:
/// of 290 sites on 23.12.2026 eleven answered only the own name (Bleeping
/// Computer, Schneier, OMG! Ubuntu and every other blog on WordPress.com, the
/// osu! changelog) and one only the browser's (AMD's driver pages).
static OWN_NAME_ON: AtomicBool = AtomicBool::new(true);

pub fn set_own_name(root: &Value) {
    let on =
        crate::js::get(crate::js::get(root, "Settings"), "HonestUserAgent") != &Value::Bool(false);
    OWN_NAME_ON.store(on, Ordering::Relaxed);
}

/// What sites (`host:port`) said to XFeeder's own name, once they had
/// refused the browser's.
#[derive(Clone, Copy)]
enum OwnName {
    /// It answered: used at once.
    Answers,
    /// It refused that too: not tried again for a day.
    Refuses(Instant),
}

static OWN_NAMES: Mutex<std::collections::BTreeMap<String, OwnName>> =
    Mutex::new(std::collections::BTreeMap::new());
const OWN_NAME_AGAIN: Duration = Duration::from_secs(24 * 60 * 60);

fn site(url: &url::Url) -> String {
    format!(
        "{}:{}",
        url.host_str().unwrap_or(""),
        url.port_or_known_default().unwrap_or(0)
    )
}

/// Sites that failed through all attempts of so many requests in a row: they
/// are down, do not answer, or refuse everybody for a while (YouTube's feeds
/// early on 25 and 26 December 2026: HTTP 503 for 1,665 of 1,998
/// requests). With fifty feeds of one such site a check took the time of
/// 150 requests and of the waits between them.
static IN_TROUBLE: Mutex<std::collections::BTreeMap<String, u32>> =
    Mutex::new(std::collections::BTreeMap::new());
/// From here on each request to them gets one attempt, until one is answered.
const TROUBLE: u32 = 2;
static ONE_ATTEMPT_ON: AtomicBool = AtomicBool::new(true);

/// `Settings.OvertakeSlow`: `false` = three attempts always, as before.
pub fn set_one_attempt(root: &Value) {
    let on =
        crate::js::get(crate::js::get(root, "Settings"), "OvertakeSlow") != &Value::Bool(false);
    ONE_ATTEMPT_ON.store(on, Ordering::Relaxed);
}

fn attempts(site: &str) -> u32 {
    let failed = IN_TROUBLE.lock().expect("lock").get(site).copied();
    match failed {
        Some(TROUBLE..) if ONE_ATTEMPT_ON.load(Ordering::Relaxed) => 1,
        _ => 3,
    }
}

/// How a request to a site ended, after its last attempt.
fn note_end(site: &str, result: &Result<Response, HttpError>) {
    let failed = match result {
        Ok(_) | Err(HttpError::TooLarge(_)) => false,
        Err(HttpError::Status(said)) => matches!(said.status, 500 | 502..=504),
        Err(HttpError::Timeout(_) | HttpError::Network { .. }) => true,
        // It was not asked.
        Err(_) => return,
    };
    let mut sites = IN_TROUBLE.lock().expect("lock");
    if !failed {
        sites.remove(site);
        return;
    }
    if sites.len() >= 2_000 {
        sites.clear();
    }
    let times = sites.entry(site.to_string()).or_default();
    *times = times.saturating_add(1);
}

/// Statuses that may be about who asks: 403, 405 (the captcha of Amazon's
/// firewall), 406 (ModSecurity), 418 and 520 (Cloudflare: the server hung
/// up). Not 429: a limit is kept under any name.
fn refuses_the_name(error: &HttpError) -> bool {
    matches!(error.status(), Some(403 | 405 | 406 | 418 | 520))
}

/// The request profile of a URL: `Settings.RequestHeaders` maps a URL prefix
/// to headers, e.g. `{ "https://osu.ppy.sh/home/changelog": { "Accept":
/// "application/json" } }`. The longest matching prefix wins; names other
/// than User-Agent, Accept and Accept-Language, and values that are empty,
/// longer than 512 characters or hold a line break, are left out (and
/// reported by [`profile_problems`]). Lower-cased names.
pub fn profile_headers(root: &Value, url: &str) -> Vec<(String, String)> {
    let Some(profiles) = root
        .get("Settings")
        .and_then(|s| s.get("RequestHeaders"))
        .and_then(Value::as_object)
    else {
        return Vec::new();
    };
    let Some((_, headers)) = profiles
        .iter()
        .filter(|(prefix, _)| !prefix.is_empty() && url.starts_with(prefix.as_str()))
        .max_by_key(|(prefix, _)| prefix.len())
    else {
        return Vec::new();
    };
    headers
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(name, value)| {
            let name = name.trim().to_ascii_lowercase();
            let value = value.as_str()?.trim();
            (PROFILE_HEADERS.contains(&name.as_str()) && profile_value_ok(value))
                .then(|| (name, value.to_string()))
        })
        .collect()
}

fn profile_value_ok(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512 && !value.contains(['\r', '\n', '\0'])
}

/// Config warnings for `Settings.RequestHeaders` (names only: a value is
/// never echoed).
pub fn profile_problems(root: &Value) -> Vec<String> {
    let Some(raw) = root.get("Settings").and_then(|s| s.get("RequestHeaders")) else {
        return Vec::new();
    };
    let Some(profiles) = raw.as_object() else {
        return vec!["Settings.RequestHeaders must be an object of URL prefixes.".into()];
    };
    let mut problems = Vec::new();
    for (prefix, headers) in profiles {
        let label = sanitize_url(prefix);
        if !(prefix.starts_with("https://") || prefix.starts_with("http://")) {
            problems.push(format!(
                "Settings.RequestHeaders: \"{label}\" is not an http(s) URL prefix."
            ));
        }
        let Some(headers) = headers.as_object() else {
            problems.push(format!(
                "Settings.RequestHeaders[\"{label}\"] must be an object of headers."
            ));
            continue;
        };
        for (name, value) in headers {
            let lower = name.trim().to_ascii_lowercase();
            if !PROFILE_HEADERS.contains(&lower.as_str()) {
                problems.push(format!(
                    "Settings.RequestHeaders[\"{label}\"]: \"{}\" is ignored (only User-Agent, Accept and Accept-Language).",
                    sanitize_text(name)
                ));
            } else if !value.as_str().is_some_and(|v| profile_value_ok(v.trim())) {
                problems.push(format!(
                    "Settings.RequestHeaders[\"{label}\"]: {name} must be a text of 1-512 characters on one line."
                ));
            }
        }
    }
    problems
}

#[derive(Clone, Debug)]
pub struct Response {
    pub status: u16,
    /// Lower-cased header names.
    pub headers: Map<String, Value>,
    pub body: String,
    /// Where the request ended, when it was redirected. (Boxed, so that
    /// `HttpError::Status(Response)` stays small.)
    pub redirect: Option<Box<Redirect>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Redirect {
    pub to: String,
    /// Every redirect on the way was permanent (301 or 308): the address to
    /// use instead of the one asked for.
    pub permanent: bool,
}

impl Response {
    /// The address of the page itself, which its relative links start from:
    /// the one `asked` for, or where that led.
    pub fn address<'a>(&'a self, asked: &'a str) -> &'a str {
        self.redirect.as_ref().map_or(asked, |r| &r.to)
    }

    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(Value::as_str)
    }
}

#[derive(Clone, Debug)]
pub enum HttpError {
    Status(Response),
    Timeout(String),
    Network {
        code: &'static str,
        message: String,
    },
    /// A post that may have arrived, but no answer came back.
    Unanswered(String),
    Cancelled,
    Blocked(String),
    InvalidUrl(String),
    UnsupportedProtocol(String),
    TooLarge(u64),
}

impl HttpError {
    pub fn status(&self) -> Option<u16> {
        match self {
            Self::Status(r) => Some(r.status),
            _ => None,
        }
    }
    pub fn response(&self) -> Option<&Response> {
        match self {
            Self::Status(r) => Some(r),
            _ => None,
        }
    }
    pub fn code(&self) -> &'static str {
        match self {
            Self::Status(_) => "ERR_BAD_RESPONSE",
            Self::Timeout(_) => "ECONNABORTED",
            Self::Network { code, .. } => code,
            Self::Unanswered(_) => "NO_ANSWER",
            Self::Cancelled => "ERR_CANCELED",
            Self::Blocked(_) => "OUTBOUND_TARGET_BLOCKED",
            Self::InvalidUrl(_) => "INVALID_URL",
            Self::UnsupportedProtocol(_) => "UNSUPPORTED_PROTOCOL",
            Self::TooLarge(_) => "ERR_RESPONSE_TOO_LARGE",
        }
    }
    fn retryable(&self) -> bool {
        match self {
            Self::Status(r) => RETRYABLE.contains(&r.status),
            Self::Timeout(_) => true,
            Self::Network { code, .. } => code != &"ENOTFOUND",
            _ => false,
        }
    }
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Status(r) => write!(f, "Request failed with status code {}", r.status),
            Self::Timeout(m)
            | Self::Unanswered(m)
            | Self::Blocked(m)
            | Self::InvalidUrl(m)
            | Self::UnsupportedProtocol(m) => f.write_str(m),
            Self::Network { message, .. } => f.write_str(message),
            Self::Cancelled => f.write_str("Request cancelled"),
            Self::TooLarge(max) => write!(f, "Response exceeded maxResponseBytes ({max})"),
        }
    }
}

// ------------------------------------------------------- public scope --

tokio::task_local! {
    static FORCED_PUBLIC: bool;
    static GUESSING: ();
    /// The redirects of the request being sent: (status, next address).
    static REDIRECTS: std::cell::RefCell<Vec<(u16, String)>>;
}

fn note_redirect(attempt: &reqwest::redirect::Attempt) {
    let _ = REDIRECTS.try_with(|chain| {
        chain
            .borrow_mut()
            .push((attempt.status().as_u16(), attempt.url().to_string()));
    });
}

/// The end of a redirect chain.
fn end_of(mut chain: Vec<(u16, String)>) -> Option<Box<Redirect>> {
    let permanent = chain.iter().all(|(status, _)| matches!(status, 301 | 308));
    let (_, to) = chain.pop()?;
    Some(Box::new(Redirect { to, permanent }))
}

/// Runs `future` with every request limited to public addresses, whatever
/// `outboundPolicy` says: the URL, every redirect and every DNS answer must
/// be public. For URLs that come from feed content rather than the config
/// (a feed a page advertises, images): a hostile page could otherwise make
/// the bot read internal services and post them (feed review F10, P0/P1).
/// Such requests go out directly, to the very address that was checked, also
/// with a `Proxy`, unless `Proxy.Content` sends them through it.
pub async fn public<F: std::future::Future>(future: F) -> F::Output {
    FORCED_PUBLIC.scope(true, future).await
}

/// Inside `public(…)`.
pub fn forced_public() -> bool {
    FORCED_PUBLIC.try_with(|v| *v).unwrap_or(false)
}

/// Runs `future`, which asks for addresses that may well not exist
/// (`find_feed`): a failure is not worth a warning.
pub async fn guess<F: std::future::Future>(future: F) -> F::Output {
    GUESSING.scope((), future).await
}

/// Inside `guess(…)`.
pub fn guessing() -> bool {
    GUESSING.try_with(|()| ()).is_ok()
}

/// Redirects only to public addresses, at most 10 (a custom policy does not
/// stop loops by itself).
fn public_redirects() -> reqwest::redirect::Policy {
    reqwest::redirect::Policy::custom(|attempt| {
        note_redirect(&attempt);
        if attempt.previous().len() >= 10 {
            attempt.error("too many redirects")
        } else if validate_public_url(attempt.url()).is_err() {
            attempt.error("redirect to a non-public address")
        } else {
            attempt.follow()
        }
    })
}

/// The way a request leaves this machine.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    /// As the config says: through the proxy, if there is one.
    Open,
    /// Directly, to public addresses only.
    Public,
    /// An address from feed content through the proxy (`Proxy.Content`). The
    /// proxy looks the name up by itself, so it is looked up here first, and
    /// each redirect is checked before it is followed ([`ask_checked`]).
    Checked,
}

// ------------------------------------------------------------ net state --

pub struct Net {
    config: Mutex<NetworkConfig>,
    signature: Mutex<String>,
    proxy: Mutex<Option<String>>,
    /// `Proxy.Content`.
    proxy_content: AtomicBool,
    client: Mutex<Option<(String, reqwest::Client)>>,
    public_client: Mutex<Option<(String, reqwest::Client)>>,
    content_client: Mutex<Option<(String, reqwest::Client)>>,
    http_gate: Mutex<Option<Arc<Semaphore>>>,
    scrapling_gate: Mutex<Option<Arc<Semaphore>>>,
    shutdown: CancellationToken,
    bucket: tokio::sync::Mutex<(f64, Instant)>,
    pub downloaded: AtomicU64,
    pub uploaded: AtomicU64,
    pub active_http: AtomicU64,
    pub waiting_http: AtomicU64,
    pub active_scrapling: AtomicU64,
    pub waiting_scrapling: AtomicU64,
    window: Mutex<[(u64, u64, u64); 5]>,
    started: Instant,
}

pub fn net() -> &'static Net {
    static NET: OnceLock<Net> = OnceLock::new();
    NET.get_or_init(Net::new)
}

impl Net {
    fn new() -> Self {
        Self {
            config: Mutex::new(NetworkConfig::default()),
            signature: Mutex::new(String::new()),
            proxy: Mutex::new(None),
            proxy_content: AtomicBool::new(false),
            client: Mutex::new(None),
            public_client: Mutex::new(None),
            content_client: Mutex::new(None),
            http_gate: Mutex::new(None),
            scrapling_gate: Mutex::new(None),
            shutdown: CancellationToken::new(),
            bucket: tokio::sync::Mutex::new((0.0, Instant::now())),
            downloaded: AtomicU64::new(0),
            uploaded: AtomicU64::new(0),
            active_http: AtomicU64::new(0),
            waiting_http: AtomicU64::new(0),
            active_scrapling: AtomicU64::new(0),
            waiting_scrapling: AtomicU64::new(0),
            window: Mutex::new([(u64::MAX, 0, 0); 5]),
            started: Instant::now(),
        }
    }
}

/// Servers whose TLS session is kept for the next check. rustls keeps 32 and
/// drops the oldest first: with feeds on more servers than that no session
/// was there any more when its server was asked again, and every check
/// verified every certificate anew.
const TLS_SERVERS: usize = 256;

/// The TLS setup reqwest makes for itself (the system's root certificates,
/// HTTP/2 and 1.1) with room for more sessions, shared by both clients.
fn tls() -> Option<rustls::ClientConfig> {
    static TLS: OnceLock<Option<rustls::ClientConfig>> = OnceLock::new();
    TLS.get_or_init(|| {
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let verifier = rustls_platform_verifier::Verifier::new(provider.clone()).ok()?;
        let mut tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .ok()?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_no_client_auth();
        tls.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
        // rustls counts eight sessions a server.
        tls.resumption = rustls::client::Resumption::in_memory_sessions(TLS_SERVERS * 8);
        Some(tls)
    })
    .clone()
}

fn gate(limit: Option<u64>) -> Option<Arc<Semaphore>> {
    limit.map(|n| Arc::new(Semaphore::new(n as usize)))
}

impl Net {
    pub fn configure(&self, config: &NetworkConfig, proxy: Option<String>, content: bool) {
        self.proxy_content.store(content, Ordering::Relaxed);
        let signature = serde_json::to_string(config).unwrap_or_default();
        {
            let mut current = self.signature.lock().expect("lock");
            if *current != signature {
                *current = signature;
                *self.http_gate.lock().expect("lock") = gate(config.http_concurrency());
                *self.scrapling_gate.lock().expect("lock") = gate(config.scrapling_concurrency());
                *self.config.lock().expect("lock") = config.clone();
            }
        }
        let mut current_proxy = self.proxy.lock().expect("lock");
        if *current_proxy != proxy {
            match &proxy {
                Some(url) => crate::info!("HTTP", "Proxy enabled: {}", sanitize_url(url)),
                None if current_proxy.is_some() => crate::info!("HTTP", "Proxy disabled."),
                None => {}
            }
            *current_proxy = proxy;
        }
    }

    pub fn config(&self) -> NetworkConfig {
        self.config.lock().expect("lock").clone()
    }

    fn way(&self) -> Way {
        if self.config().public_only() {
            Way::Public
        } else if !forced_public() {
            Way::Open
        } else if self.proxy_content.load(Ordering::Relaxed)
            && self.proxy.lock().expect("lock").is_some()
        {
            Way::Checked
        } else {
            Way::Public
        }
    }

    pub fn begin_shutdown(&self) {
        self.shutdown.cancel();
    }

    /// The client for this request, and the way it is made for.
    fn client(&self) -> Result<(reqwest::Client, Way), HttpError> {
        let way = self.way();
        let client = match self.client_with(tls(), way) {
            // Not a setup this reqwest takes: its own, with fewer sessions.
            Err(HttpError::Network {
                code: "ERR_CLIENT", ..
            }) => self.client_with(None, way)?,
            result => result?,
        };
        Ok((client, way))
    }

    fn client_with(
        &self,
        tls: Option<rustls::ClientConfig>,
        way: Way,
    ) -> Result<reqwest::Client, HttpError> {
        let config = self.config();
        let proxy = match way {
            Way::Public => None,
            Way::Open | Way::Checked => self.proxy.lock().expect("lock").clone(),
        };
        let key = format!("{proxy:?}|{}", config.setup_timeout_ms);
        let mut cache = match way {
            Way::Open => &self.client,
            Way::Public => &self.public_client,
            Way::Checked => &self.content_client,
        }
        .lock()
        .expect("lock");
        if let Some((cached, client)) = cache.as_ref()
            && *cached == key
        {
            return Ok(client.clone());
        }
        let client = self
            .builder(tls, way)?
            .build()
            .map_err(|e| HttpError::Network {
                code: "ERR_CLIENT",
                message: e.to_string(),
            })?;
        *cache = Some((key, client.clone()));
        Ok(client)
    }

    fn builder(
        &self,
        tls: Option<rustls::ClientConfig>,
        way: Way,
    ) -> Result<reqwest::ClientBuilder, HttpError> {
        let config = self.config();
        let mut builder = reqwest::Client::builder()
            .user_agent(UA)
            .redirect(match way {
                Way::Public => public_redirects(),
                Way::Checked => reqwest::redirect::Policy::none(),
                // `Policy::limited(21)`, noting each redirect.
                Way::Open => reqwest::redirect::Policy::custom(|attempt| {
                    note_redirect(&attempt);
                    if attempt.previous().len() > 21 {
                        attempt.error("too many redirects")
                    } else {
                        attempt.follow()
                    }
                }),
            })
            .pool_idle_timeout(Duration::from_secs(30));
        // The silence allowed in a download (`idleTimeoutMs`) is kept in
        // `read_body`: as a client setting it would also end the wait for
        // the answer to a post.
        if let Some(tls) = tls {
            builder = builder.tls_backend_preconfigured(tls);
        }
        if config.setup_timeout_ms > 0 {
            builder = builder.connect_timeout(Duration::from_millis(config.setup_timeout_ms));
        }
        if way == Way::Public {
            builder = builder.no_proxy().dns_resolver(Arc::new(PublicResolver));
        } else if let Some(url) = &*self.proxy.lock().expect("lock") {
            let proxy = reqwest::Proxy::all(url)
                .map_err(|e| HttpError::Network {
                    code: "ERR_PROXY",
                    message: e.to_string(),
                })?
                // This machine (n8n, RSSHub, Home Assistant next to the
                // worker): for the proxy it would be another one.
                .no_proxy(reqwest::NoProxy::from_string("localhost,127.0.0.0/8,::1"));
            builder = builder.proxy(proxy);
        } else {
            builder = builder.no_proxy();
        }
        Ok(builder)
    }

    /// Adds to the traffic the dashboard shows.
    pub fn record(&self, download: u64, upload: u64) {
        self.downloaded.fetch_add(download, Ordering::Relaxed);
        self.uploaded.fetch_add(upload, Ordering::Relaxed);
        let second = self.started.elapsed().as_secs();
        let mut window = self.window.lock().expect("lock");
        let slot = &mut window[(second % 5) as usize];
        if slot.0 != second {
            *slot = (second, 0, 0);
        }
        slot.1 += download;
        slot.2 += upload;
    }

    /// Bytes per second over the last five seconds (download, upload).
    pub fn rates(&self) -> (f64, f64) {
        let second = self.started.elapsed().as_secs();
        let window = self.window.lock().expect("lock");
        let seconds = self.started.elapsed().as_secs_f64().clamp(1.0, 5.0);
        let (down, up) = window
            .iter()
            .filter(|(s, _, _)| *s != u64::MAX && second.saturating_sub(*s) < 5)
            .fold((0, 0), |acc, (_, d, u)| (acc.0 + d, acc.1 + u));
        (down as f64 / seconds, up as f64 / seconds)
    }

    async fn shape_download(
        &self,
        bytes: usize,
        cancel: &CancellationToken,
    ) -> Result<(), HttpError> {
        let Some(rate) = self.config().download_bytes_per_second else {
            return Ok(());
        };
        let wait = {
            let mut bucket = self.bucket.lock().await;
            let now = Instant::now();
            let refill = now.duration_since(bucket.1).as_secs_f64() * rate;
            bucket.0 = (bucket.0 + refill).min(rate);
            bucket.1 = now;
            bucket.0 -= bytes as f64;
            if bucket.0 < 0.0 {
                Duration::from_secs_f64(-bucket.0 / rate)
            } else {
                Duration::ZERO
            }
        };
        if wait.is_zero() {
            return Ok(());
        }
        tokio::select! {
            () = tokio::time::sleep(wait) => Ok(()),
            () = cancel.cancelled() => Err(HttpError::Cancelled),
        }
    }

    pub async fn acquire(
        &'static self,
        scrapling: bool,
        cancel: &CancellationToken,
    ) -> Result<Permit, HttpError> {
        let (gate, active, waiting) = if scrapling {
            (
                self.scrapling_gate.lock().expect("lock").clone(),
                &self.active_scrapling,
                &self.waiting_scrapling,
            )
        } else {
            (
                self.http_gate.lock().expect("lock").clone(),
                &self.active_http,
                &self.waiting_http,
            )
        };
        let permit = match gate {
            None => None,
            Some(gate) => {
                waiting.fetch_add(1, Ordering::Relaxed);
                let result = tokio::select! {
                    permit = gate.acquire_owned() => permit.map_err(|_| HttpError::Cancelled),
                    () = cancel.cancelled() => Err(HttpError::Cancelled),
                    () = self.shutdown.cancelled() => Err(HttpError::Cancelled),
                };
                waiting.fetch_sub(1, Ordering::Relaxed);
                Some(result?)
            }
        };
        active.fetch_add(1, Ordering::Relaxed);
        Ok(Permit {
            _permit: permit,
            counter: active,
        })
    }
}

pub struct Permit {
    _permit: Option<tokio::sync::OwnedSemaphorePermit>,
    counter: &'static AtomicU64,
}

impl Drop for Permit {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::Relaxed);
    }
}

// --------------------------------------------------------- public-only --

pub fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let [a, b, c, _] = v4.octets();
            let private = a == 0
                || a == 10
                || a == 127
                || a >= 224
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192
                    && (b == 168
                        || (b == 0 && c == 0)
                        || (b == 0 && c == 2)
                        || (b == 88 && c == 99)))
                || (a == 198 && (b == 18 || b == 19 || (b == 51 && c == 100)))
                || (a == 203 && b == 0 && c == 113);
            !private && (1..=223).contains(&a)
        }
        IpAddr::V6(v6) => {
            // What is given out to networks (2000::/3), without what IANA has
            // for protocols and tests there: 2001::/23, 2001:db8::/32, 6to4,
            // and 3fff::/20 (of 3fff::/16 nothing is given out).
            let seg = v6.segments();
            (0x2000..0x3fff).contains(&seg[0])
                && seg[0] != 0x2002
                && !(seg[0] == 0x2001 && (seg[1] < 0x0200 || seg[1] == 0x0db8))
        }
    }
}

pub fn validate_public_url(url: &url::Url) -> Result<(), HttpError> {
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(HttpError::Blocked(
            "Outbound URL must use HTTP(S) without userinfo".into(),
        ));
    }
    let host = url
        .host_str()
        .unwrap_or("")
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim_end_matches('.')
        .to_ascii_lowercase();
    let internal = host.is_empty()
        || host == "localhost"
        || [
            ".localhost",
            ".local",
            ".internal",
            ".home.arpa",
            ".invalid",
        ]
        .iter()
        .any(|s| host.ends_with(s))
        || host.parse::<IpAddr>().is_ok_and(|ip| !is_public_ip(ip));
    if internal {
        Err(HttpError::Blocked(
            "Outbound destination is not public".into(),
        ))
    } else {
        Ok(())
    }
}

struct PublicResolver;

impl reqwest::dns::Resolve for PublicResolver {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let host = name.as_str().to_string();
        Box::pin(async move {
            let addrs: Vec<SocketAddr> =
                tokio::net::lookup_host((host.as_str(), 0)).await?.collect();
            if !all_public(&addrs) {
                return Err(NOT_PUBLIC.into());
            }
            let iter: reqwest::dns::Addrs = Box::new(addrs.into_iter());
            Ok(iter)
        })
    }
}

const NOT_PUBLIC: &str = "DNS resolved to an internal, mixed or non-public address";

fn all_public(addrs: &[SocketAddr]) -> bool {
    !addrs.is_empty() && addrs.iter().all(|a| is_public_ip(a.ip()))
}

/// `url`, checked as [`validate_public_url`] does and by this machine's DNS.
async fn check_public(url: &url::Url) -> Result<(), HttpError> {
    validate_public_url(url)?;
    let Some(url::Host::Domain(name)) = url.host() else {
        return Ok(());
    };
    let port = url.port_or_known_default().unwrap_or(443);
    let addrs: Vec<SocketAddr> = tokio::net::lookup_host((name, port))
        .await
        .map_err(|e| HttpError::Network {
            code: "ENOTFOUND",
            message: format!("this machine's DNS does not know the name ({e})"),
        })?
        .collect();
    if all_public(&addrs) {
        Ok(())
    } else {
        Err(HttpError::Blocked(NOT_PUBLIC.into()))
    }
}

/// Where a redirect answer leads.
fn redirected(response: &reqwest::Response, from: &url::Url) -> Option<url::Url> {
    if !matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308) {
        return None;
    }
    let to = response.headers().get(reqwest::header::LOCATION)?;
    from.join(to.to_str().ok()?).ok()
}

/// GET through the proxy for an address from feed content
/// ([`Way::Checked`]): it and every redirect (at most 10) checked before
/// they are asked for.
async fn ask_checked(
    client: &reqwest::Client,
    url: &url::Url,
    mut headers: HeaderMap,
    timeout_ms: Option<u64>,
) -> Result<reqwest::Response, HttpError> {
    let mut url = url.clone();
    for _ in 0..=10 {
        check_public(&url).await?;
        let mut request = client.get(url.clone()).headers(headers.clone());
        if let Some(timeout) = timeout_ms {
            request = request.timeout(Duration::from_millis(timeout));
        }
        let response = request.send().await.map_err(|e| classify(&e))?;
        let Some(next) = redirected(&response, &url) else {
            return Ok(response);
        };
        let _ = REDIRECTS.try_with(|chain| {
            chain
                .borrow_mut()
                .push((response.status().as_u16(), next.to_string()));
        });
        if next.host_str() != url.host_str() {
            headers.remove(reqwest::header::COOKIE);
            headers.remove(reqwest::header::AUTHORIZATION);
        }
        url = next;
    }
    Err(HttpError::Network {
        code: "ERR_NETWORK",
        message: "too many redirects".into(),
    })
}

// ------------------------------------------------------------ WebSocket --

/// Base64, for the handshake below.
fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for three in bytes.chunks(3) {
        let bits = three
            .iter()
            .chain(std::iter::repeat(&0))
            .take(3)
            .fold(0usize, |bits, byte| bits << 8 | usize::from(*byte));
        for digit in 0..4 {
            out.push(if digit <= three.len() {
                char::from(DIGITS[bits >> (18 - 6 * digit) & 63])
            } else {
                '='
            });
        }
    }
    out
}

/// What a server answers to a WebSocket key (RFC 6455, 4.2.2).
pub(crate) fn websocket_accept(key: &str) -> String {
    use sha1::Digest;
    base64(&sha1::Sha1::digest(format!(
        "{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11"
    )))
}

/// The open connection of a WebSocket at `url` (`https://…`), after the
/// handshake. It goes through the proxy when there is one, and says who
/// asks.
pub async fn websocket(url: &str) -> Result<reqwest::Upgraded, HttpError> {
    let failed = |message: String| HttpError::Network {
        code: "ERR_NETWORK",
        message,
    };
    let url = parse_url(url)?;
    // Not over HTTP/2, which upgrades nothing.
    let tls = tls().map(|mut tls| {
        tls.alpn_protocols = vec![b"http/1.1".to_vec()];
        tls
    });
    let client = net()
        .builder(tls, net().way())?
        .http1_only()
        .build()
        .map_err(|e| failed(e.to_string()))?;
    let key = base64(&rand::random::<[u8; 16]>());
    let response = client
        .get(url)
        .header("user-agent", OWN_UA)
        .header("connection", "Upgrade")
        .header("upgrade", "websocket")
        .header("sec-websocket-version", "13")
        .header("sec-websocket-key", &key)
        .send()
        .await
        .map_err(|e| classify(&e))?;
    let status = response.status().as_u16();
    let accepts = response.headers().get("sec-websocket-accept");
    if status != 101 || accepts.is_none_or(|a| a.as_bytes() != websocket_accept(&key).as_bytes()) {
        return Err(failed(format!("no WebSocket there (HTTP {status})")));
    }
    response.upgrade().await.map_err(|e| classify(&e))
}

// ------------------------------------------------------------- requests --

fn parse_url(raw: &str) -> Result<url::Url, HttpError> {
    let url =
        url::Url::parse(raw).map_err(|_| HttpError::InvalidUrl(format!("Invalid URL: {raw}")))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(HttpError::UnsupportedProtocol(format!(
            "Unsupported protocol {}:",
            url.scheme()
        )));
    }
    if net().config().public_only() || forced_public() {
        validate_public_url(&url)?;
    }
    Ok(url)
}

fn header_map(headers: &[(String, String)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in headers {
        if let (Ok(name), Ok(value)) = (
            HeaderName::from_bytes(name.as_bytes()),
            HeaderValue::from_str(value),
        ) {
            map.insert(name, value);
        }
    }
    map
}

fn classify(error: &reqwest::Error) -> HttpError {
    let mut message = error.to_string();
    let mut chain = message.to_ascii_lowercase();
    let mut cause = String::new();
    let mut source = std::error::Error::source(error);
    while let Some(e) = source {
        cause = e.to_string();
        chain.push(' ');
        chain.push_str(&cause.to_ascii_lowercase());
        source = e.source();
    }
    // reqwest says what it was doing, the last cause what went wrong.
    if !message.contains(&cause) {
        message = format!("{message}: {cause}");
    }
    let message = sanitize_text(&message);
    if error.is_timeout() || chain.contains("timed out") {
        HttpError::Timeout(format!("timeout exceeded: {message}"))
    } else if chain.contains("non-public") {
        HttpError::Blocked(message)
    } else if chain.contains("dns error") || chain.contains("failed to lookup") {
        HttpError::Network {
            code: "ENOTFOUND",
            message,
        }
    } else if chain.contains("connection refused") {
        HttpError::Network {
            code: "ECONNREFUSED",
            message,
        }
    } else if chain.contains("reset") {
        HttpError::Network {
            code: "ECONNRESET",
            message,
        }
    } else {
        HttpError::Network {
            code: "ERR_NETWORK",
            message,
        }
    }
}

pub struct Get<'a> {
    pub url: &'a str,
    pub headers: Vec<(String, String)>,
    pub cancel: &'a CancellationToken,
    pub timeout_ms: Option<u64>,
    /// Only the beginning is wanted: this many bytes, unpacked. Asking for
    /// it with `Range` cuts the packed answer of some servers (space.com),
    /// which cannot be unpacked then, and others send the whole.
    pub first: Option<usize>,
}

/// How far a server's clock is ahead (ms), by its `Date`. That of an answer
/// from a cache is as old as the answer (`Age`, in seconds), unless the cache
/// puts its own there.
fn clock_skew(date: &str, age: &str, now: i64) -> Option<i64> {
    let date = chrono::DateTime::parse_from_rfc2822(date).ok()?;
    let ahead = date.timestamp_millis() - now;
    let aged = age.trim().parse::<u32>().map_or(0, i64::from) * 1000;
    Some(if (ahead + aged).abs() < ahead.abs() {
        ahead + aged
    } else {
        ahead
    })
}

/// Diagnostics: one `http.timing` event per request with its phases.
fn record_timing(
    method: &str,
    url: &url::Url,
    started: Instant,
    permitted: Instant,
    headers_at: Option<Instant>,
    result: &Result<Response, HttpError>,
) {
    if !crate::diagnostics::enabled() && !crate::diag::capturing() {
        return;
    }
    let done = Instant::now();
    let response = match result {
        Ok(r) => Some(r),
        Err(e) => e.response(),
    };
    let header = |name: &str| response.and_then(|r| r.header(name)).unwrap_or("");
    let skew = clock_skew(
        header("date"),
        header("age"),
        chrono::Utc::now().timestamp_millis(),
    );
    let mut payload = serde_json::json!({
        "method": method,
        "host": url.host_str().unwrap_or(""),
        "url": url.as_str(),
        "status": response.map(|r| r.status),
        "error": result.as_ref().err().map(HttpError::code),
        "queueMs": permitted.duration_since(started).as_millis() as u64,
        "ttfbMs": headers_at.map(|h| h.duration_since(permitted).as_millis() as u64),
        "bodyMs": headers_at.map(|h| done.duration_since(h).as_millis() as u64),
        "totalMs": done.duration_since(started).as_millis() as u64,
        "bytes": response.map_or(0, |r| r.body.len()),
        "cacheControl": header("cache-control"),
        "age": header("age"),
        "cfCacheStatus": header("cf-cache-status"),
        "rateLimitRemaining": header("x-ratelimit-remaining"),
        "rateLimitResetAfter": header("x-ratelimit-reset-after"),
        "rateLimitBucket": header("x-ratelimit-bucket"),
        "serverClockSkewMs": skew,
    });
    if let Value::Object(map) = &mut payload {
        map.retain(|_, v| !v.is_null() && v.as_str() != Some(""));
    }
    crate::diag::captured("http.timing", &payload);
    if !crate::diagnostics::enabled() {
        return;
    }
    crate::diagnostics::record("http.timing", crate::diag::sanitize_value(&payload, "", 0));
    // Second-resolution Date header: only large differences are meaningful.
    if let Some(skew) = skew
        && skew.abs() > 5_000
    {
        crate::diagnostics::record(
            "anomaly",
            serde_json::json!({ "kind": "clock.skew", "host": url.host_str().unwrap_or(""), "serverClockSkewMs": skew }),
        );
    }
}

async fn once(get: &Get<'_>, url: &url::Url) -> Result<Response, HttpError> {
    let started = Instant::now();
    let mut headers_at = None;
    let result = once_inner(get, url, &mut headers_at).await;
    let permitted = headers_at.map_or(started, |(p, _)| p);
    record_timing(
        "GET",
        url,
        started,
        permitted,
        headers_at.map(|(_, h)| h),
        &result,
    );
    result
}

async fn once_inner(
    get: &Get<'_>,
    url: &url::Url,
    phases: &mut Option<(Instant, Instant)>,
) -> Result<Response, HttpError> {
    let net = net();
    let config = net.config();
    let _permit = net.acquire(false, get.cancel).await?;
    let permitted = Instant::now();
    let (client, way) = net.client()?;
    let headers = header_map(&get.headers);
    let ask = async {
        if way == Way::Checked {
            return ask_checked(&client, url, headers, get.timeout_ms).await;
        }
        let mut request = client.get(url.clone()).headers(headers);
        if let Some(timeout) = get.timeout_ms {
            request = request.timeout(Duration::from_millis(timeout));
        }
        request.send().await.map_err(|e| classify(&e))
    };
    let setup = Duration::from_millis(if config.setup_timeout_ms == 0 {
        86_400_000
    } else {
        config.setup_timeout_ms
    });
    let send = REDIRECTS.scope(std::cell::RefCell::new(Vec::new()), async {
        let sent = match tokio::time::timeout(setup, ask).await {
            Ok(result) => result,
            Err(_) => Err(HttpError::Timeout(format!(
                "setup timeout of {}ms exceeded",
                config.setup_timeout_ms
            ))),
        };
        let chain = REDIRECTS.with(|chain| chain.take());
        sent.map(|response| (response, end_of(chain)))
    });
    let (response, redirect) = tokio::select! {
        r = send => r?,
        () = get.cancel.cancelled() => return Err(HttpError::Cancelled),
        () = net.shutdown.cancelled() => return Err(HttpError::Cancelled),
    };
    *phases = Some((permitted, Instant::now()));
    let mut response = read_body(response, &config, get.cancel, get.first).await?;
    response.redirect = redirect;
    Ok(response)
}

async fn read_body(
    mut response: reqwest::Response,
    config: &NetworkConfig,
    cancel: &CancellationToken,
    first: Option<usize>,
) -> Result<Response, HttpError> {
    let net = net();
    let status = response.status().as_u16();
    let mut headers = Map::new();
    for (name, value) in response.headers() {
        let value = String::from_utf8_lossy(value.as_bytes()).into_owned();
        match headers.get_mut(name.as_str()) {
            Some(Value::String(existing)) => {
                existing.push_str(", ");
                existing.push_str(&value);
            }
            _ => {
                headers.insert(name.as_str().to_string(), Value::String(value));
            }
        }
    }
    let charset = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|ct| {
            ct.split(';').find_map(|p| {
                p.trim()
                    .strip_prefix("charset=")
                    .map(|c| c.trim_matches('"').to_ascii_lowercase())
            })
        });
    let limit = config.max_response_bytes;
    // Sized from Content-Length when there is one (within the limit and
    // 32 MiB), so the buffer is not regrown and copied chunk by chunk.
    let expected = response
        .content_length()
        .unwrap_or(0)
        .min(limit.unwrap_or(u64::MAX))
        .min(32 << 20) as usize;
    let mut body: Vec<u8> = Vec::with_capacity(expected);
    let idle = Duration::from_millis(match config.idle_timeout_ms {
        0 => 86_400_000,
        ms => ms,
    });
    loop {
        let chunk = tokio::select! {
            chunk = tokio::time::timeout(idle, response.chunk()) => chunk.map_err(|_| {
                HttpError::Timeout(format!(
                    "timeout exceeded: nothing received for {}ms",
                    config.idle_timeout_ms
                ))
            })?,
            () = cancel.cancelled() => return Err(HttpError::Cancelled),
            () = net.shutdown.cancelled() => return Err(HttpError::Cancelled),
        };
        let Some(chunk) = chunk.map_err(|e| classify(&e))? else {
            break;
        };
        net.record(chunk.len() as u64, 0);
        net.shape_download(chunk.len(), cancel).await?;
        body.extend_from_slice(&chunk);
        if let Some(max) = limit
            && body.len() as u64 > max
        {
            return Err(HttpError::TooLarge(max));
        }
        // Enough; what the server still sends is not waited for.
        if let Some(first) = first
            && body.len() >= first
        {
            body.truncate(first);
            // A character cut in two would make the rest look like another
            // charset.
            if let Err(error) = std::str::from_utf8(&body)
                && error.error_len().is_none()
            {
                body.truncate(error.valid_up_to());
            }
            break;
        }
    }
    let text = decode_body(body, charset.as_deref());
    let response = Response {
        status,
        headers,
        body: text,
        redirect: None,
    };
    if status == 304 || (200..300).contains(&status) {
        Ok(response)
    } else {
        Err(HttpError::Status(response))
    }
}

/// Charset declared inside the document: `<?xml … encoding="…"?>` or an
/// HTML `<meta charset>` / `http-equiv` tag within the first 2 KiB.
fn declared_charset(bytes: &[u8]) -> Option<&'static encoding_rs::Encoding> {
    static DECL: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    let re = DECL.get_or_init(|| {
        regex::bytes::Regex::new(
            r#"(?i)(?:<\?xml[^>]*?\sencoding\s*=\s*["']|<meta[^>]*?charset\s*=\s*["']?)([A-Za-z0-9_.:-]{2,40})"#,
        )
        .expect("charset regex")
    });
    let head = &bytes[..bytes.len().min(2048)];
    let label = re.captures(head)?.get(1)?.as_bytes();
    encoding_rs::Encoding::for_label(label)
}

/// What browsers take a page for that is no UTF-8 and does not say what it is:
/// the encoding of Windows for its language, else that of the West.
fn old_encoding(bytes: &[u8]) -> &'static encoding_rs::Encoding {
    static LANGUAGE: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    let language = LANGUAGE.get_or_init(|| {
        regex::bytes::Regex::new(
            r#"(?i)(?:(?-u:\b)lang\s*=\s*["']?|<language>\s*)([a-z]{2})(?-u:\b)"#,
        )
        .expect("language regex")
    });
    let head = &bytes[..bytes.len().min(2048)];
    let language = language.captures(head).and_then(|found| found.get(1));
    let language = language.map(|found| found.as_bytes().to_ascii_lowercase());
    match language.as_deref() {
        Some(b"pl" | b"cs" | b"sk" | b"hu" | b"sl" | b"hr" | b"ro") => encoding_rs::WINDOWS_1250,
        Some(b"ru" | b"uk" | b"be" | b"bg" | b"sr" | b"mk") => encoding_rs::WINDOWS_1251,
        Some(b"el") => encoding_rs::WINDOWS_1253,
        Some(b"tr") => encoding_rs::WINDOWS_1254,
        Some(b"lt" | b"lv" | b"et") => encoding_rs::WINDOWS_1257,
        _ => encoding_rs::WINDOWS_1252,
    }
}

/// Decode a response body: a BOM wins; valid UTF-8 stays UTF-8 (servers
/// and documents often mislabel UTF-8 as ISO-8859-x); otherwise the
/// `Content-Type` charset, then the document's own declaration. Without
/// either, a text that has letters in UTF-8 is that, with one of them broken
/// or pasted from another ([`mostly_utf8`]), and one that has none is in the
/// old encoding of its language.
/// Takes the bytes so that a UTF-8 body (most feeds) becomes the text
/// without a copy.
fn decode_body(bytes: Vec<u8>, charset: Option<&str>) -> String {
    use encoding_rs::{Encoding, UTF_8};
    if let Some((encoding, bom)) = Encoding::for_bom(&bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[bom..])
            .0
            .into_owned();
    }
    // UTF-16 without a byte order mark: a document starts with `<`, and
    // every other byte of it is zero (XML 1.0, appendix F). Those bytes are
    // valid UTF-8 too, so this comes first.
    let utf16 = match bytes.get(..4) {
        Some([b'<', 0, _, 0]) => Some(encoding_rs::UTF_16LE),
        Some([0, b'<', 0, _]) => Some(encoding_rs::UTF_16BE),
        _ => None,
    };
    if let Some(encoding) = utf16 {
        return encoding.decode_without_bom_handling(&bytes).0.into_owned();
    }
    let bytes = match String::from_utf8(bytes) {
        Ok(text) => return text,
        Err(error) => error.into_bytes(),
    };
    let bytes = match crate::calendar::unfolded(&bytes).map(String::from_utf8) {
        Some(Ok(text)) => return text,
        _ => bytes,
    };
    let bytes = bytes.as_slice();
    let usable = |e: &&'static Encoding| *e != UTF_8 && e.is_ascii_compatible();
    let encoding = charset
        .and_then(|c| Encoding::for_label(c.trim().as_bytes()))
        .filter(usable)
        .or_else(|| declared_charset(bytes).filter(usable))
        .unwrap_or_else(|| {
            let mut texts = bytes.utf8_chunks().map(|chunk| chunk.valid());
            match crate::text::tidy() && texts.all(str::is_ascii) {
                true => old_encoding(bytes),
                false => UTF_8,
            }
        });
    if encoding == UTF_8 && crate::text::tidy() {
        return mostly_utf8(bytes);
    }
    encoding.decode_without_bom_handling(bytes).0.into_owned()
}

/// UTF-8 with signs of the old encoding pasted into it ("it\x92s" in the
/// Teletext Museum). A byte that no letter of UTF-8 begins with is one of
/// them; one that a letter begins with may be all that is left of it.
fn mostly_utf8(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        match chunk.invalid() {
            [] => {}
            [sign @ 0x80..=0xBF] => {
                let old = old_encoding(bytes);
                text.push_str(&old.decode_without_bom_handling(&[*sign]).0);
            }
            _ => text.push('\u{FFFD}'),
        }
    }
    text
}

pub fn retry_after_ms(headers: &Map<String, Value>) -> Option<u64> {
    let value = headers.get("retry-after")?.as_str()?.trim();
    if value.is_empty() {
        return None;
    }
    if let Ok(seconds) = value.parse::<f64>() {
        return (seconds >= 0.0).then(|| (seconds * 1000.0).ceil() as u64);
    }
    let date = chrono::DateTime::parse_from_rfc2822(value).ok()?;
    Some((date.timestamp_millis() - chrono::Utc::now().timestamp_millis()).max(0) as u64)
}

async fn wait(ms: u64, cancel: &CancellationToken) -> Result<(), HttpError> {
    tokio::select! {
        () = tokio::time::sleep(Duration::from_millis(ms)) => Ok(()),
        () = cancel.cancelled() => Err(HttpError::Cancelled),
        () = net().shutdown.cancelled() => Err(HttpError::Cancelled),
    }
}

fn jitter() -> u64 {
    if net().config().network_friendly_mode {
        50 + rand::random_range(0..=100)
    } else {
        0
    }
}

/// A file, kept in memory: a release of XFeeder or its source (`update.rs`).
/// At most `most` bytes, which the limit of other answers does not bound.
/// `seen` hears how many have come, and of how many.
pub async fn download(
    url: &str,
    most: u64,
    seen: impl Fn(u64, Option<u64>),
) -> Result<Vec<u8>, HttpError> {
    const SILENCE: Duration = Duration::from_secs(60);
    let silence = || HttpError::Timeout("nothing received for 60 s".into());
    let (client, _) = net().client()?;
    let headers = header_map(&[("user-agent".to_string(), OWN_UA.to_string())]);
    let request = client.get(parse_url(url)?).headers(headers).send();
    let mut response = tokio::time::timeout(SILENCE, request)
        .await
        .map_err(|_| silence())?
        .map_err(|error| classify(&error))?;
    if !response.status().is_success() {
        return Err(HttpError::Status(Response {
            status: response.status().as_u16(),
            headers: Map::new(),
            body: String::new(),
            redirect: None,
        }));
    }
    let whole = response.content_length();
    let mut body = Vec::with_capacity(whole.unwrap_or(0).min(most).min(64 << 20) as usize);
    while let Some(part) = tokio::time::timeout(SILENCE, response.chunk())
        .await
        .map_err(|_| silence())?
        .map_err(|error| classify(&error))?
    {
        body.extend_from_slice(&part);
        if body.len() as u64 > most {
            return Err(HttpError::TooLarge(most));
        }
        seen(body.len() as u64, whole);
    }
    Ok(body)
}

/// Longest `Retry-After` waited out inside one request.
const MAX_RETRY_AFTER_MS: u64 = 30_000;

/// GET with up to three attempts for transient failures (`getWithFallback`;
/// one for a site in trouble, [`IN_TROUBLE`]), and one more under XFeeder's own name where the browser's is refused
/// ([`OwnName`]).
pub async fn get(get: Get<'_>) -> Result<Response, HttpError> {
    get_named(get, OWN_NAME_ON.load(Ordering::Relaxed)).await
}

async fn get_named(mut get: Get<'_>, own_name: bool) -> Result<Response, HttpError> {
    let url = parse_url(get.url)?;
    let deadline = net().config().request_deadline_ms;
    let site = site(&url);
    let max_attempts = attempts(&site);
    // A request that brings a User-Agent (a request profile, a saved
    // clearance, GitHub's API) keeps it.
    let own_name = own_name
        && !get
            .headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("user-agent"));
    let known = OWN_NAMES.lock().expect("lock").get(&site).copied();
    let own_ua = || ("user-agent".to_string(), OWN_UA.to_string());
    let mut named = own_name && matches!(known, Some(OwnName::Answers));
    if named {
        get.headers.push(own_ua());
    }
    let may_name = own_name
        && match known {
            None => true,
            Some(OwnName::Answers) => false,
            Some(OwnName::Refuses(at)) => at.elapsed() >= OWN_NAME_AGAIN,
        };
    let address = get.url;
    let report = |error: &HttpError, attempt: u32, started: Instant| {
        if matches!(error, HttpError::Cancelled) {
            return;
        }
        expert(
            "http.request.failed",
            serde_json::json!({ "method": "GET", "url": address, "attempt": attempt + 1, "status": error.status(), "durationMs": started.elapsed().as_millis() as u64, "error": { "code": error.code(), "message": error.to_string() } }),
        );
        if !guessing() {
            crate::warn!(
                "HTTP",
                "Request failed for {}: {}",
                sanitize_url(address),
                error
            );
        }
    };
    let run = async {
        let mut attempt = 0u32;
        // The answer to the browser's name, while the own one is tried.
        let mut refusal: Option<HttpError> = None;
        loop {
            let started = Instant::now();
            expert(
                "http.request.begin",
                serde_json::json!({ "method": "GET", "url": get.url, "attempt": attempt + 1, "maxAttempts": max_attempts }),
            );
            let answer = match once(&get, &url).await {
                // An answer that comes as an error (`alarms.rs`).
                Err(HttpError::Status(said))
                    if crate::alarms::none_now(address, said.status, &said.body) =>
                {
                    Ok(Response {
                        status: 200,
                        ..said
                    })
                }
                other => other,
            };
            match answer {
                Ok(response) => {
                    expert(
                        "http.request.complete",
                        serde_json::json!({
                            "method": "GET", "url": get.url, "attempt": attempt + 1, "status": response.status,
                            "contentType": response.header("content-type").unwrap_or(""), "bodyBytes": response.body.len(),
                            "durationMs": started.elapsed().as_millis() as u64,
                        }),
                    );
                    if let Some(refused) = refusal {
                        let mut names = OWN_NAMES.lock().expect("lock");
                        names.insert(site.clone(), OwnName::Answers);
                        crate::info!(
                            "HTTP",
                            "{} refuses the browser's User-Agent (HTTP {}) and answers XFeeder's own name: used there from now on.",
                            sanitize_text(url.host_str().unwrap_or("")),
                            refused.status().unwrap_or(0)
                        );
                    }
                    return Ok(response);
                }
                // The own name got no further: what counts is the answer to
                // the first one.
                Err(error) if refusal.is_some() => {
                    if matches!(error, HttpError::Cancelled) {
                        return Err(error);
                    }
                    if refuses_the_name(&error) {
                        let mut names = OWN_NAMES.lock().expect("lock");
                        if names.len() >= 2_000 {
                            names.retain(|_, said| matches!(said, OwnName::Answers));
                        }
                        names.insert(site.clone(), OwnName::Refuses(Instant::now()));
                    }
                    let error = refusal.take().unwrap_or(error);
                    report(&error, attempt, started);
                    return Err(error);
                }
                Err(error) if may_name && !named && refuses_the_name(&error) => {
                    named = true;
                    get.headers.push(own_ua());
                    refusal = Some(error);
                }
                Err(error)
                    if error.retryable()
                        && attempt + 1 < max_attempts
                        // A long Retry-After is not waited out inside one
                        // request (it held the whole schedule): the feed
                        // just fails this check and is tried again later.
                        && error
                            .response()
                            .filter(|r| matches!(r.status, 429 | 503))
                            .and_then(|r| retry_after_ms(&r.headers))
                            .is_none_or(|ms| ms <= MAX_RETRY_AFTER_MS) =>
                {
                    let status = error.status();
                    let delay = match error
                        .response()
                        .filter(|r| matches!(r.status, 429 | 503))
                        .and_then(|r| retry_after_ms(&r.headers))
                    {
                        Some(ms) => ms + jitter(),
                        None => {
                            let exponential = (500u64 << attempt).min(8_000) as f64;
                            (exponential * (0.8 + rand::random::<f64>() * 0.4)).round() as u64
                                + jitter()
                        }
                    };
                    crate::warn!(
                        "HTTP",
                        "Retrying {} in {delay}ms (attempt {}/{max_attempts}, status={}).",
                        sanitize_url(get.url),
                        attempt + 1,
                        status.map_or_else(|| "network".to_string(), |s| s.to_string())
                    );
                    wait(delay, get.cancel).await?;
                    attempt += 1;
                }
                Err(error) => {
                    // The site may have changed its mind: the next check
                    // starts with the browser's name again.
                    if named && refuses_the_name(&error) {
                        OWN_NAMES.lock().expect("lock").remove(&site);
                    }
                    report(&error, attempt, started);
                    return Err(error);
                }
            }
        }
    };
    let result = match deadline {
        Some(ms) => tokio::time::timeout(Duration::from_millis(ms), run)
            .await
            .unwrap_or_else(|_| {
                Err(HttpError::Timeout(format!(
                    "deadline timeout of {ms}ms exceeded"
                )))
            }),
        None => run.await,
    };
    note_end(&site, &result);
    result
}

/// POST JSON without automatic retries (a possibly accepted delivery must
/// never be replayed implicitly).
pub async fn post_json(
    url: &str,
    payload: &Value,
    timeout_ms: Option<u64>,
    cancel: &CancellationToken,
) -> Result<Response, HttpError> {
    send_json(reqwest::Method::POST, url, payload, &[], timeout_ms, cancel).await
}

/// The same with headers of the config (`JsonWebhook.Headers`).
pub async fn post_json_with(
    url: &str,
    payload: &Value,
    headers: &[(String, String)],
    cancel: &CancellationToken,
) -> Result<Response, HttpError> {
    send_json(reqwest::Method::POST, url, payload, headers, None, cancel).await
}

/// How long a post waits for its answer when nothing else is set. Long: a
/// post given up on may still arrive, and nobody can tell.
pub const ANSWER_TIMEOUT_MS: u64 = 60_000;

/// PATCH with a JSON body (editing a webhook message).
pub async fn patch_json(
    url: &str,
    payload: &Value,
    timeout_ms: Option<u64>,
    cancel: &CancellationToken,
) -> Result<Response, HttpError> {
    send_json(
        reqwest::Method::PATCH,
        url,
        payload,
        &[],
        timeout_ms,
        cancel,
    )
    .await
}

async fn send_json(
    method: reqwest::Method,
    url: &str,
    payload: &Value,
    headers: &[(String, String)],
    timeout_ms: Option<u64>,
    cancel: &CancellationToken,
) -> Result<Response, HttpError> {
    let parsed = parse_url(url)?;
    let started = Instant::now();
    let mut phases = None;
    let label = method.as_str().to_string();
    // A post, not an edit, of the worker (`Settings.SendJournal`).
    let note = (method == reqwest::Method::POST)
        .then(crate::in_flight::current)
        .flatten();
    let call = Call {
        method,
        url: &parsed,
        payload,
        headers,
        timeout_ms,
        note: note.as_deref(),
    };
    let result = post_inner(call, cancel, &mut phases).await;
    if let Some(note) = &note
        && !matches!(result, Ok(_) | Err(HttpError::Unanswered(_)))
    {
        note.back().await;
    }
    let permitted = phases.map_or(started, |(p, _)| p);
    record_timing(
        &label,
        &parsed,
        started,
        permitted,
        phases.map(|(_, h)| h),
        &result,
    );
    result
}

struct Call<'a> {
    method: reqwest::Method,
    url: &'a url::Url,
    payload: &'a Value,
    headers: &'a [(String, String)],
    timeout_ms: Option<u64>,
    note: Option<&'a crate::in_flight::Note>,
}

/// Writes the post's note. A stop that comes meanwhile (the disk can take
/// long) is one before the request: nothing was sent, and nobody has to guess
/// whether it arrived.
async fn noted(
    note: &crate::in_flight::Note,
    cancel: &CancellationToken,
    shutdown: &CancellationToken,
) -> Result<(), HttpError> {
    note.out().await.map_err(HttpError::Blocked)?;
    match cancel.is_cancelled() || shutdown.is_cancelled() {
        true => Err(HttpError::Cancelled),
        false => Ok(()),
    }
}

async fn post_inner(
    call: Call<'_>,
    cancel: &CancellationToken,
    phases: &mut Option<(Instant, Instant)>,
) -> Result<Response, HttpError> {
    let net = net();
    let config = net.config();
    let _permit = net.acquire(false, cancel).await?;
    let permitted = Instant::now();
    let (client, _) = net.client()?;
    let body = serde_json::to_vec(call.payload).unwrap_or_default();
    net.record(0, body.len() as u64);
    let mut request = client
        .request(call.method, call.url.clone())
        .header("content-type", "application/json")
        .body(body);
    for (name, value) in call.headers {
        request = request.header(name, value);
    }
    let wait = call
        .timeout_ms
        .filter(|ms| *ms > 0)
        .unwrap_or(ANSWER_TIMEOUT_MS);
    request = request.timeout(Duration::from_millis(wait));
    if cancel.is_cancelled() || net.shutdown.is_cancelled() {
        return Err(HttpError::Cancelled);
    }
    if let Some(note) = call.note {
        noted(note, cancel, &net.shutdown).await?;
    }
    let unanswered = |why: &str| {
        Err(HttpError::Unanswered(format!(
            "no answer, it may have arrived ({why})"
        )))
    };
    let response = tokio::select! {
        // The request first: what is stopped here may have arrived.
        biased;
        sent = request.send() => match sent {
            Ok(response) => response,
            // Nothing was sent before there was a connection.
            Err(error) if error.is_connect() || error.is_builder() => return Err(classify(&error)),
            Err(error) => return unanswered(&classify(&error).to_string()),
        },
        () = cancel.cancelled() => return unanswered("stopped"),
        () = net.shutdown.cancelled() => return unanswered("stopped"),
    };
    *phases = Some((permitted, Instant::now()));
    let status = response.status().as_u16();
    match read_body(response, &config, cancel, None).await {
        // The gateway gave the request on and stopped waiting for the answer.
        Err(HttpError::Status(r)) if matches!(r.status, 504 | 524) => {
            unanswered(&format!("status code {}", r.status))
        }
        // Accepted; only what the answer says was lost.
        Err(HttpError::Timeout(_) | HttpError::Network { .. } | HttpError::Cancelled)
            if (200..300).contains(&status) =>
        {
            Ok(Response {
                status,
                headers: Map::new(),
                body: String::new(),
                redirect: None,
            })
        }
        result => result,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    /// A slow disk and a stop at the same moment: the post never went out, so
    /// it is not kept as one that may have arrived.
    #[tokio::test]
    async fn a_stop_while_the_note_is_written_is_one_before_the_request() {
        use crate::in_flight::{Journal, Note, Post};
        let dir = std::env::temp_dir().join(format!("xfeeder-noted-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let journal = std::sync::Arc::new(Journal::new(&dir.join("cache.json")));
        let post = Post {
            channel: "channels:News".into(),
            label: "News".into(),
            target: "webhook".into(),
            title: "Entry 1".into(),
            entries: vec![("https://a.example/feed::webhook".into(), vec!["1".into()])],
        };
        let note = Note::new(journal.clone(), post);
        let (runs, stopped) = (CancellationToken::new(), CancellationToken::new());
        stopped.cancel();
        assert!(noted(&note, &runs, &runs).await.is_ok());
        for (cancel, shutdown) in [(&stopped, &runs), (&runs, &stopped)] {
            let result = noted(&note, cancel, shutdown).await;
            assert!(matches!(result, Err(HttpError::Cancelled)), "{result:?}");
            // What `send_json` does with everything but an unanswered request.
            assert_eq!(journal.left().len(), 1);
            note.back().await;
            assert!(journal.left().is_empty());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// reqwest takes our TLS setup only from the rustls version it was built
    /// with; after an update that splits them this fails, and the worker
    /// goes on with reqwest's own setup.
    #[test]
    fn the_date_of_a_cached_answer_is_no_wrong_clock() {
        let now = 1_798_020_000_000; // 23 Dec 2026 10:00:00
        let skew = |date: &str, age: &str| clock_skew(date, age, now);
        assert_eq!(skew("Wed, 23 Dec 2026 10:00:03 GMT", ""), Some(3_000));
        assert_eq!(skew("Wed, 23 Dec 2026 09:00:00 GMT", "3601"), Some(1_000));
        assert_eq!(skew("Wed, 23 Dec 2026 10:00:00 GMT", "3601"), Some(0));
        assert_eq!(skew("Wed, 23 Dec 2026 09:00:00 GMT", ""), Some(-3_600_000));
        assert_eq!(skew("", "5"), None);
    }

    #[test]
    fn reqwest_takes_our_tls_setup() {
        let tls = super::tls().expect("a TLS setup");
        assert_eq!(tls.alpn_protocols, [b"h2".to_vec(), b"http/1.1".to_vec()]);
        assert!(
            super::net()
                .client_with(Some(tls), super::Way::Open)
                .is_ok()
        );
    }

    /// A server that answers by the User-Agent; the requests it saw.
    async fn asks_the_name(answer: fn(&str) -> u16) -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/feed.xml", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0u8; 8192];
                let n = socket.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..n]).into_owned();
                let name = request
                    .lines()
                    .find_map(|l| l.strip_prefix("user-agent: "))
                    .unwrap_or("")
                    .to_string();
                let status = answer(&name);
                log.lock().unwrap().push(name);
                let reply = format!(
                    "HTTP/1.1 {status} X\r\nContent-Length: 4\r\nConnection: close\r\n\r\n<a/>"
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        (url, seen)
    }

    /// The address of a server that has nothing (404).
    #[tokio::test]
    async fn websocket_handshakes() {
        // The example of RFC 6455, 1.3.
        assert_eq!(base64(b"the sample nonce"), "dGhlIHNhbXBsZSBub25jZQ==");
        assert_eq!(
            websocket_accept("dGhlIHNhbXBsZSBub25jZQ=="),
            "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
        );
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc"), "YWJj");

        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/socket/", listener.local_addr().unwrap());
        let server = async {
            for good in [true, false] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut asked = Vec::new();
                while !asked.ends_with(b"\r\n\r\n") {
                    asked.push(stream.read_u8().await.unwrap());
                }
                let asked = String::from_utf8(asked).unwrap().to_ascii_lowercase();
                assert!(asked.starts_with("get /socket/ http/1.1\r\n"), "{asked}");
                assert!(asked.contains("\r\nupgrade: websocket\r\n"), "{asked}");
                assert!(asked.contains("\r\nuser-agent: xfeeder/"), "{asked}");
                let answer = if good {
                    "HTTP/1.1 101 Switching Protocols\r\nConnection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Accept: wrong\r\n\r\n"
                } else {
                    "HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n"
                };
                stream.write_all(answer.as_bytes()).await.unwrap();
            }
        };
        let client = async {
            let error = websocket(&url).await.unwrap_err().to_string();
            assert!(error.contains("no WebSocket there (HTTP 101)"), "{error}");
            let error = websocket(&url).await.unwrap_err().to_string();
            assert!(error.contains("no WebSocket there (HTTP 403)"), "{error}");
        };
        tokio::join!(server, client);
    }

    /// A server on this machine that answers everything with `json`.
    pub(crate) async fn answers(json: serde_json::Value) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let body = json.to_string();
        tokio::spawn(async move {
            while let Ok((mut stream, _)) = listener.accept().await {
                let mut asked = Vec::new();
                while !asked.ends_with(b"\r\n\r\n") {
                    let Ok(byte) = stream.read_u8().await else {
                        break;
                    };
                    asked.push(byte);
                }
                let answer = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                stream.write_all(answer.as_bytes()).await.ok();
            }
        });
        url
    }

    pub(crate) async fn answers_not_found() -> String {
        asks_the_name(|_| 404).await.0
    }

    async fn ask(url: &str, own_name: bool, headers: Vec<(String, String)>) -> Option<u16> {
        let cancel = CancellationToken::new();
        let get = Get {
            url,
            headers,
            cancel: &cancel,
            timeout_ms: Some(5_000),
            first: None,
        };
        match get_named(get, own_name).await {
            Ok(response) => Some(response.status),
            Err(error) => error.status(),
        }
    }

    #[tokio::test]
    async fn a_site_in_trouble_gets_one_attempt() {
        use std::sync::atomic::AtomicU16;
        static ANSWER: AtomicU16 = AtomicU16::new(503);
        let (url, asked) = asks_the_name(|_| ANSWER.load(Ordering::Relaxed)).await;
        for (answer, attempts) in [
            (503, 3),
            (503, 3),
            (503, 1),
            (500, 1),
            // It answers, though not with a feed: all as usual.
            (404, 1),
            (503, 3),
        ] {
            ANSWER.store(answer, Ordering::Relaxed);
            assert_eq!(ask(&url, false, Vec::new()).await, Some(answer));
            assert_eq!(std::mem::take(&mut *asked.lock().unwrap()).len(), attempts);
        }
    }

    #[tokio::test]
    async fn this_machine_is_not_asked_through_the_proxy() {
        let (service, asked) = asks_the_name(|_| 200).await;
        let (proxy, through_proxy) = asks_the_name(|_| 405).await;
        let http = super::Net::new();
        http.configure(
            &NetworkConfig::default(),
            Some(proxy.trim_end_matches("/feed.xml").into()),
            false,
        );
        let client = http.client_with(None, super::Way::Open).unwrap();
        for url in [service.clone(), service.replace("127.0.0.1", "localhost")] {
            assert_eq!(client.get(url).send().await.unwrap().status(), 200);
        }
        assert_eq!(asked.lock().unwrap().len(), 2);
        // Everything else goes through it.
        let answer = client.get("http://example.com/feed").send().await.unwrap();
        assert_eq!(answer.status(), 405);
        assert_eq!(through_proxy.lock().unwrap().len(), 1);
    }

    /// Reads only the beginning of a long answer, on a character boundary:
    /// the server would go on for ever.
    #[tokio::test]
    async fn only_the_beginning_is_read() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut request = [0u8; 2048];
                    let _ = socket.read(&mut request).await;
                    // Called ISO-8859-2, and UTF-8 (as many sites do).
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=iso-8859-2\r\nConnection: close\r\n\r\nx";
                    let _ = socket.write_all(head.as_bytes()).await;
                    while socket.write_all("ż".repeat(500).as_bytes()).await.is_ok() {
                        tokio::time::sleep(Duration::from_millis(1)).await;
                    }
                });
            }
        });
        let cancel = CancellationToken::new();
        for first in [1_000, 1_001, 40_000] {
            let answer = get(Get {
                url: &url,
                headers: Vec::new(),
                cancel: &cancel,
                timeout_ms: Some(10_000),
                first: Some(first),
            })
            .await
            .unwrap();
            // One byte of the last letter does not make it another charset.
            let letters = (first - 1) / 2;
            assert_eq!(answer.body, format!("x{}", "ż".repeat(letters)), "{first}");
        }
    }

    /// A proxy that answers for every server: `/a` leads to `/b`, `/in` to
    /// this machine, `/loop` to itself; the addresses it was asked for.
    async fn answering_proxy() -> (String, Arc<Mutex<Vec<String>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let seen = Arc::new(Mutex::new(Vec::new()));
        let log = seen.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0u8; 8192];
                let n = socket.read(&mut request).await.unwrap_or(0);
                let request = String::from_utf8_lossy(&request[..n]).into_owned();
                let asked = request.split(' ').nth(1).unwrap_or("").to_string();
                let cookie = request.to_ascii_lowercase().contains("cookie: secret");
                let to = match asked.rsplit('/').next().unwrap_or("") {
                    "a" => Some("http://1.0.0.1/b"),
                    "in" => Some("http://127.0.0.1/admin"),
                    "loop" => Some("/loop"),
                    _ => None,
                };
                log.lock()
                    .unwrap()
                    .push(format!("{asked}{}", if cookie { " +cookie" } else { "" }));
                let head = to.map_or_else(
                    || "200 OK".to_string(),
                    |to| format!("301 Moved\r\nLocation: {to}"),
                );
                let reply = format!(
                    "HTTP/1.1 {head}\r\nContent-Length: 4\r\nConnection: close\r\n\r\n<a/>"
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        (url, seen)
    }

    /// `Proxy.Content`: the address and each redirect are checked before the
    /// proxy is asked for them.
    #[tokio::test]
    async fn content_goes_through_the_proxy_only_to_public_addresses() {
        let (proxy, seen) = answering_proxy().await;
        let http: &'static super::Net = Box::leak(Box::new(super::Net::new()));
        http.configure(&NetworkConfig::default(), Some(proxy.clone()), true);
        assert_eq!(http.way(), super::Way::Open);
        let ask = async |address: &str| {
            let address = url::Url::parse(address).unwrap();
            let headers = super::header_map(&[("cookie".into(), "secret".into())]);
            super::public(async {
                let (client, way) = http.client().unwrap();
                assert_eq!(way, super::Way::Checked);
                super::ask_checked(&client, &address, headers, Some(5_000)).await
            })
            .await
            .map(|response| response.status().as_u16())
        };
        assert_eq!(ask("http://1.1.1.1/a").await.unwrap(), 200);
        // Cookies stay with their server.
        assert_eq!(
            *seen.lock().unwrap(),
            ["http://1.1.1.1/a +cookie", "http://1.0.0.1/b"]
        );
        seen.lock().unwrap().clear();
        for inside in [
            "http://1.1.1.1/in",
            "http://192.168.1.1/x",
            "http://nas.local/x",
            "http://localhost/x",
        ] {
            assert!(
                matches!(ask(inside).await, Err(HttpError::Blocked(_))),
                "{inside}"
            );
        }
        assert_eq!(*seen.lock().unwrap(), ["http://1.1.1.1/in +cookie"]);
        assert!(ask("http://1.1.1.1/loop").await.is_err());
        // Without `Proxy.Content`: directly, as with no proxy at all.
        http.configure(&NetworkConfig::default(), Some(proxy), false);
        assert_eq!(
            super::public(async { http.way() }).await,
            super::Way::Public
        );
    }

    #[tokio::test]
    async fn a_site_that_refuses_the_browser_name_gets_the_own_one() {
        let own = |name: &str| {
            if name.starts_with("XFeeder/") {
                200
            } else {
                403
            }
        };
        let (url, seen) = asks_the_name(own).await;
        // Off: one request, refused as before.
        assert_eq!(ask(&url, false, Vec::new()).await, Some(403));
        assert_eq!(seen.lock().unwrap().len(), 1);
        // On: asked again at once, and by the own name from then on.
        assert_eq!(ask(&url, true, Vec::new()).await, Some(200));
        assert_eq!(ask(&url, true, Vec::new()).await, Some(200));
        let names = seen.lock().unwrap().clone();
        assert_eq!(names.len(), 4);
        assert_eq!(names[1], UA);
        assert_eq!(&names[2..], [OWN_UA, OWN_UA]);
        // A request that brings a name keeps it.
        let theirs = vec![("User-Agent".to_string(), "Test/1".to_string())];
        assert_eq!(ask(&url, true, theirs).await, Some(403));
        assert_eq!(seen.lock().unwrap().last().unwrap(), "Test/1");
        assert_eq!(seen.lock().unwrap().len(), 5);
    }

    #[tokio::test]
    async fn a_site_that_refuses_both_names_is_asked_twice_only_once_a_day() {
        let (url, seen) = asks_the_name(|_| 403).await;
        for _ in 0..3 {
            assert_eq!(ask(&url, true, Vec::new()).await, Some(403));
        }
        let names = seen.lock().unwrap().clone();
        assert_eq!(names, [UA, OWN_UA, UA, UA]);
        // A missing page and a limit are not about the name.
        for (status, answer) in [
            (404, (|_: &str| 404) as fn(&str) -> u16),
            (401, |_: &str| 401),
        ] {
            let (url, seen) = asks_the_name(answer).await;
            assert_eq!(ask(&url, true, Vec::new()).await, Some(status));
            assert_eq!(seen.lock().unwrap().len(), 1, "HTTP {status}");
        }
    }

    #[test]
    fn request_profiles_by_longest_prefix() {
        let root = serde_json::json!({ "Settings": { "RequestHeaders": {
            "https://osu.ppy.sh/": { "User-Agent": "XFeeder" },
            "https://osu.ppy.sh/home/changelog": { "Accept": "application/json", "Cookie": "x=1",
                "accept-language": "en", "User-Agent": "bad\r\nX-Injected: 1" },
            "": { "Accept": "text/html" }
        } } });
        let mut changelog =
            profile_headers(&root, "https://osu.ppy.sh/home/changelog?stream=lazer");
        changelog.sort();
        assert_eq!(
            changelog,
            [
                ("accept".to_string(), "application/json".to_string()),
                ("accept-language".to_string(), "en".to_string())
            ]
        );
        assert_eq!(
            profile_headers(&root, "https://osu.ppy.sh/home/news"),
            [("user-agent".to_string(), "XFeeder".to_string())]
        );
        assert!(profile_headers(&root, "https://example.com/feed").is_empty());
        assert!(profile_headers(&serde_json::json!({}), "https://osu.ppy.sh/").is_empty());
        let problems = profile_problems(&root);
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("\"Cookie\" is ignored")));
        assert!(
            problems
                .iter()
                .any(|p| p.contains("User-Agent must be a text"))
        );
        assert!(problems.iter().all(|p| !p.contains("X-Injected")));
    }

    use super::*;

    #[tokio::test]
    async fn addresses_from_feed_content_must_be_public() {
        let cancel = CancellationToken::new();
        assert!(!forced_public());
        for url in [
            "http://127.0.0.1:9/secret.json",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/x",
            "http://router.local/admin",
        ] {
            let result = public(async {
                assert!(forced_public());
                get(Get {
                    url,
                    headers: Vec::new(),
                    cancel: &cancel,
                    timeout_ms: Some(2_000),
                    first: None,
                })
                .await
            })
            .await;
            assert!(
                matches!(result, Err(HttpError::Blocked(_))),
                "{url} must be blocked: {result:?}"
            );
        }
    }

    #[test]
    fn public_ip_policy() {
        assert!(!is_public_ip("127.0.0.1".parse().unwrap()));
        assert!(!is_public_ip("10.1.2.3".parse().unwrap()));
        assert!(!is_public_ip("192.168.1.1".parse().unwrap()));
        assert!(!is_public_ip("::1".parse().unwrap()));
        assert!(is_public_ip("1.1.1.1".parse().unwrap()));
        assert!(is_public_ip("2606:4700::1111".parse().unwrap()));
        // IANA's registry of special addresses, as of 31.12.2026.
        for special in [
            "::",
            "::ffff:10.0.0.1",
            "64:ff9b::1",
            "64:ff9b:1::1",
            "100::1",
            "2001::1",
            "2001:1::1",
            "2001:2::1",
            "2001:3::1",
            "2001:10::1",
            "2001:1ff::1",
            "2001:db8::1",
            "2002:a00:1::1",
            "3fff::1",
            "3fff:fff::1",
            "5f00::1",
            "fc00::1",
            "fd12:3456::1",
            "fe80::1",
            "ff02::1",
        ] {
            assert!(!is_public_ip(special.parse().unwrap()), "{special}");
        }
        for public in [
            "2001:200::1",
            "2001:4860:4860::8888",
            "2a00:1450::1",
            "2620:fe::fe",
        ] {
            assert!(is_public_ip(public.parse().unwrap()), "{public}");
        }
        assert!(validate_public_url(&url::Url::parse("http://localhost/x").unwrap()).is_err());
        assert!(validate_public_url(&url::Url::parse("https://example.com/x").unwrap()).is_ok());
    }

    #[test]
    fn retry_after_parsing() {
        let mut headers = Map::new();
        headers.insert("retry-after".into(), Value::String("2".into()));
        assert_eq!(retry_after_ms(&headers), Some(2000));
    }

    #[test]
    fn body_charsets() {
        // "Zażółć" in ISO-8859-2.
        let latin2 = b"<?xml version=\"1.0\" encoding=\"ISO-8859-2\"?><t>Za\xbf\xf3\xb3\xe6</t>";
        assert!(decode_body(latin2.to_vec(), None).contains("Zażółć"));
        assert!(decode_body(latin2.to_vec(), Some("iso-8859-2")).contains("Zażółć"));
        // Server claims UTF-8, bytes are not UTF-8: the declaration wins.
        assert!(decode_body(latin2.to_vec(), Some("utf-8")).contains("Zażółć"));
        // "śląski" in windows-1250 with an HTML meta declaration.
        let cp1250 = b"<html><head><meta charset=\"windows-1250\"></head>\x9cl\xb9ski</html>";
        assert!(decode_body(cp1250.to_vec(), None).contains("śląski"));
        // Valid UTF-8 mislabelled as ISO-8859-2 stays UTF-8.
        let utf8 = "<?xml version=\"1.0\" encoding=\"ISO-8859-2\"?><t>Zażółć</t>";
        assert!(decode_body(utf8.as_bytes().to_vec(), Some("iso-8859-2")).contains("Zażółć"));
        // UTF-16, with and without a byte order mark, and a .NET feed that
        // says UTF-16 but is UTF-8.
        let xml = "<?xml version=\"1.0\" encoding=\"utf-16\"?><t>Zażółć</t>";
        let little: Vec<u8> = xml.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let big: Vec<u8> = xml.encode_utf16().flat_map(u16::to_be_bytes).collect();
        for (bytes, charset) in [
            (little.clone(), None),
            (big.clone(), None),
            (little.clone(), Some("utf-16")),
            ([&[0xFF, 0xFE], little.as_slice()].concat(), None),
            ([&[0xFE, 0xFF], big.as_slice()].concat(), Some("utf-8")),
            (xml.as_bytes().to_vec(), Some("utf-16")),
        ] {
            assert_eq!(decode_body(bytes, charset), xml);
        }
        // BOM, Latin-1 header, invalid bytes without any declaration.
        assert_eq!(
            decode_body(b"\xEF\xBB\xBFabc".to_vec(), Some("iso-8859-2")),
            "abc"
        );
        assert_eq!(decode_body(b"caf\xe9".to_vec(), Some("latin1")), "café");
        // Nobody says what it is: the old encoding of the page's language.
        assert_eq!(
            decode_body(b"caf\xe9, it\x92s".to_vec(), None),
            "café, it’s"
        );
        assert_eq!(decode_body(b"caf\xe9".to_vec(), Some("utf-8")), "café");
        let polish = b"<html lang=\"pl-PL\">\x9cl\xb9ski</html>";
        assert!(decode_body(polish.to_vec(), None).contains("śląski"));
        // UTF-8 that was cut in the middle of a letter.
        let cut = ["zażó".as_bytes(), b"\xc5..."].concat();
        assert_eq!(decode_body(cut, None), "zażó\u{FFFD}...");
        // UTF-8 with a sign pasted from an old encoding.
        let pasted = ["Zażółć: ".as_bytes(), b"it\x92s \x93so\x94\x85"].concat();
        assert_eq!(decode_body(pasted.clone(), None), "Zażółć: it’s “so”…");
        assert_eq!(decode_body(pasted, Some("utf-8")), "Zażółć: it’s “so”…");
    }

    #[tokio::test]
    async fn permanent_redirects_report_where_the_feed_moved() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let mut request = vec![0u8; 4096];
                let n = socket.read(&mut request).await.unwrap_or(0);
                let path = String::from_utf8_lossy(&request[..n])
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                let reply = match path.as_str() {
                    "/old" => "HTTP/1.1 301 Moved Permanently\r\nLocation: /older\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                    "/older" => "HTTP/1.1 308 Permanent Redirect\r\nLocation: /new\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                    "/temp" => "HTTP/1.1 302 Found\r\nLocation: /new\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                    "/mixed" => "HTTP/1.1 301 Moved Permanently\r\nLocation: /temp\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                    _ => "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".to_string(),
                };
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let cancel = CancellationToken::new();
        let fetch = |path: &str| {
            let url = format!("http://{addr}{path}");
            let cancel = &cancel;
            async move {
                get(Get {
                    url: &url,
                    headers: Vec::new(),
                    cancel,
                    timeout_ms: Some(5_000),
                    first: None,
                })
                .await
                .unwrap()
            }
        };
        let moved = fetch("/old").await;
        assert_eq!(moved.body, "ok");
        let end = |permanent: bool| {
            Some(Box::new(Redirect {
                to: format!("http://{addr}/new"),
                permanent,
            }))
        };
        assert_eq!(moved.redirect, end(true));
        // A temporary hop anywhere: no move to report.
        assert_eq!(moved.address("x"), format!("http://{addr}/new"));
        assert_eq!(fetch("/temp").await.redirect, end(false));
        assert_eq!(fetch("/mixed").await.redirect, end(false));
        let stayed = fetch("/new").await;
        assert_eq!((stayed.address("x"), &stayed.redirect), ("x", &None));
    }
}
