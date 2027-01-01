//! Worker: channel runner, round-robin scheduler (sequential or bounded
//! concurrent), config hot reload, graceful shutdown.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

use crate::ahead::{self, Ahead, Sites};
use crate::config::{self, Channel, Config};
use crate::deliver::{self, Heading, SendError};
use crate::diag::{expert, sanitize_text, sanitize_url};
use crate::feed::{Circuit, Outcome, Pipeline, Stop};
use crate::feed_store::Keep;
use crate::histories;
use crate::http::net;
use crate::in_flight::{Journal, Note, Post};
use crate::shared::News;
use crate::state::{META_KEY, StateStore, UnsafeState, push_cache};
use crate::text::entry_identity;

const SEND_DELAY: Duration = Duration::from_millis(500);
const CACHE_LIMIT: usize = 2000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Target {
    Webhook,
    Telegram,
    Slack,
    Mattermost,
    Json,
}

impl Target {
    /// Every target (a new one goes here and in `kind`).
    const ALL: [Self; 5] = [
        Self::Webhook,
        Self::Telegram,
        Self::Slack,
        Self::Mattermost,
        Self::Json,
    ];

    /// (`trouble::look` knows these words too.)
    fn kind(self) -> &'static str {
        match self {
            Self::Webhook => "webhook",
            Self::Telegram => "telegram",
            Self::Slack => "slack",
            Self::Mattermost => "mattermost",
            Self::Json => "json",
        }
    }
}

struct Targets {
    webhook: String,
    thread: Option<String>,
    telegram: Option<config::Telegram>,
    slack: Option<crate::hooks::ChatHook>,
    mattermost: Option<crate::hooks::ChatHook>,
    json_webhook: Option<crate::hooks::JsonHook>,
    /// Channel `Ping` (Discord posts only).
    ping: Option<crate::ping::Ping>,
    /// The channel's settings, for `quiet::silent`.
    raw: Value,
    /// Destinations found unreachable during this channel run.
    unreachable: Mutex<Vec<Target>>,
    /// They had their message at the set time (`DigestAt`), and another one
    /// that could not be reached is tried again: what is new since then waits
    /// for their next one.
    later: Vec<Target>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Sent {
    Yes,
    /// Sent without an answer (`SendError::Unconfirmed`): kept as sent, and
    /// nothing more goes to that destination in this run.
    Unconfirmed,
    Failed,
    Unreachable,
}

impl Targets {
    fn new(
        webhook: String,
        thread: Option<String>,
        telegram: Option<config::Telegram>,
        ping: Option<crate::ping::Ping>,
        raw: &Value,
    ) -> Self {
        Self {
            webhook,
            thread,
            telegram,
            slack: None,
            mattermost: None,
            json_webhook: None,
            ping,
            raw: raw.clone(),
            unreachable: Mutex::new(Vec::new()),
            later: Vec::new(),
        }
    }

    /// The channel's Slack, Mattermost and JSON webhooks too.
    fn with_hooks(mut self, channel: &Channel) -> Self {
        self.slack = channel.slack.clone();
        self.mattermost = channel.mattermost.clone();
        self.json_webhook = channel.json_webhook.clone();
        self
    }

    /// Whether a post sent now makes no sound (`Silent`, `QuietHours.Silent`).
    fn silent(&self) -> bool {
        crate::quiet::silent(&self.raw, chrono::Utc::now())
    }

    /// How a post on these entries, sent now, comes to Discord.
    fn manner<'a>(
        &self,
        mention: Option<crate::ping::Mention>,
        entries: impl Iterator<Item = &'a Value> + Clone,
    ) -> deliver::Manner {
        deliver::Manner {
            mention,
            silent: self.silent(),
            tags: crate::forum::tags(&self.raw),
            sender: crate::sender::of(&self.raw, entries),
        }
    }

    /// Telegram's settings for a post sent now.
    fn telegram_now(&self) -> Option<config::Telegram> {
        let mut telegram = self.telegram.clone()?;
        telegram.silent = self.silent();
        Some(telegram)
    }

    fn is_unreachable(&self, target: Target) -> bool {
        self.unreachable.lock().expect("lock").contains(&target)
    }

    fn mark_unreachable(&self, target: Target) {
        let mut list = self.unreachable.lock().expect("lock");
        if !list.contains(&target) {
            list.push(target);
        }
    }

    /// The destinations of this run.
    fn list(&self) -> Vec<Target> {
        let mut out = self.all();
        out.retain(|target| !self.later.contains(target));
        out
    }

    fn all(&self) -> Vec<Target> {
        let mut out = Vec::new();
        if !self.webhook.trim().is_empty() {
            out.push(Target::Webhook);
        }
        if self
            .telegram
            .as_ref()
            .is_some_and(config::Telegram::is_target)
        {
            out.push(Target::Telegram);
        }
        if self.slack.is_some() {
            out.push(Target::Slack);
        }
        if self.mattermost.is_some() {
            out.push(Target::Mattermost);
        }
        if self.json_webhook.is_some() {
            out.push(Target::Json);
        }
        out
    }
}

/// The bytes of `config.json` and `.env` (`None`: unreadable).
type ConfigFiles = (Option<Vec<u8>>, Option<Vec<u8>>);

pub struct App {
    pub config_path: PathBuf,
    pub base: PathBuf,
    pub dry_run: bool,
    pub state: StateStore,
    circuit: Circuit,
    config: RwLock<Arc<Config>>,
    pub cancel: CancellationToken,
    /// Soft stop: no new channel runs; running ones get the grace period.
    pub stop: CancellationToken,
    stopping: AtomicBool,
    debug_expert: bool,
    /// The key of each channel's history in `cache.json` (its own, or the
    /// 2.x one), by `Channel::cache_key`: the channels of the config whose
    /// history was found.
    bucket_keys: Mutex<HashMap<String, String>>,
    /// The channels being checked, and how many checks of each there are.
    checking: Mutex<HashMap<String, usize>>,
    /// A changed config is taken in when no check runs any more, and none is
    /// started until then: channels of it have exchanged their keys.
    waits_for_checks: AtomicBool,
    /// The channels that were looked through for corrected addresses since
    /// the config was loaded (`keep_corrected`).
    corrected: Mutex<HashSet<String>>,
    /// What was posted while the worker runs (`Settings.OncePerChannel`).
    posted: crate::once::Posted,
    /// Names of the games posts are about (`Settings.PostSubject`).
    subjects: crate::subject::Subjects,
    /// The bytes of `config.json` and `.env` the last load read: `refresh`
    /// (every 2 s) loads again only when one of them changed. It parsed,
    /// resolved and serialized the whole config each time to compare digests
    /// (1.9 M instructions per load for 106 feeds, 2.7 % of a steady worker).
    loaded_from: Mutex<Option<ConfigFiles>>,
    /// What the log said about the config last (`config::check`).
    problems: Mutex<Vec<String>>,
    /// Diagnostics: when each entry (`seen_key`) was first fetched.
    first_seen: Mutex<HashMap<u64, i64>>,
    /// `AdaptivePolling`: when each feed (channel key + URL) is due again.
    feed_due: Mutex<HashMap<String, u64>>,
    /// The feeds that publish at round times (`adaptive::round`).
    round_times: Mutex<HashMap<String, crate::adaptive::Round>>,
    /// Feeds whose newest entry is posted when a channel sees them for the
    /// first time (`requests::Request::Added`), and until when that holds.
    first_posts: Mutex<HashMap<String, u64>>,
    /// When the feeds of several channels were read last, by any of them.
    reads: crate::shared::Reads,
    started_ms: u64,
    /// Channels in whose feeds the check of another one found something new.
    sooner: Mutex<std::collections::HashSet<String>>,
    /// The places for a solver's browser, as many of them in use as
    /// `MaxConcurrentChannels` says: slow channels that go on next to the
    /// others (`OvertakeSlow`) start no more browsers than before.
    browsers: [tokio::sync::Mutex<()>; 8],
    runs: AtomicUsize,
    /// Channels held by their quiet hours: their next run is the first after
    /// the window (`QuietHours.Digest`).
    digest_due: Mutex<HashMap<String, DigestDue>>,
    /// A dry run records nothing, so the entries a simulated digest listed
    /// (channel, source, identity, target) are left out of that run's usual
    /// delivery.
    dry_digested: Mutex<std::collections::HashSet<String>>,
    /// Feeds with nothing left to send (`feed_key`).
    settled: Mutex<HashMap<String, Settled>>,
    /// Writes of the delivery history so far (`persist`).
    history_writes: AtomicU64,
    /// When the histories were saved last, and whether something recorded
    /// since then waits for the next time (`persist_soon`).
    saved_at: Mutex<Option<Instant>>,
    unsaved: AtomicBool,
    /// Posts on their way (`Settings.SendJournal`).
    journal: Arc<Journal>,
    /// What an earlier run left in the journal is in the history.
    left_settled: AtomicBool,
}

/// A feed whose entries are all in the history of every destination. While
/// it answers with the same body, and neither the config nor the history
/// changes, its entries are not read and compared again.
#[derive(Clone)]
struct Settled {
    body: crate::state::BodyKey,
    config: [u8; 20],
    bucket: String,
    /// `AdaptivePolling`: the entries' dates.
    dates: Vec<i64>,
}

/// What came of one feed's entries.
struct Processed {
    /// A delivery failed: the channel backs off.
    failed: bool,
    /// Nothing was waiting to be sent and the history stayed as it was, so
    /// the same entries would come to nothing again.
    settled: bool,
    /// Something is still to be sent at a later check.
    waits: bool,
}

/// An entry a digest lists: its feed's history source, its identity and the
/// guid recorded next to it (`guid_aliases`), as the usual delivery does.
struct Digested {
    source: String,
    identity: String,
    alias: Option<String>,
    entry: Value,
}

impl Digested {
    /// Whether another feed's entry is the same (`Settings.OncePerChannel`).
    fn same(&self, other: &Self) -> bool {
        self.source != other.source
            && crate::once::same_entry(
                (&self.identity, &self.entry),
                (&other.identity, &other.entry),
            )
    }
}

/// What a digest run gathers: the pending entries, and per feed the ids it
/// lists now (history trimming never drops these, as in `process`).
#[derive(Default)]
struct Gathered {
    entries: Vec<Digested>,
    keep: HashMap<String, std::collections::HashSet<String>>,
}

/// An entry of a source in `App::first_seen`: 100,000 of them as text would
/// take 20 MB.
fn seen_key(source: &str, identity: &str) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut hasher = DefaultHasher::new();
    (source, identity).hash(&mut hasher);
    hasher.finish()
}

/// Digest entries in the order they were published (undated last).
fn digest_order(entries: &mut [Digested]) {
    entries.sort_by(|a, b| {
        let date = |d: &Digested| {
            crate::js::trimmed_str(crate::js::get(&d.entry, "isoDate")).map(str::to_string)
        };
        match (date(a), date(b)) {
            (Some(x), Some(y)) => x.cmp(&y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        }
    });
}

/// Puts the entries of a feed that has several next to each other, the feeds
/// as the channel lists them, and what is left behind them. Returns how many
/// each of those feeds has.
fn by_feed(wanted: &mut Vec<Vec<&Digested>>, feeds: &[String]) -> Vec<deliver::Group> {
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for listed in wanted.iter() {
        *counts.entry(&listed[0].source).or_default() += 1;
    }
    let place = |source: &str| {
        let feed = feeds.iter().position(|feed| feed == source);
        feed.unwrap_or(feeds.len())
    };
    let mut groups: Vec<(&str, usize)> = counts.into_iter().filter(|(_, n)| *n >= 2).collect();
    groups.sort_by_key(|(source, _)| (place(source), *source));
    let group = |listed: &Vec<&Digested>| {
        let source = listed[0].source.as_str();
        let group = groups.iter().position(|(other, _)| *other == source);
        group.unwrap_or(groups.len())
    };
    wanted.sort_by_key(group);
    let named = groups.into_iter().map(|(feed, count)| (count, feed.into()));
    named.collect()
}

/// A digest to send (`App::digest_due`).
#[derive(Clone, Default)]
struct DigestDue {
    /// How often it could not be sent.
    tries: u8,
    /// The targets that wait for it (none named: every one).
    targets: Vec<Target>,
}

/// How often a digest that could not be sent is tried again before its
/// entries are posted one by one.
const DIGEST_TRIES: u8 = 5;

/// The most entries one digest lists; the rest are posted as usual. (Not of
/// what a channel collected in its quiet hours: all of it is listed.)
const DIGEST_MAX: usize = 50;

/// So many new entries of a feed go out as one list in one check, in as many
/// messages as that takes (`DigestFrom`).
const MANY_MAX: usize = 200;

/// What a first check only records is saved this often (`persist_soon`).
const SAVE_SOON: Duration = Duration::from_secs(5);

pub struct ChannelResult {
    pub failure: Option<String>,
    /// With `AdaptivePolling`: when the channel's earliest feed is due.
    pub next_due_ms: Option<u64>,
    /// The same for the feeds that are due right behind a round time.
    next_round_ms: Option<u64>,
    /// The check only collected what came in (`held.rs`): nothing was sent.
    pub collected: bool,
    /// The channel keeps what it could not send, and collects until it tries
    /// again.
    pub collects: bool,
    /// Round times at which a feed of the channel publishes (none with
    /// `AdaptivePolling`, where each feed has its own next check).
    round: Option<crate::adaptive::Round>,
}

/// The settings read far from the config (requests, post texts, parsers),
/// the same for the worker, `preview`, `rerender` and the dashboard.
pub fn apply_settings(config: &Config) {
    net().configure(&config.network, config.proxy(), config.proxy_content());
    crate::http::set_own_name(&config.root);
    crate::http::set_one_attempt(&config.root);
    crate::deliver::set_post_text(&config.root);
    crate::free_games::set_starts(&config.root);
    crate::free_games::set_ends(&config.root);
    crate::on_time::set(&config.root);
    crate::deliver::set_pacing(&config.root);
    crate::deliver::set_drop_broken(&config.root);
    crate::video::set(&config.root);
    crate::adult::set(&config.root);
    crate::gaps::set(&config.root);
    crate::forum::set_enabled(&config.root);
    crate::words::set_language(&config.root);
    crate::text::set_tidy(&config.root);
    crate::parsers::set_html_fallback(&config.root);
    crate::parsers::set_most_entries(config.network.max_feed_entries);
}

impl App {
    #[cfg(test)]
    pub fn new(
        config_path: &Path,
        cache_path: &Path,
        dry_run: bool,
        debug_expert: bool,
    ) -> Result<Arc<Self>, String> {
        Self::start(config_path, cache_path, dry_run, debug_expert, true)
    }

    /// `stays`: for a worker that goes on, not for one check.
    pub fn start(
        config_path: &Path,
        cache_path: &Path,
        dry_run: bool,
        debug_expert: bool,
        stays: bool,
    ) -> Result<Arc<Self>, String> {
        let config = config::load(config_path)?;
        // `Settings.CompactHistory` (on unless `false`, read at start) packs the
        // history; `Settings.PackedLoad` (on unless `false`) packs it while
        // cache.json is read instead of after.
        let settings = crate::js::get(&config.root, "Settings");
        let compact = crate::js::get(settings, "CompactHistory") != &json!(false);
        let packed_load = compact && crate::js::get(settings, "PackedLoad") != &json!(false);
        // `Settings.CompactFeeds` (on unless `false`, read at start) packs the
        // feeds' saved entries of a worker that stays; one check
        // (`--once`) is over before that pays.
        let entries = if stays && crate::js::get(settings, "CompactFeeds") != &json!(false) {
            Keep::Packed
        } else {
            Keep::Plain
        };
        let state = StateStore::open_with(cache_path, !dry_run, packed_load, entries)
            .map_err(|e| e.to_string())?;
        if compact && !packed_load {
            state.pack_history().map_err(|e| e.to_string())?;
        }
        let base = config::absolute(config_path)
            .parent()
            .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
        crate::clearance::init(crate::clearance::path_for(&base), !dry_run);
        crate::sent::init(crate::sent::path_for(&base.join("cache.json")), !dry_run);
        let posted = state
            .delivery
            .read(|root| crate::once::Posted::from_kept(&json!(root.get(META_KEY))["posted"]));
        let app = Arc::new(Self {
            config_path: config_path.to_path_buf(),
            base,
            dry_run,
            state,
            circuit: Circuit::new(),
            config: RwLock::new(Arc::new(config)),
            cancel: CancellationToken::new(),
            stop: CancellationToken::new(),
            stopping: AtomicBool::new(false),
            debug_expert,
            bucket_keys: Mutex::new(HashMap::new()),
            checking: Mutex::new(HashMap::new()),
            waits_for_checks: AtomicBool::new(false),
            corrected: Mutex::default(),
            posted,
            subjects: Default::default(),
            loaded_from: Mutex::new(None),
            problems: Mutex::new(Vec::new()),
            first_seen: Mutex::new(HashMap::new()),
            feed_due: Mutex::new(HashMap::new()),
            round_times: Mutex::new(HashMap::new()),
            first_posts: Mutex::default(),
            reads: Default::default(),
            started_ms: now_ms(),
            sooner: Mutex::default(),
            browsers: Default::default(),
            runs: AtomicUsize::new(0),
            digest_due: Mutex::new(HashMap::new()),
            dry_digested: Mutex::new(std::collections::HashSet::new()),
            settled: Mutex::new(HashMap::new()),
            history_writes: AtomicU64::new(0),
            saved_at: Mutex::new(None),
            unsaved: AtomicBool::new(false),
            journal: Arc::new(Journal::new(cache_path)),
            left_settled: AtomicBool::new(false),
        });
        let current = app.config();
        app.apply(&current);
        app.introduce(&current);
        app.keep_feeds(&current);
        Ok(app)
    }

    /// The feeds that ended an earlier worker (`stopper`) are read later.
    pub fn leave_stoppers_alone(&self, cache: &Path) {
        for (url, stop) in crate::stopper::left_alone(cache, now_ms()) {
            Circuit::leave_alone(&self.state, &url, stop.until());
            let until = chrono::DateTime::from_timestamp_millis(stop.until() as i64);
            crate::warn!(
                "Feed pipeline",
                "{} is left alone until {}: XFeeder stopped while working on it ({}). \"Settings\": {{ \"SkipCrashingFeeds\": false }} reads it anyway",
                sanitize_url(&url),
                until.map_or(String::new(), |at| at
                    .format("%Y-%m-%d %H:%M UTC")
                    .to_string()),
                stop.error
            );
        }
    }

    pub fn config(&self) -> Arc<Config> {
        self.config.read().expect("lock").clone()
    }

    fn apply(&self, config: &Config) {
        apply_settings(config);
        crate::diag::set_expert(self.debug_expert || config.debug_expert());
        crate::diag::set_verbose(config.logs() || self.debug_expert);
    }

    /// Say what the config has that does nothing, each thing once.
    fn report_problems(&self, config: &Config) {
        let found = config::check(&self.config_path, config);
        crate::trouble::config_problems(&found);
        let known = std::mem::replace(&mut *self.problems.lock().expect("lock"), found.clone());
        for problem in found.iter().filter(|text| !known.contains(text)) {
            crate::warn!("Config", "{problem}");
        }
    }

    fn introduce(&self, config: &Config) {
        crate::info!("App", "Channels to process: {}", config.channels.len());
        self.report_problems(config);
        for channel in &config.channels {
            let targets: Vec<&str> = [
                channel.has_webhook().then_some("webhook"),
                channel.discord.is_some().then_some("discord-source"),
                channel.has_telegram().then_some("telegram"),
                channel.slack.is_some().then_some("slack"),
                channel.mattermost.is_some().then_some("mattermost"),
                channel.json_webhook.is_some().then_some("json"),
            ]
            .into_iter()
            .flatten()
            .collect();
            crate::info!(
                "App",
                "Channel {}: {} feeds={} targets={} interval={}m burst={} cacheKey={}",
                if channel.enabled {
                    "configured"
                } else {
                    "paused"
                },
                channel.label(),
                channel.feeds.len(),
                if targets.is_empty() {
                    "none".to_string()
                } else {
                    targets.join("+")
                },
                channel.time_checker,
                channel.request_send,
                channel.cache_key
            );
        }
    }

    /// Reload config from disk when its resolved content changed. Of a file
    /// that cannot be used the log says so once, and the last one stays.
    pub fn refresh(&self) -> bool {
        // Read before loading: a change in between is read again next time.
        let read = || {
            (
                std::fs::read(&self.config_path).ok(),
                std::fs::read(config::env_path(&self.config_path)).ok(),
            )
        };
        let sources = read();
        if self.loaded_from.lock().expect("lock").as_ref() == Some(&sources) {
            return false;
        }
        match config::load(&self.config_path) {
            Ok(next) => {
                crate::trouble::config_broken(None);
                let now = self.config();
                // Two channels exchanged their names: the checks that run
                // end first, and no new ones start (`waits_for_checks`).
                let trade =
                    next.digest != now.digest && histories::trades(&now.channels, &next.channels);
                let waits = trade && !self.checking.lock().expect("lock").is_empty();
                self.waits_for_checks.store(waits, Ordering::Relaxed);
                if waits {
                    return false;
                }
                *self.loaded_from.lock().expect("lock") = Some(sources);
                if next.digest == now.digest {
                    return false;
                }
                self.apply(&next);
                crate::info!(
                    "App",
                    "Configuration reloaded: {} channels, {} feeds",
                    next.channels.len(),
                    next.channels.iter().map(|c| c.feeds.len()).sum::<usize>()
                );
                self.report_problems(&next);
                self.settled.lock().expect("lock").clear();
                self.reads.keep(&next.in_several);
                expert(
                    "config.loaded",
                    json!({ "channelCount": next.channels.len() }),
                );
                let next = Arc::new(next);
                *self.config.write().expect("lock") = next.clone();
                if trade {
                    self.bucket_keys.lock().expect("lock").clear();
                }
                self.keep_feeds(&next);
                self.forget_channels(&next);
                self.corrected.lock().expect("lock").clear();
                true
            }
            Err(error) => {
                self.waits_for_checks.store(false, Ordering::Relaxed);
                // Not when it was being written just now.
                if read() == sources {
                    *self.loaded_from.lock().expect("lock") = Some(sources);
                }
                crate::error!(
                    "App",
                    "Configuration reload failed, the last one stays in use: {error}"
                );
                crate::trouble::config_broken(Some(&error));
                false
            }
        }
    }

    /// After a check that sent: what waited is gone, or stays when it could
    /// not all be sent, together with what the feed lists now (`kept`, for a
    /// channel that collects).
    fn keep_waiting(&self, place: &str, waited: usize, done: &Processed, kept: Option<Vec<Value>>) {
        match kept {
            Some(kept) if done.waits => {
                let kept = crate::held::noted(kept, now_ms() as i64);
                self.state.hold(place, &kept);
            }
            _ if waited > 0 && !done.waits => self.state.hold(place, &[]),
            _ => {}
        }
    }

    /// The round times at which one of the channel's feeds publishes.
    fn round_of(&self, channel: &Channel) -> Option<crate::adaptive::Round> {
        let known = self.round_times.lock().expect("lock");
        let feeds = channel.feeds.iter();
        feeds.filter_map(|feed| known.get(feed)).max().copied()
    }

    /// When the channel's last digest was (`DigestAt`); a new one begins now.
    fn last_digest(&self, channel: &Channel) -> u64 {
        let place = crate::digest_at::place(&channel.cache_key);
        let last = self
            .state
            .with_feed_state(&place, |state| state["at"].as_u64());
        last.unwrap_or_else(|| {
            let now = now_ms();
            self.state.set_feed_state(&place, json!({ "at": now }));
            now
        })
    }

    /// The channel's next check that posts sends one message.
    fn want_digest(&self, channel: &Channel) {
        // (For all targets, also while the last one waits for one of them.)
        let mut due = self.digest_due.lock().expect("lock");
        due.insert(channel.cache_key.clone(), DigestDue::default());
    }

    /// The saved state of feeds that are in no channel goes after a month.
    fn keep_feeds(&self, config: &Config) {
        let feeds = config.channels.iter().flat_map(|c| &c.feeds);
        let held = config.channels.iter().filter(|c| c.collects());
        let held = held.flat_map(|c| {
            c.feeds
                .iter()
                .map(|url| crate::held::place(&c.cache_key, url))
        });
        let times = config.channels.iter().filter(|c| c.digest_at.is_some());
        let times = times.map(|c| crate::digest_at::place(&c.cache_key));
        let held: Vec<String> = held.chain(times).collect();
        let used = feeds.chain(&held).map(String::as_str).collect();
        self.state.keep_feeds(&used, now_ms());
    }

    /// After a config change. An edited channel looks for its history when
    /// it is checked (`begin`); with none to look for one, the keys of the
    /// channels that are gone are noted as out of use from now on.
    fn forget_channels(&self, config: &Config) {
        let mut keys = self.bucket_keys.lock().expect("lock");
        keys.retain(|key, _| has_channel(config, key));
        let mut channels = config.channels.iter();
        if !config.channels.is_empty() && channels.all(|c| keys.contains_key(&c.cache_key)) {
            let _ = self.settle_keys(config, &mut keys);
        }
    }

    pub fn stopping(&self) -> bool {
        self.stopping.load(Ordering::Relaxed)
    }

    /// `Settings.RetryUnconfirmed`: post an entry again when no answer came
    /// back for it (it may then be there twice). Without it the entry counts
    /// as sent.
    fn retry_unconfirmed(&self) -> bool {
        crate::js::get(self.config().settings(), "RetryUnconfirmed") == &json!(true)
    }

    /// The note a post carries to its request (`in_flight`). `None`: a dry
    /// run, `Settings.SendJournal: false`, or nothing to recognise it by.
    /// `entries`: the feed, identity and guid alias of each entry it holds.
    fn note(
        &self,
        bucket_key: &str,
        label: &str,
        target: Target,
        title: &str,
        entries: Vec<(&str, &str, Option<&String>)>,
    ) -> Option<Arc<Note>> {
        let off = crate::js::get(self.config().settings(), "SendJournal") == &json!(false);
        if self.dry_run || off {
            return None;
        }
        let entries: Vec<(String, Vec<String>)> = entries
            .into_iter()
            .filter(|(_, identity, _)| !identity.is_empty())
            .map(|(source, identity, alias)| {
                let ids = std::iter::once(identity.to_string()).chain(alias.cloned());
                (format!("{source}::{}", target.kind()), ids.collect())
            })
            .collect();
        (!entries.is_empty()).then(|| {
            let post = Post {
                channel: bucket_key.to_string(),
                label: label.to_string(),
                target: target.kind().to_string(),
                title: crate::js::prefix16(title, 200).to_string(),
                entries,
            };
            Note::new(self.journal.clone(), post)
        })
    }

    /// Posts that were on their way when XFeeder last ended without saying
    /// so (`in_flight`): kept as sent, like any post nobody confirmed.
    async fn settle_left_posts(&self) -> Result<(), Stop> {
        if self.dry_run {
            return Ok(());
        }
        let kept = !self.retry_unconfirmed();
        let left = self.journal.left();
        if !left.is_empty() && !kept {
            // They go out again, but not at every start of a program that
            // cannot save what it sent (a full disk).
            self.state.delivery.save().await?;
        }
        for post in left {
            let mut added = Map::new();
            for (name, ids) in &post.entries {
                let mut known: Vec<Value> = self.state.delivery.read(|root| {
                    root.get(&post.channel)
                        .and_then(|channel| channel.get(name))
                        .map(crate::state::unpacked)
                        .and_then(|bucket| bucket.as_array().cloned())
                        .unwrap_or_default()
                });
                let before = known.len();
                for id in ids {
                    if !known.iter().any(|v| v.as_str() == Some(id)) {
                        known.push(json!(id));
                    }
                }
                if known.len() > before {
                    added.insert(name.clone(), Value::Array(known));
                }
            }
            // The history has them: only the note was still there.
            if added.is_empty() {
                continue;
            }
            if let Some(target) = Target::ALL.iter().find(|t| t.kind() == post.target) {
                let why = "XFeeder ended while it was being sent";
                self.report_unconfirmed(&post.label, *target, &post.title, why, kept);
            }
            if kept {
                if let [(name, ids)] = post.entries.as_slice()
                    && let Some(source) = name.strip_suffix(&format!("::{}", post.target))
                    && let Some(id) = ids.first()
                {
                    let entry = json!({ "title": post.title });
                    self.posted
                        .note(&post.channel, &post.target, source, id, &entry);
                }
                self.persist(&post.channel, &added).await?;
            }
        }
        self.journal.clear().await;
        self.left_settled.store(true, Ordering::Relaxed);
        Ok(())
    }

    /// Report a post nobody confirmed; `kept`: it counts as sent.
    fn report_unconfirmed(&self, label: &str, target: Target, what: &str, why: &str, kept: bool) {
        crate::error!(
            "Channel",
            "{label}: {} did not confirm {}: {}. {}",
            target.kind(),
            sanitize_text(what),
            sanitize_text(why),
            if kept {
                "Kept as sent, so it is not posted twice (Settings.RetryUnconfirmed)"
            } else {
                "Posted again at the next check (Settings.RetryUnconfirmed)"
            }
        );
    }

    /// Report a destination that asked for a long pause (`SendError::Later`).
    fn report_later(&self, label: &str, why: &str) {
        crate::warn!(
            "Channel",
            "{label}: {why} (HTTP 429, too many requests); its entries wait for a later check"
        );
    }

    pub fn begin_stop(&self) {
        self.stopping.store(true, Ordering::Relaxed);
        self.stop.cancel();
    }

    /// Drop one remembered entry (dashboard request). False if it was not
    /// there; nothing is written in a dry run.
    pub async fn forget_entry(
        &self,
        bucket: &str,
        feed: &str,
        id: &str,
    ) -> Result<bool, UnsafeState> {
        if self.dry_run {
            return Ok(false);
        }
        let packs = self.state.delivery.packs();
        let removed = self.state.delivery.with(|root| {
            root.get_mut(bucket)
                .and_then(Value::as_object_mut)
                .and_then(|b| b.get_mut(feed))
                .is_some_and(|value| {
                    let Value::Array(mut list) = crate::state::unpacked(value) else {
                        return false;
                    };
                    let before = list.len();
                    list.retain(|v| v.as_str() != Some(id));
                    if list.len() == before {
                        return false;
                    }
                    *value = if packs {
                        crate::state::pack(Value::Array(list))
                    } else {
                        Value::Array(list)
                    };
                    true
                })
        })?;
        if removed {
            self.settled.lock().expect("lock").clear();
            self.state.delivery.save().await?;
        }
        Ok(removed)
    }

    /// Make every feed of the channel due now (AdaptivePolling).
    fn clear_feed_due(&self, cache_key: &str) {
        let prefix = format!("{cache_key}|");
        self.feed_due
            .lock()
            .expect("lock")
            .retain(|k, _| !k.starts_with(&prefix));
    }

    /// Notes what this channel has just read, for the others that have the feed
    /// (`Settings.ShareFeeds`). When it has something new, those that ask for
    /// each feed on its own (`AdaptivePolling`) look at once.
    fn share(&self, config: &Config, channel: &Channel, url: &str, outcome: &Outcome, at: u64) {
        if outcome.shared || !config.in_several.contains(url) {
            return;
        }
        // Only what is saved can be read again.
        if let Some(failure) = &outcome.failure {
            return self.reads.fail(url, at, failure);
        }
        if !outcome.saved {
            return self.reads.forget(url);
        }
        let read = crate::shared::Read {
            at,
            body: outcome.body,
            source: outcome.source.clone(),
        };
        let news = self.reads.note(url, read, outcome.same);
        if news == News::Same {
            return;
        }
        let others = config.channels.iter().filter(|other| {
            let looks = other.adaptive.is_some() && other.digest_at.is_none();
            // (One that only follows others waits for the first read, too.)
            let looks = looks && news == News::New;
            other.enabled
                && other.cache_key != channel.cache_key
                && (other.borrowed.contains_key(url)
                    || looks && other.feeds.iter().any(|feed| feed == url))
        });
        for other in others {
            let due_key = format!("{}|{url}", other.cache_key);
            self.feed_due.lock().expect("lock").insert(due_key, at);
            let key = other.cache_key.clone();
            self.sooner.lock().expect("lock").insert(key);
        }
    }

    /// The key of the channel's history in `cache.json`.
    fn bucket_key(&self, channel: &Channel) -> String {
        let mut keys = self.bucket_keys.lock().expect("lock");
        if !keys.contains_key(&channel.cache_key) {
            let config = self.config();
            if has_channel(&config, &channel.cache_key) {
                let _ = self.settle_keys(&config, &mut keys);
            }
        }
        match keys.get(&channel.cache_key) {
            Some(key) => key.clone(),
            // A check that goes on after its channel left the config.
            None => self
                .state
                .delivery
                .read(|root| histories::key_of(root, channel)),
        }
    }

    /// Finds the history of every channel that is not in `keys` yet, also
    /// after a hand edit that changed its key (see `histories`).
    fn settle_keys(
        &self,
        config: &Config,
        keys: &mut HashMap<String, String>,
    ) -> Result<(), UnsafeState> {
        let new: Vec<bool> = config
            .channels
            .iter()
            .map(|channel| !keys.contains_key(&channel.cache_key))
            .collect();
        let left = self.state.lately_left(now_ms());
        // Before the history is locked: a feed's state may be read from it.
        let names: Vec<histories::Names> = config
            .channels
            .iter()
            .zip(&new)
            .map(|(channel, new)| match new {
                true => self.history_names(channel, &left),
                false => Vec::new(),
            })
            .collect();
        let kinds = Target::ALL.map(Target::kind);
        let key_now = |moved: &histories::Moved| config.channels[moved.channel].cache_key.clone();
        // At once: two channels may have exchanged their names.
        let renamed = |moved: &[histories::Moved]| -> HashMap<String, String> {
            let renamed = moved.iter().filter(|moved| moved.renamed);
            renamed.map(|m| (m.from.clone(), key_now(m))).collect()
        };
        let left_over =
            |moved: &histories::Moved| !moved.renamed && !has_channel(config, &moved.from);
        let moved = self.state.delivery.with(|root| {
            let moved = histories::settle(root, &config.channels, keys, &names, now_ms());
            // With what was posted: a run that posts nothing would keep the
            // new names of the histories and lose those of the notes.
            self.posted.rename(&renamed(&moved), &kinds, None);
            for moved in moved.iter().filter(|moved| left_over(moved)) {
                let keys = HashMap::from([(moved.from.clone(), key_now(moved))]);
                self.posted.rename(&keys, &kinds, moved.names.as_ref());
            }
            if !moved.is_empty() {
                self.keep_posted(root);
            }
            moved
        })?;
        for (channel, _) in config.channels.iter().zip(new).filter(|(_, new)| *new) {
            let key = &keys[&channel.cache_key];
            if *key != channel.cache_key {
                crate::info!(
                    "Cache",
                    "{}: using delivery history recorded by XFeeder 2.x ({key})",
                    channel.label()
                );
            }
        }
        crate::sent::rename(&renamed(&moved));
        self.move_waiting(config, &moved, |moved| moved.renamed || left_over(moved));
        for moved in moved {
            let channel = &config.channels[moved.channel];
            crate::info!(
                "Cache",
                "{}: the channel's settings changed (new history key {}); keeping the delivery history recorded under {}",
                channel.label(),
                channel.cache_key,
                moved.from
            );
            if left_over(&moved) {
                let key = &channel.cache_key;
                crate::sent::take_over(&moved.from, key, moved.names.as_ref());
            }
        }
        Ok(())
    }

    /// What waits for the end of a channel's quiet hours or for its next digest,
    /// and when its last one was, goes with its history. `gone`: nobody has
    /// the old key any more.
    fn move_waiting(
        &self,
        config: &Config,
        moved: &[histories::Moved],
        gone: impl Fn(&histories::Moved) -> bool,
    ) {
        // All of it is taken first: two channels may have exchanged their keys.
        let mut entries = Vec::new();
        let mut times = Vec::new();
        for moved in moved {
            let channel = &config.channels[moved.channel];
            // (Also those of a feed whose address was corrected with it.)
            let all = crate::held::place(&moved.from, "");
            for from in self.state.feeds_where(|url, _| url.starts_with(&all)) {
                let to = crate::held::place(&channel.cache_key, &from[all.len()..]);
                let waiting = self.state.feed_items(&from);
                entries.push((to, waiting, gone(moved).then_some(from)));
            }
            let from = crate::digest_at::place(&moved.from);
            let state = self.state.with_feed_state(&from, Value::clone);
            if state["at"].is_u64() {
                times.push((crate::digest_at::place(&channel.cache_key), state));
            }
        }
        for from in entries.iter().filter_map(|(.., from)| from.as_ref()) {
            self.state.hold(from, &[]);
        }
        for (to, waiting, _) in entries {
            let waiting = crate::held::joined(waiting, self.state.feed_items(&to));
            self.state.hold(&to, &waiting);
        }
        for (to, state) in times {
            self.state.set_feed_state(&to, state);
        }
    }

    /// The names under which the histories of the channel's sources can be.
    /// A page's is kept under the feed it led to, one whose address was
    /// corrected under the old one. `left`: the feeds that left the config.
    fn history_names(&self, channel: &Channel, left: &[String]) -> histories::Names {
        let now = now_ms();
        let mut names: histories::Names = channel
            .feeds
            .iter()
            .map(|url| {
                let found = self.state.found_feed(url).map(|found| found.url);
                std::iter::once(url.clone())
                    .chain(found)
                    .chain(crate::feed::page_feed(url))
                    .chain({
                        let is = |old: &&String| self.state.is_corrected(old, url, now);
                        left.iter().filter(is).cloned()
                    })
                    .flat_map(|source| history_keys(&source))
                    .collect()
            })
            .collect();
        if channel.discord.is_some() {
            names.push(history_keys("discord"));
        }
        names
    }

    /// Registers a check of the channel, for as long as the result lives.
    /// `None`: the config no longer has the channel.
    ///
    /// A channel new to the config may be one that was edited. Its former
    /// self has to end its check before the history is taken over: what it
    /// still posts would be posted again.
    async fn begin(&self, channel: &Channel) -> Result<Option<Checking<'_>>, Stop> {
        let checking = Checking::new(&self.checking, &channel.cache_key);
        loop {
            {
                // Locked before the config is read: a newer one then drops
                // the keys found under this one (`forget_channels`).
                let mut keys = self.bucket_keys.lock().expect("lock");
                let config = self.config();
                if !has_channel(&config, &channel.cache_key) {
                    return Ok(None);
                }
                let former = |key: &String| !has_channel(&config, key);
                if !keys.contains_key(&channel.cache_key)
                    && !self.checking.lock().expect("lock").keys().any(former)
                {
                    self.settle_keys(&config, &mut keys)?;
                }
                if keys.contains_key(&channel.cache_key) {
                    return Ok(Some(checking));
                }
            }
            self.sleep(Duration::from_millis(200)).await?;
        }
    }

    fn pending(
        cache: &mut Map<String, Value>,
        source: &str,
        identity: &str,
        targets: &[Target],
    ) -> Vec<Target> {
        // Migrate a legacy single bucket (pre target-split) on first use.
        if let Some(Value::Array(legacy)) = cache.get(source).cloned()
            && !legacy.is_empty()
        {
            for target in targets {
                let name = format!("{source}::{}", target.kind());
                if cache
                    .get(&name)
                    .and_then(Value::as_array)
                    .is_none_or(Vec::is_empty)
                {
                    cache.insert(name, Value::Array(push_cache(&[], &legacy, CACHE_LIMIT)));
                }
            }
        }
        targets
            .iter()
            .copied()
            .filter(|target| {
                let name = format!("{source}::{}", target.kind());
                let bucket = cache
                    .entry(name)
                    .or_insert_with(|| Value::Array(Vec::new()));
                if !bucket.is_array() {
                    *bucket = Value::Array(Vec::new());
                }
                identity.is_empty()
                    || !bucket
                        .as_array()
                        .expect("array")
                        .iter()
                        .any(|v| v.as_str() == Some(identity))
            })
            .collect()
    }

    async fn sleep(&self, duration: Duration) -> Result<(), Stop> {
        tokio::select! {
            () = tokio::time::sleep(duration) => Ok(()),
            () = self.cancel.cancelled() => Err(Stop::Cancelled),
        }
    }

    async fn with_working_image(&self, entry: &Value) -> Value {
        if self.dry_run {
            return entry.clone();
        }
        crate::deliver::working_image(entry, &self.cancel).await.0
    }

    /// `Settings.SteamMerge`: edit the earlier Steam/SteamDB post of this
    /// update instead of posting again. `None` = post normally.
    async fn merge_steam(
        &self,
        channel_key: &str,
        label: &str,
        source: &str,
        targets: &Targets,
        entry: &Value,
    ) -> Result<Option<Sent>, Stop> {
        let Some(merge) = crate::steam_merge::from_config(&self.config().root) else {
            return Ok(None);
        };
        let now = chrono::Utc::now().timestamp_millis();
        let posts = crate::steam_merge::earlier_posts(channel_key, source, now, &merge);
        let Some((record, merged)) =
            crate::steam_merge::find(&posts, channel_key, source, entry, now, &merge)
        else {
            return Ok(None);
        };
        // Both parts were slimmed for `sent.json`, which keeps no template.
        let merged = crate::template::carried(entry, merged);
        let title = crate::js::to_string_or_empty(crate::js::get(entry, "title"));
        if self.dry_run {
            crate::out!(
                "[Dry Run] {label}: {} -> webhook (merged into message {}): {}",
                sanitize_url(source),
                record.message_id,
                sanitize_text(&title)
            );
            return Ok(Some(Sent::Yes));
        }
        let own = crate::forum::thread_of(&record.message_id, &record.discord_channel);
        match deliver::edit_webhook(
            &targets.webhook,
            targets.thread.as_deref().or(own),
            &record.message_id,
            &merged,
            targets
                .ping
                .as_ref()
                .and_then(|p| p.mention(&merged, source))
                .as_ref(),
            &self.cancel,
        )
        .await
        {
            Ok(()) => {
                crate::sent::update_entry(&record.message_id, &merged);
                crate::info!(
                    "Channel",
                    "{label}: {} merged into the earlier post {} instead of a new message",
                    sanitize_text(&title),
                    record.message_id
                );
                expert(
                    "delivery.merged",
                    json!({ "channel": label, "source": sanitize_url(source), "messageId": record.message_id }),
                );
                Ok(Some(Sent::Yes))
            }
            Err(SendError::Cancelled) => Err(Stop::Cancelled),
            // The earlier post may have it already: a post of its own could be
            // the second one. The same edit again does no harm.
            Err(SendError::Unconfirmed(why)) => {
                crate::warn!(
                    "Channel",
                    "{label}: {} may be in post {} now ({why}); tried again at the next check",
                    sanitize_text(&title),
                    record.message_id
                );
                Ok(Some(Sent::Failed))
            }
            Err(_) => {
                crate::warn!(
                    "Channel",
                    "{label}: could not merge {} into post {}; posting it separately",
                    sanitize_text(&title),
                    record.message_id
                );
                Ok(None)
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    async fn deliver(
        &self,
        channel_key: &str,
        identity: &str,
        label: &str,
        source: &str,
        target: Target,
        targets: &Targets,
        entry: &Value,
    ) -> Result<Sent, Stop> {
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let started = Instant::now();
        let title = crate::js::to_string(crate::js::or(&[
            crate::js::get(entry, "title"),
            crate::js::get(entry, "link"),
            crate::js::get(entry, "guid"),
            &json!("unknown"),
        ]));
        expert(
            "delivery.begin",
            json!({ "channel": label, "source": source, "target": target.kind(), "dryRun": self.dry_run }),
        );
        if target == Target::Webhook
            && let Some(sent) = self
                .merge_steam(channel_key, label, source, targets, entry)
                .await?
        {
            return Ok(sent);
        }
        if self.dry_run {
            let ping = match target {
                Target::Webhook => targets
                    .ping
                    .as_ref()
                    .and_then(|p| p.mention(entry, source))
                    .map(|m| format!(" (ping {})", m.line))
                    .unwrap_or_default(),
                Target::Telegram | Target::Slack | Target::Mattermost | Target::Json => {
                    String::new()
                }
            };
            crate::out!(
                "[Dry Run] {label}: {} -> {}{ping}: {}",
                sanitize_url(source),
                target.kind(),
                sanitize_text(&title)
            );
            expert(
                "delivery.simulated",
                json!({ "channel": label, "target": target.kind(), "dryRun": true }),
            );
            return Ok(Sent::Yes);
        }
        let result = match target {
            Target::Webhook => {
                deliver::send_webhook(
                    &targets.webhook,
                    targets.thread.as_deref(),
                    entry,
                    &targets.manner(
                        targets.ping.as_ref().and_then(|p| p.mention(entry, source)),
                        std::iter::once(entry),
                    ),
                    &self.cancel,
                )
                .await
            }
            .map(|message| {
                // Kept for later edits (`xfeeder rerender`, Steam merging).
                if let Some(message) = message {
                    crate::sent::record(channel_key, source, identity, &message, entry);
                }
            }),
            Target::Telegram => match &targets.telegram_now() {
                Some(tg) => deliver::send_telegram(tg, entry, &self.cancel).await,
                None => Ok(()),
            },
            Target::Slack | Target::Mattermost => {
                let hook = if target == Target::Slack {
                    &targets.slack
                } else {
                    &targets.mattermost
                };
                match hook {
                    Some(hook) => crate::hooks::send_chat(hook, entry, source, &self.cancel).await,
                    None => Ok(()),
                }
            }
            Target::Json => match &targets.json_webhook {
                Some(hook) => {
                    crate::hooks::send_json(hook, entry, source, label, &self.cancel).await
                }
                None => Ok(()),
            },
        };
        match &result {
            Ok(()) => crate::trouble::posted(label, target.kind(), None),
            Err(SendError::Unreachable(answer)) => {
                crate::trouble::posted(label, target.kind(), Some(answer));
            }
            Err(_) => {}
        }
        match result {
            Ok(()) => {
                expert(
                    "delivery.complete",
                    json!({ "channel": label, "target": target.kind(), "durationMs": started.elapsed().as_millis() as u64 }),
                );
                Ok(Sent::Yes)
            }
            Err(SendError::Cancelled) => Err(Stop::Cancelled),
            Err(SendError::Unreachable(message)) => {
                crate::error!(
                    "Channel",
                    "{label}: {} destination unreachable ({}); skipping its remaining entries this run. Check the Webhook/Thread/ChatID in config.json.",
                    target.kind(),
                    sanitize_text(&message)
                );
                expert(
                    "delivery.failed",
                    json!({ "channel": label, "target": target.kind(), "durationMs": started.elapsed().as_millis() as u64, "error": { "code": "TARGET_UNREACHABLE", "message": message } }),
                );
                Ok(Sent::Unreachable)
            }
            Err(SendError::Later(message)) => {
                self.report_later(label, &message);
                expert(
                    "delivery.failed",
                    json!({ "channel": label, "target": target.kind(), "durationMs": started.elapsed().as_millis() as u64, "error": { "code": "RATE_LIMITED", "message": message } }),
                );
                Ok(Sent::Unreachable)
            }
            Err(SendError::Gone) => Ok(Sent::Failed),
            Err(SendError::Unconfirmed(message)) => {
                let kept = !self.retry_unconfirmed();
                self.report_unconfirmed(label, target, &title, &message, kept);
                expert(
                    "delivery.failed",
                    json!({ "channel": label, "target": target.kind(), "durationMs": started.elapsed().as_millis() as u64, "error": { "code": "UNCONFIRMED", "message": message } }),
                );
                Ok(if kept {
                    Sent::Unconfirmed
                } else {
                    Sent::Failed
                })
            }
            Err(SendError::Failed(message) | SendError::Refused(message)) => {
                crate::error!(
                    "Channel",
                    "{label} send failed ({} -> {}): {}: {}",
                    sanitize_url(source),
                    target.kind(),
                    sanitize_text(&title),
                    sanitize_text(&message)
                );
                expert(
                    "delivery.failed",
                    json!({ "channel": label, "target": target.kind(), "durationMs": started.elapsed().as_millis() as u64, "error": { "message": message } }),
                );
                Ok(Sent::Failed)
            }
        }
    }

    /// Diagnostics: remember first-fetch times and report feed freshness and
    /// data anomalies (future dates, duplicate or missing identities).
    fn observe_entries(&self, channel: &Channel, source: &str, identified: &[&(String, Value)]) {
        if !crate::diagnostics::enabled() {
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let label = channel.label();
        let mut dates: Vec<i64> = Vec::new();
        let mut ids = std::collections::HashSet::new();
        let anomaly = |kind: &str, extra: Value| {
            let mut payload =
                json!({ "kind": kind, "channel": label, "url": sanitize_url(source) });
            if let (Value::Object(map), Value::Object(more)) = (&mut payload, extra) {
                map.extend(more);
            }
            crate::diagnostics::record("anomaly", payload);
        };
        {
            let mut seen = self.first_seen.lock().expect("lock");
            if seen.len() > 100_000 {
                let cutoff = now - 7 * 86_400_000;
                seen.retain(|_, at| *at > cutoff);
            }
            for (identity, entry) in identified {
                if identity.is_empty() {
                    anomaly(
                        "entry.no_identity",
                        json!({ "title": sanitize_text(&crate::js::to_string_or_empty(crate::js::get(entry, "title"))) }),
                    );
                    continue;
                }
                if !ids.insert(identity.clone()) {
                    anomaly(
                        "entry.duplicate_in_feed",
                        json!({ "id": sanitize_url(identity) }),
                    );
                }
                seen.entry(seen_key(source, identity)).or_insert(now);
                if let Some(date) = crate::js::get(entry, "isoDate")
                    .as_str()
                    .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                {
                    let ms = date.timestamp_millis();
                    let ahead = ms > now + 10 * 60_000;
                    // A free game announced for next week has its first day.
                    if ahead && entry.get("offer").is_none() {
                        anomaly(
                            "entry.future_date",
                            json!({ "id": sanitize_url(identity), "aheadMs": ms - now }),
                        );
                    }
                    if !ahead {
                        dates.push(ms.min(now));
                    }
                }
            }
        }
        dates.sort_unstable_by(|a, b| b.cmp(a));
        let mut gaps: Vec<i64> = dates
            .windows(2)
            .map(|w| w[0] - w[1])
            .filter(|g| *g > 0)
            .collect();
        gaps.sort_unstable();
        expert(
            "feed.freshness",
            json!({
                "channel": channel.label(), "url": source, "entries": identified.len(), "dated": dates.len(),
                "newestAgeMs": dates.first().map(|d| now - d),
                "medianGapMs": gaps.get(gaps.len() / 2),
            }),
        );
    }

    /// `Settings.OncePerChannel`: entries that another feed of the channel
    /// posted count as sent. Returns whether there were any.
    fn leave_out_posted(
        &self,
        channel: &Channel,
        cache: &mut Map<String, Value>,
        source: &str,
        kinds: &[Target],
        pending: &mut Vec<&(String, Value)>,
        ids: &FetchIds,
    ) -> bool {
        let mut any = false;
        pending.retain(|(identity, entry)| {
            let targets = Self::pending(cache, source, identity, kinds);
            let mut left = targets.len();
            for target in targets {
                let kind = target.kind();
                let key = &channel.cache_key;
                let posted = &self.posted;
                if !posted.by_another(key, kind, source, identity, entry) {
                    continue;
                }
                let title = crate::js::to_string_or_empty(crate::js::get(entry, "title"));
                crate::info!(
                    "Channel",
                    "{}: {} of {} was posted from another feed of the channel (Settings.OncePerChannel)",
                    channel.label(),
                    sanitize_text(&title),
                    sanitize_url(source)
                );
                Self::count_as_sent(cache, source, target, identity, ids);
                (any, left) = (true, left - 1);
            }
            left > 0
        });
        any
    }

    /// Adds the entry to the feed's history for `target`; `false`: it is
    /// there.
    fn count_as_sent(
        cache: &mut Map<String, Value>,
        source: &str,
        target: Target,
        identity: &str,
        ids: &FetchIds,
    ) -> bool {
        let name = format!("{source}::{}", target.kind());
        let existing = cache.get(&name).and_then(Value::as_array);
        let existing = existing.cloned().unwrap_or_default();
        let known = |id: &str| existing.iter().any(|v| v.as_str() == Some(id));
        if known(identity) {
            return false;
        }
        let alias = ids.aliases.get(identity).filter(|alias| !known(alias));
        let new: Vec<Value> = std::iter::once(json!(identity))
            .chain(alias.map(|alias| json!(alias)))
            .collect();
        let list = crate::state::push_cache_keeping(&existing, &new, CACHE_LIMIT, &ids.keep);
        cache.insert(name, Value::Array(list));
        true
    }

    /// The entry with the game, repository or package it is about, when its
    /// title does not say it (`Settings.PostSubject`).
    async fn with_subject(&self, source: &str, entry: &Value) -> Option<Value> {
        if self.dry_run {
            return None;
        }
        let root = &self.config().root;
        self.subjects
            .attach(root, source, entry, &self.cancel)
            .await
    }

    /// Diagnostics: publication → first fetch → Discord for one delivery.
    fn observe_sent(
        &self,
        channel: &Channel,
        source: &str,
        target: Target,
        identity: &str,
        entry: &Value,
    ) {
        if !crate::diagnostics::enabled() || self.dry_run {
            return;
        }
        let now = chrono::Utc::now().timestamp_millis();
        let seen = self
            .first_seen
            .lock()
            .expect("lock")
            .get(&seen_key(source, identity))
            .copied();
        let published = crate::js::get(entry, "isoDate")
            .as_str()
            .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
            .map(|d| d.timestamp_millis())
            // A future publication date says nothing about our latency.
            .filter(|p| *p <= now + 10 * 60_000);
        expert(
            "latency.entry",
            json!({
                "channel": channel.label(), "url": source, "target": target.kind(),
                "title": crate::js::to_string_or_empty(crate::js::get(entry, "title")),
                "publishedAt": crate::js::get(entry, "isoDate"),
                "publishToSeenMs": published.zip(seen).map(|(p, s)| (s - p).max(0)),
                "seenToSentMs": seen.map(|s| now - s),
                "publishToSentMs": published.map(|p| (now - p).max(0)),
            }),
        );
    }

    /// The page `url` leads to the feed `source`, and led to another address
    /// before (`FoundFeed::former`): what was sent from there counts here.
    async fn follow_feed(
        &self,
        channel: &Channel,
        bucket_key: &str,
        url: &str,
        source: &str,
        items: &[Value],
    ) -> Result<(), Stop> {
        let former = self.state.found_feed(url).map(|found| found.former);
        let Some(former) = former.filter(|former| !former.is_empty() && former != source) else {
            return Ok(());
        };
        let names: Vec<(String, String)> = history_keys(&former)
            .into_iter()
            .zip(history_keys(source))
            .collect();
        let bucket = |root: &Map<String, Value>, name: &str| {
            root.get(bucket_key)
                .and_then(|bucket| bucket.get(name))
                .cloned()
                .unwrap_or(Value::Null)
        };
        let has_former = self
            .state
            .delivery
            .read(|root| names.iter().any(|(old, _)| !bucket(root, old).is_null()));
        if !has_former {
            return Ok(());
        }
        let entries = crate::parsers::finish(source, items.to_vec());
        let aliases = guid_aliases(&entries, false);
        let listed: Vec<histories::Listed> = entries
            .iter()
            .map(|entry| {
                let id = entry_identity(entry, false);
                let alias = aliases.get(&id).cloned();
                let former = crate::moved::former_identities(entry).map(str::to_string);
                let date = crate::js::trimmed_str(crate::js::get(entry, "isoDate"));
                histories::Listed {
                    ids: std::iter::once(id).chain(alias).chain(former).collect(),
                    date: date.map(str::to_string),
                }
            })
            .filter(|entry| !entry.ids[0].is_empty())
            .collect();
        let followed = self.state.delivery.with(|root| {
            let mut followed = false;
            for (old, new) in &names {
                let (before, own) = (bucket(root, old), bucket(root, new));
                let real = real_history(source, Some(&crate::state::unpacked(&own)));
                if let Some(list) = histories::follow(&before, &own, real, &listed, CACHE_LIMIT) {
                    root[bucket_key][new] = list;
                    // The old address keeps its own only when it is a feed
                    // of the channel, too.
                    if !channel.feeds.contains(&former)
                        && let Some(bucket) = root[bucket_key].as_object_mut()
                    {
                        bucket.shift_remove(old);
                    }
                    followed = true;
                }
            }
            followed
        })?;
        if !followed {
            return Ok(());
        }
        crate::info!(
            "Channel",
            "{}: the feed of {} is now {}; the history of {} goes on there",
            channel.label(),
            sanitize_url(url),
            sanitize_url(source),
            sanitize_url(&former)
        );
        if !self.dry_run {
            self.state.delivery.save().await?;
        }
        Ok(())
    }

    /// Feeds of the channel whose address was corrected in config.json
    /// (`State::is_corrected`): their histories and saved entries go on under
    /// the new one, so that nothing is posted again or lost.
    async fn keep_corrected(&self, channel: &Channel, bucket_key: &str) -> Result<(), Stop> {
        let key = channel.cache_key.clone();
        if !self.corrected.lock().expect("lock").insert(key) {
            return Ok(());
        }
        let source = |name: &String| {
            let kinds = Target::ALL.iter().map(|t| format!("::{}", t.kind()));
            let mut kinds = kinds.filter_map(|kind| name.strip_suffix(&kind).map(str::to_string));
            kinds.next().unwrap_or_else(|| name.clone())
        };
        let known: HashSet<String> = self.state.delivery.read(|root| {
            let bucket = root.get(bucket_key).and_then(Value::as_object);
            bucket.into_iter().flat_map(Map::keys).map(source).collect()
        });
        // Every address a feed of the channel has its history under.
        let feeds: Vec<(&String, Vec<String>)> = channel
            .feeds
            .iter()
            .map(|feed| {
                let found = self.state.found_feed(feed);
                let found = found
                    .into_iter()
                    .flat_map(|found| [found.url, found.former]);
                let page = crate::feed::page_feed(feed);
                (
                    feed,
                    std::iter::once(feed.clone())
                        .chain(found)
                        .chain(page)
                        .collect(),
                )
            })
            .collect();
        let mut gone: Vec<&String> = known
            .iter()
            .filter(|old| !feeds.iter().any(|(_, addresses)| addresses.contains(old)))
            .collect();
        let new = feeds
            .iter()
            .filter(|(_, addresses)| !addresses.iter().any(|a| known.contains(a)));
        let mut moves: Vec<(&String, &String)> = Vec::new();
        for (feed, _) in new {
            let old = gone
                .iter()
                .position(|old| self.state.is_corrected(old, feed, now_ms()));
            if let Some(old) = old {
                moves.push((gone.swap_remove(old), feed));
            }
        }
        if moves.is_empty() {
            return Ok(());
        }
        self.state.delivery.with(|root| {
            let Some(bucket) = root.get_mut(bucket_key).and_then(Value::as_object_mut) else {
                return;
            };
            for (old, new) in &moves {
                for (from, to) in history_keys(old).into_iter().zip(history_keys(new)) {
                    if let Some(ids) = bucket.shift_remove(&from) {
                        bucket.insert(to, histories::readdressed(ids, old, new));
                    }
                }
            }
        })?;
        for (old, new) in moves {
            self.state.copy_feed_items(old, new);
            let place = |url: &String| crate::held::place(&channel.cache_key, url);
            let waiting = self.state.feed_items(&place(old));
            if !waiting.is_empty() {
                self.state.hold(&place(old), &[]);
                self.state
                    .hold(&place(new), &crate::held::readdressed(waiting, old, new));
            }
            crate::sent::readdress(bucket_key, old, new);
            crate::info!(
                "Channel",
                "{}: {} is {} at a corrected address; its history goes on",
                channel.label(),
                sanitize_url(new),
                sanitize_url(old)
            );
        }
        if !self.dry_run {
            self.state.delivery.save().await?;
        }
        Ok(())
    }

    /// A feed without entries (a new blog, a repository without releases, no
    /// sale today) was checked for the first time: what comes later is new,
    /// not the feed's first list (`baseline`). The mark says when that was.
    async fn note_empty(
        &self,
        bucket_key: &str,
        source: &str,
        kinds: &[Target],
    ) -> Result<(), Stop> {
        let mut history = self.source_history(bucket_key, source)?;
        if real_history(source, history.get(source)) {
            return Ok(());
        }
        let mark = json!(format!("{CHECKED}:{}", now_ms()));
        let mut noted = false;
        for target in kinds {
            let name = format!("{source}::{}", target.kind());
            let list = history.get(&name);
            if !real_history(source, list) {
                let own = list
                    .and_then(Value::as_array)
                    .map_or(&[][..], Vec::as_slice);
                let list = push_cache(own, std::slice::from_ref(&mark), CACHE_LIMIT);
                history.insert(name, Value::Array(list));
                noted = true;
            }
        }
        if noted {
            self.persist(bucket_key, &history).await?;
        }
        Ok(())
    }

    /// The first entries of a feed that had none (`note_empty`): those from
    /// before that check are not news, the feed only failed to list them.
    /// Returns whether there were any.
    fn seen_when_empty(
        cache: &mut Map<String, Value>,
        source: &str,
        kinds: &[Target],
        identified: &[(String, Value)],
        keep: &std::collections::HashSet<String>,
    ) -> bool {
        /// Dates without a time, other time zones, a post written before.
        const GRACE_MS: i64 = 36 * 3_600_000;
        /// More entries without a date than this at once are a whole list.
        const UNDATED_MAX: usize = 5;
        let now = chrono::Utc::now().timestamp_millis();
        let own = crate::text::normalize_link(source);
        let mut any = false;
        for target in kinds {
            let list = cache.get(&format!("{source}::{}", target.kind()));
            let mut ids = list
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .filter(|id| *id != own);
            let (Some(only), None) = (ids.next(), ids.next()) else {
                continue;
            };
            let Some(checked) = only
                .strip_prefix(CHECKED)
                .and_then(|rest| rest.strip_prefix(':')?.parse::<i64>().ok())
            else {
                continue;
            };
            let date = |entry: &Value| {
                let date = crate::js::get(entry, "isoDate").as_str()?;
                let date = chrono::DateTime::parse_from_rfc3339(date).ok()?;
                Some(date.timestamp_millis())
            };
            let entries = || identified.iter().filter(|(id, _)| !id.is_empty());
            // An entry without a date has the time of this check.
            let undated = |entry: &Value| date(entry).is_none_or(|date| date > now - 120_000);
            let whole = entries().filter(|(_, entry)| undated(entry)).count() > UNDATED_MAX;
            let before: Vec<&(String, Value)> = entries()
                .filter(|(_, entry)| {
                    (whole && undated(entry))
                        || date(entry).is_some_and(|date| date < checked - GRACE_MS)
                })
                .collect();
            any |= Self::record_seen(cache, source, &[*target], &before, keep);
        }
        any
    }

    /// First sight of a feed for a destination (no delivery history and no
    /// legacy bucket): record its current entries as seen, except the newest
    /// `FirstRunSend`, so a new feed, a new destination or an edited channel
    /// (whose cache key changes) does not replay the whole feed.
    #[allow(clippy::too_many_arguments)]
    async fn baseline(
        &self,
        channel: &Channel,
        cache: &mut Map<String, Value>,
        source: &str,
        identified: &[(String, Value)],
        accepted: &[bool],
        kinds: &[Target],
        bucket_key: &str,
        ids: &FetchIds,
    ) -> Result<(), Stop> {
        let (aliases, keep) = (&ids.aliases, &ids.keep);
        let has_history = |value: Option<&Value>| real_history(source, value);
        if has_history(cache.get(source)) {
            return Ok(()); // legacy single bucket, migrated by `pending`
        }
        let fresh: Vec<Target> = kinds
            .iter()
            .copied()
            .filter(|t| !has_history(cache.get(&format!("{source}::{}", t.kind()))))
            .collect();
        let (send, mut seen) =
            first_check_split(identified, accepted, channel.first_run_send, aliases);
        // An only entry without a link of its own has the feed's address for
        // an id, which alone is no history: the next check would be a first
        // check again, and mark what is new as seen.
        let own = crate::text::normalize_link(source);
        if !identified.is_empty() && identified.iter().all(|(id, _)| *id == own) {
            seen.push(json!(CHECKED));
        }
        if fresh.is_empty() || seen.is_empty() {
            return Ok(());
        }
        for target in &fresh {
            cache.insert(
                format!("{source}::{}", target.kind()),
                Value::Array(crate::state::push_cache_keeping(
                    &[],
                    &seen,
                    CACHE_LIMIT,
                    keep,
                )),
            );
        }
        let kinds: Vec<&str> = fresh.iter().map(|t| t.kind()).collect();
        crate::info!(
            "Channel",
            "{}{}: first check of {} for {}: {} existing entries marked as seen, newest {} will be sent (FirstRunSend)",
            if self.dry_run { "[Dry Run] " } else { "" },
            channel.label(),
            sanitize_url(source),
            kinds.join("+"),
            identified.len() - send.len(),
            send.len()
        );
        // (A post must not be known before the rest is: after a crash that
        // would be new.)
        match send.is_empty() {
            true => self.persist_soon(bucket_key, cache).await,
            false => self.persist(bucket_key, cache).await,
        }
    }

    /// One source's delivery history (`history_keys`) in a channel's bucket,
    /// copied out of the live state to work on.
    fn source_history(&self, bucket_key: &str, source: &str) -> Result<Map<String, Value>, Stop> {
        Ok(self.state.delivery.with(|root| {
            let mut history = Map::new();
            if let Some(channel) = root.get(bucket_key).and_then(Value::as_object) {
                for key in history_keys(source) {
                    if let Some(value) = channel.get(&key) {
                        history.insert(key, crate::state::unpacked(value));
                    }
                }
            }
            history
        })?)
    }

    /// The channel with a `FirstRunSend` of one, at least, for a feed that
    /// somebody has just added and wants to see at work.
    fn with_first<'a>(&self, channel: &'a Channel, feed: &str) -> Cow<'a, Channel> {
        let mut wanted = self.first_posts.lock().expect("lock");
        wanted.retain(|_, until| *until > now_ms());
        if channel.first_run_send > 0 || !wanted.contains_key(feed) {
            return Cow::Borrowed(channel);
        }
        Cow::Owned(Channel {
            first_run_send: 1,
            ..channel.clone()
        })
    }

    /// What was posted lately (`once`), for the next run.
    fn keep_posted(&self, root: &mut Map<String, Value>) {
        let posted = self.posted.kept();
        if posted.as_array().is_some_and(|posts| !posts.is_empty()) {
            let meta = root.entry(META_KEY).or_insert_with(|| json!({}));
            if meta.is_object() {
                meta["posted"] = posted;
            }
        }
    }

    /// Writes one source's history (`source_history`) back into the live
    /// state and saves it.
    async fn persist(&self, bucket_key: &str, cache: &Map<String, Value>) -> Result<(), Stop> {
        if self.dry_run {
            return Ok(());
        }
        self.unsaved.store(false, Ordering::SeqCst);
        self.record(bucket_key, cache)?;
        self.save_histories().await
    }

    /// The same for the first check of a feed of which nothing is posted. The
    /// file has the histories of all channels: a new channel with 330 feeds
    /// wrote its 2.8 MB 330 times, for 54 seconds. Saved every few seconds, with
    /// whatever is saved next and at the end of the check at the latest; lost
    /// before that, the next check is the first one.
    async fn persist_soon(&self, bucket_key: &str, cache: &Map<String, Value>) -> Result<(), Stop> {
        let last = *self.saved_at.lock().expect("lock");
        if self.dry_run || last.is_none_or(|last| last.elapsed() >= SAVE_SOON) {
            return self.persist(bucket_key, cache).await;
        }
        self.record(bucket_key, cache)?;
        self.unsaved.store(true, Ordering::SeqCst);
        Ok(())
    }

    fn record(&self, bucket_key: &str, cache: &Map<String, Value>) -> Result<(), Stop> {
        self.history_writes.fetch_add(1, Ordering::Relaxed);
        let packs = self.state.delivery.packs();
        self.state.delivery.with(|root| {
            self.keep_posted(root);
            let channel = root
                .entry(bucket_key.to_string())
                .or_insert_with(|| Value::Object(Map::new()));
            if !channel.is_object() {
                *channel = Value::Object(Map::new());
            }
            let channel = channel.as_object_mut().expect("object");
            for (key, value) in cache {
                let value = packs
                    .then(|| crate::state::packed_copy(value))
                    .flatten()
                    .unwrap_or_else(|| value.clone());
                channel.insert(key.clone(), value);
            }
        })?;
        Ok(())
    }

    async fn save_histories(&self) -> Result<(), Stop> {
        let started = Instant::now();
        self.state.delivery.save().await?;
        *self.saved_at.lock().expect("lock") = Some(Instant::now());
        let elapsed = started.elapsed().as_millis() as u64;
        if elapsed >= 1000 {
            crate::warn!(
                "Delivery cache",
                "Delivery cache write was slow ({elapsed}ms)"
            );
        }
        Ok(())
    }

    /// Records entries as seen where a destination does not have them yet.
    /// Returns whether one was new to any.
    fn record_seen(
        cache: &mut Map<String, Value>,
        source: &str,
        kinds: &[Target],
        entries: &[&(String, Value)],
        keep: &std::collections::HashSet<String>,
    ) -> bool {
        let mut new = false;
        for target in kinds {
            let ids: Vec<Value> = entries
                .iter()
                .filter(|(id, _)| Self::pending(cache, source, id, &[*target]).contains(target))
                .map(|(id, _)| json!(id))
                .collect();
            if ids.is_empty() {
                continue;
            }
            let name = format!("{source}::{}", target.kind());
            let bucket = cache.get(&name).and_then(Value::as_array);
            let list = crate::state::push_cache_keeping(
                bucket.map_or(&[], Vec::as_slice),
                &ids,
                CACHE_LIMIT,
                keep,
            );
            cache.insert(name, Value::Array(list));
            new = true;
        }
        new
    }

    /// Deliver up to `RequestSend` pending entries of one source, oldest
    /// first; every confirmed delivery is persisted before the next one.
    /// With `collect`, the pending entries (all of them, with an identity)
    /// go there instead, for a digest; the history is kept as usual.
    #[allow(clippy::too_many_arguments)]
    async fn process(
        &self,
        channel: &Channel,
        cache: &mut Map<String, Value>,
        source: &str,
        entries: Vec<Value>,
        targets: &Targets,
        discord: bool,
        collect: Option<&mut Gathered>,
    ) -> Result<Processed, Stop> {
        let history_writes = self.history_writes.load(Ordering::Relaxed);
        let kinds = targets.list();
        let label = channel.label();
        let bucket_key = self.bucket_key(channel);
        let mut entries = if discord {
            entries
        } else {
            crate::parsers::finish(source, entries)
        };
        let given = crate::free_games::is_api(source) || crate::steam_wishlist::is_url(source);
        let store = entries.iter().any(crate::steam_new::is_entry);
        let ends = crate::free_games::may_end(&entries);
        let mut told: Vec<(String, Value)> = Vec::new();
        if given || store || ends {
            let ids: Vec<&str> = kinds
                .iter()
                .filter_map(|target| cache.get(&format!("{source}::{}", target.kind())))
                .filter_map(Value::as_array)
                .flatten()
                .filter_map(Value::as_str)
                .collect();
            if given {
                let starts = crate::free_games::starts();
                crate::free_games::given_again(&mut entries, &ids, starts);
            }
            if store {
                crate::steam_new::since_then(&mut entries, &ids);
            }
            if ends {
                let now = chrono::Utc::now().timestamp();
                let late = crate::free_games::ending(&mut entries, &ids, now);
                told.extend(late.into_iter().map(|id| (id, Value::Null)));
            }
        }
        let fetched = entries.len();
        // Ids of everything the feed lists now (filtered or not): history
        // trimming never drops these.
        let mut keep: std::collections::HashSet<String> = entries
            .iter()
            .map(|e| entry_identity(e, discord))
            .filter(|id| !id.is_empty())
            .collect();
        let aliases = guid_aliases(&entries, discord);
        keep.extend(aliases.values().cloned());
        // History decisions (shared links, first check, guid aliases) see
        // everything the feed lists; the filter only decides what is sent.
        // A first check with `MaxAgeHours` used to leave the older entries
        // unrecorded, and an edit (`updated` moving) later posted them.
        let now = chrono::Utc::now().timestamp_millis();
        let mut identified: Vec<(String, Value)> = entries
            .into_iter()
            .map(|e| (entry_identity(&e, discord), e))
            .collect();
        let sent_guid = |link: &str| sent_guid(&channel.cache_key, source, link);
        if stabilize_shared_links(cache, source, &kinds, &mut identified, &label, &sent_guid) {
            self.persist(&bucket_key, cache).await?;
        }
        keep.extend(identified.iter().map(|(id, _)| id.clone()));
        let accepted: Vec<bool> = identified
            .iter()
            .map(|(_, e)| {
                let filter = channel.filter.as_ref();
                filter.is_none_or(|f| f.accepts(e, source, now))
            })
            .collect();
        let kept = accepted.iter().filter(|a| **a).count();
        if kept != fetched {
            expert(
                "channel.feed.filtered",
                json!({ "channel": label, "url": source, "fetched": fetched, "kept": kept }),
            );
        }
        let shown: Vec<&(String, Value)> = identified
            .iter()
            .zip(&accepted)
            .filter(|(_, a)| **a)
            .map(|(e, _)| e)
            .collect();
        self.observe_entries(channel, source, &shown);
        let ids = FetchIds { aliases, keep };
        self.baseline(
            channel,
            cache,
            source,
            &identified,
            &accepted,
            &kinds,
            &bucket_key,
            &ids,
        )
        .await?;
        let FetchIds { aliases, keep } = &ids;
        // (`GiveawayEnds`: found in its last hours, a game needs no reminder.)
        let told: Vec<&(String, Value)> = told.iter().collect();
        if !told.is_empty() && Self::record_seen(cache, source, &kinds, &told, keep) {
            self.persist(&bucket_key, cache).await?;
        }
        if Self::seen_when_empty(cache, source, &kinds, &identified, keep) {
            self.persist(&bucket_key, cache).await?;
        }
        if adopt_former_identities(cache, source, &kinds, &identified, keep) {
            self.persist(&bucket_key, cache).await?;
        }
        if sync_guid_aliases(cache, source, &kinds, &identified, aliases, keep, &label) {
            self.persist(&bucket_key, cache).await?;
        }
        let old: Vec<&(String, Value)> = identified
            .iter()
            .filter(|(id, entry)| !id.is_empty() && crate::moved::is_old(entry))
            .collect();
        if !old.is_empty() && Self::record_seen(cache, source, &kinds, &old, keep) {
            self.persist(&bucket_key, cache).await?;
        }
        let mut pending: Vec<&(String, Value)> = identified
            .iter()
            .zip(&accepted)
            .filter(|(_, a)| **a)
            .map(|(e, _)| e)
            .filter(|(id, _)| !Self::pending(cache, source, id, &kinds).is_empty())
            .collect();
        // Oldest first, so a long backlog (after downtime) loses nothing off
        // the end of a rolling feed; undated entries keep their feed place.
        oldest_first(&mut pending);
        if crate::once::enabled(&self.config().root)
            && self.leave_out_posted(channel, cache, source, &kinds, &mut pending, &ids)
        {
            self.persist(&bucket_key, cache).await?;
        }
        // What a page without a feed shows anew may be old (`page_links`).
        let mut old = Vec::new();
        let undated = pending
            .iter()
            .filter(|(_, entry)| !self.dry_run && crate::page_links::is_undated(entry));
        for one in undated.take(crate::page_links::ASKED) {
            if crate::page_links::is_old(&one.1, &self.cancel).await {
                old.push(*one);
            }
        }
        if !old.is_empty() {
            Self::record_seen(cache, source, &kinds, &old, keep);
            pending.retain(|e| !old.iter().any(|o| std::ptr::eq(*o, *e)));
            self.persist(&bucket_key, cache).await?;
        }
        if let Some(guard) = RepostGuard::from_root(&self.config().root) {
            let stale = stale_pending(&guard, &pending, kept, now);
            if !stale.is_empty() {
                Self::record_seen(cache, source, &kinds, &stale, keep);
                crate::warn!(
                    "Channel",
                    "{}{}: {} of {} entries of {} look new at once (changed links or ids?); {} older than {} h recorded as seen, not posted (Settings.RepostGuard)",
                    if self.dry_run { "[Dry Run] " } else { "" },
                    label,
                    pending.len(),
                    kept,
                    sanitize_url(source),
                    stale.len(),
                    guard.max_age_ms / 3_600_000
                );
                expert(
                    "channel.feed.repost_guard",
                    json!({ "channel": label, "url": source, "pending": pending.len(), "kept": kept, "recordedAsSeen": stale.len() }),
                );
                pending.retain(|e| !stale.iter().any(|s| std::ptr::eq(*s, *e)));
                self.persist(&bucket_key, cache).await?;
            }
        }
        expert(
            "channel.feed.pending",
            json!({ "channel": label, "url": source, "fetched": kept, "pending": pending.len() }),
        );
        // Something new may wait for the targets that have had their digest.
        let others = !targets.later.is_empty();
        if pending.is_empty() {
            let unchanged = self.history_writes.load(Ordering::Relaxed) == history_writes;
            return Ok(Processed {
                failed: false,
                settled: unchanged && !others,
                waits: others,
            });
        }
        let gather = |gathered: &mut Gathered, pending: &[&(String, Value)]| {
            gathered.keep.insert(source.to_string(), keep.clone());
            gathered.entries.extend(
                pending
                    .iter()
                    .filter(|(identity, _)| !identity.is_empty())
                    .map(|(identity, entry)| Digested {
                        source: source.to_string(),
                        identity: identity.clone(),
                        alias: aliases.get(identity).cloned(),
                        entry: entry.clone(),
                    }),
            );
        };
        if let Some(gathered) = collect {
            gather(gathered, &pending);
            return Ok(Processed {
                failed: false,
                settled: false,
                waits: true,
            });
        }
        let mut failed = false;
        // Many at once: one message that lists them. What it did not take
        // (the other targets, one that was refused) is posted as usual, and
        // more than the messages of a check take waits for the next one.
        let mut later = false;
        if !discord
            && channel
                .digest_from
                .is_some_and(|from| pending.len() >= from)
        {
            let mut many = Gathered::default();
            gather(&mut many, &pending);
            digest_order(&mut many.entries);
            let most = MANY_MAX.max(channel.request_send).min(many.entries.len());
            let rest = many.entries.split_off(most);
            let due = DigestDue {
                // (Refused: one by one at once, not after some tries.)
                tries: DIGEST_TRIES,
                targets: Vec::new(),
            };
            (failed, _) = self
                .send_digest(channel, &bucket_key, targets, &many, &due, Heading::Many)
                .await?;
            *cache = self.source_history(&bucket_key, source)?;
            later = !rest.is_empty();
            pending.retain(|(id, _)| {
                !Self::pending(cache, source, id, &kinds).is_empty()
                    && !rest.iter().any(|entry| entry.identity == *id)
            });
        }
        let later = later || pending.len() > channel.request_send;
        let selected: Vec<&(String, Value)> =
            pending.into_iter().take(channel.request_send).collect();
        for one in &selected {
            let (identity, entry) = one;
            // No new post once the worker is stopping; the rest waits for
            // the next start.
            if self.stopping() {
                return Err(Stop::Cancelled);
            }
            // A page of a sitemap under its own name (never in a dry run:
            // nothing is fetched for it).
            let page_title = if self.dry_run {
                None
            } else {
                crate::og_image::with_page_title(entry, &self.cancel).await
            };
            let entry = page_title.as_ref().unwrap_or(entry);
            // An article of a page without a feed: what the list did not say.
            let page_head = if self.dry_run {
                None
            } else {
                crate::page_links::from_its_page(entry, &self.cancel).await
            };
            let entry = page_head.as_ref().unwrap_or(entry);
            // `OgImage`: the article page's preview image for an entry
            // without one.
            let page_image = if self.dry_run {
                None
            } else {
                let entries = identified.iter().map(|(_, entry)| entry);
                crate::og_image::with_page_image(&channel.raw, entry, entries, &self.cancel).await
            };
            let entry = page_image.as_ref().unwrap_or(entry);
            // `FullText`: the article's text for an entry with little text
            // of its own (never in a dry run either).
            let page_text = if self.dry_run {
                None
            } else {
                let entries = identified.iter().map(|(_, entry)| entry);
                crate::full_text::with_text(&channel.raw, source, entry, entries, &self.cancel)
                    .await
            };
            let entry = page_text.as_ref().unwrap_or(entry);
            // `Filters.MinDiscount`, `SkipExpired`: the feeds of deals seldom
            // say how much less it is and never that it is over, their pages
            // do.
            let filter = channel.filter.as_ref().filter(|_| page_text.is_some());
            if filter.is_some_and(|filter| filter.turns_down(entry, source, now)) {
                if Self::record_seen(cache, source, &kinds, &[*one], keep) {
                    self.persist(&bucket_key, cache).await?;
                }
                continue;
            }
            let entry = &self.with_working_image(entry).await;
            // `Replace`: the channel's corrections of what the post shows. What
            // was posted is remembered as the site wrote it.
            let written = entry;
            let corrected = channel.replace.as_ref();
            let corrected = corrected.and_then(|rules| rules.applied(entry));
            let entry = corrected.as_ref().unwrap_or(entry);
            // `Filters.ShowMatch`: where the text has the word that was asked
            // for.
            let filter = channel.filter.as_ref();
            let found = filter.and_then(|filter| filter.with_match(entry, source));
            let entry = found.as_ref().unwrap_or(entry);
            // `Template`: the channel's own text for the post.
            let templated = crate::template::attach(&channel.raw, entry);
            let entry = templated.as_ref().unwrap_or(entry);
            // `ImageProxy`: the image the post will show, through the relay.
            let proxied = crate::image_proxy::with_proxy(&self.config().root, &channel.raw, entry);
            let entry = proxied.as_ref().unwrap_or(entry);
            for target in Self::pending(cache, source, identity, &kinds) {
                if targets.is_unreachable(target) {
                    failed = true;
                    continue;
                }
                if self.dry_run
                    && self.dry_digested.lock().expect("lock").contains(&format!(
                        "{}\n{source}\n{identity}\n{}",
                        channel.cache_key,
                        target.kind()
                    ))
                {
                    continue;
                }
                let alias = aliases.get(identity.as_str());
                let title = crate::js::to_string_or_empty(crate::js::get(entry, "title"));
                let listed = vec![(source, identity.as_str(), alias)];
                let named = self.with_subject(source, entry).await;
                let note = self.note(&bucket_key, &label, target, &title, listed);
                let delivery = self.deliver(
                    &channel.cache_key,
                    identity,
                    &label,
                    source,
                    target,
                    targets,
                    named.as_ref().unwrap_or(entry),
                );
                let delivered = match &note {
                    Some(note) => note.during(delivery).await,
                    None => delivery.await,
                };
                let out = matches!(delivered, Ok(Sent::Yes | Sent::Unconfirmed));
                if let Some(note) = note.as_ref().filter(|_| !out) {
                    note.back().await;
                }
                let delivered = delivered?;
                if delivered == Sent::Yes {
                    self.observe_sent(channel, source, target, identity, entry);
                }
                if out {
                    self.posted
                        .note(&channel.cache_key, target.kind(), source, identity, written);
                }
                if delivered == Sent::Unconfirmed {
                    targets.mark_unreachable(target);
                    failed = true;
                }
                match delivered {
                    Sent::Yes | Sent::Unconfirmed if !identity.is_empty() => {
                        if Self::count_as_sent(cache, source, target, identity, &ids) {
                            self.persist(&bucket_key, cache).await?;
                        }
                    }
                    Sent::Yes | Sent::Unconfirmed => {}
                    Sent::Failed => failed = true,
                    Sent::Unreachable => {
                        targets.mark_unreachable(target);
                        failed = true;
                    }
                }
                if let Some(note) = note.filter(|_| out) {
                    note.recorded().await;
                }
                // Webhook calls pace themselves (`Settings.DiscordPacing`).
                let paced = target == Target::Webhook && crate::deliver::pacing();
                if !self.dry_run && !paced {
                    // Pace provider requests even after a failure. The pause
                    // comes after the history write: before it, a stop during
                    // the pause dropped a confirmed send from cache.json, and
                    // the entry was posted again after the restart.
                    self.sleep(SEND_DELAY).await?;
                }
            }
        }
        let total = kinds.len();
        let mut completed = 0;
        let mut partial = 0;
        for (identity, _) in &selected {
            if identity.is_empty() {
                continue;
            }
            let left = Self::pending(cache, source, identity, &kinds).len();
            if left == 0 {
                completed += 1;
            } else if left < total {
                partial += 1;
            }
        }
        crate::out!(
            "[Channel {}] {label}: {} completed {completed}/{} entries. Partial: {partial}.",
            channel.index + 1,
            sanitize_url(source),
            selected.len()
        );
        expert(
            "channel.feed.delivery_summary",
            json!({ "channel": label, "url": source, "completed": completed, "selected": selected.len(), "partial": partial, "dryRun": self.dry_run }),
        );
        Ok(Processed {
            failed,
            settled: false,
            waits: failed || later || others,
        })
    }

    /// `QuietHours.Digest`, `DigestFrom`: one message (more when long) that
    /// lists them, for each Discord and Telegram target with at least two
    /// to send. Every confirmed message records its entries as sent, all
    /// feeds in one history write, before the next message. An entry that two
    /// feeds have is listed once (`Settings.OncePerChannel`). Other targets,
    /// and the entries of a message that was refused, are left to the usual
    /// delivery. Returns whether a message failed, and the targets to try
    /// again at the next check: they cannot be reached now, which says
    /// nothing against the message.
    async fn send_digest(
        &self,
        channel: &Channel,
        bucket_key: &str,
        targets: &Targets,
        gathered: &Gathered,
        due: &DigestDue,
        heading: Heading,
    ) -> Result<(bool, Vec<Target>), Stop> {
        let label = channel.label();
        let digested = &gathered.entries;
        let once = crate::once::enabled(&self.config().root);
        let mut failed = false;
        let mut again = Vec::new();
        for target in targets.list() {
            if !matches!(target, Target::Webhook | Target::Telegram)
                || targets.is_unreachable(target)
                || !(due.targets.is_empty() || due.targets.contains(&target))
            {
                continue;
            }
            // Each with the same entry of other feeds behind it.
            let mut wanted: Vec<Vec<&Digested>> = Vec::new();
            for item in digested {
                let mut history = self.source_history(bucket_key, &item.source)?;
                if Self::pending(&mut history, &item.source, &item.identity, &[target]).is_empty() {
                    continue;
                }
                let listed = wanted
                    .iter_mut()
                    .find(|listed| once && listed.iter().any(|other| item.same(other)));
                match listed {
                    Some(listed) => listed.push(item),
                    None => wanted.push(vec![item]),
                }
            }
            if wanted.len() < 2 {
                continue;
            }
            let groups = match heading {
                Heading::Day => by_feed(&mut wanted, &channel.feeds),
                _ => Vec::new(),
            };
            let mut entries: Vec<Cow<Value>> = Vec::new();
            for listed in &wanted {
                let entry = &listed[0].entry;
                let named = self.with_subject(&listed[0].source, entry).await;
                let entry = named.map_or(Cow::Borrowed(entry), Cow::Owned);
                let corrected = channel.replace.as_ref();
                let corrected = corrected.and_then(|rules| rules.applied(&entry));
                entries.push(corrected.map_or(entry, Cow::Owned));
            }
            let entries: Vec<&Value> = entries.iter().map(AsRef::as_ref).collect();
            let messages = match target {
                Target::Webhook => deliver::digest_discord(&entries, heading, &groups),
                _ => deliver::digest_telegram(&entries, heading, &groups),
            };
            // Once for all of its messages.
            let mut mentioned = Vec::new();
            for (index, (text, members)) in messages.iter().enumerate() {
                if self.cancel.is_cancelled() {
                    return Err(Stop::Cancelled);
                }
                if index > 0 && !self.dry_run {
                    self.sleep(SEND_DELAY).await?;
                }
                let title = format!("a digest of {} entries", members.len());
                let shown = members.iter().flat_map(|&i| {
                    let sources = wanted[i].iter().map(|item| item.source.as_str());
                    sources.map(move |source| (i, source))
                });
                let shown: Vec<(usize, &str)> = shown.collect();
                let members: Vec<&Vec<&Digested>> = members.iter().map(|&i| &wanted[i]).collect();
                let listed = members
                    .iter()
                    .copied()
                    .flatten()
                    .map(|d| (d.source.as_str(), d.identity.as_str(), d.alias.as_ref()))
                    .collect();
                let note = self.note(bucket_key, &label, target, &title, listed);
                let sending = async {
                    if self.dry_run {
                        crate::out!(
                            "[Dry Run] {label}: digest of {} entries -> {}",
                            members.len(),
                            target.kind()
                        );
                        let mut listed = self.dry_digested.lock().expect("lock");
                        for item in members.iter().copied().flatten() {
                            listed.insert(format!(
                                "{}\n{}\n{}\n{}",
                                channel.cache_key,
                                item.source,
                                item.identity,
                                target.kind()
                            ));
                        }
                        Ok(())
                    } else if target == Target::Webhook {
                        let mention = targets.ping.as_ref().and_then(|ping| {
                            let shown = shown.iter().map(|(i, source)| (entries[*i], &**source));
                            ping.mention_for(&shown.collect::<Vec<_>>(), &mut mentioned)
                        });
                        deliver::send_webhook_digest(
                            &targets.webhook,
                            targets.thread.as_deref(),
                            text,
                            &targets.manner(
                                mention,
                                members.iter().copied().flatten().map(|item| &item.entry),
                            ),
                            &self.cancel,
                        )
                        .await
                    } else {
                        match &targets.telegram_now() {
                            Some(telegram) => {
                                deliver::send_telegram_digest(telegram, text, &self.cancel).await
                            }
                            None => Ok(()),
                        }
                    }
                };
                let result = match &note {
                    Some(note) => note.during(sending).await,
                    None => sending.await,
                };
                let unconfirmed = match &result {
                    Err(SendError::Unconfirmed(why)) => {
                        let kept = !self.retry_unconfirmed();
                        self.report_unconfirmed(&label, target, &title, why, kept);
                        kept
                    }
                    _ => false,
                };
                let out = unconfirmed || result.is_ok();
                if let Some(note) = note.as_ref().filter(|_| !out) {
                    note.back().await;
                }
                match result {
                    _ if out => {
                        // Each feed's history for this target, with the entries
                        // the message listed; written once for all of them.
                        let mut written = Map::new();
                        let name_of = |source: &str| format!("{source}::{}", target.kind());
                        for item in members.iter().copied().flatten() {
                            let name = name_of(&item.source);
                            if !written.contains_key(&name) {
                                let mut history = self.source_history(bucket_key, &item.source)?;
                                Self::pending(&mut history, &item.source, "", &[target]);
                                written.insert(
                                    name.clone(),
                                    history.remove(&name).unwrap_or(Value::Array(Vec::new())),
                                );
                            }
                            let none = std::collections::HashSet::new();
                            let keep = gathered.keep.get(&item.source).unwrap_or(&none);
                            let bucket = written[&name].as_array().cloned().unwrap_or_default();
                            let known = |id: &str| bucket.iter().any(|v| v.as_str() == Some(id));
                            if !known(&item.identity) {
                                let mut ids = vec![json!(item.identity)];
                                ids.extend(
                                    item.alias.iter().filter(|a| !known(a)).map(|a| json!(a)),
                                );
                                written.insert(
                                    name,
                                    Value::Array(crate::state::push_cache_keeping(
                                        &bucket,
                                        &ids,
                                        CACHE_LIMIT,
                                        keep,
                                    )),
                                );
                            }
                        }
                        for item in members.iter().map(|listed| listed[0]) {
                            let (key, kind) = (&channel.cache_key, target.kind());
                            self.posted
                                .note(key, kind, &item.source, &item.identity, &item.entry);
                        }
                        self.persist(bucket_key, &written).await?;
                        if let Some(note) = &note {
                            note.recorded().await;
                        }
                        if unconfirmed {
                            targets.mark_unreachable(target);
                            failed = true;
                            break;
                        }
                        crate::info!(
                            "Channel",
                            "{label}: digest of {} entries sent to {}",
                            members.len(),
                            target.kind()
                        );
                    }
                    Err(SendError::Cancelled) => return Err(Stop::Cancelled),
                    result => {
                        failed = true;
                        let error = result.err();
                        let tried = due.tries >= DIGEST_TRIES;
                        match &error {
                            Some(SendError::Later(message)) => self.report_later(&label, message),
                            Some(SendError::Unreachable(message)) => crate::error!(
                                "Channel",
                                "{label}: {} destination unreachable ({}); skipping its remaining entries this run.",
                                target.kind(),
                                sanitize_text(message)
                            ),
                            Some(SendError::Failed(_) | SendError::Unconfirmed(_)) if !tried => {
                                crate::error!(
                                    "Channel",
                                    "{label}: digest to {} failed; it is tried again at the next check",
                                    target.kind()
                                );
                            }
                            _ => {
                                crate::error!(
                                    "Channel",
                                    "{label}: digest to {} failed; its entries are posted one by one",
                                    target.kind()
                                );
                                // (And when they fail, too, it was not the
                                // digest: it is what is sent in the end.)
                                if !matches!(error, Some(SendError::Refused(_))) {
                                    again.push(target);
                                }
                                break;
                            }
                        }
                        targets.mark_unreachable(target);
                        again.push(target);
                        break;
                    }
                }
            }
        }
        Ok((failed, again))
    }

    pub async fn run_channel(&self, channel: &Channel) -> Result<ChannelResult, Stop> {
        self.check(channel, None).await
    }

    /// One check of a channel. `until`: the end of its quiet hours (ms); it
    /// only collects what comes in until then (`held.rs`).
    async fn check(&self, channel: &Channel, until: Option<u64>) -> Result<ChannelResult, Stop> {
        let started = Instant::now();
        let label = channel.label();
        let config = self.config();
        expert(
            "channel.process.begin",
            json!({ "index": channel.index + 1, "channel": label, "feedCount": channel.feeds.len(), "dryRun": self.dry_run }),
        );
        let Some(_checking) = self.begin(channel).await? else {
            return Ok(ChannelResult {
                failure: None,
                next_due_ms: None,
                next_round_ms: None,
                collected: until.is_some(),
                collects: channel.collects(),
                round: None,
            });
        };
        let bucket_key = self.bucket_key(channel);
        // Each source is processed on a copy of its own history, written back
        // after every confirmed send (`persist`). A copy of the whole channel
        // took as much memory again as its history (25 MB for 102 feeds with
        // 2,000 ids each), and every send copied it again.
        self.state.delivery.with(|_| ())?;
        self.keep_corrected(channel, &bucket_key).await?;
        let mut failure: Option<String> = None;

        let discord_key = format!("{}|discord", channel.cache_key);
        let discord_due = channel.adaptive.is_none()
            || self
                .feed_due
                .lock()
                .expect("lock")
                .get(&discord_key)
                .is_none_or(|due| *due <= now_ms());
        let posts = until.is_none();
        if let Some(discord) = channel.discord.as_ref().filter(|_| discord_due && posts) {
            if channel.adaptive.is_some() {
                self.feed_due
                    .lock()
                    .expect("lock")
                    .insert(discord_key, now_ms() + channel.time_checker * 60_000);
            }
            let targets = Targets::new(
                channel.discord_webhook(),
                channel.discord_thread(),
                channel.telegram.clone(),
                channel.ping.clone(),
                &channel.raw,
            );
            if targets.list().is_empty() {
                crate::warn!(
                    "Channel",
                    "[Channel {}] {label}: Discord source has no delivery target configured.",
                    channel.index + 1
                );
            } else {
                match deliver::read_discord(discord, &self.cancel).await {
                    Ok((messages, error)) => {
                        failure = failure.or(error);
                        if self
                            .process(
                                channel,
                                &mut self.source_history(&bucket_key, "discord")?,
                                "discord",
                                messages,
                                &targets,
                                true,
                                None,
                            )
                            .await?
                            .failed
                        {
                            failure.get_or_insert_with(|| "Discord delivery failed".into());
                        }
                    }
                    Err(_) => return Err(Stop::Cancelled),
                }
            }
        }

        let own = tokio::sync::Mutex::new(());
        let browser = match config.overtakes_slow() {
            true => {
                let limit = config.max_concurrent_channels().clamp(1, 8);
                &self.browsers[self.runs.fetch_add(1, Ordering::Relaxed) % limit]
            }
            false => &own,
        };
        let pipeline = Pipeline {
            config: &config,
            state: &self.state,
            circuit: &self.circuit,
            base: &self.base,
            cancel: &self.cancel,
            browser: Some(browser),
        };
        // One instance per channel run: an unreachable destination is
        // skipped for every remaining feed of this channel.
        let mut targets = Targets::new(
            channel.webhook.clone(),
            channel.thread.clone(),
            channel.telegram.clone(),
            channel.ping.clone(),
            &channel.raw,
        )
        .with_hooks(channel);
        let (next_due, next_round) = (AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX));
        let wake_at = |due: u64| {
            let next = match crate::adaptive::is_round(due, &channel.cache_key) {
                true => &next_round,
                false => &next_due,
            };
            next.fetch_min(due, Ordering::Relaxed);
        };
        let max_ms = channel.time_checker * 60_000;
        // `QuietHours.Digest`: the first run after the quiet window gathers
        // the new entries of every feed first, sends them as one digest, and
        // then delivers as usual what the digest did not take (one entry, the
        // other targets, a digest that failed).
        let digest = posts
            .then(|| {
                let mut due = self.digest_due.lock().expect("lock");
                due.remove(&channel.cache_key)
            })
            .flatten()
            .filter(|_| {
                channel.digest_at.is_some() || channel.quiet.is_some_and(|quiet| quiet.digest())
            });
        if let Some(due) = &digest
            && channel.digest_at.is_some()
            && !due.targets.is_empty()
        {
            targets.later = targets.all();
            targets.later.retain(|target| !due.targets.contains(target));
        }
        let mut digested = Gathered::default();
        let mut gathered: Vec<(&String, usize, String, Vec<Value>)> = Vec::new();
        let (mut read, mut unread) = (false, false);
        let sites = Sites::of(&channel.feeds);
        // Diagnostics look at every entry at every check.
        let may_skip = digest.is_none() && !crate::diagnostics::enabled();
        // By number: a closure over `&String` makes the future of the check
        // "not general enough" to be spawned (rust-lang/rust#110338).
        let readings = (0..channel.feeds.len()).filter_map(|feed| {
            let url = &channel.feeds[feed];
            if !posts && !crate::held::is_log(url) {
                return None;
            }
            let several = config.in_several.contains(url);
            let follows = channel.borrowed.get(url).copied().filter(|_| several);
            if channel.adaptive.is_some() || !channel.borrowed.is_empty() {
                let due_key = format!("{}|{url}", channel.cache_key);
                let due = self.feed_due.lock().expect("lock").get(&due_key).copied();
                // After a start the channel that has the feed reads it first.
                let first = || {
                    let good_for = follows.filter(|_| !self.reads.has(url))?;
                    Some(self.started_ms + good_for)
                };
                let due = due.or_else(first);
                if let Some(due) = due.filter(|d| *d > now_ms()) {
                    wake_at(due);
                    // (Most of what others read, each time one has news.)
                    if !channel.borrowed.contains_key(url) {
                        expert(
                            "channel.feed.not_due",
                            json!({ "channel": label, "url": url, "dueInSec": (due - now_ms()) / 1000 }),
                        );
                    }
                    return None;
                }
            }
            let known = self
                .settled
                .lock()
                .expect("lock")
                .get(&format!("{}|{url}", channel.index))
                .filter(|s| may_skip && s.config == config.fingerprint && s.bucket == bucket_key)
                .cloned();
            let (sites, pipeline, label) = (&sites, &pipeline, &label);
            let settled = known.as_ref().map(|s| s.body);
            let fresh = follows.unwrap_or_else(|| crate::shared::fresh_for(max_ms, !posts));
            let by_another = move || {
                let read = several.then(|| self.reads.fresh(url, now_ms(), fresh));
                pipeline.read_before(url, read.flatten()?, settled)
            };
            let config = &config;
            let read = by_another();
            Some(async move {
                if let Some(outcome) = read {
                    return (url, known, Ok(outcome), now_ms());
                }
                let _turn = sites.turn(url).await;
                // (After the turn: who asks waits for nobody.)
                let since = now_ms();
                let _alone = match several {
                    true => Some(self.reads.alone(url).await),
                    false => None,
                };
                if let Some(outcome) = by_another() {
                    return (url, known, Ok(outcome), now_ms());
                }
                if several && let Some(failure) = self.reads.failure_since(url, since) {
                    let outcome = Outcome {
                        failure: Some(failure),
                        shared: true,
                        ..Default::default()
                    };
                    return (url, known, Ok(outcome), now_ms());
                }
                if self.cancel.is_cancelled() || self.stopping() {
                    return (url, known, Err(Stop::Cancelled), now_ms());
                }
                expert(
                    "channel.feed.begin",
                    json!({ "channel": label, "url": url }),
                );
                // (36 KB, and those that wait for their turn need none of it.)
                let fetch = crate::stopper::on(url, pipeline.fetch(url, settled));
                let outcome = Box::pin(fetch).await;
                let at = now_ms();
                if let Ok(outcome) = &outcome {
                    self.share(config, channel, url, outcome, at);
                }
                (url, known, outcome, at)
            })
        });
        let follows_round_times = crate::adaptive::follows_round_times(&config.root);
        if !follows_round_times {
            self.round_times.lock().expect("lock").clear();
        }
        let mut ahead = Ahead::new(readings, config.max_concurrent_feeds(), ahead::PATIENCE);
        if config.overtakes_slow() {
            ahead = ahead.beside(&sites);
        }
        while let Some((url, known, outcome, fetched_at)) = ahead.next().await {
            if self.cancel.is_cancelled() || self.stopping() {
                return Err(Stop::Cancelled);
            }
            let outcome = outcome?;
            let feed_key = format!("{}|{url}", channel.index);
            let take = async {
                if follows_round_times && !outcome.settled && !outcome.items.is_empty() {
                    let dates = crate::adaptive::dates(&outcome.items);
                    let round = crate::adaptive::round(&dates, fetched_at as i64);
                    let mut known = self.round_times.lock().expect("lock");
                    match round {
                        Some(round) => known.insert(url.clone(), round),
                        None => known.remove(url),
                    };
                }
                let several = config.in_several.contains(url);
                let follows = channel.borrowed.get(url).copied().filter(|_| several);
                let steady = (!channel.borrowed.is_empty()).then_some((max_ms, "TimeChecker"));
                let interval = if let Some(good_for) = follows {
                    // Another channel asks, and says when it has something new.
                    Some((good_for, "another channel's"))
                } else if let Some(adaptive) = &channel.adaptive {
                    Some(if outcome.failure.is_some() {
                        (max_ms, "failed")
                    } else if let Some(known) = known.as_ref().filter(|_| outcome.settled) {
                        crate::adaptive::interval_from(
                            &known.dates,
                            fetched_at as i64,
                            max_ms,
                            adaptive,
                        )
                    } else {
                        crate::adaptive::interval_ms(
                            &outcome.items,
                            fetched_at as i64,
                            max_ms,
                            adaptive,
                        )
                    })
                } else {
                    steady
                };
                if outcome.failure.is_none() {
                    let calendar = crate::calendar::ahead(url);
                    let nothing =
                        outcome.empty || crate::steam_pics::is_url(url) && outcome.items.is_empty();
                    if calendar.is_some() || nothing {
                        let calendar = calendar.map(|calendar| {
                            let next = calendar.events.first();
                            json!({ "name": calendar.name, "at": next.map(|next| next.at),
                                    "title": next.map(|next| &next.title) })
                        });
                        self.state.note_answer(url, calendar);
                    }
                }
                // The next event of a calendar waits for no interval, nor does
                // the next free game.
                crate::on_time::note(url, &outcome.items, fetched_at);
                let event = crate::calendar::due(url, fetched_at)
                    .or_else(|| crate::on_time::due(url, fetched_at));
                if let Some(event) = event {
                    next_due.fetch_min(event, Ordering::Relaxed);
                }
                if let Some((interval, reason)) = interval {
                    let round = self.round_times.lock().expect("lock").get(url).copied();
                    let round = round.filter(|_| outcome.failure.is_none() && follows.is_none());
                    let whose = &channel.cache_key;
                    let due = crate::adaptive::due(fetched_at, interval, round, whose);
                    let due = due.min(until.unwrap_or(u64::MAX));
                    let due = due.min(event.unwrap_or(u64::MAX));
                    let due_key = format!("{}|{url}", channel.cache_key);
                    self.feed_due.lock().expect("lock").insert(due_key, due);
                    wake_at(due);
                    expert(
                        "feed.interval",
                        json!({ "channel": label, "url": url, "minutes": interval as f64 / 60_000.0, "reason": reason }),
                    );
                }
                // A feed that fails backs off on its own (feed health); it does
                // not hold back the channel's other feeds (channels12: 232 feeds
                // waited 2–8× their interval for one broken one). Only failed
                // deliveries back off the whole channel.
                read |= outcome.failure.is_none() && (outcome.settled || !outcome.items.is_empty());
                unread |= outcome.failure.is_some();
                if let Some(error) = outcome.failure {
                    expert(
                        "channel.feed.failed",
                        json!({ "channel": label, "url": url, "error": { "message": error } }),
                    );
                }
                if outcome.settled {
                    expert(
                        "channel.feed.settled",
                        json!({ "channel": label, "url": url }),
                    );
                    return Ok::<(), Stop>(());
                }
                // What came in during the quiet hours waits for their end.
                let place = crate::held::place(&channel.cache_key, url);
                let waiting = self.state.feed_items(&place);
                let waits = waiting.len();
                let channel = &*with_room(channel, waits);
                let channel = &*self.with_first(channel, url);
                let items = crate::held::joined(outcome.items, waiting);
                if items.is_empty() {
                    if outcome.empty {
                        let source = outcome.source.as_deref().unwrap_or(url);
                        self.note_empty(&bucket_key, source, &targets.list())
                            .await?;
                    }
                    expert(
                        "channel.feed.empty",
                        json!({ "channel": label, "url": url }),
                    );
                    return Ok(());
                }
                if targets.list().is_empty() {
                    crate::warn!(
                        "Channel",
                        "[Channel {}] {label}: Feed {} has no delivery target configured.",
                        channel.index + 1,
                        sanitize_url(url)
                    );
                    return Ok(());
                }
                let source = outcome.source.as_deref().unwrap_or(url);
                if outcome.source.is_some() {
                    expert(
                        "channel.feed.source",
                        json!({ "channel": label, "url": url, "source": source }),
                    );
                    self.follow_feed(channel, &bucket_key, url, source, &items)
                        .await?;
                }
                if !posts {
                    if crate::page_list::tells_prices(url, &items) {
                        return Ok(());
                    }
                    // What a feed lists at its very first check is history.
                    let mut history = self.source_history(&bucket_key, source)?;
                    if history.is_empty() {
                        self.process(
                            channel,
                            &mut history,
                            source,
                            items.clone(),
                            &targets,
                            false,
                            Some(&mut Gathered::default()),
                        )
                        .await?;
                    }
                    let items = crate::held::noted(items, now_ms() as i64);
                    self.state.hold(&place, &items);
                    self.settled.lock().expect("lock").remove(&feed_key);
                    return Ok(());
                }
                if digest.is_some() {
                    self.process(
                        channel,
                        &mut self.source_history(&bucket_key, source)?,
                        source,
                        items.clone(),
                        &targets,
                        false,
                        Some(&mut digested),
                    )
                    .await?;
                    gathered.push((url, waits, source.to_string(), items));
                    return Ok(());
                }
                let dates = match channel.adaptive {
                    Some(_) => crate::adaptive::dates(&items),
                    None => Vec::new(),
                };
                let kept = channel.collects().then(|| items.clone());
                let done = self
                    .process(
                        channel,
                        &mut self.source_history(&bucket_key, source)?,
                        source,
                        items,
                        &targets,
                        false,
                        None,
                    )
                    .await?;
                if done.failed {
                    failure.get_or_insert_with(|| "Delivery failed".into());
                }
                self.keep_waiting(&place, waits, &done, kept);
                let mut settled = self.settled.lock().expect("lock");
                match outcome.body.filter(|_| done.settled) {
                    Some(body) => settled.insert(
                        feed_key,
                        Settled {
                            body,
                            config: config.fingerprint,
                            bucket: bucket_key.clone(),
                            dates,
                        },
                    ),
                    None => settled.remove(&feed_key),
                };
                Ok(())
            };
            ahead.during(crate::stopper::on(url, take)).await?;
        }
        if let Some(due) = digest {
            digest_order(&mut digested.entries);
            if !channel.collects() {
                digested.entries.truncate(DIGEST_MAX);
            }
            let heading = match channel.digest_at {
                Some(_) => Heading::Day,
                None => Heading::Quiet,
            };
            let (failed, again) = self
                .send_digest(channel, &bucket_key, &targets, &digested, &due, heading)
                .await?;
            if failed {
                failure.get_or_insert_with(|| "Digest delivery failed".into());
            }
            // No feed could be read (the network was down when the window
            // ended; saved entries are replayed), or nothing could be sent:
            // the digest waits for the next check.
            let next = if unread && !read {
                Some(due)
            } else {
                (!again.is_empty()).then(|| DigestDue {
                    tries: due.tries.saturating_add(1),
                    targets: again,
                })
            };
            if let Some(next) = next {
                let mut waiting = self.digest_due.lock().expect("lock");
                waiting.insert(channel.cache_key.clone(), next);
            }
            for (url, waits, source, items) in gathered {
                let kept = channel.collects().then(|| items.clone());
                let done = self
                    .process(
                        &with_room(channel, waits),
                        &mut self.source_history(&bucket_key, &source)?,
                        &source,
                        items,
                        &targets,
                        false,
                        None,
                    )
                    .await?;
                if done.failed {
                    failure.get_or_insert_with(|| "Delivery failed".into());
                }
                let place = crate::held::place(&channel.cache_key, url);
                self.keep_waiting(&place, waits, &done, kept);
            }
        }
        if posts && channel.digest_at.is_some() {
            let waiting = self.digest_due.lock().expect("lock");
            if !waiting.contains_key(&channel.cache_key) {
                let place = crate::digest_at::place(&channel.cache_key);
                self.state.set_feed_state(&place, json!({ "at": now_ms() }));
            }
        }
        if self.unsaved.swap(false, Ordering::SeqCst) {
            self.save_histories().await?;
        }
        if self.dry_run {
            let own = format!("{}\n", channel.cache_key);
            let mut listed = self.dry_digested.lock().expect("lock");
            listed.retain(|key| !key.starts_with(&own));
        }
        expert(
            "channel.process.complete",
            json!({ "index": channel.index + 1, "channel": label, "durationMs": started.elapsed().as_millis() as u64 }),
        );
        Ok(ChannelResult {
            failure,
            next_due_ms: Some(next_due.into_inner()).filter(|due| *due < u64::MAX),
            next_round_ms: Some(next_round.into_inner()).filter(|due| *due < u64::MAX),
            collected: !posts,
            collects: channel.collects(),
            round: channel
                .adaptive
                .is_none()
                .then(|| self.round_of(channel))
                .flatten(),
        })
    }

    /// Every channel once, as many at a time as `MaxConcurrentChannels` says.
    pub async fn run_once(self: &Arc<Self>) -> Result<(usize, usize), Stop> {
        self.refresh();
        self.settle_left_posts().await?;
        let config = self.config();
        if config.channels.is_empty() {
            crate::error!(
                "Scheduler",
                "No valid channels configured for one-shot execution"
            );
            return Ok((0, 0));
        }
        let limit = config.max_concurrent_channels().clamp(1, 8);
        let total = config.channels.iter().filter(|c| c.enabled).count();
        let mut waiting = config.channels.iter().filter(|c| c.enabled);
        let mut running = tokio::task::JoinSet::new();
        let mut checked = 0;
        let mut stop = None;
        loop {
            while running.len() < limit && stop.is_none() && !self.stopping() {
                let Some(channel) = waiting.next().cloned() else {
                    break;
                };
                crate::info!(
                    "Scheduler",
                    "Checking channel {} ({}/{})",
                    channel.label(),
                    channel.index + 1,
                    config.channels.len()
                );
                let app = self.clone();
                if channel.digest_at.is_some() {
                    app.want_digest(&channel);
                }
                running.spawn(async move { app.run_channel(&channel).await.map(|_| ()) });
            }
            // (A panic ends the program: there is no other join error.)
            match running.join_next().await {
                Some(Ok(Ok(()))) => checked += 1,
                Some(Ok(Err(error))) => stop = stop.or(Some(error)),
                Some(Err(_)) => {}
                None => break,
            }
        }
        match stop {
            Some(error) if !matches!(error, Stop::Cancelled) => Err(error),
            _ => Ok((checked, total)),
        }
    }

    pub async fn flush(&self) {
        // What an earlier run left stays until it is in the history.
        if self.left_settled.load(Ordering::Relaxed) {
            self.journal.clear().await;
        }
        if let Err(error) = self.state.flush().await {
            crate::error!("Shutdown", "Final state flush failed: {error}");
        }
        let _ = tokio::task::spawn_blocking(crate::sent::flush).await;
    }
}

// --------------------------------------------------------------- scheduler --

#[derive(Clone, Copy, Default)]
struct Schedule {
    next_run_at: u64,
    failures: u32,
    /// When the last successful run finished (0 = never).
    last_run_at: u64,
    /// "Check now" from the dashboard: runs even in quiet hours.
    forced: bool,
    /// The end of the quiet window the channel was last seen in (0 = none).
    quiet_until: u64,
    /// The time of `DigestAt` that a check was planned for last.
    digest_for: u64,
    /// When a channel that collects tries again to send what it could not
    /// (0 = now); the checks before that only collect.
    send_at: u64,
}

impl Schedule {
    /// After a check. What was only collected says nothing about whether the
    /// channel's targets answer again. A channel that collects goes on with it
    /// while it backs off from them.
    fn done(&mut self, minutes: u64, result: &ChannelResult) {
        let failed = result.failure.is_some();
        if result.collected && self.send_at > 0 {
            let failures = self.failures;
            reschedule(self, minutes, false);
            self.failures = failures;
            return;
        }
        reschedule(self, minutes, failed);
        self.send_at = 0;
        if failed && result.collects && !result.collected {
            self.send_at = self.next_run_at;
            self.next_run_at = self.next_run_at.min(now_ms() + minutes * 60_000);
        }
    }

    /// `AdaptivePolling`: sooner for the first feed that is due. Not within a
    /// minute, so that feeds whose times lie close to each other are read in
    /// one check; those right behind a round time are due together.
    fn wake(&mut self, result: &ChannelResult, now: u64) {
        let due = |due: Option<u64>, least: u64| due.map(|due| due.max(now + least));
        let sooner = [
            due(result.next_due_ms, 60_000),
            due(result.next_round_ms, 2_000),
        ];
        for due in sooner.into_iter().flatten() {
            self.next_run_at = self.next_run_at.min(due);
        }
    }
}

/// A channel that has just entered its quiet hours (see [`hold_quiet`]).
#[derive(Debug, PartialEq)]
struct Quiet {
    key: String,
    label: String,
    /// When the next check may run, when the window put one off (`None`: the
    /// next check is after the window anyway).
    until: Option<String>,
    /// `Digest`: the first check after the window sends one.
    digest: bool,
    /// `Collect`: its feeds are checked in the window.
    collect: bool,
}

/// The channel with room for `more` entries in one check: what waited for the
/// end of the quiet hours is posted at once. At `RequestSend` entries a check
/// it would be late for hours, and what comes in later with it.
fn with_room(channel: &Channel, more: usize) -> Cow<'_, Channel> {
    match more {
        0 => Cow::Borrowed(channel),
        _ => Cow::Owned(Channel {
            request_send: channel.request_send.saturating_add(more),
            ..channel.clone()
        }),
    }
}

/// The end of the window in which a channel only collects what comes in.
/// `last`: when its last digest was (`DigestAt`).
fn collects_until(
    channel: &Channel,
    now: chrono::DateTime<chrono::Utc>,
    last: impl FnOnce() -> u64,
) -> Option<u64> {
    if let Some(times) = &channel.digest_at {
        let (due, next) = times.around(now);
        return (last() >= due).then_some(next);
    }
    let quiet = channel.quiet.filter(crate::quiet::QuietHours::collects)?;
    u64::try_from(quiet.ends(now)?.timestamp_millis()).ok()
}

/// A channel with `DigestAt` is checked at these times, with a digest. One
/// that could not be sent is tried again as any check that failed.
fn keep_times(
    app: &App,
    channels: &[Channel],
    schedules: &mut HashMap<String, Schedule>,
    active: &[String],
    now: chrono::DateTime<chrono::Utc>,
) {
    for channel in channels {
        let Some(times) = &channel.digest_at else {
            continue;
        };
        if !channel.enabled || active.contains(&channel.cache_key) {
            continue;
        }
        let (due, next) = times.around(now);
        let schedule = schedules.entry(channel.cache_key.clone()).or_default();
        if app.last_digest(channel) >= due {
            schedule.next_run_at = schedule.next_run_at.min(next);
        } else if schedule.digest_for != due {
            schedule.digest_for = due;
            schedule.next_run_at = 0;
            schedule.send_at = 0;
            app.want_digest(channel);
        }
    }
}

/// Channels in their quiet hours wait for the window's end (`QuietHours`);
/// a channel already running or checked on request is left alone. Returns
/// each channel once per window.
fn hold_quiet(
    channels: &[Channel],
    schedules: &mut HashMap<String, Schedule>,
    active: &[String],
    now: chrono::DateTime<chrono::Utc>,
) -> Vec<Quiet> {
    let mut entered = Vec::new();
    for channel in channels {
        if active.contains(&channel.cache_key) || !channel.enabled {
            continue;
        }
        let window = channel
            .quiet
            .filter(crate::quiet::QuietHours::holds)
            .and_then(|q| Some((q, q.ends(now)?)));
        let Some((quiet, end)) = window else {
            if let Some(schedule) = schedules.get_mut(&channel.cache_key) {
                schedule.quiet_until = 0;
            }
            continue;
        };
        let schedule = schedules.entry(channel.cache_key.clone()).or_default();
        if schedule.forced {
            continue;
        }
        let end_ms = u64::try_from(end.timestamp_millis()).unwrap_or(0);
        // `apply_interval` moves a held check back to its interval on every
        // pass, so it is put off again each time, but reported once.
        let held = schedule.next_run_at < end_ms;
        if held && !quiet.collects() || !held && quiet.collects() {
            // (One that collects posts at the end, not some time after it.)
            schedule.next_run_at = end_ms;
        }
        if std::mem::replace(&mut schedule.quiet_until, end_ms) != end_ms {
            entered.push(Quiet {
                key: channel.cache_key.clone(),
                label: channel.label(),
                until: (held || quiet.collects()).then(|| quiet.end_text()),
                digest: quiet.digest(),
                collect: quiet.collects(),
            });
        }
    }
    entered
}

/// Notices that the machine's clock was set back. Planned checks are kept in
/// its time, which goes on while the machine sleeps; one that was an hour
/// ahead until the time service answered (a hardware clock in local time)
/// would put every check off by that hour.
struct Clock {
    wall: u64,
    at: Instant,
}

impl Clock {
    fn new(wall: u64, at: Instant) -> Self {
        Self { wall, at }
    }

    /// By how much (ms) it was set back since the last call. Small steps are
    /// the time service's daily work.
    fn set_back(&mut self, wall: u64, at: Instant) -> Option<u64> {
        let last = std::mem::replace(self, Self { wall, at });
        let expected = last.wall + at.duration_since(last.at).as_millis() as u64;
        Some(expected.saturating_sub(wall)).filter(|by| *by >= 5_000)
    }
}

/// The next channel that is due, in round-robin order from `cursor`. One that
/// follows other channels goes behind them for a minute: what they read then
/// needs no request of its own (after a start all are due at once).
fn pick(
    channels: &[Channel],
    schedules: &HashMap<String, Schedule>,
    active: &[String],
    cursor: usize,
    now: u64,
) -> Option<usize> {
    let order = || (0..channels.len()).map(|step| (cursor + step) % channels.len());
    let schedule = |index: usize| schedules.get(&channels[index].cache_key);
    let due = |index: &usize| {
        let (channel, schedule) = (&channels[*index], schedule(*index));
        !active.contains(&channel.cache_key)
            && schedule.is_none_or(|s| s.next_run_at <= now)
            && (channel.enabled || schedule.is_some_and(|s| s.forced))
    };
    let goes_first = |index: &usize| {
        channels[*index].borrowed.is_empty()
            || schedule(*index).is_some_and(|s| now.saturating_sub(s.next_run_at) > 60_000)
    };
    let first = order().filter(due).find(goes_first);
    first.or_else(|| order().find(due))
}

/// How long the queue may sleep when no channel is due: until the earliest
/// planned run of a channel that is not running, at most `delay`. A fixed
/// `delay` made a channel due 2 s into the sleep wait ~28 s more (15 s on
/// average with the default 30 s).
fn until_next_due<'a>(
    keys: impl Iterator<Item = &'a str>,
    schedules: &HashMap<String, Schedule>,
    active: &[String],
    now: u64,
    delay: Duration,
) -> Duration {
    keys.filter(|key| !active.iter().any(|a| a == key))
        .filter_map(|key| schedules.get(key))
        .map(|s| Duration::from_millis(s.next_run_at.saturating_sub(now)))
        .min()
        .map_or(delay, |due| due.clamp(Duration::from_millis(10), delay))
}

/// A channel that takes longer than this no longer holds up the others
/// (`Settings.OvertakeSlow`): it waits for a site that does not answer, or
/// posts a long list.
const SLOW_CHANNEL: Duration = Duration::from_secs(10);
/// So many of them go on next to `MaxConcurrentChannels`.
const SLOW_CHANNELS: usize = 3;

/// `None` when one more channel may start. Else how long until it may although
/// none is done by then. `running`: for how long the channels run now;
/// `limit`: `MaxConcurrentChannels`.
fn no_place(running: &[Duration], limit: usize, overtakes: bool) -> Option<Duration> {
    if running.len() < limit {
        return None;
    }
    if !overtakes || running.len() >= limit + SLOW_CHANNELS {
        return Some(Duration::MAX);
    }
    let mut quick: Vec<Duration> = running.to_vec();
    quick.retain(|time| *time < SLOW_CHANNEL);
    if quick.len() < limit {
        return None;
    }
    // (Of more than `limit`, which a smaller number in config.json leaves,
    // all but `limit - 1` have to be.)
    quick.sort_unstable();
    Some(SLOW_CHANNEL.saturating_sub(quick[limit - 1]))
}

/// A shorter `TimeChecker` (config reload) applies to runs that are
/// already planned: next run = last run + new interval, if that is sooner.
fn apply_interval(schedule: &mut Schedule, minutes: u64) {
    if schedule.failures == 0 && schedule.last_run_at > 0 {
        let sooner = schedule.last_run_at + minutes * 60_000;
        if sooner < schedule.next_run_at {
            schedule.next_run_at = sooner;
        }
    }
}

/// So long a [`crate::requests::Request::Added`] waits for a channel with its
/// feed, and the newest entry of that for the first check that works.
const ADDED_WAITS: Duration = Duration::from_secs(10 * 60);
const FIRST_POST_MS: u64 = 30 * 60_000;

fn now_ms() -> u64 {
    chrono::Utc::now().timestamp_millis() as u64
}

fn next_index(channels: &[Channel], expected: Option<&str>, fallback: usize) -> usize {
    if channels.is_empty() {
        return 0;
    }
    let bounded = fallback % channels.len();
    if let Some(key) = expected {
        if channels[bounded].cache_key == key {
            return bounded;
        }
        if let Some(index) = channels.iter().position(|c| c.cache_key == key) {
            return index;
        }
    }
    bounded
}

fn reschedule(schedule: &mut Schedule, minutes: u64, failed: bool) {
    let interval = minutes * 60_000;
    // "Check now" pressed during the run is served by it.
    schedule.forced = false;
    if failed {
        schedule.failures = (schedule.failures + 1).min(32);
        let backoff = (interval << (schedule.failures - 1).min(3)).min(interval.max(3_600_000));
        schedule.next_run_at = now_ms() + interval.max(backoff);
    } else {
        schedule.failures = 0;
        schedule.last_run_at = now_ms();
        schedule.next_run_at = schedule.last_run_at + interval;
    }
}

/// Run the round-robin queue until shutdown. Due channels are started one
/// after another in round-robin order (up to `MaxConcurrentChannels` at a
/// time); the queue only sleeps for `delay` when no channel is due. 2.x
/// considered a single channel per tick, so with N channels a due channel
/// could wait N × 30 s.
pub async fn run_queue(app: Arc<App>, delay: Duration) {
    if let Err(Stop::Unsafe(error)) = app.settle_left_posts().await {
        crate::error!("Scheduler", "Persistent state is unsafe: {error}");
        return;
    }
    let mut schedules: HashMap<String, Schedule> = HashMap::new();
    let mut cursor = 0usize;
    let mut next_key: Option<String> = None;
    let mut running: JoinSet<(String, String, u64, Result<ChannelResult, Stop>)> = JoinSet::new();
    let mut active: Vec<String> = Vec::new();
    let mut started: HashMap<String, Instant> = HashMap::new();
    // Channels live mode woke while they were running: checked again as soon
    // as that run ends (its reschedule would otherwise push the wake back).
    let mut rewake: std::collections::HashSet<String> = std::collections::HashSet::new();
    // Channels with something new by another one's check; a running check may
    // have read that feed already.
    let mut sooner: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut first = true;
    // How long to wait when nothing is due: until the next channel is due,
    // at most `delay`.
    let mut idle = delay;
    let mut clock = Clock::new(now_ms(), Instant::now());
    loop {
        crate::alive::round();
        if !first {
            // Something may have finished while the previous channel ran.
            let wait = std::mem::replace(&mut idle, delay);
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                // Live mode saw a Steam change: look at the steampics:// channels now.
                () = crate::steam_pics::woken() => {}
                () = app.stop.cancelled() => break,
                () = app.cancel.cancelled() => break,
                Some(done) = running.join_next(), if !running.is_empty() => {
                    handle_done(&app, done, &mut schedules, &mut active);
                    // A slot is free: start the next due channel right away.
                    first = true;
                    continue;
                }
            }
        }
        first = false;
        while let Some(done) = running.try_join_next() {
            handle_done(&app, done, &mut schedules, &mut active);
        }
        if app.stopping() {
            break;
        }
        if let Some(by) = clock.set_back(now_ms(), Instant::now()) {
            crate::info!(
                "Scheduler",
                "The clock was set back by {} s: planned checks move along",
                by / 1000
            );
            for schedule in schedules.values_mut() {
                schedule.next_run_at = schedule.next_run_at.saturating_sub(by);
                schedule.last_run_at = schedule.last_run_at.saturating_sub(by);
            }
            for due in app.feed_due.lock().expect("lock").values_mut() {
                *due = due.saturating_sub(by);
            }
        }
        app.refresh();
        if app.waits_for_checks.load(Ordering::Relaxed) {
            idle = idle.min(Duration::from_secs(1));
            continue;
        }
        let config = app.config();
        let channels = &config.channels;
        apply_requests(&app, channels, &mut schedules, &active).await;
        let woken = crate::steam_pics::take_woken();
        if !woken.is_empty() {
            for channel in channels {
                let hit = channel
                    .feeds
                    .iter()
                    .filter_map(|f| crate::steam_pics::number(f))
                    .any(|id| woken.contains(&id));
                if hit && channel.enabled {
                    rewake.insert(channel.cache_key.clone());
                }
            }
        }
        rewake.retain(|key| {
            if active.contains(key) {
                return true;
            }
            if let Some(channel) = channels.iter().find(|c| &c.cache_key == key) {
                schedules.entry(key.clone()).or_default().next_run_at = 0;
                app.clear_feed_due(key);
                crate::info!(
                    "SteamLive",
                    "Checking {} now (Steam change)",
                    channel.label()
                );
            }
            false
        });
        // (Its turn after a start counts from now, see `pick`.)
        for channel in channels.iter().filter(|c| !c.borrowed.is_empty()) {
            let key = channel.cache_key.clone();
            schedules.entry(key).or_insert_with(|| Schedule {
                next_run_at: now_ms(),
                ..Default::default()
            });
        }
        sooner.extend(app.sooner.lock().expect("lock").drain());
        sooner.retain(|key| {
            let runs = active.contains(key);
            let schedule = schedules.get_mut(key).filter(|_| !runs);
            // (Not one that waits because its posts were refused.)
            if let Some(schedule) = schedule.filter(|schedule| schedule.failures == 0) {
                schedule.next_run_at = schedule.next_run_at.min(now_ms());
            }
            runs
        });
        for channel in channels {
            if let Some(schedule) = schedules.get_mut(&channel.cache_key) {
                apply_interval(schedule, channel.time_checker);
            }
        }
        keep_times(&app, channels, &mut schedules, &active, chrono::Utc::now());
        for quiet in hold_quiet(channels, &mut schedules, &active, chrono::Utc::now()) {
            if quiet.digest {
                let mut due = app.digest_due.lock().expect("lock");
                due.insert(quiet.key, DigestDue::default());
            }
            if let Some(until) = quiet.until {
                crate::info!(
                    "Scheduler",
                    "Quiet hours: {} {} {until}",
                    quiet.label,
                    match quiet.collect {
                        true => "posts what comes in at",
                        false => "is checked again at",
                    }
                );
            }
        }
        let due = channels
            .iter()
            .filter(|c| c.enabled)
            .filter(|c| {
                schedules
                    .get(&c.cache_key)
                    .is_none_or(|s| s.next_run_at <= now_ms())
            })
            .count();
        crate::telemetry::set_gauges(active.len() as u64, due as u64);
        if channels.is_empty() {
            crate::warn!("Scheduler", "No channels available after refresh; waiting");
            expert("queue.wait", json!({ "reason": "no channels" }));
            continue;
        }
        let limit = config.max_concurrent_channels().clamp(1, 8);
        let overtakes = config.overtakes_slow();
        let times = active.iter().filter_map(|key| started.get(key));
        let times: Vec<Duration> = times.map(Instant::elapsed).collect();
        if let Some(wait) = no_place(&times, limit, overtakes) {
            idle = idle.min(wait);
            continue;
        }
        // Next due channel in round-robin order, starting at the cursor.
        cursor = next_index(channels, next_key.as_deref(), cursor);
        let Some(index) = pick(channels, &schedules, &active, cursor, now_ms()) else {
            let keys = channels.iter().filter(|c| c.enabled);
            let keys = keys.map(|c| c.cache_key.as_str());
            idle = until_next_due(keys, &schedules, &active, now_ms(), delay);
            expert(
                "queue.wait",
                json!({ "reason": "no channel due", "waitMs": idle.as_millis() as u64 }),
            );
            continue;
        };
        let channel = channels[index].clone();
        cursor = (index + 1) % channels.len();
        next_key = Some(channels[cursor].cache_key.clone());
        let key = channel.cache_key.clone();
        crate::info!(
            "Scheduler",
            "Checking channel {} ({}/{})",
            channel.label(),
            channel.index + 1,
            channels.len()
        );
        let due_at = schedules.get(&key).map_or(0, |s| s.next_run_at);
        let mut asked = false;
        if let Some(schedule) = schedules.get_mut(&key)
            && std::mem::take(&mut schedule.forced)
        {
            // Checked on request in quiet hours: after it the channel waits
            // for the window's end again, with its digest.
            schedule.quiet_until = 0;
            asked = true;
        }
        expert(
            "queue.channel.selected",
            json!({
                "index": channel.index + 1, "channel": channel.label(),
                "lateMs": (due_at > 0).then(|| now_ms().saturating_sub(due_at)),
                "intervalMin": channel.time_checker, "active": active.len(),
            }),
        );
        active.push(key.clone());
        started.retain(|key, _| active.contains(key));
        started.insert(key.clone(), Instant::now());
        let worker = app.clone();
        // ("Check now" posts, too.)
        let send_at = schedules.get(&key).map_or(0, |s| s.send_at);
        let until = (!asked)
            .then(|| {
                collects_until(&channel, chrono::Utc::now(), || app.last_digest(&channel))
                    .or_else(|| Some(send_at).filter(|at| channel.collects() && *at > now_ms()))
            })
            .flatten();
        if asked && channel.digest_at.is_some() {
            app.want_digest(&channel);
        }
        running.spawn(async move {
            let minutes = channel.time_checker;
            let result = worker.check(&channel, until).await;
            if asked {
                // Whoever asked for the check wants to see what it brought.
                worker.state.save_feeds_soon();
            }
            (channel.cache_key.clone(), channel.label(), minutes, result)
        });
        if limit == 1 {
            // Sequential mode: finish this channel before the next one,
            // unless it takes long.
            tokio::select! {
                Some(done) = running.join_next() => handle_done(&app, done, &mut schedules, &mut active),
                () = tokio::time::sleep(SLOW_CHANNEL), if overtakes => {}
                () = app.stop.cancelled() => break,
                () = app.cancel.cancelled() => break,
            }
        }
        // Look for the next due channel right away instead of sleeping.
        first = true;
    }
    // Shutdown: give running channels the network grace period, then cancel.
    let grace = Duration::from_millis(net().config().shutdown_grace_ms);
    let deadline = tokio::time::sleep(grace);
    tokio::pin!(deadline);
    while !running.is_empty() {
        tokio::select! {
            Some(done) = running.join_next() => handle_done(&app, done, &mut schedules, &mut active),
            () = &mut deadline => {
                app.cancel.cancel();
                let _ = tokio::time::timeout(Duration::from_secs(2), async { while running.join_next().await.is_some() {} }).await;
                running.abort_all();
                break;
            }
        }
    }
}

/// Dashboard requests (see `requests.rs`). A forget for a channel that is
/// running now waits: the running round would write its own copy back.
async fn apply_requests(
    app: &App,
    channels: &[Channel],
    schedules: &mut HashMap<String, Schedule>,
    active: &[String],
) {
    let dir = crate::requests::dir_for(&app.config_path);
    for (path, request) in crate::requests::pending(&dir) {
        match request {
            crate::requests::Request::Check { channel } => {
                match channels.iter().find(|c| c.cache_key == channel) {
                    Some(found) => {
                        let schedule = schedules.entry(channel.clone()).or_default();
                        schedule.next_run_at = 0;
                        schedule.forced = true;
                        app.clear_feed_due(&channel);
                        // (What it only follows, it takes from the others.)
                        let own = |feed: &&String| !found.borrowed.contains_key(*feed);
                        for feed in found.feeds.iter().filter(own) {
                            app.reads.forget(feed);
                        }
                        crate::info!("Requests", "Checking {} now (dashboard)", found.label());
                    }
                    None => crate::warn!("Requests", "Check requested for an unknown channel"),
                }
                crate::requests::done(&path);
            }
            crate::requests::Request::Forget { bucket, feed, id } => {
                let busy = channels
                    .iter()
                    .any(|c| active.contains(&c.cache_key) && app.bucket_key(c) == bucket);
                if busy {
                    continue;
                }
                match app.forget_entry(&bucket, &feed, &id).await {
                    Ok(removed) => {
                        crate::info!(
                            "Requests",
                            "{} a remembered entry of {} (dashboard); it can be posted again",
                            if removed { "Forgot" } else { "Did not find" },
                            sanitize_text(feed.rsplit_once("::").map_or(&feed, |(u, _)| u))
                        );
                        crate::requests::done(&path);
                    }
                    Err(error) => crate::error!("Requests", "Cannot forget the entry: {error}"),
                }
            }
            crate::requests::Request::Added { feed, post } => {
                let mut there = false;
                for channel in channels.iter().filter(|c| c.feeds.contains(&feed)) {
                    let schedule = schedules.entry(channel.cache_key.clone()).or_default();
                    schedule.next_run_at = 0;
                    let due = format!("{}|{feed}", channel.cache_key);
                    app.feed_due.lock().expect("lock").remove(&due);
                    there = true;
                }
                if post {
                    let until = now_ms() + FIRST_POST_MS;
                    app.first_posts.lock().expect("lock").insert(feed, until);
                }
                if there || crate::requests::is_older(&path, ADDED_WAITS) {
                    crate::requests::done(&path);
                }
            }
            crate::requests::Request::Enable { feed } => {
                crate::stopper::forget(&feed);
                crate::info!(
                    "Requests",
                    "{} {} (dashboard)",
                    if Circuit::enable(&app.state, &feed) {
                        "Enabled again:"
                    } else {
                        "Already enabled:"
                    },
                    sanitize_text(&feed)
                );
                app.state.save_feeds_soon();
                crate::requests::done(&path);
            }
        }
    }
}

fn handle_done(
    app: &App,
    done: Result<(String, String, u64, Result<ChannelResult, Stop>), tokio::task::JoinError>,
    schedules: &mut HashMap<String, Schedule>,
    active: &mut Vec<String>,
) {
    let Ok((key, label, minutes, result)) = done else {
        return;
    };
    active.retain(|k| k != &key);
    let schedule = schedules.entry(key.clone()).or_default();
    if let Ok(result) = &result {
        schedule.done(minutes, result);
        if result.failure.is_none() {
            let due = crate::adaptive::due(now_ms(), minutes * 60_000, result.round, &key);
            schedule.next_run_at = schedule.next_run_at.min(due);
        }
    }
    match result {
        Ok(result @ ChannelResult { failure: None, .. }) => {
            schedule.wake(&result, now_ms());
            expert("queue.channel.complete", json!({ "channel": label }));
        }
        Ok(ChannelResult {
            failure: Some(message),
            ..
        }) => {
            crate::warn!(
                "Scheduler",
                "Channel {label} finished with errors: {}",
                sanitize_text(&message)
            );
            expert(
                "queue.channel.failed",
                json!({ "channel": label, "error": { "message": message } }),
            );
        }
        Err(Stop::Cancelled) => reschedule(schedule, minutes, false),
        Err(Stop::Unsafe(error)) => {
            crate::error!(
                "Scheduler",
                "Persistent state is unsafe; stopping scheduler: {error}"
            );
            app.begin_stop();
            app.cancel.cancel();
        }
    }
}

/// Link and guid of an entry that the parsers would key `link#guid` when the
/// link is shared (see `parsers::mark_shared_links`).
fn link_and_guid(entry: &Value) -> Option<(String, String)> {
    use crate::js::{get, or, to_string_or_empty};
    let link = crate::text::normalize_link(&to_string_or_empty(or(&[
        get(entry, "sourceLink"),
        get(entry, "link"),
    ])));
    let guid = to_string_or_empty(get(entry, "guid")).trim().to_string();
    (!link.is_empty() && !guid.is_empty() && guid != link).then_some((link, guid))
}

/// First check of a feed: which entries are sent (the newest `first_run_send`
/// by date among those the filter accepts and that are not only for the
/// history; feed order breaks ties) and which ids are recorded as seen (every
/// other listed entry, filtered or not, so a later edit cannot bring an old
/// one back).
fn first_check_split(
    identified: &[(String, Value)],
    accepted: &[bool],
    first_run_send: usize,
    aliases: &std::collections::HashMap<String, String>,
) -> (Vec<usize>, Vec<Value>) {
    let mut order: Vec<usize> = (0..identified.len())
        .filter(|&i| accepted.get(i).copied().unwrap_or(true))
        .filter(|&i| !crate::moved::is_old(&identified[i].1))
        .collect();
    order.sort_by_key(|&i| {
        std::cmp::Reverse(
            crate::js::get(&identified[i].1, "isoDate")
                .as_str()
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                .map_or(i64::MIN, |d| d.timestamp_millis()),
        )
    });
    let send: Vec<usize> = order.into_iter().take(first_run_send).collect();
    let seen: Vec<Value> = identified
        .iter()
        .enumerate()
        .filter(|(i, (id, _))| !id.is_empty() && !send.contains(i))
        .flat_map(|(_, (id, _))| {
            std::iter::once(json!(id)).chain(aliases.get(id).map(|a| json!(a)))
        })
        .collect();
    (send, seen)
}

/// Whether `id` is that of an entry that has `link` in common with others:
/// `link#guid`, or the mark `link#`. Not `link#c:<print>`, for entries that
/// also have the guid in common (`parsers::mark_same_link_and_guid`): the
/// oldest of those keeps the bare link, and must not become `link#guid`,
/// which no history knows.
fn shares_link(id: &str, link: &str) -> bool {
    id.strip_prefix(link)
        .and_then(|rest| rest.strip_prefix('#'))
        .is_some_and(|guid| {
            guid.strip_prefix("c:").is_none_or(|print| {
                print.len() != 8 || !print.bytes().all(|b| b.is_ascii_hexdigit())
            })
        })
}

/// Keeps identities of entries that share a link stable across checks.
///
/// The parsers key an entry `link#guid` only while another entry of the same
/// fetch has that link, so one entry could change identity between checks:
/// sent again when a second entry with its link appeared, or a new entry
/// swallowed when it was alone again with a link already in history. Here:
/// - a link that history already holds as `link#…` keeps `link#guid` for
///   every entry with it, even when it is alone in this fetch;
/// - the first time a link is seen shared while history has only the bare
///   link (sent when it was alone), the bare link's place goes to the entry
///   that was really sent under it: `sent_guid(link)` is the guid recorded
///   when it was sent (sent.json). Without that proof, or when the sent entry
///   is not in this fetch (it left the feed, or a filter hid it), nothing is
///   handed over and every entry with the link is sent: at worst one post
///   twice, never a new post skipped.
///
/// Returns whether the history was changed.
fn stabilize_shared_links(
    cache: &mut Map<String, Value>,
    source: &str,
    kinds: &[Target],
    identified: &mut [(String, Value)],
    label: &str,
    sent_guid: &dyn Fn(&str) -> Option<String>,
) -> bool {
    let names: Vec<String> = std::iter::once(source.to_string())
        .chain(kinds.iter().map(|t| format!("{source}::{}", t.kind())))
        .collect();
    let any_key = |cache: &Map<String, Value>, test: &dyn Fn(&str) -> bool| {
        names.iter().any(|n| {
            cache
                .get(n)
                .and_then(Value::as_array)
                .is_some_and(|l| l.iter().filter_map(Value::as_str).any(test))
        })
    };
    // Sticky: once shared, always `link#guid`.
    for (id, entry) in identified.iter_mut() {
        let Some((link, guid)) = link_and_guid(entry) else {
            continue;
        };
        if *id == link && any_key(cache, &|k: &str| shares_link(k, &link)) {
            *id = format!("{link}#{guid}");
            entry["identityKey"] = json!(id.clone());
        }
    }
    // First time shared: the bare link in history belongs to the entry that
    // was sent under it, if the send record says which one that was.
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
    for (i, (id, entry)) in identified.iter().enumerate() {
        if let Some((link, guid)) = link_and_guid(entry)
            && *id == format!("{link}#{guid}")
        {
            groups.entry(link).or_default().push(i);
        }
    }
    let mut changed = false;
    for (link, members) in groups {
        let needs_owner = names.iter().skip(1).any(|name| {
            cache
                .get(name)
                .and_then(Value::as_array)
                .is_some_and(|list| {
                    list.iter().any(|v| v.as_str() == Some(link.as_str()))
                        && !list
                            .iter()
                            .filter_map(Value::as_str)
                            .any(|k| shares_link(k, &link))
                })
        });
        if !needs_owner {
            continue;
        }
        let proof = sent_guid(&link);
        let owner = proof.as_deref().and_then(|guid| {
            members
                .iter()
                .copied()
                .find(|&i| link_and_guid(&identified[i].1).is_some_and(|(_, g)| g == guid))
        });
        let Some(owner) = owner else {
            crate::info!(
                "Channel",
                "{label}: {} entries now share the link {}; {}, so all of them are sent",
                members.len(),
                sanitize_url(&link),
                if proof.is_some() {
                    "the one sent before is no longer in the feed"
                } else {
                    "no send record says which one was sent before"
                }
            );
            // Mark the link as shared so this is decided only once.
            for name in names.iter().skip(1) {
                if let Some(list) = cache.get(name).and_then(Value::as_array)
                    && list.iter().any(|v| v.as_str() == Some(link.as_str()))
                {
                    let marker = json!(format!("{link}#"));
                    let list = crate::state::push_cache(list, &[marker], CACHE_LIMIT);
                    cache.insert(name.clone(), Value::Array(list));
                    changed = true;
                }
            }
            continue;
        };
        let owner_id = identified[owner].0.clone();
        for name in names.iter().skip(1) {
            let Some(list) = cache.get(name).and_then(Value::as_array) else {
                continue;
            };
            let has_bare = list.iter().any(|v| v.as_str() == Some(link.as_str()));
            let has_shared = list
                .iter()
                .filter_map(Value::as_str)
                .any(|k| shares_link(k, &link));
            if has_bare && !has_shared {
                let list = crate::state::push_cache(list, &[json!(owner_id)], CACHE_LIMIT);
                cache.insert(name.clone(), Value::Array(list));
                changed = true;
                crate::info!(
                    "Channel",
                    "{label}: {} entries now share the link {}; the one already sent ({}) keeps its place, the others are new",
                    members.len(),
                    sanitize_url(&link),
                    crate::text::cut_text(
                        crate::js::get(&identified[owner].1, "title")
                            .as_str()
                            .unwrap_or(""),
                        80
                    )
                );
            }
        }
    }
    changed
}

/// What one fetch lists: guid aliases and every id history must keep.
struct FetchIds {
    aliases: std::collections::HashMap<String, String>,
    keep: std::collections::HashSet<String>,
}

/// The number and the site of a Drupal guid: `116533 at https://site.example`.
fn drupal_guid(guid: &str) -> Option<(&str, &str)> {
    guid.split_once(" at ").filter(|(number, site)| {
        !number.is_empty()
            && number.bytes().all(|b| b.is_ascii_digit())
            && (site.starts_with("https://") || site.starts_with("http://"))
    })
}

/// `identity → guid:<guid>` for entries whose guid is not a URL and is unique
/// in the fetch (onet: UUIDs). Such an entry counts as seen under either key,
/// so a feed that changes its links but keeps its guids posts nothing twice
/// (onet did on 2026-11-24: 21 posts went out again).
///
/// Drupal's guid names the site: a site with two addresses writes both the
/// links and the guids with one or the other (naukawpolsce.pl and
/// scienceinpoland.pl on 2026-12-23, minutes apart). There the number is the
/// guid, unless the feed collects posts of several sites.
fn guid_aliases(entries: &[Value], discord: bool) -> std::collections::HashMap<String, String> {
    let raw_guid = |e: &Value| {
        crate::js::to_string_or_empty(crate::js::get(e, "guid"))
            .trim()
            .to_string()
    };
    let mut sites: Vec<String> = entries
        .iter()
        .filter_map(|e| drupal_guid(&raw_guid(e)).map(|(_, site)| site.to_string()))
        .collect();
    sites.dedup();
    let one_site = sites.len() == 1;
    let guid = |e: &Value| {
        let raw = raw_guid(e);
        match drupal_guid(&raw) {
            Some((number, _)) if one_site => format!("node {number}"),
            _ => raw,
        }
    };
    let mut count: std::collections::HashMap<String, usize> = Default::default();
    for e in entries {
        *count.entry(guid(e)).or_default() += 1;
    }
    entries
        .iter()
        .filter_map(|e| {
            let g = guid(e);
            let id = entry_identity(e, discord);
            (!g.is_empty()
                && count.get(&g) == Some(&1)
                && !g.contains("://")
                && !id.is_empty()
                && id != g)
                .then(|| (id, format!("guid:{g}")))
        })
        .collect()
}

/// Entries known under another identity (`formerIdentity`) are recorded under
/// their own instead of being sent again: the feed moved them to another
/// address (`moved`), or it is never well-formed, and until 3.1 its entries
/// had other links (`parsers::parse_rss`). Returns whether the history
/// changed.
fn adopt_former_identities(
    cache: &mut Map<String, Value>,
    source: &str,
    kinds: &[Target],
    identified: &[(String, Value)],
    keep: &std::collections::HashSet<String>,
) -> bool {
    let former: Vec<(&str, Vec<&str>)> = identified
        .iter()
        .map(|(id, entry)| {
            (
                id.as_str(),
                crate::moved::former_identities(entry).collect(),
            )
        })
        .filter(|(id, former): &(&str, Vec<&str>)| !id.is_empty() && !former.is_empty())
        .collect();
    let mut changed = false;
    for target in kinds.iter().filter(|_| !former.is_empty()) {
        let name = format!("{source}::{}", target.kind());
        let Some(list) = cache.get(&name).and_then(Value::as_array) else {
            continue;
        };
        let has = |key: &str| list.iter().any(|v| v.as_str() == Some(key));
        let add: Vec<Value> = former
            .iter()
            .filter(|(id, former)| !has(id) && former.iter().any(|former| has(former)))
            .map(|(id, _)| json!(id))
            .collect();
        if !add.is_empty() {
            let list = crate::state::push_cache_keeping(list, &add, CACHE_LIMIT, keep);
            cache.insert(name, Value::Array(list));
            changed = true;
        }
    }
    changed
}

/// Keeps an entry's identity and its guid alias together in every bucket:
/// an entry seen under one is recorded under the other. Returns whether the
/// history changed.
fn sync_guid_aliases(
    cache: &mut Map<String, Value>,
    source: &str,
    kinds: &[Target],
    identified: &[(String, Value)],
    aliases: &std::collections::HashMap<String, String>,
    keep: &std::collections::HashSet<String>,
    label: &str,
) -> bool {
    let mut changed = false;
    for target in kinds {
        let name = format!("{source}::{}", target.kind());
        let Some(list) = cache.get(&name).and_then(Value::as_array) else {
            continue;
        };
        let has = |key: &str| list.iter().any(|v| v.as_str() == Some(key));
        let mut add: Vec<Value> = Vec::new();
        for (id, entry) in identified {
            let Some(alias) = aliases.get(id) else {
                continue;
            };
            match (has(id), has(alias)) {
                (true, false) => add.push(json!(alias)),
                (false, true) => {
                    crate::info!(
                        "Channel",
                        "{label}: {} has a new link but the same guid; not sent again",
                        crate::text::cut_text(
                            crate::js::get(entry, "title").as_str().unwrap_or(""),
                            80
                        )
                    );
                    add.push(json!(id));
                }
                _ => {}
            }
        }
        if !add.is_empty() {
            let list = crate::state::push_cache_keeping(list, &add, CACHE_LIMIT, keep);
            cache.insert(name, Value::Array(list));
            changed = true;
        }
    }
    changed
}

/// Stable sort by `isoDate`, oldest first; undated entries stay right after
/// the dated entry before them in the feed.
/// `Settings.RepostGuard`: a known feed whose entries look new at once had
/// its links or ids changed (Mesa, 2026-11-25: release links moved to a CI
/// host and 494 old releases looked new). When at least `MinEntries` entries,
/// and at least `Share` % of what the feed lists, are pending at once, the
/// pending ones dated more than `MaxAgeHours` ago are recorded as seen instead
/// of posted. Off unless `true` or an object; undated entries carry the
/// fetch time, so they always count as recent.
struct RepostGuard {
    min_entries: usize,
    share: usize,
    max_age_ms: i64,
}

impl RepostGuard {
    fn from_root(root: &Value) -> Option<Self> {
        let raw = crate::js::get(crate::js::get(root, "Settings"), "RepostGuard");
        let options = match raw {
            Value::Bool(true) => &Map::new(),
            Value::Object(options) if options.get("Enabled") != Some(&json!(false)) => options,
            _ => return None,
        };
        let number = |key: &str, default: u64, range: std::ops::RangeInclusive<u64>| {
            options
                .get(key)
                .and_then(Value::as_u64)
                .filter(|n| range.contains(n))
                .unwrap_or(default)
        };
        Some(Self {
            min_entries: number("MinEntries", 10, 2..=10_000) as usize,
            share: number("Share", 80, 1..=100) as usize,
            max_age_ms: number("MaxAgeHours", 48, 1..=8_760) as i64 * 3_600_000,
        })
    }
}

/// The pending entries `RepostGuard` records as seen: none unless enough of
/// the feed (`kept` entries pass the filter) looks new at once.
fn stale_pending<'a>(
    guard: &RepostGuard,
    pending: &[&'a (String, Value)],
    kept: usize,
    now: i64,
) -> Vec<&'a (String, Value)> {
    if pending.len() < guard.min_entries || pending.len() * 100 < kept * guard.share {
        return Vec::new();
    }
    pending
        .iter()
        .copied()
        .filter(|(_, entry)| {
            let cutoff = crate::held::looked_at(entry, now) - guard.max_age_ms;
            crate::js::get(entry, "isoDate")
                .as_str()
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
                .is_some_and(|t| t.timestamp_millis() < cutoff)
        })
        .collect()
}

fn oldest_first(pending: &mut [&(String, Value)]) {
    let mut last = i64::MIN;
    let keys: Vec<i64> = pending
        .iter()
        .rev()
        .map(|(_, e)| {
            if let Some(t) = crate::js::get(e, "isoDate")
                .as_str()
                .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
            {
                last = t.timestamp_millis();
            }
            last
        })
        .collect();
    let mut keyed: Vec<(i64, usize)> = keys.into_iter().rev().zip(0..).collect();
    keyed.sort_by_key(|&(k, i)| (k, std::cmp::Reverse(i)));
    let order: Vec<&(String, Value)> = keyed.iter().map(|&(_, i)| pending[i]).collect();
    pending.copy_from_slice(&order);
}

/// The guid of the entry last sent with identity `link` (the bare link) from
/// this channel and feed, from the send records.
fn sent_guid(channel: &str, source: &str, link: &str) -> Option<String> {
    crate::sent::select(|r| r.channel == channel && r.source == source && r.identity == link)
        .pop()
        .and_then(|r| {
            let guid = crate::js::to_string_or_empty(crate::js::get(&r.entry, "guid"));
            let guid = guid.trim();
            (!guid.is_empty()).then(|| guid.to_string())
        })
}

fn has_channel(config: &Config, cache_key: &str) -> bool {
    config.channels.iter().any(|c| c.cache_key == cache_key)
}

/// A check of a channel in progress (`App::checking`).
struct Checking<'a> {
    all: &'a Mutex<HashMap<String, usize>>,
    key: String,
}

impl<'a> Checking<'a> {
    fn new(all: &'a Mutex<HashMap<String, usize>>, key: &str) -> Self {
        let key = key.to_string();
        *all.lock().expect("lock").entry(key.clone()).or_default() += 1;
        Self { all, key }
    }
}

impl Drop for Checking<'_> {
    fn drop(&mut self) {
        let mut all = self
            .all
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(checks) = all.get_mut(&self.key) {
            *checks -= 1;
            if *checks == 0 {
                all.remove(&self.key);
            }
        }
    }
}

/// The keys of one source's history in a channel's bucket: the single bucket
/// of XFeeder before the split by target, and one bucket per target.
fn history_keys(source: &str) -> Vec<String> {
    std::iter::once(source.to_string())
        .chain(
            Target::ALL
                .iter()
                .map(|t| format!("{source}::{}", t.kind())),
        )
        .collect()
}

/// In the history of a feed whose first check left nothing else there: its
/// only entry has the feed's own address for an id (`App::baseline`), or it
/// had none (`App::note_empty`, with the time of that check).
const CHECKED: &str = "first-check";

/// Whether a destination has a history for a feed. The feed's own address
/// alone is none: until 3.1 all entries without a link had it for an id, and
/// now that they have ids of their own, the feed would be sent whole.
fn real_history(source: &str, bucket: Option<&Value>) -> bool {
    let own = crate::text::normalize_link(source);
    bucket
        .and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|id| id.as_str() != Some(own.as_str())))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One check of a feed: parse like the parsers do, stabilize, then send
    /// what is pending (recorded in history). Returns the titles sent.
    fn check(cache: &mut Map<String, Value>, items: &[(&str, &str, &str)]) -> Vec<String> {
        check_with(cache, items, &mut std::collections::HashMap::new())
    }

    /// `sent`: identity → guid of what was sent, like the send records.
    fn check_with(
        cache: &mut Map<String, Value>,
        items: &[(&str, &str, &str)],
        sent_records: &mut std::collections::HashMap<String, String>,
    ) -> Vec<String> {
        const SRC: &str = "https://feed.example/rss";
        let entries: Vec<Value> = items
            .iter()
            .map(|(title, link, date)| json!({ "title": title, "link": link, "guid": format!("g-{title}"), "isoDate": date }))
            .collect();
        let entries = crate::parsers::finish(SRC, entries);
        let mut identified: Vec<(String, Value)> = entries
            .into_iter()
            .map(|e| (entry_identity(&e, true), e))
            .collect();
        let records = sent_records.clone();
        let proof = |link: &str| records.get(link).cloned();
        stabilize_shared_links(
            cache,
            SRC,
            &[Target::Webhook],
            &mut identified,
            "test",
            &proof,
        );
        let mut sent = Vec::new();
        for (id, entry) in &identified {
            if !App::pending(cache, SRC, id, &[Target::Webhook]).is_empty() {
                sent.push(entry["title"].as_str().unwrap().to_string());
                sent_records.insert(id.clone(), entry["guid"].as_str().unwrap().to_string());
                let name = format!("{SRC}::webhook");
                let list = cache[&name].as_array().unwrap().clone();
                cache.insert(
                    name,
                    Value::Array(crate::state::push_cache(&list, &[json!(id)], CACHE_LIMIT)),
                );
            }
        }
        sent
    }

    #[test]
    fn the_config_is_loaded_again_only_when_its_files_change() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-refresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (config, cache, env) = (
            dir.join("config.json"),
            dir.join("cache.json"),
            dir.join(".env"),
        );
        let write = |feeds: &[&str], indent: bool| {
            let raw = json!({ "channels": [{ "Webhook": "${HOOK}", "RSS": feeds }] });
            let text = if indent {
                serde_json::to_string_pretty(&raw).unwrap()
            } else {
                raw.to_string()
            };
            std::fs::write(&config, text).unwrap();
        };
        write(&["https://a.example/feed"], false);
        std::fs::write(&env, "HOOK=https://discord.com/api/webhooks/1/a\n").unwrap();
        let app = App::new(&config, &cache, false, false).unwrap();
        assert!(!app.refresh(), "same files, same config");
        assert!(!app.refresh());
        write(&["https://a.example/feed", "https://b.example/feed"], false);
        assert!(app.refresh(), "a feed added");
        assert_eq!(app.config().channels[0].feeds.len(), 2);
        assert!(!app.refresh());
        // Only the layout changed: read again, nothing to apply.
        write(&["https://a.example/feed", "https://b.example/feed"], true);
        assert!(!app.refresh());
        std::fs::write(&env, "HOOK=https://discord.com/api/webhooks/1/b\n").unwrap();
        assert!(app.refresh(), ".env changed the webhook");
        assert!(!app.refresh());
        std::fs::remove_file(&env).unwrap();
        assert!(app.refresh(), ".env removed");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A local site: `/feed/<n>` answers the RSS the test set for feed n,
    /// `/api/webhooks/…` records each post's body and answers like Discord.
    async fn digest_site(feeds: Arc<Mutex<Vec<String>>>, posts: Arc<Mutex<Vec<Value>>>) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            loop {
                let Ok((mut socket, _)) = listener.accept().await else {
                    return;
                };
                let (feeds, posts) = (feeds.clone(), posts.clone());
                tokio::spawn(async move {
                    let mut request = Vec::new();
                    let mut chunk = vec![0u8; 65_536];
                    // Headers, then as much body as Content-Length says.
                    loop {
                        let Ok(n) = socket.read(&mut chunk).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        request.extend_from_slice(&chunk[..n]);
                        let text = String::from_utf8_lossy(&request).to_string();
                        if let Some(end) = text.find("\r\n\r\n") {
                            let length = text[..end]
                                .lines()
                                .find_map(|l| {
                                    l.to_ascii_lowercase()
                                        .strip_prefix("content-length:")
                                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                                })
                                .unwrap_or(0);
                            if request.len() >= end + 4 + length {
                                break;
                            }
                        }
                    }
                    let text = String::from_utf8_lossy(&request).to_string();
                    let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let (kind, body) = if let Some(n) = path.strip_prefix("/feed/") {
                        let n: usize = n.parse().unwrap_or(0);
                        let body = feeds.lock().unwrap()[n].clone();
                        // An empty body in the test's list: no such page now.
                        if body.is_empty() {
                            let _ = socket
                                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                                .await;
                            return;
                        }
                        ("application/rss+xml", body)
                    } else {
                        let body = text.split("\r\n\r\n").nth(1).unwrap_or("");
                        let so_far = {
                            let mut posts = posts.lock().unwrap();
                            posts.push(serde_json::from_str(body).unwrap_or(Value::Null));
                            posts.len()
                        };
                        // Taken, but never answered.
                        if path.contains("/silent") {
                            return;
                        }
                        // The first n posts fail, or every digest is refused.
                        let webhook = path.split('?').next().unwrap_or("");
                        let busy = webhook
                            .split_once("/busy-")
                            .is_some_and(|(_, n)| so_far <= n.parse().unwrap_or(0));
                        let digest = body.contains("Quiet hours") || body.contains(" new posts");
                        let refused = webhook.ends_with("/picky") && digest;
                        if busy || refused {
                            let status = if busy { "503 Busy" } else { "400 Bad Request" };
                            let _ = socket
                                .write_all(format!("HTTP/1.1 {status}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").as_bytes())
                                .await;
                            return;
                        }
                        // A forum channel: a post opens a thread, whose id is
                        // that of its first message.
                        if webhook.ends_with("/forum") && !body.contains("\"thread_name\"") {
                            let why = r#"{"message": "Webhooks posted to forum channels must have a thread_name or thread_id", "code": 220001}"#;
                            let _ = socket
                                .write_all(format!("HTTP/1.1 400 Bad Request\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{why}", why.len()).as_bytes())
                                .await;
                            return;
                        }
                        let id = if webhook.ends_with("/forum") { 2 } else { 1 };
                        (
                            "application/json",
                            format!(r#"{{"id":"{id}","channel_id":"2"}}"#),
                        )
                    };
                    let reply = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: {kind}\r\nX-RateLimit-Remaining: 5\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = socket.write_all(reply.as_bytes()).await;
                });
            }
        });
        format!("http://{addr}")
    }

    fn rss(items: &[(&str, &str)]) -> String {
        let items: String = items
            .iter()
            .map(|(id, date)| {
                format!(
                    "<item><title>Post {id}</title><link>https://site.example/{id}</link><guid>https://site.example/{id}</guid><pubDate>{date}</pubDate></item>"
                )
            })
            .collect();
        format!(
            "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>T</title><link>https://site.example/</link>{items}</channel></rss>"
        )
    }

    /// A feed that had no entries at the first check: the first ones are new,
    /// unless they are from before it.
    #[test]
    fn the_first_entries_of_an_empty_feed() {
        let source = "https://a.example/feed";
        let name = format!("{source}::webhook");
        let now = chrono::Utc::now().timestamp_millis();
        let checked = now - 10 * 86_400_000;
        let entry = |id: &str, days: i64| -> (String, Value) {
            let at = chrono::DateTime::from_timestamp_millis(now - days * 86_400_000).unwrap();
            (id.into(), json!({ "isoDate": at.to_rfc3339() }))
        };
        let seen = |list: Value, entries: &[(String, Value)]| -> Vec<String> {
            let mut cache = Map::from_iter([(name.clone(), list)]);
            let keep = Default::default();
            App::seen_when_empty(&mut cache, source, &[Target::Webhook], entries, &keep);
            let ids = cache[&name].as_array().unwrap().clone();
            let ids = ids.iter().map(|id| id.as_str().unwrap().to_string());
            ids.filter(|id| !id.starts_with(CHECKED)).collect()
        };
        let mark = || json!([format!("{CHECKED}:{checked}")]);
        let listed = [
            entry("new", 1),
            entry("near", 11),
            entry("old", 12),
            entry("older", 90),
        ];
        assert_eq!(seen(mark(), &listed), ["old", "older"]);
        // Without dates: a few are new, a whole list is not.
        let undated = |count: usize| -> Vec<(String, Value)> {
            (0..count).map(|i| (format!("u{i}"), json!({}))).collect()
        };
        assert!(seen(mark(), &undated(5)).is_empty());
        assert_eq!(seen(mark(), &undated(6)).len(), 6);
        // Any other history is left alone.
        assert_eq!(
            seen(json!([format!("{CHECKED}:{checked}"), "x"]), &listed),
            ["x"]
        );
        assert!(seen(json!([CHECKED]), &listed).is_empty());
    }

    /// What a first check only records waits for the next save, and is in the
    /// file when the check is over.
    #[test]
    fn a_first_check_is_saved_when_it_is_over() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-first-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let feed = |n: usize| {
            format!(
                "<rss version=\"2.0\"><channel><title>T</title><item><title>Post {n}</title><link>https://site.example/{n}</link></item></channel></rss>"
            )
        };
        let feeds = Arc::new(Mutex::new((0..4).map(feed).collect()));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds, posts.clone()));
        let config = dir.join("config.json");
        let list: Vec<String> = (0..4).map(|n| format!("{site}/feed/{n}")).collect();
        let raw = json!({ "channels": { "new": {
            "RSS": list, "Webhook": format!("{site}/api/webhooks/9/first") } } });
        std::fs::write(&config, raw.to_string()).unwrap();
        let file = dir.join("cache.json");
        let app = App::new(&config, &file, false, false).unwrap();
        // As if something had been saved a moment ago.
        *app.saved_at.lock().unwrap() = Some(Instant::now());
        let known = || {
            let saved = std::fs::read_to_string(&file).unwrap_or_default();
            let saved: Value = serde_json::from_str(&saved).unwrap_or_default();
            saved["channels:new"].as_object().map_or(0, Map::len)
        };
        let history = Map::from_iter([("x::webhook".to_string(), json!(["1"]))]);
        let soon = app.persist_soon("channels:other", &history);
        runtime.block_on(soon).unwrap();
        assert!(app.unsaved.load(Ordering::SeqCst) && !file.exists());
        let channel = app.config().channels[0].clone();
        runtime.block_on(app.run_channel(&channel)).unwrap();
        assert_eq!(known(), 4);
        assert!(!app.unsaved.load(Ordering::SeqCst));
        assert!(posts.lock().unwrap().is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Two channels have one feed: the second reads what the first has saved,
    /// and looks at once when that was something new.
    #[test]
    fn a_feed_of_two_channels_is_asked_once() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let feed = |titles: &[&str]| {
            let item = |title: &&str| {
                format!(
                    "<item><title>Post {title}</title><link>https://site.example/{title}</link></item>"
                )
            };
            let items: String = titles.iter().map(item).collect();
            format!("<rss version=\"2.0\"><channel><title>T</title>{items}</channel></rss>")
        };
        let feeds = Arc::new(Mutex::new(vec![feed(&["a"])]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let write = |shares: bool| {
            let channel = |name: &str| {
                json!({ "RSS": [format!("{site}/feed/0")], "AdaptivePolling": true,
                    "Webhook": format!("{site}/api/webhooks/9/shared-{name}") })
            };
            let raw = json!({ "Settings": { "ShareFeeds": shares },
                "channels": { "one": channel("one"), "two": channel("two"),
                    "alerts": { "RSS": ["xfeeder://channel/one"], "Filters": { "Include": ["c", "e"] },
                        "Webhook": format!("{site}/api/webhooks/9/shared-alerts") } } });
            std::fs::write(&config, raw.to_string()).unwrap();
        };
        write(true);
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let check = |number: usize, new: &[&str]| {
            let channel = app.config().channels[number].clone();
            app.clear_feed_due(&channel.cache_key);
            runtime.block_on(app.run_channel(&channel)).unwrap();
            let sent = std::mem::take(&mut *posts.lock().unwrap());
            let sent: Vec<String> = sent.iter().map(Value::to_string).collect();
            assert_eq!(sent.len(), new.len(), "{sent:?}");
            for (post, title) in sent.iter().zip(new) {
                assert!(post.contains(&format!("Post {title}")), "{post}");
            }
        };
        // As if more than two minutes went by.
        let url = format!("{site}/feed/0");
        let later = || {
            let body = app.state.saved_body(&url).unwrap();
            let long_ago = crate::shared::Read {
                at: 1,
                body: Some(body),
                source: None,
            };
            app.reads.note(&url, long_ago, false);
        };
        let woken = || std::mem::take(&mut *app.sooner.lock().unwrap());
        // The one that only follows waits for the first read of the others.
        check(2, &[]);
        assert!(!app.state.has_feed_items(&url));
        check(0, &[]);
        assert_eq!(woken(), ["channels:alerts".to_string()].into());
        check(1, &[]);
        check(2, &[]);
        later();
        check(1, &[]);
        assert!(woken().is_empty(), "nothing was new");
        *feeds.lock().unwrap() = vec![feed(&["b", "a"])];
        later();
        check(0, &["b"]);
        let keys = |names: [&str; 2]| names.map(|name| format!("channels:{name}")).into();
        assert_eq!(woken(), keys(["two", "alerts"]));
        *feeds.lock().unwrap() = vec![feed(&["c", "b", "a"])];
        // The second channel gets what the first one saw, and nobody asks.
        check(1, &["b"]);
        later();
        check(1, &["c"]);
        assert_eq!(woken(), keys(["one", "alerts"]));
        check(0, &["c"]);
        // It has no feeds of its own: what the others have read does for longer
        // than two minutes.
        let good_for = app.config().channels[2].borrowed[&url];
        assert_eq!(good_for, 45 * 60_000);
        check(2, &["c"]);
        *feeds.lock().unwrap() = vec![feed(&["e", "d", "c", "b", "a"])];
        check(2, &[]);
        // Switched off, each asks for itself.
        write(false);
        assert!(app.refresh());
        check(2, &["e"]);
        *feeds.lock().unwrap() = vec![feed(&["d", "c", "b", "a"])];
        check(0, &["d"]);
        *feeds.lock().unwrap() = vec![feed(&["e", "d", "c", "b", "a"])];
        check(1, &["d", "e"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A site that somebody has just added in the dashboard: its channel looks
    /// at once, and posts the newest entry once when that is wanted.
    #[test]
    fn an_added_site_shows_that_it_works() {
        use crate::requests::Request;
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-added-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let feed = |name: &str, days: &[u32]| {
            let items: Vec<(String, String)> = days
                .iter()
                .map(|day| {
                    (
                        format!("{name}{day}"),
                        format!("{day:02} Dec 2026 10:00:00 GMT"),
                    )
                })
                .collect();
            let items: Vec<(&str, &str)> = items.iter().map(|(a, b)| (&**a, &**b)).collect();
            rss(&items)
        };
        let feeds = Arc::new(Mutex::new(vec![
            feed("old", &[2, 1]),
            feed("wanted", &[3, 2, 1]),
            feed("quiet", &[3, 2, 1]),
        ]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let url = |n: usize| format!("{site}/feed/{n}");
        let write = |sites: &[usize]| {
            let raw = json!({ "channels": { "a": {
                "Webhook": format!("{site}/api/webhooks/9/added-test"), "TimeChecker": 60,
                "RSS": sites.iter().map(|n| url(*n)).collect::<Vec<_>>(),
            } } });
            std::fs::write(&config, raw.to_string()).unwrap();
        };
        write(&[0]);
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let requests = crate::requests::dir_for(&config);
        let mut schedules = HashMap::new();
        let later = now_ms() + 3_600_000;
        // What the scheduler does in a round: is the channel due?
        let mut round = |posted: &[&str]| -> bool {
            app.refresh();
            let channel = app.config().channels[0].clone();
            let key = channel.cache_key.clone();
            runtime.block_on(apply_requests(
                &app,
                std::slice::from_ref(&channel),
                &mut schedules,
                &[],
            ));
            let schedule: &mut Schedule = schedules.get_mut(&key).unwrap();
            let due = std::mem::replace(&mut schedule.next_run_at, later) == 0;
            if due {
                runtime.block_on(app.run_channel(&channel)).unwrap();
            }
            let sent = std::mem::take(&mut *posts.lock().unwrap());
            let sent: Vec<String> = sent.iter().map(|post| post.to_string()).collect();
            assert_eq!(sent.len(), posted.len(), "{sent:?}");
            for (sent, title) in sent.iter().zip(posted) {
                assert!(sent.contains(&format!("Post {title}")), "{sent}");
            }
            due
        };
        let left = || crate::requests::pending(&requests).len();
        let ask = |n: usize, post: bool| {
            let feed = url(n);
            crate::requests::submit(&requests, &Request::Added { feed, post }).unwrap();
        };
        let check = |app: &App| {
            let channel = app.config().channels[0].cache_key.clone();
            crate::requests::submit(&requests, &Request::Check { channel }).unwrap();
        };
        check(&app);
        assert!(round(&[]));
        assert!(!round(&[]), "an hour to go");
        // The request is there before config.json is: it waits.
        ask(1, true);
        assert!(!round(&[]));
        assert_eq!(left(), 1);
        write(&[0, 1]);
        assert!(round(&["wanted3"]));
        assert_eq!(left(), 0);
        // Once, and what comes then as always.
        check(&app);
        assert!(round(&[]));
        feeds.lock().unwrap()[1] = feed("wanted", &[4, 3, 2, 1]);
        check(&app);
        assert!(round(&["wanted4"]));
        // Without the wish: looked at, nothing posted.
        ask(2, false);
        write(&[0, 1, 2]);
        assert!(round(&[]));
        assert!(!round(&[]));
        // One that the channel knows is not posted again for it.
        ask(0, true);
        assert!(round(&[]));
        assert_eq!(left(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Feeds whose entries have nothing but a title, or all the same link
    /// and guid: a new one is posted once, an old one never, also when the
    /// feed had one entry at the first check.
    #[test]
    fn entries_hard_to_tell_apart_are_posted_once() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-alike-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let feed = |more: &str, titles: &[&str]| {
            let items: String = titles
                .iter()
                .map(|title| format!("<item><title>Post {title}</title>{more}</item>"))
                .collect();
            format!(
                "<?xml version=\"1.0\"?><rss version=\"2.0\"><channel><title>T</title>{items}</channel></rss>"
            )
        };
        let same = "<link>https://site.example/</link><guid isPermaLink=\"false\">site</guid>";
        let feeds = Arc::new(Mutex::new(vec![
            feed("", &["a"]),
            feed(same, &["k"]),
            // Nothing yet.
            feed("", &[]),
        ]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let raw = json!({ "channels": [{
            "Webhook": format!("{site}/api/webhooks/9/alike-test"),
            "RSS": [format!("{site}/feed/0"), format!("{site}/feed/1"), format!("{site}/feed/2")],
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let channel = app.config().channels[0].clone();
        let check = |new: &[&str]| {
            for _ in 0..3 {
                runtime.block_on(app.run_channel(&channel)).unwrap();
            }
            let sent = std::mem::take(&mut *posts.lock().unwrap());
            assert_eq!(sent.len(), new.len(), "{sent:?}");
            for (post, title) in sent.iter().zip(new) {
                assert!(
                    post.to_string().contains(&format!("Post {title}")),
                    "{post}"
                );
            }
        };
        check(&[]);
        *feeds.lock().unwrap() = vec![
            feed("", &["b", "a"]),
            feed(same, &["l", "k"]),
            feed("", &["x"]),
        ];
        check(&["b", "l", "x"]);
        *feeds.lock().unwrap() = vec![
            feed("", &["c", "b", "a"]),
            feed(same, &["m", "l", "k"]),
            feed("", &["y", "x"]),
        ];
        check(&["c", "m", "y"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ids_of_a_shared_link() {
        let link = "https://site.example/";
        for (id, shares) in [
            ("https://site.example/#guid-1", true),
            ("https://site.example/#", true),
            ("https://site.example/#c:chapter", true),
            ("https://site.example/#c:9ec26a72", false),
            ("https://site.example/", false),
            ("https://site.example/post#guid-1", false),
        ] {
            assert_eq!(shares_link(id, link), shares, "{id}");
        }
    }

    /// `DigestFrom`: that many new entries of one feed are one message.
    #[test]
    fn many_new_entries_of_a_feed_are_one_message() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        for (hook, dry) in [("many", false), ("many/picky", false), ("many", true)] {
            let name = format!("xfeeder-test-many-{}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // The entries of the days, the newest first.
            let list = |days: std::ops::RangeInclusive<u32>| {
                let days: Vec<(String, String)> = days
                    .rev()
                    .map(|day| (format!("p{day}"), format!("{day:02} Dec 2026 10:00:00 GMT")))
                    .collect();
                let days: Vec<(&str, &str)> = days
                    .iter()
                    .map(|(id, date)| (id.as_str(), date.as_str()))
                    .collect();
                rss(&days)
            };
            let feeds = Arc::new(Mutex::new(vec![list(1..=2)]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({ "channels": [{
                "Webhook": format!("{site}/api/webhooks/9/{hook}"),
                "RSS": [format!("{site}/feed/0")],
                "DigestFrom": 3,
            }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            let check = |app: &App| {
                runtime.block_on(app.run_channel(&channel)).unwrap();
                std::mem::take(&mut *posts.lock().unwrap())
            };
            assert!(check(&app).is_empty(), "the first check");
            // Two are posts of their own.
            feeds.lock().unwrap()[0] = list(1..=4);
            assert_eq!(check(&app).len(), 2);
            feeds.lock().unwrap()[0] = list(1..=8);
            if dry {
                // Nothing is sent, and the entries are not listed twice.
                drop(app);
                let app = App::new(&config, &cache, true, false).unwrap();
                assert!(check(&app).is_empty());
                assert!(app.dry_digested.lock().unwrap().is_empty());
                continue;
            }
            let sent = check(&app);
            let text = sent[0]["components"][0]["components"][0]["content"].as_str();
            let text = text.unwrap().to_string();
            assert!(
                text.starts_with("🗂️ **4 new posts · site.example**\n\n• [Post p5](https://site.example/p5)\n• [Post p6]"),
                "{text}"
            );
            if hook.ends_with("picky") {
                // Refused: each is a post, at the same check.
                assert_eq!(sent.len(), 5);
                assert!(sent[4].to_string().contains("Post p8"));
            } else {
                assert_eq!(sent.len(), 1, "{sent:?}");
            }
            assert!(check(&app).is_empty(), "all of them are known");
            feeds.lock().unwrap()[0] = list(1..=9);
            let sent = check(&app);
            assert_eq!(sent.len(), 1);
            assert!(!sent[0].to_string().contains("new posts"));
            if hook == "many" {
                // However many: a list, not a list and some posts. What is more
                // than a check takes comes with the next one.
                feeds.lock().unwrap()[0] = list(1..=9 + MANY_MAX as u32 + 20);
                let sent = check(&app);
                assert!((2..=20).contains(&sent.len()), "{}", sent.len());
                assert!(sent[0].to_string().contains("200 new posts"));
                let links = |sent: &[Value]| {
                    let text: String = sent.iter().map(Value::to_string).collect();
                    text.matches("](https://site.example/p").count()
                };
                assert_eq!(links(&sent), MANY_MAX);
                let sent = check(&app);
                assert!(sent[0].to_string().contains("20 new posts"));
                assert_eq!(links(&sent), 20);
                assert!(check(&app).is_empty());
            }
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// `DigestAt`: one message at a set time with all that came in, the feeds
    /// with several entries under their names.
    #[test]
    fn everything_comes_as_one_message_at_a_set_time() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-day-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let day = |hour: u32| format!("Fri, 18 Dec 2026 {hour:02}:00:00 GMT");
        let list = |name: &str, hours: &[u32]| {
            let entries: Vec<(String, String)> = hours
                .iter()
                .map(|h| (format!("{name}{h}"), day(*h)))
                .collect();
            let entries: Vec<(&str, &str)> = entries
                .iter()
                .map(|(n, d)| (n.as_str(), d.as_str()))
                .collect();
            rss(&entries)
        };
        let feeds = Arc::new(Mutex::new(vec![
            list("a", &[1]),
            list("b", &[2]),
            list("c", &[3]),
        ]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let raw = json!({ "channels": [{
            "Webhook": format!("{site}/api/webhooks/9/day"), "DigestAt": "18:00",
            "RSS": (0..3).map(|n| format!("{site}/feed/{n}")).collect::<Vec<_>>(),
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &cache, false, false).unwrap();
        let channels = app.config().channels.clone();
        let channel = &channels[0];
        let mut schedules: HashMap<String, Schedule> = HashMap::new();
        let now = chrono::Utc::now();
        // New: it waits for the next time.
        keep_times(&app, &channels, &mut schedules, &[], now);
        assert!(app.digest_due.lock().unwrap().is_empty());
        let until = collects_until(channel, now, || app.last_digest(channel));
        assert!(until.is_some_and(|until| until > now_ms()));
        // The first check: what the feeds list now is history.
        runtime.block_on(app.check(channel, until)).unwrap();
        *feeds.lock().unwrap() = vec![
            list("a", &[7, 1]),
            list("b", &[9, 5, 2]),
            list("c", &[8, 6, 4, 3]),
        ];
        runtime.block_on(app.check(channel, until)).unwrap();
        *feeds.lock().unwrap() = vec![list("a", &[7]), list("b", &[9]), list("c", &[8])];
        runtime.block_on(app.check(channel, until)).unwrap();
        assert!(posts.lock().unwrap().is_empty());
        // Its time comes: once, however often the queue looks.
        let tomorrow = now + chrono::Duration::days(1);
        // (Also when it waits for a webhook that did not answer.)
        schedules.get_mut(&channel.cache_key).unwrap().send_at = u64::MAX;
        for _ in 0..2 {
            keep_times(&app, &channels, &mut schedules, &[], tomorrow);
            let schedule = &schedules[&channel.cache_key];
            assert_eq!((schedule.next_run_at, schedule.send_at), (0, 0));
        }
        assert!(
            app.digest_due
                .lock()
                .unwrap()
                .contains_key(&channel.cache_key)
        );
        assert_eq!(
            collects_until(channel, tomorrow, || app.last_digest(channel)),
            None
        );
        runtime.block_on(app.check(channel, None)).unwrap();
        let sent = std::mem::take(&mut *posts.lock().unwrap());
        assert_eq!(sent.len(), 1, "{sent:?}");
        let text = sent[0]["components"][0]["components"][0]["content"].as_str();
        let link = |name: &str| format!("• [Post {name}](https://site.example/{name})");
        let lines = [
            "🗂️ **6 new posts**".to_string(),
            String::new(),
            "**site.example**".into(),
            link("b5"),
            link("b9"),
            String::new(),
            "**site.example**".into(),
            link("c4"),
            link("c6"),
            link("c8"),
            String::new(),
            format!("{} · site.example", link("a7")),
        ];
        assert_eq!(text.unwrap(), lines.join("\n"));
        // Done until the next time.
        assert!(app.last_digest(channel) >= u64::try_from(now.timestamp_millis()).unwrap());
        let until = collects_until(channel, chrono::Utc::now(), || app.last_digest(channel));
        assert!(until.is_some());
        runtime.block_on(app.check(channel, until)).unwrap();
        assert!(posts.lock().unwrap().is_empty());
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `QuietHours.Collect`: what a short feed had at night and dropped is
    /// posted in the morning, once, also after a restart.
    #[test]
    fn what_came_in_at_night_is_posted_in_the_morning() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let list = |from: u32, to: u32| {
            let entries: Vec<(String, String)> = (from..=to)
                .rev()
                .map(|n| (format!("n{n}"), format!("Fri, 18 Dec 2026 0{n}:00:00 GMT")))
                .collect();
            let entries: Vec<(&str, &str)> = entries
                .iter()
                .map(|(n, d)| (n.as_str(), d.as_str()))
                .collect();
            rss(&entries)
        };
        for digest in [false, true] {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-night-{digest}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let feeds = Arc::new(Mutex::new(vec![list(1, 1)]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({ "channels": [{
                "Webhook": format!("{site}/api/webhooks/9/night-{digest}"),
                "RSS": [format!("{site}/feed/0")], "RequestSend": 4,
                "QuietHours": { "From": "23:00", "To": "07:00", "Collect": true, "Digest": digest },
            }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let mut app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            let end = Some(now_ms() + 3_600_000);
            runtime.block_on(app.run_channel(&channel)).unwrap();
            // The feed has two entries at a time.
            for from in 2..=5 {
                feeds.lock().unwrap()[0] = list(from, from + 1);
                runtime.block_on(app.check(&channel, end)).unwrap();
                if from == 3 {
                    runtime.block_on(app.flush());
                    drop(app);
                    app = App::new(&config, &cache, false, false).unwrap();
                }
            }
            assert!(posts.lock().unwrap().is_empty());
            if digest {
                let mut due = app.digest_due.lock().unwrap();
                due.insert(channel.cache_key.clone(), DigestDue::default());
            }
            let place = crate::held::place(&channel.cache_key, &channel.feeds[0]);
            assert_eq!(app.state.feed_items(&place).len(), 5);
            feeds.lock().unwrap()[0] = list(6, 7);
            let mut sent = Vec::new();
            for count in [if digest { 1 } else { 6 }, 0, 0] {
                runtime.block_on(app.run_channel(&channel)).unwrap();
                let new: Vec<Value> = posts.lock().unwrap().drain(..).collect();
                assert_eq!(new.len(), count, "{digest}");
                assert!(!app.state.has_feed_items(&place));
                sent.extend(new);
            }
            let text = sent.iter().map(|post: &Value| post.to_string());
            let text = text.collect::<Vec<_>>().join("\n");
            assert_eq!(sent.len(), if digest { 1 } else { 6 }, "{text}");
            let at: Vec<usize> = (2..=7)
                .map(|n| text.find(&format!("Post n{n}")).unwrap())
                .collect();
            assert!(at.is_sorted(), "oldest first: {at:?}");
            assert!(!text.contains("Post n1"));
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_digest_lists_the_new_entries_of_every_feed_once() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-digest-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let old = [("a1", "Thu, 17 Dec 2026 10:00:00 GMT")];
        let feeds = Arc::new(Mutex::new(vec![
            rss(&old),
            rss(&[("b1", "Thu, 17 Dec 2026 11:00:00 GMT")]),
        ]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let raw = json!({ "channels": [{
            // Its own path: webhook pacing is kept per path, shared by tests.
            "Webhook": format!("{site}/api/webhooks/9/digest-test"),
            "RSS": [format!("{site}/feed/0"), format!("{site}/feed/1")],
            "QuietHours": { "From": "23:00", "To": "07:00", "Digest": true },
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &cache, false, false).unwrap();
        let channel = app.config().channels[0].clone();
        // First check: what the feeds list now is history, nothing is posted.
        runtime.block_on(app.run_channel(&channel)).unwrap();
        assert!(posts.lock().unwrap().is_empty());
        // The night: two new posts in one feed, one in the other.
        feeds.lock().unwrap()[0] = rss(&[
            ("a3", "Fri, 18 Dec 2026 03:00:00 GMT"),
            ("a2", "Fri, 18 Dec 2026 01:00:00 GMT"),
            old[0],
        ]);
        feeds.lock().unwrap()[1] = rss(&[
            ("b2", "Fri, 18 Dec 2026 02:00:00 GMT"),
            ("b1", "Thu, 17 Dec 2026 11:00:00 GMT"),
        ]);
        app.digest_due
            .lock()
            .unwrap()
            .insert(channel.cache_key.clone(), DigestDue::default());
        runtime.block_on(app.run_channel(&channel)).unwrap();
        let sent = posts.lock().unwrap().clone();
        assert_eq!(sent.len(), 1, "{sent:?}");
        let text = sent[0]["components"][0]["components"][0]["content"]
            .as_str()
            .unwrap();
        assert!(
            text.starts_with("🌙 **Quiet hours: 3 new posts**"),
            "{text}"
        );
        let a2 = text.find("Post a2").unwrap();
        let b2 = text.find("Post b2").unwrap();
        let a3 = text.find("Post a3").unwrap();
        assert!(a2 < b2 && b2 < a3, "oldest first across feeds: {text}");
        assert_eq!(sent[0]["allowed_mentions"], json!({ "parse": [] }));
        // Recorded: the next check posts nothing, digest or not.
        runtime.block_on(app.run_channel(&channel)).unwrap();
        app.digest_due
            .lock()
            .unwrap()
            .insert(channel.cache_key.clone(), DigestDue::default());
        runtime.block_on(app.run_channel(&channel)).unwrap();
        assert_eq!(posts.lock().unwrap().len(), 1);
        // One new entry after a quiet night: the usual post.
        feeds.lock().unwrap()[1] = rss(&[
            ("b3", "Sat, 19 Dec 2026 02:00:00 GMT"),
            ("b2", "Fri, 18 Dec 2026 02:00:00 GMT"),
        ]);
        app.digest_due
            .lock()
            .unwrap()
            .insert(channel.cache_key.clone(), DigestDue::default());
        runtime.block_on(app.run_channel(&channel)).unwrap();
        let sent = posts.lock().unwrap().clone();
        assert_eq!(sent.len(), 2);
        assert!(!sent[1].to_string().contains("Quiet hours"), "{}", sent[1]);
        assert!(sent[1].to_string().contains("Post b3"));
        // No feed can be read when the window ends: the digest waits.
        let saved = std::mem::replace(
            &mut *feeds.lock().unwrap(),
            vec![String::new(), String::new()],
        );
        app.digest_due
            .lock()
            .unwrap()
            .insert(channel.cache_key.clone(), DigestDue::default());
        runtime.block_on(app.run_channel(&channel)).unwrap();
        assert_eq!(posts.lock().unwrap().len(), 2);
        *feeds.lock().unwrap() = saved;
        feeds.lock().unwrap()[0] = rss(&[
            ("a5", "Sun, 20 Dec 2026 03:00:00 GMT"),
            ("a4", "Sun, 20 Dec 2026 01:00:00 GMT"),
            ("a3", "Fri, 18 Dec 2026 03:00:00 GMT"),
        ]);
        runtime.block_on(app.run_channel(&channel)).unwrap();
        let sent = posts.lock().unwrap().clone();
        assert_eq!(sent.len(), 3, "{sent:?}");
        assert!(sent[2].to_string().contains("Quiet hours: 2 new posts"));
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An entry that two feeds have is listed once, and the history of both
    /// has it (`Settings.OncePerChannel`).
    #[test]
    fn a_digest_lists_an_entry_of_two_feeds_once() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let entries = |names: &[&str]| {
            let entry = |(i, name): (usize, &&str)| {
                format!(
                    "<item><title>Post {name}</title><link>https://x.example/{name}</link>\
                     <pubDate>Fri, 18 Dec 2026 0{i}:00:00 GMT</pubDate></item>"
                )
            };
            let items: String = names.iter().enumerate().map(entry).collect();
            format!("<rss version=\"2.0\"><channel><title>t</title>{items}</channel></rss>")
        };
        for (once, posts_then) in [(true, 1), (false, 2)] {
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-test-twice-{once}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let feeds = Arc::new(Mutex::new(vec![entries(&["a"]), entries(&["b"])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({ "channels": [{
                "Webhook": format!("{site}/api/webhooks/9/twice-{once}"),
                "RSS": [format!("{site}/feed/0"), format!("{site}/feed/1"), format!("{site}/feed/2")],
                "QuietHours": { "From": "23:00", "To": "07:00", "Digest": true },
            }], "Settings": { "OncePerChannel": once } });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            let check = |digest: bool| {
                if digest {
                    let mut due = app.digest_due.lock().unwrap();
                    due.insert(channel.cache_key.clone(), DigestDue::default());
                }
                runtime.block_on(app.run_channel(&channel)).unwrap();
                posts.lock().unwrap().clone()
            };
            feeds.lock().unwrap().push(entries(&["c"]));
            assert!(check(false).is_empty());
            *feeds.lock().unwrap() = vec![
                entries(&["a", "x", "y"]),
                entries(&["b", "x"]),
                entries(&["c"]),
            ];
            let sent = check(true);
            assert_eq!(sent.len(), 1);
            let text = sent[0]["components"][0]["components"][0]["content"]
                .as_str()
                .unwrap();
            let times = text.matches("Post x").count();
            assert_eq!(times, if once { 1 } else { 2 }, "{text}");
            assert!(text.contains("Post y"));
            // Both feeds have it in their history, and a third feed that
            // brings it later has nothing new.
            assert_eq!(check(false).len(), 1);
            feeds.lock().unwrap()[2] = entries(&["c", "x"]);
            assert_eq!(check(false).len(), posts_then);
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Epic's list and GamerPower's in one channel: one post when a game is
    /// announced, one when it is free, whoever has it first.
    #[test]
    fn a_giveaway_is_posted_when_it_begins() {
        const EPIC: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions";
        const POWER: &str = "https://www.gamerpower.com/api/giveaways?type=game";
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        // (Of the store, by the number of the game and whether it has begun.)
        let epic = |game: u32, status: &str| {
            let soon = if status == "Upcoming" {
                ":upcoming"
            } else {
                ""
            };
            json!({ "title": format!("Game {game}"), "link": format!("https://store.epicgames.com/en-US/p/game-{game}"),
                "guid": format!("epic:{game}:1798{game}{soon}"), "isoDate": "2026-12-25T16:00:00.000Z",
                "categories": [status, "Epic Games"], "offer": { "status": status } })
        };
        let power = |game: u32| {
            json!({ "title": format!("Game {game} (Epic Games) Giveaway"), "link": format!("https://www.gamerpower.com/game-{game}"),
                "guid": format!("gamerpower:{game}"), "isoDate": "2026-12-25T17:00:00.000Z",
                "categories": ["Free now", "PC", "Epic Games Store"], "offer": { "status": "Free now" } })
        };
        for (first, expected) in [
            // GamerPower comes after the store, or before it.
            (EPIC, ["Upcoming", "Free now"]),
            (POWER, ["Upcoming", "Giveaway"]),
        ] {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-begins-{}-{}",
                expected[1].len(),
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(Default::default(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({ "channels": [{ "Webhook": format!("{site}/api/webhooks/9/begins"), "RSS": [EPIC, POWER] }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            let webhook = format!("{site}/api/webhooks/9/begins");
            let targets = Targets::new(webhook, None, None, None, &channel.raw);
            let look = |source: &str, entries: Vec<Value>| {
                let bucket = app.bucket_key(&channel);
                let mut history = app.source_history(&bucket, source).unwrap();
                let all = app.process(
                    &channel,
                    &mut history,
                    source,
                    entries,
                    &targets,
                    false,
                    None,
                );
                assert!(!runtime.block_on(all).unwrap().failed);
                posts.lock().unwrap().len()
            };
            let (old, soon, now) = (
                epic(1, "Free now"),
                epic(2, "Upcoming"),
                epic(2, "Free now"),
            );
            assert_eq!(look(EPIC, vec![old.clone()]), 0);
            assert_eq!(look(POWER, vec![power(1)]), 0);
            assert_eq!(look(EPIC, vec![old.clone(), soon.clone()]), 1);
            assert_eq!(look(EPIC, vec![old.clone(), soon]), 1);
            for source in [first, if first == EPIC { POWER } else { EPIC }, EPIC, POWER] {
                let entries = match source {
                    EPIC => vec![now.clone()],
                    _ => vec![power(2), power(1)],
                };
                assert_eq!(look(source, entries), 2, "{source}");
            }
            let said = posts
                .lock()
                .unwrap()
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>();
            for (said, words) in said.iter().zip(expected) {
                assert!(said.contains(words), "{words}: {said}");
            }
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// `GiveawayEnds`: a free game comes once more before it is over, but not
    /// one that is found in its last hours.
    #[test]
    fn a_giveaway_is_posted_again_before_it_ends() {
        const EPIC: &str = "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions";
        const POWER: &str = "https://www.gamerpower.com/api/giveaways?type=game";
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let until =
            |hours: i64| crate::text::iso(chrono::Utc::now() + chrono::Duration::hours(hours));
        let epic = |game: u32, hours: i64| {
            json!({ "title": format!("Game {game}"), "link": format!("https://store.epicgames.com/en-US/p/game-{game}"),
                "guid": format!("epic:{game}:1798{game}"), "isoDate": "2026-12-25T16:00:00.000Z",
                "categories": ["Free now", "Epic Games"], "offer": { "status": "Free now", "until": until(hours) } })
        };
        let power = |game: u32, hours: i64| {
            json!({ "title": format!("Game {game} (Epic Games) Giveaway"), "link": format!("https://www.gamerpower.com/game-{game}"),
                "guid": format!("gamerpower:{game}"), "isoDate": "2026-12-25T17:00:00.000Z",
                "categories": ["Free now", "PC", "Epic Games Store"], "offer": { "status": "Free now", "until": until(hours) } })
        };
        for (ends, expected) in [
            (json!(3), [1, 3, 3, 3, 4, 4]),
            (json!(null), [1, 1, 1, 1, 2, 2]),
        ] {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-ends-{}-{}",
                expected[1],
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(Default::default(), posts.clone()));
            let config = dir.join("config.json");
            let webhook = format!("{site}/api/webhooks/9/ends");
            let raw = json!({ "Settings": { "GiveawayEnds": ends }, "channels": [{ "Webhook": webhook, "RSS": [EPIC, POWER] }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
            apply_settings(&app.config());
            let channel = app.config().channels[0].clone();
            let targets = Targets::new(webhook, None, None, None, &channel.raw);
            let look = |source: &str, entries: Vec<Value>| {
                let bucket = app.bucket_key(&channel);
                let mut history = app.source_history(&bucket, source).unwrap();
                let all = app.process(
                    &channel,
                    &mut history,
                    source,
                    entries,
                    &targets,
                    false,
                    None,
                );
                assert!(!runtime.block_on(all).unwrap().failed);
                posts.lock().unwrap().len()
            };
            assert_eq!(look(EPIC, vec![epic(1, 24)]), 0);
            assert_eq!(look(POWER, vec![power(1, 24)]), 0);
            let counts = [
                look(EPIC, vec![epic(1, 24), epic(2, 24)]),
                look(EPIC, vec![epic(1, 2), epic(2, 2)]),
                look(EPIC, vec![epic(1, 2), epic(2, 2)]),
                // The other source has the same reminder.
                look(POWER, vec![power(1, 2), power(2, 2)]),
                look(EPIC, vec![epic(3, 1), epic(1, 2), epic(2, 2)]),
                look(EPIC, vec![epic(3, 1), epic(1, 1), epic(2, 1)]),
            ];
            assert_eq!(counts, expected);
            let said: Vec<String> = posts.lock().unwrap().iter().map(Value::to_string).collect();
            let last = |said: &String| said.contains("⏰ **Last hours**");
            assert_eq!(
                said.iter().filter(|said| last(said)).count(),
                expected[1] - 1,
                "{said:?}"
            );
            assert!(!last(&said[0]) && !last(said.last().unwrap()));
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
        crate::free_games::set_ends(&Value::Null);
    }

    /// The channel gets another name while XFeeder is stopped, and nothing is
    /// posted in the next run: what another of its feeds brings later is
    /// still known (`cache.json`; `sent.json` may be older than the post).
    #[test]
    fn what_was_posted_follows_a_renamed_channel() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let entries = |names: &[&str]| {
            let entry = |(i, name): (usize, &&str)| {
                format!(
                    "<item><title>Post number {name}</title><link>https://x.example/{name}</link>\
                     <pubDate>Fri, 18 Dec 2026 0{i}:00:00 GMT</pubDate></item>"
                )
            };
            let items: String = names.iter().enumerate().map(entry).collect();
            format!("<rss version=\"2.0\"><channel><title>t</title>{items}</channel></rss>")
        };
        let dir = std::env::temp_dir().join(format!("xfeeder-test-notes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let feeds = Arc::new(Mutex::new(vec![entries(&["a"]), entries(&["b"])]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let run = |name: &str| {
            let channel = json!({
                "Webhook": format!("{site}/api/webhooks/9/notes"),
                "RSS": [format!("{site}/feed/0"), format!("{site}/feed/1")],
            });
            let raw = json!({ "channels": { name: channel } });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            runtime.block_on(app.run_channel(&channel)).unwrap();
            runtime.block_on(app.flush());
            // Killed before it was written.
            let _ = std::fs::remove_file(dir.join("sent.json"));
            posts.lock().unwrap().len()
        };
        assert_eq!(run("news"), 0);
        feeds.lock().unwrap()[0] = entries(&["x", "a"]);
        assert_eq!(run("news"), 1);
        assert_eq!(run("games"), 1);
        feeds.lock().unwrap()[1] = entries(&["x", "b"]);
        assert_eq!(run("games"), 1);
        feeds.lock().unwrap()[1] = entries(&["y", "x", "b"]);
        assert_eq!(run("deals"), 2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What waits for the next digest goes with a channel whose key changes:
    /// a feed added to a channel of a list, a new name.
    #[test]
    fn what_waits_follows_an_edited_channel() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        for (number, edit) in [
            "a feed more",
            "another name",
            "names exchanged",
            "a corrected address",
            "a corrected address in a list",
        ]
        .into_iter()
        .enumerate()
        {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-waits-{number}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let at = |n: u32| format!("Fri, 18 Dec 2026 0{n}:00:00 GMT");
            let feed = |entries: &[(&str, u32)]| {
                let entries: Vec<_> = entries.iter().map(|(id, n)| (*id, at(*n))).collect();
                let entries: Vec<_> = entries.iter().map(|(id, at)| (*id, at.as_str())).collect();
                rss(&entries)
            };
            let feeds = Arc::new(Mutex::new(vec![
                feed(&[("a1", 1)]),
                feed(&[("b1", 1)]),
                feed(&[("c1", 1)]),
            ]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let channel = |hook: u32, feeds: &[u32]| {
                let feeds: Vec<String> = feeds.iter().map(|n| format!("{site}/feed/{n}")).collect();
                json!({ "Webhook": format!("{site}/api/webhooks/{hook}/x"), "RSS": feeds, "DigestAt": "18:00" })
            };
            let (before, after, times) = match number {
                0 => (
                    json!([channel(1, &[0])]),
                    json!([channel(1, &[0, 2])]),
                    [1_000, 0],
                ),
                1 => (
                    json!({ "x": channel(1, &[0]) }),
                    json!({ "y": channel(1, &[0]) }),
                    [1_000, 0],
                ),
                3 | 4 => {
                    let mut corrected = channel(1, &[0]);
                    corrected["RSS"] = json!([format!("{site}/feed/0/")]);
                    let list = number == 4;
                    let channels = |channel: Value| match list {
                        true => json!([channel]),
                        false => json!({ "x": channel }),
                    };
                    (channels(channel(1, &[0])), channels(corrected), [1_000, 0])
                }
                _ => (
                    json!({ "x": channel(1, &[0]), "y": channel(2, &[1]) }),
                    json!({ "x": channel(2, &[1]), "y": channel(1, &[0]) }),
                    [1_001, 1_000],
                ),
            };
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let write = |channels: &Value| {
                std::fs::write(&config, json!({ "channels": channels }).to_string()).unwrap();
            };
            write(&before);
            let app = App::new(&config, &cache, false, false).unwrap();
            let last = |app: &App, index: usize| app.last_digest(&app.config().channels[index]);
            for (index, channel) in app.config().channels.iter().enumerate() {
                let place = crate::digest_at::place(&channel.cache_key);
                app.state
                    .set_feed_state(&place, json!({ "at": 1_000 + index }));
                runtime
                    .block_on(app.check(channel, Some(u64::MAX)))
                    .unwrap();
            }
            *feeds.lock().unwrap() = vec![
                feed(&[("a3", 3), ("a2", 2)]),
                feed(&[("b3", 3), ("b2", 2)]),
                feed(&[("c1", 1)]),
            ];
            for channel in app.config().channels.clone() {
                runtime
                    .block_on(app.check(&channel, Some(u64::MAX)))
                    .unwrap();
            }
            runtime.block_on(app.flush());
            drop(app);
            write(&after);
            *feeds.lock().unwrap() =
                vec![feed(&[("a4", 4)]), feed(&[("b4", 4)]), feed(&[("c1", 1)])];
            let app = App::new(&config, &cache, false, false).unwrap();
            for (index, channel) in app.config().channels.iter().enumerate() {
                app.bucket_key(channel);
                assert_eq!(last(&app, index), times[index], "{edit}");
                app.want_digest(channel);
                runtime.block_on(app.run_channel(channel)).unwrap();
            }
            let sent: Vec<String> = posts.lock().unwrap().iter().map(Value::to_string).collect();
            let all = sent.concat();
            for id in ["a2", "a3", "a4"] {
                assert_eq!(
                    all.matches(&format!("Post {id}")).count(),
                    1,
                    "{edit}: {id} in {sent:?}"
                );
            }
            assert_eq!(
                sent.len(),
                after.as_object().map_or(1, serde_json::Map::len),
                "{edit}"
            );
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A webhook of a forum channel: each post opens a thread with the title
    /// as its name (`Settings.ForumPosts`).
    #[test]
    fn posts_in_a_forum_channel_open_threads() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        for on in [true, false] {
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-test-forum-{on}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let old = ("a1", "Thu, 17 Dec 2026 10:00:00 GMT");
            let feeds = Arc::new(Mutex::new(vec![rss(&[old])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let config = dir.join("config.json");
            let raw = json!({ "Settings": { "ForumPosts": on }, "channels": [{
                "Webhook": format!("{site}/api/webhooks/9/{on}/forum"),
                "ForumTags": ["77"],
                "RSS": [format!("{site}/feed/0")],
            }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
            let channel = app.config().channels[0].clone();
            runtime.block_on(app.run_channel(&channel)).unwrap();
            feeds.lock().unwrap()[0] = rss(&[
                ("a3", "Fri, 18 Dec 2026 03:00:00 GMT"),
                ("a2", "Fri, 18 Dec 2026 01:00:00 GMT"),
                old,
            ]);
            runtime.block_on(app.run_channel(&channel)).unwrap();
            let names: Vec<String> = posts
                .lock()
                .unwrap()
                .iter()
                .map(|post| format!("{}{}", post["thread_name"], post["applied_tags"]))
                .collect();
            if on {
                // Asked once without a name, then the webhook is known.
                let named = |name: &str| format!("\"{name}\"[\"77\"]");
                assert_eq!(
                    names,
                    ["nullnull".into(), named("Post a2"), named("Post a3")]
                );
                let sent = crate::sent::select(|record| record.channel == channel.cache_key);
                let thread = crate::forum::thread_of(&sent[0].message_id, &sent[0].discord_channel);
                assert_eq!(thread, Some("2"));
            } else {
                assert!(names.iter().all(|name| name == "nullnull"), "{names:?}");
            }
            // For the other tests.
            crate::forum::set_enabled(&json!({}));
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A digest that cannot be sent waits for the next check; one that is
    /// refused becomes the usual posts.
    #[test]
    fn a_digest_waits_for_discord() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let old = ("a1", "Thu, 17 Dec 2026 10:00:00 GMT");
        let night = [
            ("a3", "Fri, 18 Dec 2026 03:00:00 GMT"),
            ("a2", "Fri, 18 Dec 2026 01:00:00 GMT"),
            old,
        ];
        // The path of the webhook, and what is asked of it at each check:
        // a digest (`D`) or the post of an entry.
        let cases: [(&str, &[&str]); 4] = [
            ("busy-2", &["D", "D", "D", ""]),
            // (The posts fail, too: it is not the digest.)
            ("busy-8", &["D", "D", "D", "D", "D", "D 2 3", "D", ""]),
            ("busy-99", &["D", "D", "D", "D", "D", "D 2 3", "D 2 3"]),
            ("picky", &["D 2 3", ""]),
        ];
        for (number, (webhook, checks)) in cases.into_iter().enumerate() {
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-test-busy-{number}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let feeds = Arc::new(Mutex::new(vec![rss(&[old])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let config = dir.join("config.json");
            let raw = json!({ "channels": [{
                "Webhook": format!("{site}/api/webhooks/{number}/{webhook}"),
                "RSS": [format!("{site}/feed/0")],
                "QuietHours": { "From": "23:00", "To": "07:00", "Digest": true },
            }] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
            let channel = app.config().channels[0].clone();
            runtime.block_on(app.run_channel(&channel)).unwrap();
            assert!(posts.lock().unwrap().is_empty());
            feeds.lock().unwrap()[0] = rss(&night);
            let key = channel.cache_key.clone();
            let mut due = app.digest_due.lock().unwrap();
            due.insert(key, DigestDue::default());
            drop(due);
            let mut asked = 0;
            for (check, expected) in checks.iter().enumerate() {
                runtime.block_on(app.run_channel(&channel)).unwrap();
                let all = posts.lock().unwrap().clone();
                let sent: Vec<&str> = all[asked..]
                    .iter()
                    .map(|post| {
                        let post = post.to_string();
                        ["Quiet hours", "Post a2", "Post a3"]
                            .iter()
                            .position(|text| post.contains(text))
                            .map_or("?", |at| ["D", "2", "3"][at])
                    })
                    .collect();
                asked = all.len();
                assert_eq!(&sent.join(" "), expected, "{webhook}, check {check}");
            }
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// A channel that collects misses nothing while its webhook is down: what
    /// the feed listed then is in the digest that gets through.
    #[test]
    fn what_a_digest_could_not_send_is_kept() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let entry = |n: u32| (format!("a{n}"), format!("Fri, 18 Dec 2026 0{n}:00:00 GMT"));
        let feed = |numbers: &[u32]| {
            let entries: Vec<_> = numbers.iter().map(|n| entry(*n)).collect();
            let entries: Vec<_> = entries
                .iter()
                .map(|(name, date)| (name.as_str(), date.as_str()))
                .collect();
            rss(&entries)
        };
        for (number, setting) in [
            json!({ "DigestAt": "18:00" }),
            json!({ "QuietHours": { "From": "23:00", "To": "07:00", "Collect": true, "Digest": true } }),
            json!({ "QuietHours": { "From": "23:00", "To": "07:00", "Collect": true } }),
        ]
        .into_iter()
        .enumerate()
        {
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-test-kept-{number}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let feeds = Arc::new(Mutex::new(vec![feed(&[1])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let config = dir.join("config.json");
            let mut channel = setting;
            channel["Webhook"] = json!(format!("{site}/api/webhooks/{number}/busy-1"));
            channel["RSS"] = json!([format!("{site}/feed/0")]);
            let raw = json!({ "Settings": { "Retries": { "WebhookAttempts": 1 } }, "channels": [channel] });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
            let channel = app.config().channels[0].clone();
            assert!(channel.collects());
            let check = |feed: String, until: Option<u64>, digest: bool| {
                feeds.lock().unwrap()[0] = feed;
                if digest {
                    app.want_digest(&channel);
                }
                runtime.block_on(app.check(&channel, until)).unwrap()
            };
            let later = Some(u64::MAX);
            check(feed(&[1]), later, false);
            check(feed(&[3, 2]), later, false);
            let digest = number < 2;
            // The webhook is down when the time comes; then only collected.
            let result = check(feed(&[4, 3]), None, digest);
            assert!(result.failure.is_some() && !result.collected, "{number}");
            let result = check(feed(&[6, 5]), later, false);
            assert!(result.failure.is_none() && result.collected, "{number}");
            check(feed(&[7]), None, false);
            // (All but the first one, which failed.)
            let sent: Vec<String> = posts.lock().unwrap()[1..]
                .iter()
                .map(Value::to_string)
                .collect();
            for n in 1..8 {
                let times = sent.concat().matches(&format!("Post a{n}")).count();
                assert_eq!(times, usize::from(n > 1), "{number}: a{n} in {sent:?}");
            }
            assert_eq!(sent.len(), if digest { 1 } else { 6 }, "{number}");
            let count = posts.lock().unwrap().len();
            // Nothing is left to send.
            check(feed(&[7]), None, false);
            assert_eq!(posts.lock().unwrap().len(), count);
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    /// Discord does not answer at the set time, Telegram does: only Discord's
    /// message is sent again, and the next one is for both.
    #[test]
    fn a_digest_for_one_of_two_targets() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-two-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // (The feed keeps only its last two.)
        let feed = |names: &[u32]| {
            let day = |n: &u32| format!("Fri, 18 Dec 2026 0{n}:00:00 GMT");
            let entries: Vec<_> = names.iter().map(|n| (format!("a{n}"), day(n))).collect();
            let entries: Vec<_> = entries
                .iter()
                .map(|(n, d)| (n.as_str(), d.as_str()))
                .collect();
            rss(&entries)
        };
        let feeds = Arc::new(Mutex::new(vec![feed(&[1])]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let raw = json!({ "Settings": { "Retries": { "WebhookAttempts": 1 } }, "channels": [{
            "Webhook": format!("{site}/api/webhooks/9/busy-1"),
            "Telegram": { "BotToken": "1:x", "ChatID": "1", "ApiUrl": site },
            "RSS": [format!("{site}/feed/0")],
            "DigestAt": "18:00",
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let channel = app.config().channels[0].clone();
        // What a check sent: "T 2 3" to Telegram, "D 2 3" to Discord, whose
        // webhook is busy for the first post counted.
        let check = |busy: bool, listed: &[u32], until: Option<u64>, digest: bool| {
            *posts.lock().unwrap() = vec![Value::Null; usize::from(!busy)];
            feeds.lock().unwrap()[0] = feed(listed);
            if digest {
                app.want_digest(&channel);
            }
            runtime.block_on(app.check(&channel, until)).unwrap();
            let sent = posts.lock().unwrap();
            let mut sent: Vec<String> = sent
                .iter()
                .filter(|post| !post.is_null())
                .map(|post| {
                    let text = post.to_string();
                    let named = (1..10).filter(|n| text.contains(&format!("Post a{n}")));
                    let named: String = named.map(|n| format!(" {n}")).collect();
                    let to = if post.get("chat_id").is_some() {
                        "T"
                    } else {
                        "D"
                    };
                    format!("{to}{named}")
                })
                .collect();
            sent.sort();
            sent
        };
        let nothing: [&str; 0] = [];
        assert_eq!(check(true, &[1], Some(u64::MAX), false), nothing);
        assert_eq!(check(true, &[3, 2], None, true), ["D 2 3", "T 2 3"]);
        let again = || app.digest_due.lock().unwrap().len();
        assert_eq!(again(), 1);
        assert_eq!(check(true, &[5, 4], None, false), ["D 2 3 4 5"]);
        assert_eq!(again(), 1);
        // Telegram has waited for 4 and 5, which the feed no longer lists.
        assert_eq!(
            check(true, &[7, 6], None, true),
            ["D 2 3 4 5 6 7", "T 4 5 6 7"]
        );
        assert_eq!(check(false, &[9, 8], None, false), ["D 2 3 4 5 6 7 8 9"]);
        assert_eq!(again(), 0);
        assert_eq!(check(false, &[9], None, true), ["T 8 9"]);
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `Replace` is for what a post shows: the history and the other feeds of
    /// the channel are compared with what the site wrote.
    #[test]
    fn corrections_are_for_the_post_alone() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-replace-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let day = "Fri, 18 Dec 2026 01:00:00 GMT";
        let feeds = Arc::new(Mutex::new(vec![rss(&[("a1", day)]); 2]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let raw = json!({ "channels": [{
            "Webhook": format!("{site}/api/webhooks/9/replace"),
            "RSS": [format!("{site}/feed/0"), format!("{site}/feed/1")],
            "DigestAt": "18:00",
            "Replace": { "Find": "/^Post (.)/", "With": "Wpis $1-", "In": "title" },
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let channel = app.config().channels[0].clone();
        let check = |listed: &[(&str, &str)]| {
            posts.lock().unwrap().clear();
            *feeds.lock().unwrap() = vec![rss(listed); 2];
            app.want_digest(&channel);
            runtime.block_on(app.check(&channel, None)).unwrap();
            posts
                .lock()
                .unwrap()
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
        };
        assert!(check(&[("a1", day)]).is_empty());
        // One new entry is a post, and the other feed has it too.
        let sent = check(&[("a2", day), ("a1", day)]);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(
            sent[0].contains("Wpis a-2") && !sent[0].contains("Post a2"),
            "{sent:?}"
        );
        // Two are a list.
        let sent = check(&[("a4", day), ("a3", day), ("a2", day)]);
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(
            sent[0].contains("Wpis a-3") && sent[0].contains("Wpis a-4"),
            "{sent:?}"
        );
        assert!(check(&[("a4", day), ("a3", day)]).is_empty());
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One notification for a digest, however many messages it takes.
    #[test]
    fn a_long_digest_mentions_once() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = ("a0", "Thu, 17 Dec 2026 10:00:00 GMT");
        let feeds = Arc::new(Mutex::new(vec![rss(&[old])]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let raw = json!({ "channels": [{
            "Webhook": format!("{site}/api/webhooks/5/x"), "RSS": [format!("{site}/feed/0")],
            "DigestAt": "18:00", "Ping": "123456789012345678",
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let channel = app.config().channels[0].clone();
        runtime
            .block_on(app.check(&channel, Some(u64::MAX)))
            .unwrap();
        let ids: Vec<String> = (1..=150).map(|n| format!("a{n}")).collect();
        let new = "Fri, 18 Dec 2026 03:00:00 GMT";
        let entries: Vec<(&str, &str)> = ids.iter().map(|id| (id.as_str(), new)).collect();
        feeds.lock().unwrap()[0] = rss(&entries);
        app.want_digest(&channel);
        runtime.block_on(app.run_channel(&channel)).unwrap();
        let sent = std::mem::take(&mut *posts.lock().unwrap());
        assert!(sent.len() > 1);
        let mentions: Vec<bool> = sent
            .iter()
            .map(|post| post["allowed_mentions"]["roles"].is_array())
            .collect();
        assert!(
            mentions[0] && !mentions[1..].contains(&true),
            "{mentions:?}"
        );
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// How old an entry may be is about the time when it came in.
    #[test]
    fn a_weekly_digest_lists_what_was_fresh_when_it_came_in() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-fresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = ("a1", "Thu, 17 Dec 2026 10:00:00 GMT");
        let feeds = Arc::new(Mutex::new(vec![rss(&[old])]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let config = dir.join("config.json");
        let raw = json!({
            "Settings": { "RepostGuard": { "MinEntries": 2, "Share": 10, "MaxAgeHours": 24 } },
            "channels": [{
                "Webhook": format!("{site}/api/webhooks/3/x"), "RSS": [format!("{site}/feed/0")],
                "DigestAt": "Fri 18:00", "Filters": { "MaxAgeHours": 24 },
            }],
        });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        let channel = app.config().channels[0].clone();
        runtime
            .block_on(app.check(&channel, Some(u64::MAX)))
            .unwrap();
        let hours = |ago: i64| chrono::Utc::now() - chrono::Duration::hours(ago);
        let entry = |id: &str, published: i64, came_in: i64| {
            json!({ "title": format!("Post {id}"), "link": format!("https://site.example/{id}"),
                "isoDate": crate::text::iso(hours(published)), "cameIn": hours(came_in).timestamp_millis() })
        };
        let place = crate::held::place(&channel.cache_key, &channel.feeds[0]);
        let waiting = [
            entry("fresh1", 100, 99),
            entry("fresh2", 90, 80),
            entry("stale", 100, 60),
        ];
        app.state.hold(&place, &waiting);
        app.want_digest(&channel);
        runtime.block_on(app.run_channel(&channel)).unwrap();
        let sent = posts
            .lock()
            .unwrap()
            .iter()
            .map(Value::to_string)
            .collect::<String>();
        for (id, listed) in [("fresh1", true), ("fresh2", true), ("stale", false)] {
            assert_eq!(
                sent.contains(&format!("Post {id}")),
                listed,
                "{id} in {sent}"
            );
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_channel_that_collects_goes_on_while_its_webhook_is_down() {
        let result = |failed: bool, collected: bool, collects: bool| ChannelResult {
            failure: failed.then(|| "Digest delivery failed".into()),
            next_due_ms: None,
            next_round_ms: None,
            collected,
            collects,
            round: None,
        };
        let minutes = |at: u64| (at.saturating_sub(now_ms()) as f64 / 60_000.0).round();
        let mut schedule = Schedule::default();
        // It backs off from the webhook, not from the feeds.
        for (send, check) in [(10.0, 10.0), (20.0, 10.0), (40.0, 10.0)] {
            schedule.done(10, &result(true, false, true));
            assert_eq!(minutes(schedule.send_at), send);
            assert_eq!(minutes(schedule.next_run_at), check);
        }
        let (send_at, failures) = (schedule.send_at, schedule.failures);
        schedule.done(10, &result(false, true, true));
        assert_eq!((schedule.send_at, schedule.failures), (send_at, failures));
        assert_eq!(minutes(schedule.next_run_at), 10.0);
        schedule.done(10, &result(false, false, true));
        assert_eq!((schedule.send_at, schedule.failures), (0, 0));
        // Any other channel waits with everything.
        for wait in [10.0, 20.0] {
            schedule.done(10, &result(true, false, false));
            assert_eq!((schedule.send_at, minutes(schedule.next_run_at)), (0, wait));
        }
    }

    #[test]
    fn a_post_nobody_confirmed_is_not_posted_twice() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        // Default, then `RetryUnconfirmed`.
        for (retry, checks) in [
            (false, [(1, true), (2, true), (2, false)]),
            (true, [(2, true), (4, true), (6, true)]),
        ] {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-unconfirmed-{retry}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let feeds = Arc::new(Mutex::new(vec![rss(&[(
                "a1",
                "Thu, 17 Dec 2026 10:00:00 GMT",
            )])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({
                "Settings": { "RetryUnconfirmed": retry },
                "channels": [{
                    "Webhook": format!("{site}/api/webhooks/9/silent-{retry}"),
                    "RSS": [format!("{site}/feed/0")],
                }],
            });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            runtime.block_on(app.run_channel(&channel)).unwrap();
            feeds.lock().unwrap()[0] = rss(&[
                ("a3", "Fri, 18 Dec 2026 03:00:00 GMT"),
                ("a2", "Fri, 18 Dec 2026 01:00:00 GMT"),
                ("a1", "Thu, 17 Dec 2026 10:00:00 GMT"),
            ]);
            // By default one entry a check: the destination does not
            // answer, so the rest of that check is not tried.
            for (total, failed) in checks {
                let result = runtime.block_on(app.run_channel(&channel)).unwrap();
                assert_eq!(posts.lock().unwrap().len(), total, "retry {retry}");
                assert_eq!(result.failure.is_some(), failed, "retry {retry}");
            }
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn one_shot_checks_as_many_channels_at_once_as_the_config_says() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        for (setting, expected) in [(json!(null), 1), (json!(3), 3)] {
            // A site that takes 100 ms for a feed and counts how many wait.
            let open = Arc::new(AtomicUsize::new(0));
            let most = Arc::new(AtomicUsize::new(0));
            let listener = runtime
                .block_on(tokio::net::TcpListener::bind("127.0.0.1:0"))
                .unwrap();
            let site = format!("http://{}", listener.local_addr().unwrap());
            let (now, max) = (open.clone(), most.clone());
            runtime.spawn(async move {
                while let Ok((mut socket, _)) = listener.accept().await {
                    let (now, max) = (now.clone(), max.clone());
                    tokio::spawn(async move {
                        let _ = socket.read(&mut [0; 4096]).await;
                        max.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                        tokio::time::sleep(Duration::from_millis(100)).await;
                        now.fetch_sub(1, Ordering::SeqCst);
                        let feed = rss(&[("a1", "Thu, 17 Dec 2026 10:00:00 GMT")]);
                        let reply = format!(
                            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{feed}",
                            feed.len()
                        );
                        let _ = socket.write_all(reply.as_bytes()).await;
                    });
                }
            });
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-once-{expected}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            // One of them is paused.
            let channels: Vec<_> = (0..7)
                .map(|n| json!({ "Webhook": format!("{site}/api/webhooks/{n}/x"), "RSS": [format!("{site}/{n}")], "Enabled": n != 2 }))
                .collect();
            let raw =
                json!({ "Settings": { "MaxConcurrentChannels": setting }, "channels": channels });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = Arc::new(App::new(&config, &cache, false, false).unwrap());
            assert_eq!(runtime.block_on(app.run_once()).unwrap(), (6, 6));
            assert_eq!(most.load(Ordering::SeqCst), expected);
            let checked = app.state.feeds_where(|_, _| true);
            assert!(checked.len() == 6 && !checked.contains(&format!("{site}/2")));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_feed_that_was_always_broken_keeps_its_history() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let dir = std::env::temp_dir().join(format!("xfeeder-test-former-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let item = |id: &str| {
            format!(
                "<item><title>Post {id}</title><link>https://site.example/?p={id}&amp;b=1</link><pubDate>Thu, 17 Dec 2026 10:00:00 GMT</pubDate></item>"
            )
        };
        // Never closed: read entry by entry.
        let feed = |items: &str| format!("<rss version=\"2.0\"><channel>{items}</channel>");
        let feeds = Arc::new(Mutex::new(vec![feed(&(item("2") + &item("1")))]));
        let posts = Arc::new(Mutex::new(Vec::new()));
        let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let raw = json!({ "channels": [{
            "Webhook": format!("{site}/api/webhooks/9/former"),
            "RSS": [format!("{site}/feed/0")],
        }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &cache, false, false).unwrap();
        let channel = app.config().channels[0].clone();
        let bucket = app.bucket_key(&channel);
        let source = format!("{site}/feed/0::webhook");
        // What 3.1 recorded for post 1; post 2 is new.
        let former = crate::text::normalize_link("https://site.example/?p=1&amp;b=1");
        runtime
            .block_on(app.persist(
                &bucket,
                json!({ source.clone(): [former] }).as_object().unwrap(),
            ))
            .unwrap();
        for _ in 0..2 {
            runtime.block_on(app.run_channel(&channel)).unwrap();
            let sent = posts.lock().unwrap().clone();
            assert_eq!(sent.len(), 1, "{sent:?}");
            assert!(sent[0].to_string().contains("Post 2"));
        }
        let kept = app
            .source_history(&bucket, &format!("{site}/feed/0"))
            .unwrap()[&source]
            .to_string();
        for id in ["?p=1&b=1", "?p=2&b=1"] {
            assert!(
                kept.contains(&format!("https://site.example/{id}\"")),
                "{kept}"
            );
        }
        drop(app);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_feed_with_nothing_to_send_is_not_compared_again() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        for skip in [true, false] {
            let dir = std::env::temp_dir().join(format!(
                "xfeeder-test-settled-{skip}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            // Built anew for every answer, like most feeds.
            let feed = |built: u32, items: &[(&str, &str)]| {
                rss(items).replace(
                    "<channel>",
                    &format!("<channel><lastBuildDate>{built}</lastBuildDate>"),
                )
            };
            let old = ("a1", "Thu, 17 Dec 2026 10:00:00 GMT");
            let feeds = Arc::new(Mutex::new(vec![feed(1, &[old])]));
            let posts = Arc::new(Mutex::new(Vec::new()));
            let site = runtime.block_on(digest_site(feeds.clone(), posts.clone()));
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({
                "Settings": { "SkipUnchangedBody": skip },
                "ChannelDefaults": { "AdaptivePolling": { "MinMinutes": 1 } },
                "channels": [{
                    "Webhook": format!("{site}/api/webhooks/9/settled-{skip}"),
                    "RSS": [format!("{site}/feed/0")],
                }],
            });
            std::fs::write(&config, raw.to_string()).unwrap();
            let app = App::new(&config, &cache, false, false).unwrap();
            let channel = app.config().channels[0].clone();
            let bucket = app.bucket_key(&channel);
            let check = |n: u32, items: &[(&str, &str)]| {
                feeds.lock().unwrap()[0] = feed(n, items);
                app.feed_due.lock().unwrap().clear();
                let result = runtime.block_on(app.run_channel(&channel)).unwrap();
                let minutes = |due: u64| (due.saturating_sub(now_ms()) + 30_000) / 60_000;
                let settled = app.settled.lock().unwrap().len();
                (
                    posts.lock().unwrap().len(),
                    settled,
                    result.next_due_ms.map(minutes),
                )
            };
            let done = usize::from(skip);
            // The first check records the feed; the second finds nothing to
            // do, and the third does not look at the entries at all.
            assert_eq!((check(1, &[old]).0, check(2, &[old]).0), (0, 0));
            assert_eq!(app.settled.lock().unwrap().len(), done);
            // Behind the worker's back: only a check that compares sees it.
            let wipe = || {
                app.state
                    .delivery
                    .with(|root| {
                        root[&bucket] =
                            json!({ format!("{site}/feed/0::webhook"): ["https://x/1"] });
                    })
                    .unwrap();
            };
            wipe();
            let (sent, settled, due) = check(3, &[old]);
            assert_eq!((sent, settled), (usize::from(!skip), done), "skip {skip}");
            assert_eq!(due, Some(30), "still scheduled by its dates");
            // The dashboard's "forget" takes effect at the next check.
            let id = "https://site.example/a1";
            let source = format!("{site}/feed/0::webhook");
            let before = posts.lock().unwrap().len();
            runtime
                .block_on(
                    app.persist(
                        &bucket,
                        json!({ source.clone(): ["https://x/1", id] })
                            .as_object()
                            .unwrap(),
                    ),
                )
                .unwrap();
            assert!(
                runtime
                    .block_on(app.forget_entry(&bucket, &source, id))
                    .unwrap()
            );
            assert_eq!(app.settled.lock().unwrap().len(), 0);
            assert_eq!(check(4, &[old]).0, before + 1);
            // News is news, whatever was settled.
            check(5, &[old]);
            assert_eq!(app.settled.lock().unwrap().len(), done);
            let new = ("a2", "Fri, 18 Dec 2026 10:00:00 GMT");
            assert_eq!(check(6, &[new, old]).0, before + 2);
            check(7, &[new, old]);
            assert_eq!(check(8, &[new, old]), (before + 2, done, Some(30)));
            // Another config: compared again.
            let mut changed = raw.clone();
            changed["channels"][0]["RequestSend"] = json!(3);
            std::fs::write(&config, changed.to_string()).unwrap();
            assert!(app.refresh());
            assert_eq!(app.settled.lock().unwrap().len(), 0);
            drop(app);
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn a_source_works_on_its_own_history() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-source-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let raw = json!({ "channels": [{ "Webhook": "https://discord.com/api/webhooks/1/abc", "RSS": ["https://a.example/feed"] }] });
        std::fs::write(&config, raw.to_string()).unwrap();
        let app = App::new(&config, &cache, false, false).unwrap();
        app.state
            .delivery
            .with(|root| {
                root.insert(
                    "bucket".into(),
                    json!({
                        "https://a.example/feed": ["legacy"],
                        "https://a.example/feed::webhook": ["x"],
                        "https://b.example/feed::webhook": ["y"],
                        "https://a.example/feed::webhook::extra": ["z"],
                        "other": 1,
                    }),
                )
            })
            .unwrap();
        let mut history = app
            .source_history("bucket", "https://a.example/feed")
            .unwrap();
        assert_eq!(
            Value::Object(history.clone()),
            json!({ "https://a.example/feed": ["legacy"], "https://a.example/feed::webhook": ["x"] })
        );
        history.insert("https://a.example/feed::webhook".into(), json!(["x2", "x"]));
        history.insert("https://a.example/feed::telegram".into(), json!(["t"]));
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        runtime.block_on(app.persist("bucket", &history)).unwrap();
        let bucket = app.state.delivery.read(|root| root["bucket"].clone());
        // Packed in memory (`Settings.CompactHistory` is on by default).
        assert!(crate::state::packed_ids(&bucket["https://a.example/feed::webhook"]).is_some());
        let unpack = |value: &Value| -> Value {
            Value::Object(
                value
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| (k.clone(), crate::state::unpacked(v)))
                    .collect(),
            )
        };
        let bucket = unpack(&bucket);
        let keys: Vec<&String> = bucket.as_object().unwrap().keys().collect();
        assert_eq!(
            keys,
            [
                "https://a.example/feed",
                "https://a.example/feed::webhook",
                "https://b.example/feed::webhook",
                "https://a.example/feed::webhook::extra",
                "other",
                "https://a.example/feed::telegram",
            ]
        );
        assert_eq!(
            bucket["https://a.example/feed::webhook"],
            json!(["x2", "x"])
        );
        assert_eq!(bucket["https://b.example/feed::webhook"], json!(["y"]));
        // A channel without a bucket gets one.
        runtime.block_on(app.persist("new", &history)).unwrap();
        assert_eq!(
            unpack(&app.state.delivery.read(|root| root["new"].clone())),
            Value::Object(history)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_hand_edited_channel_keeps_its_history() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("xfeeder-test-adopt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
        let write = |feeds: &[&str]| {
            let raw = json!({ "channels": [{
                "Webhook": "https://discord.com/api/webhooks/1/abc",
                "RSS": feeds,
            }] });
            std::fs::write(&config, raw.to_string()).unwrap();
        };
        let bucket = "https://a.example/feed::webhook";
        write(&["https://a.example/feed"]);
        let app = App::new(&config, &cache, false, false).unwrap();
        let channel = app.config().channels[0].clone();
        let old = app.bucket_key(&channel);
        app.state
            .delivery
            .with(|root| root.insert(old.clone(), json!({ bucket: ["https://a.example/1"] })))
            .unwrap();
        app.state.delivery.save_blocking().unwrap();
        drop(app);
        // A feed added by hand: a new key, the same history.
        write(&["https://a.example/feed", "https://b.example/feed"]);
        let app = App::new(&config, &cache, false, false).unwrap();
        let channel = app.config().channels[0].clone();
        let new = app.bucket_key(&channel);
        assert_ne!(new, old);
        let (moved, gone) = app.state.delivery.read(|root| {
            (
                root.get(&new)
                    .and_then(|b| b.get(bucket))
                    .map(crate::state::unpacked),
                !root.contains_key(&old),
            )
        });
        assert_eq!(moved, Some(json!(["https://a.example/1"])));
        assert!(gone, "the old bucket is moved, not copied");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A channel edited while it is checked: the check goes on under the old
    /// key, and the new one takes the history over when it has ended.
    #[tokio::test]
    async fn an_edited_channel_waits_for_its_last_check() {
        let dir = std::env::temp_dir().join(format!("xfeeder-test-former-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = dir.join("config.json");
        let write = |feeds: &[&str]| {
            let raw = json!({ "channels": [
                { "Webhook": "https://discord.com/api/webhooks/1/abc", "RSS": feeds },
                { "Webhook": "https://discord.com/api/webhooks/2/def", "RSS": ["https://c.example/feed"] },
            ] });
            std::fs::write(&config, raw.to_string()).unwrap();
        };
        let ids = |app: &App, key: &str| {
            app.state.delivery.read(|root| {
                root.get(key)
                    .and_then(|b| b.get("https://a.example/feed::webhook"))
                    .map(crate::state::unpacked)
            })
        };
        let (one, two) = (
            ["https://a.example/feed"],
            ["https://a.example/feed", "https://b.example/feed"],
        );
        write(&one);
        let app = App::new(&config, &dir.join("cache.json"), false, false).unwrap();
        app.refresh();
        let before = app.config().channels[0].clone();
        let other = app.config().channels[1].clone();
        let checking = app.begin(&before).await.unwrap().unwrap();
        let history = |id: &str| -> Map<String, Value> {
            json!({ "https://a.example/feed::webhook": [id] })
                .as_object()
                .cloned()
                .unwrap()
        };
        app.persist(&app.bucket_key(&before), &history("1"))
            .await
            .unwrap();

        write(&two);
        assert!(app.refresh());
        let after = app.config().channels[0].clone();
        assert_ne!(after.cache_key, before.cache_key);
        // The channel that did not change is checked meanwhile.
        assert!(app.begin(&other).await.unwrap().is_some());
        let mut waiting = std::pin::pin!(app.begin(&after));
        let soon = Duration::from_millis(300);
        assert!(tokio::time::timeout(soon, &mut waiting).await.is_err());
        app.persist(&app.bucket_key(&before), &history("2"))
            .await
            .unwrap();
        assert_eq!(ids(&app, &after.cache_key), None);
        drop(checking);
        let checking = waiting.await.unwrap().unwrap();
        assert_eq!(ids(&app, &after.cache_key), Some(json!(["2"])));
        assert_eq!(ids(&app, &before.cache_key), None, "moved, not copied");
        // A check of the old channel that comes too late does nothing.
        assert!(app.begin(&before).await.unwrap().is_none());
        drop(checking);

        // The edit undone: the history goes back.
        write(&one);
        assert!(app.refresh());
        assert!(app.begin(&before).await.unwrap().is_some());
        assert_eq!(app.bucket_key(&before), before.cache_key);
        assert_eq!(ids(&app, &before.cache_key), Some(json!(["2"])));
        assert!(app.checking.lock().unwrap().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A post was on its way when XFeeder ended: kept as sent, or posted
    /// again with `RetryUnconfirmed`; the note goes once that is settled.
    #[test]
    fn a_post_left_on_its_way_is_settled_at_the_start() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let bucket = "https://a.example/feed::webhook";
        for retry in [false, true] {
            let dir = std::env::temp_dir()
                .join(format!("xfeeder-test-left-{retry}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let (config, cache) = (dir.join("config.json"), dir.join("cache.json"));
            let raw = json!({
                "Settings": { "RetryUnconfirmed": retry },
                "channels": [{
                    "Webhook": "https://discord.com/api/webhooks/1/abc",
                    "RSS": ["https://a.example/feed"],
                }],
            });
            std::fs::write(&config, raw.to_string()).unwrap();
            let left = |ids: &[&str]| {
                let post = Post {
                    channel: "channels:x".into(),
                    label: "News".into(),
                    target: "webhook".into(),
                    title: "An entry".into(),
                    entries: vec![(bucket.into(), ids.iter().map(|id| id.to_string()).collect())],
                };
                std::fs::write(dir.join("cache.sending.json"), json!([post]).to_string()).unwrap();
            };
            let history = |app: &App| {
                app.state.delivery.read(|root| {
                    root.get("channels:x")
                        .and_then(|b| b.get(bucket))
                        .map(crate::state::unpacked)
                })
            };
            left(&["https://a.example/2", "guid-2"]);
            let app = App::new(&config, &cache, false, false).unwrap();
            app.state
                .delivery
                .with(|root| {
                    root.insert(
                        "channels:x".into(),
                        json!({ bucket: ["https://a.example/1"] }),
                    )
                })
                .unwrap();
            // Not settled yet: ending now leaves the note for the next start.
            runtime.block_on(app.flush());
            assert!(dir.join("cache.sending.json").exists());
            runtime.block_on(app.settle_left_posts()).unwrap();
            let sent = if retry {
                json!(["https://a.example/1"])
            } else {
                json!(["https://a.example/1", "https://a.example/2", "guid-2"])
            };
            assert_eq!(history(&app), Some(sent.clone()));
            assert!(!dir.join("cache.sending.json").exists());
            // One the history has already changes nothing.
            left(&["https://a.example/1"]);
            runtime.block_on(app.settle_left_posts()).unwrap();
            assert_eq!(history(&app), Some(sent));
            assert!(!dir.join("cache.sending.json").exists());
            let _ = std::fs::remove_dir_all(&dir);
        }
    }

    #[test]
    fn first_check_records_what_the_filter_hides() {
        // F07-6: MaxAgeHours hides the old release; it must still be
        // recorded, or a later `updated` bump posts it as new.
        let identified: Vec<(String, Value)> = [
            ("https://r/new", "2026-11-27T00:00:00Z"),
            ("https://r/old", "2026-11-10T00:00:00Z"),
            ("https://r/older", "2026-11-01T00:00:00Z"),
        ]
        .iter()
        .map(|(id, date)| (id.to_string(), json!({ "isoDate": date })))
        .collect();
        let accepted = [true, false, false];
        let none = std::collections::HashMap::new();
        let (send, seen) = first_check_split(&identified, &accepted, 0, &none);
        assert!(send.is_empty());
        assert_eq!(
            seen,
            [
                json!("https://r/new"),
                json!("https://r/old"),
                json!("https://r/older")
            ]
        );
        // FirstRunSend picks among accepted entries only.
        let accepted = [false, true, false];
        let (send, seen) = first_check_split(&identified, &accepted, 1, &none);
        assert_eq!(send, [1]);
        assert_eq!(seen, [json!("https://r/new"), json!("https://r/older")]);
        // And none that is only for the history.
        let mut identified = identified;
        identified[0].1["oldEntry"] = json!(true);
        let (send, seen) = first_check_split(&identified, &[true; 3], 1, &none);
        assert_eq!(send, [1]);
        assert_eq!(seen, [json!("https://r/new"), json!("https://r/older")]);
    }

    #[test]
    fn shared_links_send_nothing_twice_and_miss_nothing() {
        let mut cache = Map::new();
        let mut sent = std::collections::HashMap::new();
        let l = "https://kernel.example/";
        assert_eq!(
            check_with(&mut cache, &[("A", l, "2026-11-01T00:00:00Z")], &mut sent),
            ["A"]
        );
        // B appears with the same link: B is new, A was sent already.
        let ab = [
            ("B", l, "2026-11-02T00:00:00Z"),
            ("A", l, "2026-11-01T00:00:00Z"),
        ];
        assert_eq!(check_with(&mut cache, &ab, &mut sent), ["B"]);
        assert!(check_with(&mut cache, &ab, &mut sent).is_empty());
        // Back to one entry with that link: a new one is sent, an old one is not.
        assert_eq!(
            check_with(&mut cache, &[("C", l, "2026-11-03T00:00:00Z")], &mut sent),
            ["C"]
        );
        assert!(check_with(&mut cache, &[("A", l, "2026-11-01T00:00:00Z")], &mut sent).is_empty());
        assert!(check_with(&mut cache, &[("B", l, "2026-11-02T00:00:00Z")], &mut sent).is_empty());
    }

    #[test]
    fn a_feed_that_changes_its_links_but_keeps_guids_posts_nothing_twice() {
        // onet, 2026-11-24: same UUID guid, a new link format for a while.
        const SRC: &str = "https://onet.example/feed";
        let entry = |link: &str| {
            crate::parsers::finish(
                SRC,
                vec![
                    json!({ "title": "Bitwa", "link": link, "guid": "9c401436-415a-46bf-971b-dd753ed16254" }),
                ],
            )
        };
        let mut cache = Map::new();
        let kinds = [Target::Webhook];
        let name = format!("{SRC}::webhook");
        // Sent under the old link: history gets the link and the guid alias.
        let first = entry("https://onet.example/kraj/bitwa/cj9cqjm");
        let aliases = guid_aliases(&first, true);
        let id = entry_identity(&first[0], true);
        let alias = aliases.get(&id).expect("alias").clone();
        cache.insert(name.clone(), json!([id, alias]));
        // Next check: the same article under a new link.
        let second = entry("https://onet.example/1795482011830/4/kraj_bitwa_cj9cqjm");
        let aliases = guid_aliases(&second, true);
        let identified: Vec<(String, Value)> = second
            .into_iter()
            .map(|e| (entry_identity(&e, true), e))
            .collect();
        let keep = std::collections::HashSet::new();
        assert!(sync_guid_aliases(
            &mut cache,
            SRC,
            &kinds,
            &identified,
            &aliases,
            &keep,
            "t"
        ));
        assert!(App::pending(&mut cache, SRC, &identified[0].0, &kinds).is_empty());
        // Guids that are URLs or repeat in the fetch get no alias.
        let shared = vec![
            json!({ "title": "a", "link": "https://x/1", "guid": "same" }),
            json!({ "title": "b", "link": "https://x/2", "guid": "same" }),
            json!({ "title": "c", "link": "https://x/3", "guid": "https://x/3?p=1" }),
        ];
        assert!(guid_aliases(&shared, true).is_empty());

        // Drupal names the site in the guid: naukawpolsce.pl answers with
        // the links and guids of its other address from time to time.
        let node = |site: &str| {
            let items = ["116533", "116562"].map(|n| {
                json!({ "title": n, "link": format!("{site}/news%2C{n}"), "guid": format!("{n} at {site}") })
            });
            guid_aliases(&items, true)
        };
        let (one, other) = (
            node("https://naukawpolsce.pl"),
            node("https://scienceinpoland.pl"),
        );
        let sorted = |a: &std::collections::HashMap<String, String>| {
            let mut all: Vec<String> = a.values().cloned().collect();
            all.sort();
            all
        };
        assert_eq!(sorted(&one), ["guid:node 116533", "guid:node 116562"]);
        assert_eq!(sorted(&one), sorted(&other));
        assert!(one.keys().all(|id| !other.contains_key(id)));
        // A feed of several sites: the numbers may repeat.
        let planet = ["https://a.example", "https://b.example"].map(|site| {
            json!({ "title": site, "link": format!("{site}/1"), "guid": format!("12 at {site}") })
        });
        assert!(guid_aliases(&planet, true).is_empty());
    }

    #[test]
    fn pending_entries_go_out_oldest_first() {
        let e = |id: &str, date: &str| (id.to_string(), json!({ "isoDate": date }));
        let items = [
            e("new", "2026-11-03T00:00:00Z"),
            e("undated", ""),
            e("mid", "2026-11-02T00:00:00Z"),
            e("old", "2026-11-01T00:00:00Z"),
        ];
        let mut pending: Vec<&(String, Value)> = items.iter().collect();
        oldest_first(&mut pending);
        let order: Vec<&str> = pending.iter().map(|(id, _)| id.as_str()).collect();
        assert_eq!(order, ["old", "mid", "undated", "new"]);
    }

    #[test]
    fn a_new_entry_on_a_sent_link_is_never_swallowed() {
        let l = "https://kernel.example/";
        // V10 F1a: the sent entry left the feed, two new ones share its link.
        let mut cache = Map::new();
        let mut sent = std::collections::HashMap::new();
        check_with(&mut cache, &[("A", l, "2026-11-01T00:00:00Z")], &mut sent);
        let bc = [
            ("C", l, "2026-11-03T00:00:00Z"),
            ("B", l, "2026-11-02T00:00:00Z"),
        ];
        let mut got = check_with(&mut cache, &bc, &mut sent);
        got.sort();
        assert_eq!(got, ["B", "C"]);
        assert!(check_with(&mut cache, &bc, &mut sent).is_empty());
        // V10 F5 / F07: the sent entry is undated; dates never pick the owner.
        let mut cache = Map::new();
        let mut sent = std::collections::HashMap::new();
        check_with(&mut cache, &[("A", l, "2026-11-01T00:00:00Z")], &mut sent);
        let ab = [("B", l, ""), ("A", l, "2026-11-01T00:00:00Z")];
        assert_eq!(check_with(&mut cache, &ab, &mut sent), ["B"]);
        // No send record (older history): both are sent, nothing is lost.
        let mut cache = Map::new();
        check_with(
            &mut cache,
            &[("A", l, "2026-11-01T00:00:00Z")],
            &mut std::collections::HashMap::new(),
        );
        let ab = [
            ("B", l, "2026-11-02T00:00:00Z"),
            ("A", l, "2026-11-01T00:00:00Z"),
        ];
        let mut empty = std::collections::HashMap::new();
        let mut got = check_with(&mut cache, &ab, &mut empty);
        got.sort();
        assert_eq!(got, ["A", "B"]);
        assert!(check_with(&mut cache, &ab, &mut empty).is_empty());
    }

    #[test]
    fn unshared_links_keep_their_identity_when_the_guid_changes() {
        // Feeds whose guid changes on every fetch stay keyed by link alone.
        let mut cache = Map::new();
        let m = "https://site.example/post";
        assert_eq!(
            check(&mut cache, &[("one", m, "2026-11-01T00:00:00Z")]),
            ["one"]
        );
        assert!(check(&mut cache, &[("one again", m, "2026-11-01T00:00:00Z")]).is_empty());
    }

    #[test]
    fn a_history_of_only_the_feed_address_is_not_real() {
        let feed = "https://launchercontent.mojang.com/v2/javaPatchNotes.json";
        assert!(!real_history(feed, None));
        assert!(!real_history(feed, Some(&json!([]))));
        assert!(!real_history(feed, Some(&json!([feed, feed, feed]))));
        assert!(real_history(
            feed,
            Some(&json!([feed, "mojang:java:26-4-snapshot-9"]))
        ));
        assert!(real_history("https://f", Some(&json!(["a"]))));
    }

    #[test]
    fn backoff_caps_at_eight_intervals_or_one_hour() {
        let mut schedule = Schedule::default();
        for _ in 0..10 {
            reschedule(&mut schedule, 60, true);
        }
        let remaining = schedule.next_run_at - now_ms();
        assert!((3_600_000 - 1000..=3_600_000 + 1000).contains(&remaining));
        let mut short = Schedule::default();
        for _ in 0..10 {
            reschedule(&mut short, 1, true);
        }
        assert!(short.next_run_at - now_ms() <= 8 * 60_000 + 1000);
    }

    #[test]
    fn a_clock_that_is_set_back_is_noticed() {
        let start = Instant::now();
        let after = |seconds| start + Duration::from_secs(seconds);
        let wall = 1_800_000_000_000;
        let mut clock = Clock::new(wall, start);
        assert_eq!(clock.set_back(wall + 30_000, after(30)), None);
        // A second off, as the time service does.
        assert_eq!(clock.set_back(wall + 59_000, after(60)), None);
        let hour = 3_600_000;
        let back = wall + 89_000 - hour;
        assert_eq!(clock.set_back(back, after(90)), Some(hour));
        assert_eq!(clock.set_back(back + 30_000, after(120)), None);
        // Set forward, or the machine slept (its own clock stood still).
        assert_eq!(clock.set_back(back + hour, after(121)), None);
        assert_eq!(clock.set_back(back + hour + 30_000, after(151)), None);
    }

    #[test]
    fn shorter_interval_moves_planned_run_forward() {
        let mut schedule = Schedule::default();
        reschedule(&mut schedule, 60, false);
        let planned = schedule.next_run_at;
        apply_interval(&mut schedule, 90);
        assert_eq!(
            schedule.next_run_at, planned,
            "a longer interval waits for the planned run"
        );
        apply_interval(&mut schedule, 30);
        assert_eq!(schedule.next_run_at, schedule.last_run_at + 30 * 60_000);
        let mut failing = Schedule::default();
        reschedule(&mut failing, 60, true);
        let backoff = failing.next_run_at;
        apply_interval(&mut failing, 1);
        assert_eq!(failing.next_run_at, backoff, "backoff is kept");
    }

    #[test]
    fn a_silent_window_holds_nothing_back() {
        let root = json!({ "channels": [{ "RSS": ["https://a/f"], "Webhook": "https://discord.com/api/webhooks/1/x",
              "QuietHours": { "From": "23:00", "To": "07:00", "UtcOffset": "+01:00", "Silent": true } }] });
        let channels = config::collect_channels(&root);
        let night = chrono::DateTime::parse_from_rfc3339("2026-12-18T23:30:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let mut schedules: HashMap<String, Schedule> = HashMap::new();
        assert!(hold_quiet(&channels, &mut schedules, &[], night).is_empty());
        assert!(schedules.is_empty());
        // A new setting of a channel leaves its history where it is.
        let mut plain = root.clone();
        plain["channels"][0]
            .as_object_mut()
            .unwrap()
            .remove("QuietHours");
        plain["channels"][0]["Silent"] = json!(true);
        let plain = &config::collect_channels(&plain)[0];
        assert_eq!(plain.cache_key, channels[0].cache_key);
        assert!(crate::quiet::silent(&plain.raw, night));
    }

    #[test]
    fn a_channel_that_collects_is_checked_in_its_quiet_hours() {
        let root = json!({ "channels": [{ "RSS": ["https://a/f"], "Webhook": "https://discord.com/api/webhooks/1/x",
              "QuietHours": { "From": "23:00", "To": "07:00", "UtcOffset": "+01:00", "Collect": true } }] });
        let channels = config::collect_channels(&root);
        let channel = &channels[0];
        let night = chrono::DateTime::parse_from_rfc3339("2026-12-18T23:30:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let end = 1_797_660_000_000; // 2026-12-19T06:00:00Z = 07:00 at +01:00
        let mut schedules: HashMap<String, Schedule> = HashMap::new();
        let entered = hold_quiet(&channels, &mut schedules, &[], night);
        assert_eq!(entered[0].until.as_deref(), Some("07:00"));
        assert!(entered[0].collect && entered.len() == 1);
        // A check that is due goes on; one after the end comes at the end.
        for (planned, then) in [(0, 0), (end - 60_000, end - 60_000), (end + 60_000, end)] {
            schedules.get_mut(&channel.cache_key).unwrap().next_run_at = planned;
            assert!(hold_quiet(&channels, &mut schedules, &[], night).is_empty());
            assert_eq!(schedules[&channel.cache_key].next_run_at, then);
        }
        assert_eq!(collects_until(channel, night, || 0), Some(end));
        let day = night + chrono::Duration::hours(8);
        assert_eq!(collects_until(channel, day, || 0), None);
        // With `Silent` nothing waits.
        let mut silent = root.clone();
        silent["channels"][0]["QuietHours"]["Silent"] = json!(true);
        let silent = config::collect_channels(&silent);
        assert_eq!(collects_until(&silent[0], night, || 0), None);
        // `DigestAt`: until the next time, unless the last one was missed.
        let mut times = root.clone();
        times["channels"][0]["DigestAt"] = json!({ "At": "18:00", "UtcOffset": "+01:00" });
        let times = config::collect_channels(&times);
        assert!(times[0].collects() && times[0].quiet.is_none());
        let hour = 3_600_000;
        let next = end + 11 * hour; // 2026-12-19T17:00:00Z
        let last = next - 24 * hour;
        assert_eq!(collects_until(&times[0], night, || last), Some(next));
        assert_eq!(collects_until(&times[0], night, || last - 1), None);
    }

    #[test]
    fn quiet_channels_wait_for_the_end_of_the_window() {
        let root = json!({ "channels": [
            { "RSS": ["https://a/f"], "Webhook": "https://discord.com/api/webhooks/1/x",
              "QuietHours": { "From": "23:00", "To": "07:00", "UtcOffset": "+01:00" } },
            { "RSS": ["https://b/f"], "Webhook": "https://discord.com/api/webhooks/1/x" }
        ] });
        let channels = config::collect_channels(&root);
        let (quiet, loud) = (&channels[0], &channels[1]);
        let night = chrono::DateTime::parse_from_rfc3339("2026-12-18T23:30:00Z")
            .unwrap()
            .with_timezone(&chrono::Utc);
        let end = 1_797_660_000_000; // 2026-12-19T06:00:00Z = 07:00 at +01:00
        let mut schedules: HashMap<String, Schedule> = HashMap::new();
        let entered = |until: Option<&str>| {
            vec![Quiet {
                key: quiet.cache_key.clone(),
                label: quiet.label(),
                until: until.map(str::to_string),
                digest: false,
                collect: false,
            }]
        };
        let held = hold_quiet(&channels, &mut schedules, &[], night);
        assert_eq!(held, entered(Some("07:00")));
        assert_eq!(schedules[&quiet.cache_key].next_run_at, end);
        assert!(!schedules.contains_key(&loud.cache_key));
        // Reported once: `apply_interval` moves the check back on every
        // pass, and each pass puts it off again.
        for _ in 0..3 {
            let schedule = schedules.get_mut(&quiet.cache_key).unwrap();
            schedule.last_run_at = end - 8 * 3_600_000;
            apply_interval(schedule, 30);
            assert!(schedule.next_run_at < end);
            assert!(hold_quiet(&channels, &mut schedules, &[], night).is_empty());
            assert_eq!(schedules[&quiet.cache_key].next_run_at, end);
        }
        // "Check now" runs it anyway; so does a run already going.
        let schedule = schedules.get_mut(&quiet.cache_key).unwrap();
        schedule.next_run_at = 0;
        schedule.forced = true;
        assert!(hold_quiet(&channels, &mut schedules, &[], night).is_empty());
        assert_eq!(schedules[&quiet.cache_key].next_run_at, 0);
        schedules.get_mut(&quiet.cache_key).unwrap().forced = false;
        assert!(
            hold_quiet(
                &channels,
                &mut schedules,
                std::slice::from_ref(&quiet.cache_key),
                night
            )
            .is_empty()
        );
        // Outside the window nothing waits.
        let day = night + chrono::Duration::hours(8);
        assert!(hold_quiet(&channels, &mut schedules, &[], day).is_empty());
        assert_eq!(schedules[&quiet.cache_key].next_run_at, 0);
        // The next night counts anew. A channel whose next check is after
        // the window anyway (`TimeChecker` 12 h) is not put off, but the
        // window is still reported: its digest is due.
        schedules.get_mut(&quiet.cache_key).unwrap().next_run_at = end + 26 * 3_600_000;
        let next_night = night + chrono::Duration::days(1);
        let window = hold_quiet(&channels, &mut schedules, &[], next_night);
        assert_eq!(window, entered(None));
        assert_eq!(
            schedules[&quiet.cache_key].next_run_at,
            end + 26 * 3_600_000
        );
        assert!(hold_quiet(&channels, &mut schedules, &[], next_night).is_empty());
        // "Check now" pressed while the channel runs is served by that run.
        let schedule = schedules.get_mut(&quiet.cache_key).unwrap();
        schedule.forced = true;
        reschedule(schedule, 30, false);
        assert!(!schedule.forced);
    }

    #[test]
    fn chat_and_json_hooks_are_targets_with_their_own_history() {
        let root = json!({ "channels": [{ "RSS": ["https://f"],
            "Slack": "https://hooks.slack.com/services/T/B/x",
            "Mattermost": "https://mm.example.com/hooks/x",
            "JsonWebhook": "https://n8n.example.com/webhook/x" }] });
        let channel = &config::collect_channels(&root)[0];
        let targets =
            Targets::new(String::new(), None, None, None, &channel.raw).with_hooks(channel);
        assert_eq!(
            targets.list(),
            vec![Target::Slack, Target::Mattermost, Target::Json]
        );
        let kinds: Vec<&str> = Target::ALL.iter().map(|t| t.kind()).collect();
        let unique: std::collections::HashSet<&str> = kinds.iter().copied().collect();
        assert_eq!(unique.len(), kinds.len());
        // A legacy bucket seeds the new kinds too: adding a hook sends nothing old.
        let mut cache = Map::new();
        cache.insert("https://f".into(), json!(["a"]));
        assert!(App::pending(&mut cache, "https://f", "a", &targets.list()).is_empty());
        assert_eq!(cache["https://f::mattermost"], json!(["a"]));
        assert_eq!(
            App::pending(&mut cache, "https://f", "b", &targets.list()),
            targets.list()
        );
    }

    #[test]
    fn legacy_bucket_migrates_per_target() {
        let mut cache = Map::new();
        cache.insert("https://f".into(), json!(["a", "b"]));
        let pending = App::pending(
            &mut cache,
            "https://f",
            "a",
            &[Target::Webhook, Target::Telegram],
        );
        assert!(pending.is_empty());
        assert_eq!(cache["https://f::webhook"], json!(["a", "b"]));
        assert_eq!(
            App::pending(&mut cache, "https://f", "c", &[Target::Webhook]),
            vec![Target::Webhook]
        );
    }

    #[test]
    fn a_channel_wakes_up_for_its_first_feed() {
        let now = 1_800_000_000_000_u64;
        let at = |seconds: Option<u64>| seconds.map(|seconds| now + seconds * 1_000);
        for (due, round, then) in [
            (None, None, 600),
            (Some(300), None, 300),
            // Those within a minute are read together.
            (Some(10), None, 60),
            // Not right behind a round time, for which all are due at once.
            (Some(10), Some(30), 30),
            (None, Some(0), 2),
            // Never later than `TimeChecker`.
            (Some(900), Some(700), 600),
        ] {
            let mut schedule = Schedule {
                next_run_at: now + 600_000,
                ..Default::default()
            };
            let result = ChannelResult {
                failure: None,
                next_due_ms: at(due),
                next_round_ms: at(round),
                collected: false,
                collects: false,
                round: None,
            };
            schedule.wake(&result, now);
            assert_eq!(schedule.next_run_at, now + then * 1_000);
        }
    }

    #[test]
    fn a_slow_channel_holds_up_nobody() {
        let secs = |all: &[u64]| -> Vec<Duration> {
            all.iter().map(|&secs| Duration::from_secs(secs)).collect()
        };
        let wait = |running: &[u64], limit: usize| no_place(&secs(running), limit, true);
        let after = |secs: u64| Some(Duration::from_secs(secs));
        assert_eq!(wait(&[], 1), None);
        assert_eq!(wait(&[3], 1), after(7));
        assert_eq!(wait(&[10], 1), None);
        assert_eq!(wait(&[300, 2, 100], 1), after(8));
        assert_eq!(wait(&[300, 200, 100], 1), None);
        // Three slow ones and no more.
        assert_eq!(wait(&[300, 200, 100, 50], 1), Some(Duration::MAX));
        assert_eq!(wait(&[4, 9], 2), after(1));
        assert_eq!(wait(&[4, 90], 2), None);
        // `MaxConcurrentChannels` was 3 a moment ago.
        assert_eq!(wait(&[1, 5, 9], 1), after(9));
        // As before.
        assert_eq!(no_place(&secs(&[300]), 1, false), Some(Duration::MAX));
        assert_eq!(no_place(&secs(&[300]), 2, false), None);
    }

    #[test]
    fn channels_that_follow_others_go_behind_them() {
        let channel = |feed: &str| json!({ "RSS": [feed], "Webhook": "https://a.example/hook" });
        let root = json!({ "channels": {
            "all": channel("xfeeder://channels"),
            "one": channel("https://a.example/feed"),
            "two": channel("https://b.example/feed"),
        } });
        let channels = crate::config::collect_channels(&root);
        let now = 1_000_000;
        let at = |next_run_at: u64| Schedule {
            next_run_at,
            ..Default::default()
        };
        let mut schedules = HashMap::from([("channels:all".to_string(), at(now))]);
        let none: [String; 0] = [];
        // After a start: the others first, wherever the queue stands.
        assert_eq!(pick(&channels, &schedules, &none, 0, now), Some(1));
        assert_eq!(pick(&channels, &schedules, &none, 2, now), Some(2));
        let active = ["channels:one".to_string(), "channels:two".to_string()];
        assert_eq!(pick(&channels, &schedules, &active, 0, now), Some(0));
        // Not for longer than a minute, and not when it is to be checked now.
        assert_eq!(pick(&channels, &schedules, &none, 0, now + 60_001), Some(0));
        schedules.insert("channels:all".into(), at(0));
        assert_eq!(pick(&channels, &schedules, &none, 0, now), Some(0));
        for name in ["all", "one", "two"] {
            schedules.insert(format!("channels:{name}"), at(now + 5));
        }
        assert_eq!(pick(&channels, &schedules, &none, 0, now), None);
    }

    #[test]
    fn the_queue_sleeps_until_the_next_due_channel() {
        let delay = Duration::from_secs(30);
        let now = 1_000_000;
        let at = |next_run_at| Schedule {
            next_run_at,
            ..Schedule::default()
        };
        let schedules: HashMap<String, Schedule> = [
            ("a".to_string(), at(now + 2_000)),
            ("b".to_string(), at(now + 60_000)),
            ("c".to_string(), at(now + 500)),
        ]
        .into();
        let keys = || ["a", "b", "c"].into_iter();
        // The earliest channel that is not running decides.
        assert_eq!(
            until_next_due(keys(), &schedules, &[], now, delay),
            Duration::from_millis(500)
        );
        let running = ["c".to_string()];
        assert_eq!(
            until_next_due(keys(), &schedules, &running, now, delay),
            Duration::from_secs(2)
        );
        // Never longer than `delay`, never a busy loop, and no channels at all
        // waits `delay` as before.
        assert_eq!(
            until_next_due(["b"].into_iter(), &schedules, &[], now, delay),
            delay
        );
        assert_eq!(
            until_next_due(["a"].into_iter(), &schedules, &[], now + 5_000, delay),
            Duration::from_millis(10)
        );
        assert_eq!(
            until_next_due(std::iter::empty(), &schedules, &[], now, delay),
            delay
        );
    }

    #[test]
    fn the_repost_guard_needs_a_whole_feed_turning_new() {
        let now = chrono::DateTime::parse_from_rfc3339("2026-12-18T12:00:00Z")
            .unwrap()
            .timestamp_millis();
        let entry = |n: usize, iso: &str| (format!("id{n}"), json!({ "isoDate": iso }));
        let old: Vec<(String, Value)> = (0..12)
            .map(|n| entry(n, "2025-03-01T00:00:00.000Z"))
            .collect();
        let fresh = entry(99, "2026-12-18T10:00:00.000Z");
        let mut all: Vec<&(String, Value)> = old.iter().collect();
        all.push(&fresh);
        let guard =
            RepostGuard::from_root(&json!({ "Settings": { "RepostGuard": true } })).unwrap();
        // 13 of 13 listed entries new at once: the 12 old ones are recorded,
        // the one from two hours ago is still posted.
        let stale = stale_pending(&guard, &all, 13, now);
        assert_eq!(stale.len(), 12);
        assert!(!stale.iter().any(|e| e.0 == "id99"));
        // Below MinEntries, or a small share of a long feed: nothing.
        assert!(stale_pending(&guard, &all[..5], 5, now).is_empty());
        assert!(stale_pending(&guard, &all, 100, now).is_empty());
        // Off by default, and with "Enabled": false; options are read.
        assert!(RepostGuard::from_root(&json!({})).is_none());
        assert!(
            RepostGuard::from_root(&json!({ "Settings": { "RepostGuard": { "Enabled": false } } }))
                .is_none()
        );
        let custom = RepostGuard::from_root(
            &json!({ "Settings": { "RepostGuard": { "MinEntries": 3, "Share": 50, "MaxAgeHours": 1 } } }),
        )
        .unwrap();
        assert_eq!(
            (custom.min_entries, custom.share, custom.max_age_ms),
            (3, 50, 3_600_000)
        );
        // The entry from two hours ago is old for a one-hour limit.
        assert_eq!(stale_pending(&custom, &all, 13, now).len(), 13);
    }
}
