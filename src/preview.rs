//! `xfeeder preview`: what XFeeder reads from a feed and how long each stage
//! takes, without sending or saving anything.
//!
//! ```text
//! xfeeder preview <URL>... [--profile NAME|FILE] [--items N] [--pages]
//!                 [--bench N] [--config PATH] [--json]
//! ```
//!
//! The feed goes through the same path as the worker (HTTP client, Scrapling
//! and solver from `config.json`, parsers, `parsers::finish`, the image check
//! before sending). Delivery history is never read or written: every run is a
//! full download, as for a feed seen for the first time.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Instant;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::config;
use crate::feed::{Circuit, Pipeline};
use crate::feed_store::{FeedStore, Keep};
use crate::js::{self, get};
use crate::state::StateStore;

pub const HELP: &str = "Usage: xfeeder preview <URL>... [options]
       xfeeder preview --channel NAME [URL]... [options]

Shows what XFeeder reads from each feed (title, author, date, image, link,
text) and how long download, parsing and the image check take. Nothing is
sent and no history is read or written.

Options:
  --channel NAME   What the Filters of this channel in config.json leave in and
                   out, entry by entry, and why, and what its Replace changes;
                   of all its feeds, or of the addresses given.
  --saved          With --channel: the same of the entries that the worker has
                   saved of these feeds (cache.feeds.json next to config.json).
                   Nobody is asked, so it takes a moment also for all feeds;
                   the newest 40 that pass, or --items N. With --json: one
                   object for each feed, so many entries of each.
  --profile NAME   Feeds of a profile: profiles/NAME.json (news, games, dev)
                   or a path to a profile file.
  --items N        Entries shown per feed (default 3, 0 = timings only).
  --pages          Read the pages of the entries shown, as a channel with
                   FullText and OgImage does.
  --bench N        Fetch every feed N times and print min/median/p95/max.
  --config PATH    config.json for Scrapling, solver, proxy and network
                   settings (default ./config.json when it exists).
  --json           Print one JSON object per feed instead of text.
  --payload        With --json: add the Discord webhook payload of each entry
                   (as it would be posted, Settings.PostText from config; with
                   --channel also its Template, FoldText and YouTubePlayer).";

struct Args {
    urls: Vec<String>,
    channel: Option<String>,
    items: usize,
    saved: bool,
    pages: bool,
    bench: usize,
    config: Option<PathBuf>,
    json: bool,
    payload: bool,
}

fn parse_args(args: Vec<String>) -> Result<Args, String> {
    let mut out = Args {
        urls: Vec::new(),
        channel: None,
        items: 3,
        saved: false,
        pages: false,
        bench: 1,
        config: None,
        json: false,
        payload: false,
    };
    if args.iter().any(|arg| arg == "--saved") {
        out.items = 40;
    }
    let mut iter = args.into_iter();
    while let Some(arg) = iter.next() {
        let mut value = |name: &str| iter.next().ok_or(format!("{name} requires a value"));
        match arg.as_str() {
            "--items" => out.items = value("--items")?.parse().map_err(|_| "--items: number")?,
            "--bench" => {
                out.bench = value("--bench")?.parse().map_err(|_| "--bench: number")?;
                if !(1..=100).contains(&out.bench) {
                    return Err("--bench: 1 to 100".into());
                }
            }
            "--config" => out.config = Some(PathBuf::from(value("--config")?)),
            "--channel" => out.channel = Some(value("--channel")?),
            "--profile" => out.urls.extend(profile_urls(&value("--profile")?)?),
            "--saved" => out.saved = true,
            "--pages" => out.pages = true,
            "--json" => out.json = true,
            "--payload" => out.payload = true,
            url if url.starts_with("http://")
                || url.starts_with("https://")
                || crate::rsshub::is_url(url) =>
            {
                out.urls.push(url.to_string());
            }
            other => return Err(format!("Unknown argument: {other}")),
        }
    }
    if out.urls.is_empty() && out.channel.is_none() {
        return Err("Give at least one feed URL, --channel or --profile".into());
    }
    if out.saved && (out.channel.is_none() || out.pages) {
        return Err("--saved goes with --channel, and not with --pages".into());
    }
    Ok(out)
}

/// Feed URLs of a profile file (`{"feeds": [{"url": …}, …]}`).
pub fn profile_urls(name: &str) -> Result<Vec<String>, String> {
    let path = profile_path(name);
    let text = std::fs::read_to_string(&path)
        .map_err(|e| format!("Cannot read profile {}: {e}", path.display()))?;
    let profile: Value = serde_json::from_str(&text)
        .map_err(|e| format!("Invalid profile {}: {e}", path.display()))?;
    let urls: Vec<String> = get(&profile, "feeds")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| get(f, "url").as_str().map(str::to_string))
        .collect();
    if urls.is_empty() {
        return Err(format!("Profile {} has no feeds", path.display()));
    }
    Ok(urls)
}

/// The channel of the config that somebody calls `name`.
fn channel_named<'a>(
    config: &'a config::Config,
    name: &str,
) -> Result<&'a config::Channel, String> {
    let same = |other: &str| other.to_lowercase() == name.trim().to_lowercase();
    let is = |channel: &&config::Channel| {
        same(&channel.label()) || channel.name.as_deref().is_some_and(same)
    };
    config.channels.iter().find(is).ok_or_else(|| {
        let names: Vec<String> = config.channels.iter().map(|c| c.label()).collect();
        format!(
            "No channel is called {name}. There are: {}",
            names.join(", ")
        )
    })
}

fn profile_path(name: &str) -> PathBuf {
    let direct = PathBuf::from(name);
    if direct.extension().is_some() || name.contains('/') {
        return direct;
    }
    PathBuf::from("profiles").join(format!("{name}.json"))
}

fn load_config(path: Option<&Path>) -> Result<(config::Config, PathBuf), String> {
    let path = path.map_or_else(|| PathBuf::from("./config.json"), Path::to_path_buf);
    if path.exists() {
        return Ok((config::load(&path)?, path));
    }
    let empty = config::from_value(&json!({}), &config::Env::new())?;
    Ok((empty, path))
}

/// Per-stage timings of one fetch, from the events the pipeline emits.
#[derive(Clone, Default)]
struct Timing {
    total_ms: u64,
    http_ms: u64,
    ttfb_ms: Option<u64>,
    bytes: u64,
    requests: usize,
    parse_ms: Option<u64>,
    parser: String,
    scrapling: bool,
    clearance: bool,
    image_ms: u64,
    image_checks: usize,
}

struct Run {
    timing: Timing,
    /// `AdaptivePolling` interval this feed would get (minutes, reason).
    interval: (f64, &'static str),
    items: Vec<Value>,
    image_status: Vec<Option<u16>>,
    failure: Option<String>,
    /// The feed that was read instead of the address (a page's).
    feed: Option<String>,
}

async fn fetch_once(
    pipeline: &Pipeline<'_>,
    url: &str,
    items_shown: usize,
    cancel: &CancellationToken,
    adaptive: &crate::adaptive::Adaptive,
) -> Result<Run, String> {
    crate::diag::capture_start();
    let started = Instant::now();
    let outcome = pipeline
        .fetch(url, None)
        .await
        .map_err(|e| format!("{e:?}"))?;
    let fetched_ms = started.elapsed().as_millis() as u64;
    let events = crate::diag::capture_take();
    let mut timing = Timing {
        total_ms: fetched_ms,
        ..Timing::default()
    };
    for (event, details) in &events {
        match event.as_str() {
            "http.timing" => {
                timing.requests += 1;
                timing.http_ms += get(details, "totalMs").as_u64().unwrap_or(0);
                timing.bytes += get(details, "bytes").as_u64().unwrap_or(0);
                if timing.ttfb_ms.is_none() {
                    timing.ttfb_ms = get(details, "ttfbMs").as_u64();
                }
            }
            "feed.parsed" => {
                timing.parse_ms = get(details, "parseMs").as_u64();
                timing.parser = js::to_string(get(details, "parser"));
            }
            "clearance.reused" => timing.clearance = true,
            e if e.starts_with("scrapling.") => timing.scrapling = true,
            _ => {}
        }
    }
    let feed = outcome.source.filter(|source| source != url);
    let source = feed.as_deref().unwrap_or(url);
    let items = crate::parsers::finish(source, outcome.items);
    let (interval_ms, reason) = crate::adaptive::interval_ms(
        &items,
        chrono::Utc::now().timestamp_millis(),
        30 * 60_000,
        adaptive,
    );
    let mut shown = Vec::new();
    let mut image_status = Vec::new();
    let image_started = Instant::now();
    for item in items.iter().take(items_shown.max(1)) {
        let (checked, status) = crate::deliver::working_image(item, cancel).await;
        if status.is_some() {
            timing.image_checks += 1;
        }
        image_status.push(status);
        shown.push(checked);
    }
    timing.image_ms = image_started.elapsed().as_millis() as u64;
    timing.total_ms += timing.image_ms;
    let mut all = shown;
    all.extend(items.into_iter().skip(items_shown.max(1)));
    Ok(Run {
        timing,
        interval: (interval_ms as f64 / 60_000.0, reason),
        items: all,
        image_status,
        failure: outcome.failure,
        feed,
    })
}

fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[rank.min(sorted.len() - 1)]
}

fn stats(values: &[u64]) -> Value {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    json!({
        "min": sorted.first().copied().unwrap_or(0),
        "median": percentile(&sorted, 0.5),
        "p95": percentile(&sorted, 0.95),
        "max": sorted.last().copied().unwrap_or(0),
    })
}

fn n(value: &Value) -> u64 {
    value.as_u64().unwrap_or(0)
}

fn line(label: &str, value: &Value) -> String {
    let text = js::to_string(value);
    if value.is_null() || text.is_empty() {
        format!("    {label:<8} —")
    } else {
        format!("    {label:<8} {text}")
    }
}

/// Things worth knowing before adding the feed to a channel.
fn hints(url: &str, items: &[Value]) -> Vec<String> {
    let mut out = Vec::new();
    let count = |field: &str| items.iter().filter(|i| js::truthy(get(i, field))).count();
    let n = items.len();
    let dates = crate::adaptive::dates(items);
    match crate::adaptive::round(&dates, chrono::Utc::now().timestamp_millis()) {
        Some(crate::adaptive::Round::HalfHour) => {
            out.push("published at full and half hours: checked right after them".into());
        }
        Some(crate::adaptive::Round::FiveMinutes) => {
            out.push("published at times like 14:05: checked right after them".into());
        }
        None => {}
    }
    if let Some(calendar) = crate::calendar::ahead(url) {
        out.push("a calendar: an event is an entry when it begins (#before=1h, #new)".into());
        out.extend(calendar.events.iter().map(|event| {
            let when = crate::calendar::local(event.at);
            format!("next: {when} {}", event.title)
        }));
        return out;
    }
    if n == 0 {
        out.push("no entries".into());
        out.extend(crate::pages::no_feed(url));
        if crate::twitch::channel(url).is_some() {
            out.push("the channel is not live now: it is a post when it is".into());
        }
        return out;
    }
    for (field, what) in [
        ("isoDate", "date"),
        ("enclosure", "image"),
        ("author", "author"),
        ("contentSnippet", "text"),
    ] {
        let have = count(field);
        if have < n {
            out.push(format!("{what}: {have}/{n} entries"));
        }
    }
    // What a channel can switch on for this feed.
    let cut = items
        .iter()
        .filter(|item| crate::excerpt::of(item).is_some())
        .count();
    // (Enough to tell: each is compared with the others.)
    let some = &items[..n.min(100)];
    let short = some
        .iter()
        .filter(|item| crate::full_text::could_have_more(url, item, some.iter()))
        .count();
    if cut * 2 > n {
        out.push(format!(
            "only the beginning of the text: {cut}/{n} entries (FullText takes the articles)"
        ));
    } else if short * 2 > some.len() {
        out.push(format!(
            "little text: {short}/{} entries (FullText takes the articles)",
            some.len()
        ));
    }
    if count("enclosure") * 2 < n {
        out.push("few images (OgImage takes those of the pages)".into());
    }
    let upgraded = count("imageFallback");
    if upgraded > 0 {
        out.push(format!("larger image used for {upgraded}/{n} entries"));
    }
    let fixed = count("sourceLink");
    if fixed > 0 {
        out.push(format!(
            "relative link made absolute for {fixed}/{n} entries"
        ));
    }
    out
}

/// The entries as a channel with `OgImage` and `FullText` posts them.
async fn read_pages(source: &str, items: &mut [Value], shown: usize, cancel: &CancellationToken) {
    let channel = json!({ "OgImage": true, "FullText": true });
    let all = items.to_vec();
    for item in items.iter_mut().take(shown) {
        if let Some(with) = crate::og_image::with_page_title(item, cancel).await {
            *item = with;
        }
        if let Some(with) = crate::page_links::from_its_page(item, cancel).await {
            *item = with;
        }
        let with = crate::og_image::with_page_image(&channel, item, all.iter(), cancel);
        if let Some(with) = with.await {
            *item = with;
        }
        let with = crate::full_text::with_text(&channel, source, item, all.iter(), cancel);
        if let Some(with) = with.await {
            *item = with;
            item["fromPage"] = json!(true);
        }
    }
}

/// What a channel's filters make of each entry of a feed.
fn print_filtered(channel: &config::Channel, url: &str, items: &[Value]) {
    let now = chrono::Utc::now().timestamp_millis();
    let why = |item: &Value| {
        let filter = channel.filter.as_ref();
        let (why, by) = filter?.why_not(item, url, now)?;
        Some(format!("{why} {by}").trim_end().to_string())
    };
    let passes = items.iter().filter(|item| why(item).is_none()).count();
    let filters = match channel.filter {
        Some(_) => "",
        None => " (it has no Filters)",
    };
    crate::out!(
        "  {}: {passes} of {} entries pass{filters}",
        channel.label(),
        items.len()
    );
    for item in items {
        let corrected = channel.replace.as_ref();
        let corrected = corrected.and_then(|rules| rules.applied(item));
        let title = get(corrected.as_ref().unwrap_or(item), "title");
        let title = js::collapse_ws(&js::to_string(title));
        let title: String = title.chars().take(100).collect();
        match why(item) {
            Some(why) => crate::out!("  ✗ {title}  ({why})"),
            None => crate::out!("  ✓ {title}"),
        }
        let filter = channel.filter.as_ref().filter(|_| why(item).is_none());
        if let Some(found) = filter.and_then(|filter| filter.found(item, url)) {
            crate::out!("      🔎 {}", js::collapse_ws(&found.concat()));
        }
        if let Some(rules) = channel.replace.as_ref().filter(|_| corrected.is_some()) {
            let mut found = rules.found(item);
            let more = found.len().saturating_sub(4);
            found.truncate(4);
            for text in &mut found {
                let short: String = js::collapse_ws(text).chars().take(60).collect();
                *text = format!("“{short}”");
            }
            let more = if more > 0 {
                format!(" +{more}")
            } else {
                String::new()
            };
            crate::out!("      Replace: {}{more}", found.join(", "));
        }
    }
}

/// `--saved`: what a channel's filters make of the entries that the worker has
/// saved of its feeds.
fn print_saved(channel: &config::Channel, args: &Args, base: &Path) -> Result<(), String> {
    let (urls, most) = (&args.urls, args.items);
    let path = crate::state::feed_state_path(&base.join("cache.json"));
    if !path.exists() {
        return Err(format!(
            "{} is not there: the worker saves what it reads next to config.json.",
            path.display()
        ));
    }
    let saved = FeedStore::open(&path, Keep::Packed).map_err(|error| error.0)?;
    if args.json {
        print_saved_json(channel, urls, &saved, most, args.payload);
        return Ok(());
    }
    let now = chrono::Utc::now();
    let (mut all, mut feeds) = (0, 0);
    let mut seen = HashSet::new();
    let mut left: BTreeMap<String, usize> = BTreeMap::new();
    let mut pass = Vec::new();
    for url in urls {
        let items = crate::parsers::finish(url, saved.entries(url));
        feeds += usize::from(!items.is_empty());
        for item in items {
            if !seen.insert(crate::text::entry_identity(&item, false)) {
                continue;
            }
            all += 1;
            let filter = channel.filter.as_ref();
            match filter.and_then(|filter| filter.why_not(&item, url, now.timestamp_millis())) {
                Some((why, by)) => {
                    let by = by.as_str().split(" (").next().unwrap_or_default();
                    *left.entry(format!("{why} {by}")).or_default() += 1;
                }
                None => {
                    let date = js::to_string_or_empty(get(&item, "isoDate"));
                    let title = js::collapse_ws(&js::to_string_or_empty(get(&item, "title")));
                    let found = filter.and_then(|filter| filter.found(&item, url));
                    pass.push((date, url, title, found.map(|found| found.concat())));
                }
            }
        }
    }
    let from: HashSet<&String> = pass.iter().map(|(_, url, ..)| *url).collect();
    let week = (now - chrono::Duration::days(7)).to_rfc3339();
    let week = pass.iter().filter(|(date, ..)| *date > week).count();
    crate::out!(
        "━━ {}: what the worker has saved of {feeds} feeds",
        channel.label()
    );
    if urls.len() > feeds {
        crate::out!("  nothing is saved yet of {} more", urls.len() - feeds);
    }
    crate::out!(
        "  {} of {all} entries pass, from {} feeds; {week} of them are of the last 7 days",
        pass.len(),
        from.len()
    );
    let mut left: Vec<(String, usize)> = left.into_iter().collect();
    left.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    for (why, count) in left.iter().take(8) {
        crate::out!("  ✗ {count} {}", why.trim_end());
    }
    pass.sort_by(|a, b| b.0.cmp(&a.0));
    for (date, url, title, found) in pass.iter().take(most) {
        let title: String = title.chars().take(100).collect();
        let date = date.get(..16).unwrap_or("–").replace('T', " ");
        let url = crate::diag::sanitize_url(url);
        let from = url.split_once("://").map_or(url.as_str(), |(_, rest)| rest);
        let from = js::prefix16(from.trim_start_matches("www."), 50);
        crate::out!("  ✓ {date}  {title}  ({from})");
        if let Some(found) = found {
            crate::out!("      🔎 {}", js::collapse_ws(found));
        }
    }
    if pass.len() > most {
        crate::out!("  and {} older ones (--items N)", pass.len() - most);
    }
    Ok(())
}

fn print_text(url: &str, runs: &[Run], items_shown: usize, hints: &[String]) {
    let first = &runs[0];
    let t = &first.timing;
    crate::out!("━━ {}", crate::diag::sanitize_url(url));
    if let Some(feed) = &first.feed {
        crate::out!("  feed: {}", crate::diag::sanitize_url(feed));
    }
    crate::out!(
        "  {} entries · parser {} · {} request(s), {} KB{}",
        first.items.len(),
        if t.parser.is_empty() {
            "—"
        } else {
            &t.parser
        },
        t.requests,
        t.bytes / 1024,
        if t.scrapling {
            " · Scrapling"
        } else if t.clearance {
            " · saved Cloudflare clearance"
        } else {
            ""
        }
    );
    if let Some(failure) = &first.failure {
        crate::out!("  ✗ {failure}");
    }
    if runs.len() == 1 {
        crate::out!(
            "  time: total {} ms = download {} ms (first byte {} ms) + parse {} ms + image check {} ms ({}×)",
            t.total_ms,
            t.http_ms,
            t.ttfb_ms.map_or("—".into(), |v| v.to_string()),
            t.parse_ms.map_or("—".into(), |v| v.to_string()),
            t.image_ms,
            t.image_checks
        );
    } else {
        let col = |f: fn(&Timing) -> u64| {
            let s = stats(&runs.iter().map(|r| f(&r.timing)).collect::<Vec<_>>());
            format!(
                "{:>6} {:>6} {:>6} {:>6}",
                n(&s["min"]),
                n(&s["median"]),
                n(&s["p95"]),
                n(&s["max"])
            )
        };
        crate::out!(
            "  bench ×{} (ms)       min median    p95    max",
            runs.len()
        );
        crate::out!("    total          {}", col(|t| t.total_ms));
        crate::out!("    download       {}", col(|t| t.http_ms));
        crate::out!("    first byte     {}", col(|t| t.ttfb_ms.unwrap_or(0)));
        crate::out!("    parse          {}", col(|t| t.parse_ms.unwrap_or(0)));
        crate::out!("    image check    {}", col(|t| t.image_ms));
    }
    crate::out!(
        "  AdaptivePolling: checked every {:.1} min ({}; TimeChecker 30)",
        first.interval.0,
        first.interval.1
    );
    for hint in hints {
        crate::out!("  · {hint}");
    }
    for (index, item) in first.items.iter().take(items_shown).enumerate() {
        crate::out!("  [{}] {}", index + 1, js::to_string(get(item, "title")));
        if crate::moved::is_old(item) {
            crate::out!("             (goes to the history only, no post)");
        }
        crate::out!("{}", line("author", get(item, "author")));
        crate::out!("{}", line("date", get(item, "isoDate")));
        let image = match (
            get(item, "enclosure").as_str(),
            first.image_status.get(index),
        ) {
            (Some(url), Some(Some(status))) if (200..300).contains(status) => {
                json!(format!("{url}  (larger version OK)"))
            }
            (Some(url), Some(Some(status))) => {
                json!(format!(
                    "{url}  (larger version missing: {status}, using feed image)"
                ))
            }
            (Some(url), _) => json!(url),
            (None, _) => Value::Null,
        };
        crate::out!("{}", line("image", &image));
        crate::out!("{}", line("link", get(item, "link")));
        let page = get(item, "fromPage") == &json!(true);
        // As the post has it.
        let text = js::to_string(js::or(&[
            get(item, "contentText"),
            get(item, "contentSnippet"),
        ]));
        let shown: String = text.replace('\n', " ⏎ ").chars().take(240).collect();
        crate::out!("{}", line("text", &json!(shown)));
        if let Some(offer) = crate::deliver::offer_words(item) {
            crate::out!("{}", line("offer", &json!(offer)));
        }
        if page {
            let length = text.chars().count();
            crate::out!("             ({length} characters, from its page)");
        }
    }
}

/// The post of an entry as a channel with these settings has it.
fn post(channel_raw: &Value, item: &Value) -> Value {
    let templated = crate::template::attach(channel_raw, item);
    crate::deliver::preview_payload(templated.as_ref().unwrap_or(item))
}

/// `--saved --json`: the newest entries of each feed that pass, as the worker
/// has saved them, and with `payload` their posts.
fn print_saved_json(
    channel: &config::Channel,
    urls: &[String],
    saved: &FeedStore,
    most: usize,
    payload: bool,
) {
    let now = chrono::Utc::now().timestamp_millis();
    for url in urls {
        let items = crate::parsers::finish(url, saved.entries(url));
        let filter = channel.filter.as_ref();
        let pass = items
            .into_iter()
            .filter(|item| filter.is_none_or(|filter| filter.why_not(item, url, now).is_none()));
        let pass: Vec<Value> = pass
            .take(most)
            .map(|item| {
                let corrected = channel.replace.as_ref().and_then(|r| r.applied(&item));
                let mut item = corrected.unwrap_or(item);
                if payload {
                    item["payload"] = post(&channel.raw, &item);
                }
                item
            })
            .collect();
        if !pass.is_empty() {
            crate::out!(
                "{}",
                json!({ "url": crate::diag::sanitize_url(url), "items": pass })
            );
        }
    }
}

/// `payload`: how the posts of the channel look, or of one that says nothing.
fn print_json(
    url: &str,
    runs: &[Run],
    items_shown: usize,
    payload: Option<&Value>,
    hints: &[String],
) {
    let first = &runs[0];
    let items: Vec<Value> = first
        .items
        .iter()
        .take(items_shown)
        .map(|item| {
            let mut item = item.clone();
            if let Some(channel) = payload {
                item["payload"] = post(channel, &item);
            }
            item
        })
        .collect();
    let calendar = crate::calendar::ahead(url).map(|calendar| {
        let event = |event: crate::calendar::Next| json!({ "title": event.title, "at": event.at });
        let events: Vec<Value> = calendar.events.into_iter().map(event).collect();
        json!({ "name": calendar.name, "events": events })
    });
    let col = |f: fn(&Timing) -> u64| stats(&runs.iter().map(|r| f(&r.timing)).collect::<Vec<_>>());
    let out = json!({
        "url": crate::diag::sanitize_url(url),
        "feed": first.feed.as_deref().map(crate::diag::sanitize_url),
        "entries": first.items.len(),
        "parser": first.timing.parser,
        "scrapling": first.timing.scrapling,
        "requests": first.timing.requests,
        "bytes": first.timing.bytes,
        "failure": first.failure,
        "runs": runs.len(),
        "ms": {
            "total": col(|t| t.total_ms),
            "download": col(|t| t.http_ms),
            "firstByte": col(|t| t.ttfb_ms.unwrap_or(0)),
            "parse": col(|t| t.parse_ms.unwrap_or(0)),
            "imageCheck": col(|t| t.image_ms),
        },
        "hints": hints,
        "calendar": calendar,
        "adaptiveMinutes": first.interval.0,
        "adaptiveReason": first.interval.1,
        "items": items,
    });
    crate::out!("{out}");
}

pub async fn run(args: Vec<String>) -> ExitCode {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        crate::out!("{HELP}");
        return ExitCode::SUCCESS;
    }
    let args = match parse_args(args) {
        Ok(args) => args,
        Err(error) => {
            crate::err!("{error}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    let mut args = args;
    let (config, config_path) = match load_config(args.config.as_deref()) {
        Ok(loaded) => loaded,
        Err(error) => {
            crate::err!("{error}");
            return ExitCode::FAILURE;
        }
    };
    let channel = args.channel.take();
    let channel = match channel
        .map(|name| channel_named(&config, &name))
        .transpose()
    {
        Ok(channel) => channel,
        Err(error) => {
            crate::err!("{error}");
            return ExitCode::from(2);
        }
    };
    if let Some(channel) = channel.filter(|_| args.urls.is_empty()) {
        args.urls.clone_from(&channel.feeds);
    }
    let base = config::absolute(&config_path)
        .parent()
        .map_or_else(|| PathBuf::from("."), Path::to_path_buf);
    if let Some(channel) = channel.filter(|_| args.saved) {
        crate::diag::set_verbose(false);
        crate::app::apply_settings(&config);
        return match print_saved(channel, &args, &base) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                crate::err!("{error}");
                ExitCode::FAILURE
            }
        };
    }
    // Quiet first: the network setup logs the proxy, and with --json the
    // standard output must hold only the JSON.
    crate::diag::set_verbose(false);
    crate::app::apply_settings(&config);
    // An empty, never-saved history: each fetch is a full first download.
    let scratch = std::env::temp_dir().join(format!("xfeeder-preview-{}", std::process::id()));
    let state = match StateStore::open(&scratch.join("cache.json"), false) {
        Ok(state) => state,
        Err(error) => {
            crate::err!("{error}");
            return ExitCode::FAILURE;
        }
    };
    // Saved clearances are used but never written by a preview.
    crate::clearance::init(crate::clearance::path_for(&base), false);
    let cancel = CancellationToken::new();
    let adaptive = crate::adaptive::from_config(&json!({}), &config.root).unwrap_or_default();
    let mut failed = false;
    for url in &args.urls {
        let mut runs = Vec::new();
        for _ in 0..args.bench {
            // A fresh circuit per run: a failure must not pause the next one.
            let circuit = Circuit::new();
            let pipeline = Pipeline {
                config: &config,
                state: &state,
                circuit: &circuit,
                base: &base,
                cancel: &cancel,
                browser: None,
            };
            match fetch_once(&pipeline, url, args.items, &cancel, &adaptive).await {
                Ok(run) => runs.push(run),
                Err(error) => {
                    crate::err!("{}: {error}", crate::diag::sanitize_url(url));
                    break;
                }
            }
        }
        if runs.is_empty() {
            failed = true;
            continue;
        }
        failed |= runs[0].items.is_empty() || runs[0].failure.is_some();
        let hints = hints(url, &runs[0].items);
        if args.pages {
            let shown = args.items.min(runs[0].items.len());
            read_pages(url, &mut runs[0].items, shown, &cancel).await;
        }
        if let Some(filter) = channel.and_then(|channel| channel.filter.as_ref()) {
            let now = chrono::Utc::now().timestamp_millis();
            for item in runs[0].items.iter_mut().filter(|_| args.json) {
                let why = filter.why_not(item, url, now);
                item["leftOut"] = json!(why.map(|(why, by)| format!("{why} {by}")));
            }
        }
        if let Some(rules) = channel.and_then(|channel| channel.replace.as_ref()) {
            for item in runs[0].items.iter_mut().filter(|_| args.json) {
                if let Some(corrected) = rules.applied(item) {
                    *item = corrected;
                    item["replaced"] = json!(true);
                }
            }
        }
        if args.json {
            let look = channel.map_or(&Value::Null, |channel| &channel.raw);
            let payload = args.payload.then_some(look);
            print_json(url, &runs, args.items, payload, &hints);
        } else {
            match channel {
                Some(channel) => {
                    print_text(url, &runs, 0, &[]);
                    print_filtered(channel, url, &runs[0].items);
                }
                None => print_text(url, &runs, args.items, &hints),
            }
            crate::out!("");
        }
    }
    crate::http::net().begin_shutdown();
    crate::scrapling::close().await;
    let _ = std::fs::remove_dir_all(&scratch);
    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn percentiles_and_hints() {
        let s = stats(&[5, 1, 3, 2, 4]);
        assert_eq!(
            (s["min"].as_u64(), s["median"].as_u64(), s["max"].as_u64()),
            (Some(1), Some(3), Some(5))
        );
        let items = vec![
            json!({ "title": "a", "isoDate": "x", "enclosure": "https://i", "imageFallback": "https://s" }),
            json!({ "title": "b", "isoDate": "x" }),
        ];
        let h = hints("https://a/feed", &items);
        assert!(h.contains(&"image: 1/2 entries".to_string()));
        assert!(h.contains(&"author: 0/2 entries".to_string()));
        assert!(h.contains(&"larger image used for 1/2 entries".to_string()));
        assert!(h.contains(&"little text: 2/2 entries (FullText takes the articles)".to_string()));
        assert!(
            !h.iter().any(|hint| hint.starts_with("few images")),
            "{h:?}"
        );
        let cut = json!({ "title": "a", "contentText": format!("{}[…]", "word ".repeat(60)) });
        let h = hints("https://a/feed", &[cut.clone(), cut]);
        assert!(
            h.contains(
                &"only the beginning of the text: 2/2 entries (FullText takes the articles)"
                    .to_string()
            )
        );
        assert!(h.contains(&"few images (OgImage takes those of the pages)".to_string()));
        assert_eq!(hints("https://a/feed", &[]), ["no entries"]);
        assert_eq!(
            hints("https://www.tiktok.com/@nasa", &[]),
            ["no entries", "tiktok.com has no feeds"]
        );
    }

    #[test]
    fn a_channel_by_its_name() {
        let raw = json!({ "channels": {
            "Deals": { "RSS": ["https://a/feed"], "Webhook": "https://a/hook" },
            "news": { "Label": "Wiadomości", "RSS": ["https://b/feed"], "Webhook": "https://a/hook" }
        } });
        let config = config::from_value(&raw, &config::Env::new()).unwrap();
        let feed = |name: &str| channel_named(&config, name).map(|c| c.feeds[0].clone());
        assert_eq!(feed("deals").unwrap(), "https://a/feed");
        assert_eq!(feed(" WIADOMOŚCI").unwrap(), "https://b/feed");
        assert_eq!(feed("news").unwrap(), "https://b/feed");
        let unknown = feed("x").unwrap_err();
        assert!(
            unknown.ends_with("There are: Deals, Wiadomości"),
            "{unknown}"
        );
        // Its feeds, unless addresses are given.
        let args = parse_args(vec!["--channel".into(), "deals".into()]).unwrap();
        assert!(args.urls.is_empty() && args.channel.as_deref() == Some("deals"));
        assert!(parse_args(vec!["--json".into()]).is_err());
        let args = |more: &[&str]| {
            let args = ["--channel", "deals", "--saved"].iter().chain(more);
            parse_args(args.map(|arg| arg.to_string()).collect())
        };
        assert!(args(&[]).is_ok_and(|args| args.saved && args.items == 40));
        assert!(args(&["--items", "5"]).is_ok_and(|args| args.items == 5));
        assert!(args(&["--json"]).is_ok());
        assert!(parse_args(vec!["--saved".into(), "https://a.example".into()]).is_err());
    }

    #[test]
    fn arguments() {
        let a = parse_args(vec![
            "https://a/feed".into(),
            "--bench".into(),
            "5".into(),
            "--items".into(),
            "0".into(),
        ])
        .unwrap();
        assert_eq!((a.urls.len(), a.bench, a.items, a.pages), (1, 5, 0, false));
        let a = parse_args(vec!["https://a/feed".into(), "--pages".into()]).unwrap();
        assert!(a.pages);
        assert!(parse_args(vec![]).is_err());
        assert!(parse_args(vec!["https://a".into(), "--bench".into(), "0".into()]).is_err());
    }
}
