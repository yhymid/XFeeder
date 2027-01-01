//! Messages posted through webhooks (`sent.json`, next to `cache.json`).
//!
//! For every Discord message XFeeder posts it keeps the message id and the
//! entry it was built from, so the message can be edited later: `xfeeder
//! rerender` rebuilds old posts in the current layout, and Steam + SteamDB
//! merging adds an announcement to the build post sent before it.
//! Webhook URLs are not stored; they come from the current config.
//!
//! Bounded to the newest `LIMIT` messages. Written every few seconds at most
//! (`save_if_due`): after a crash the last posts cannot be edited any more,
//! nothing else is lost.

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

const LIMIT: usize = 2_000;

/// Entry fields kept for rebuilding a message: every one the layouts read,
/// but those of Discord messages (their pictures' addresses expire, so such
/// posts are not rebuilt).
const FIELDS: [&str; 24] = [
    "title",
    "link",
    "sourceLink",
    "identityKey",
    "contentSnippet",
    "contentText",
    "contentSummary",
    "isoDate",
    "enclosure",
    "images",
    "video",
    "audio",
    "imageFallback",
    "imageFallbackCheck",
    "author",
    "guid",
    "categories",
    "adult",
    "merged",
    "steamPics",
    "offer",
    "subject",
    "branch",
    "sign",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Record {
    /// Channel identity (`Channel::cache_key`).
    pub channel: String,
    /// Feed URL the entry came from.
    pub source: String,
    pub identity: String,
    #[serde(rename = "messageId")]
    pub message_id: String,
    /// Discord channel or thread of the message.
    #[serde(rename = "discordChannel")]
    pub discord_channel: String,
    /// Unix milliseconds.
    #[serde(rename = "sentAt")]
    pub sent_at: i64,
    pub entry: Value,
}

/// A post as the dashboard lists it. The rest of the file, most of all the
/// texts, is passed over: 4 MB of it are read in a fifth of the time.
#[derive(Clone, Debug, Deserialize)]
pub struct Listed {
    pub channel: String,
    pub source: String,
    #[serde(rename = "sentAt")]
    pub sent_at: i64,
    entry: Option<ListedEntry>,
}

#[derive(Clone, Debug, Deserialize)]
struct ListedEntry {
    #[serde(default)]
    title: Value,
    #[serde(default)]
    link: Value,
    #[serde(default)]
    subject: Value,
}

impl Listed {
    fn of(&self, what: impl Fn(&ListedEntry) -> &Value) -> &str {
        let value = self.entry.as_ref().map(what);
        value.and_then(Value::as_str).unwrap_or("").trim()
    }
    pub fn title(&self) -> &str {
        self.of(|entry| &entry.title)
    }
    pub fn link(&self) -> &str {
        self.of(|entry| &entry.link)
    }
    pub fn subject(&self) -> &str {
        self.of(|entry| &entry.subject)
    }
}

/// The newest posts of the file at `path`, the newest first.
pub fn listed(path: &Path, limit: usize) -> Vec<Listed> {
    let text = std::fs::read_to_string(path).unwrap_or_default();
    let mut all: Vec<Listed> = serde_json::from_str(&text).unwrap_or_default();
    all.reverse();
    all.truncate(limit);
    all
}

/// A record as it is kept in memory: the entry as its JSON text (a tree of
/// values takes twice the memory, and few records are ever looked at again).
/// Read from the file one by one, so the trees are never all there at once.
#[derive(Deserialize)]
#[serde(from = "Record")]
struct Kept {
    /// The record with `entry: null`.
    head: Record,
    entry: Box<str>,
}

impl From<Record> for Kept {
    fn from(mut head: Record) -> Self {
        let entry = std::mem::take(&mut head.entry).to_string().into();
        Self { head, entry }
    }
}

impl Kept {
    fn whole(&self) -> Record {
        Record {
            entry: serde_json::from_str(&self.entry).unwrap_or(Value::Null),
            ..self.head.clone()
        }
    }
}

struct Store {
    path: PathBuf,
    persist: bool,
    records: Vec<Kept>,
    /// Changed since the file was written.
    dirty: bool,
    written: std::time::Instant,
}

static STORE: Mutex<Option<Store>> = Mutex::new(None);

const SAVE_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

pub fn path_for(cache_path: &Path) -> PathBuf {
    cache_path.with_file_name("sent.json")
}

pub fn init(path: PathBuf, persist: bool) {
    let then = "older posts can no longer be changed, and the dashboard does not list them";
    let records: Vec<Kept> = crate::in_flight::read_or_put_aside(&path, then);
    *STORE.lock().expect("sent lock") = Some(Store {
        path,
        persist,
        records,
        dirty: false,
        written: std::time::Instant::now(),
    });
}

/// Writes `sent.json` when it changed and the last write is `SAVE_EVERY` ago.
/// It is rewritten whole (up to 5 MB): with a write per post that cost more
/// than the post. Blocking, for `spawn_blocking`.
pub fn save_if_due() {
    save(SAVE_EVERY);
}

/// Writes `sent.json` if it changed, at the end of a run.
pub fn flush() {
    save(std::time::Duration::ZERO);
}

fn save(every: std::time::Duration) {
    /// One writer at a time, so an older text never replaces a newer one.
    static WRITER: Mutex<()> = Mutex::new(());
    let _writer = WRITER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let (path, text) = {
        let mut guard = STORE.lock().expect("sent lock");
        let Some(store) = guard.as_mut() else { return };
        if !store.persist || !store.dirty || store.written.elapsed() < every {
            return;
        }
        store.dirty = false;
        store.written = std::time::Instant::now();
        (store.path.clone(), to_json(&store.records))
    };
    if let Err(error) = crate::state::write_atomic(&path, &text, 0o600) {
        crate::warn!("Sent messages", "Cannot save {}: {error}", path.display());
        if let Some(store) = STORE.lock().expect("sent lock").as_mut() {
            store.dirty = true;
        }
    }
}

/// The records as `serde_json` writes them, the entries' texts copied as they
/// are: every head ends with `"entry":null}`.
fn to_json(records: &[Kept]) -> Vec<u8> {
    let size: usize = records.iter().map(|r| r.entry.len() + 400).sum();
    let mut out = Vec::with_capacity(size + 2);
    out.push(b'[');
    for record in records {
        if out.len() > 1 {
            out.push(b',');
        }
        // Cannot fail: a `Vec` takes every byte.
        let _ = serde_json::to_writer(&mut out, &record.head);
        out.truncate(out.len() - "null}".len());
        out.extend_from_slice(record.entry.as_bytes());
        out.push(b'}');
    }
    out.push(b']');
    out
}

/// The entry fields needed to rebuild the message.
pub fn slim(entry: &Value) -> Value {
    let mut out = Map::new();
    for field in FIELDS {
        if let Some(value) = entry.get(field).filter(|v| !v.is_null()) {
            // The longer post text is kept only as long as a post shows, so
            // sent.json stays small (it is rewritten on every send).
            let value = match (field, value.as_str()) {
                ("contentText", Some(text)) => {
                    let shown = match crate::fold::of(entry) {
                        Some(_) => crate::fold::LENGTH,
                        None => crate::deliver::post_text_shown().max(1500),
                    };
                    Value::String(crate::deliver::as_posted(text, shown))
                }
                _ => value.clone(),
            };
            out.insert(field.into(), value);
        }
    }
    Value::Object(out)
}

pub fn record(
    channel: &str,
    source: &str,
    identity: &str,
    message: &crate::deliver::SentMessage,
    entry: &Value,
) {
    let mut guard = STORE.lock().expect("sent lock");
    let Some(store) = guard.as_mut() else { return };
    store.records.retain(|r| r.head.message_id != message.id);
    store.records.push(Kept::from(Record {
        channel: channel.to_string(),
        source: source.to_string(),
        identity: identity.to_string(),
        message_id: message.id.clone(),
        discord_channel: message.channel_id.clone(),
        sent_at: chrono::Utc::now().timestamp_millis(),
        entry: slim(entry),
    }));
    if store.records.len() > LIMIT {
        let excess = store.records.len() - LIMIT;
        store.records.drain(..excess);
    }
    store.dirty = true;
}

/// The records `wanted` accepts, oldest first. It sees them without their
/// entries (`null`).
pub fn select(wanted: impl Fn(&Record) -> bool) -> Vec<Record> {
    let guard = STORE.lock().expect("sent lock");
    let records = guard.iter().flat_map(|store| &store.records);
    records
        .filter(|r| wanted(&r.head))
        .map(Kept::whole)
        .collect()
}

/// Gives the messages of one channel key to another: those of these feeds,
/// or all.
pub fn take_over(from: &str, to: &str, sources: Option<&std::collections::HashSet<String>>) {
    let mut guard = STORE.lock().expect("sent lock");
    let Some(store) = guard.as_mut() else { return };
    for Kept { head, .. } in &mut store.records {
        if head.channel == from && sources.is_none_or(|feeds| feeds.contains(&head.source)) {
            head.channel = to.to_string();
            store.dirty = true;
        }
    }
}

/// Channels got other keys: from → to, all at once.
pub fn rename(keys: &std::collections::HashMap<String, String>) {
    let mut guard = STORE.lock().expect("sent lock");
    let Some(store) = guard.as_mut().filter(|_| !keys.is_empty()) else {
        return;
    };
    for Kept { head, .. } in &mut store.records {
        if let Some(to) = keys.get(&head.channel) {
            head.channel.clone_from(to);
            store.dirty = true;
        }
    }
}

/// A feed of the channel is at another address now.
pub fn readdress(channel: &str, from: &str, to: &str) {
    let mut guard = STORE.lock().expect("sent lock");
    let Some(store) = guard.as_mut() else { return };
    for Kept { head, .. } in &mut store.records {
        if head.channel == channel && head.source == from {
            head.source = to.to_string();
            store.dirty = true;
        }
    }
}

/// Store the entry a message now shows (after an edit).
pub fn update_entry(message_id: &str, entry: &Value) {
    let mut guard = STORE.lock().expect("sent lock");
    let Some(store) = guard.as_mut() else { return };
    if let Some(record) = store
        .records
        .iter_mut()
        .find(|r| r.head.message_id == message_id)
    {
        record.entry = slim(entry).to_string().into();
        store.dirty = true;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::deliver::SentMessage;
    use serde_json::json;

    /// Tests share the process-wide store; they run under this lock.
    pub static LOCK: Mutex<()> = Mutex::new(());

    /// A field a layout reads but `FIELDS` lacks is lost from a post when it
    /// is edited (the other pictures of a Bluesky post were, until 3.1).
    #[test]
    fn every_field_the_layouts_read_is_kept() {
        let layouts: String = [
            include_str!("deliver.rs"),
            include_str!("video.rs"),
            include_str!("adult.rs"),
            include_str!("subject.rs"),
            include_str!("discussion.rs"),
            include_str!("sender.rs"),
        ]
        .iter()
        .map(|source| &source[..source.find("#[cfg(test)]\nmod tests").unwrap()])
        .collect();
        let read = regex::Regex::new(r#"get\(\s*entry,\s*"(\w+)"\s*\)"#).unwrap();
        // Only in Discord messages (`rerender::rebuild` leaves them alone).
        let discord = [
            "attachments",
            "content",
            "discordData",
            "embedThumbnail",
            "referenced",
            "timestamp",
        ];
        let mut seen = 0;
        for field in read.captures_iter(&layouts).map(|c| c[1].to_string()) {
            assert!(
                FIELDS.contains(&field.as_str()) || discord.contains(&field.as_str()),
                "{field} is read by a layout, but not kept in sent.json"
            );
            seen += 1;
        }
        assert!(seen > 40, "{seen}");
        let gallery =
            json!({ "title": "T", "enclosure": "https://a/1.jpg", "images": ["https://a/2.jpg"] });
        assert_eq!(slim(&gallery), gallery);
    }

    #[test]
    fn records_are_bounded_slim_and_persisted() {
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("xf-sent-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("sent.json");
        init(path.clone(), true);
        let entry = json!({ "title": "T", "link": "https://a/1", "contentSnippet": "x", "secret": "no", "isoDate": null });
        let message = SentMessage {
            id: "1".into(),
            channel_id: "9".into(),
        };
        let all = || select(|_| true);
        record("ch", "https://a/feed", "https://a/1", &message, &entry);
        record("ch", "https://a/feed", "https://a/1", &message, &entry);
        let records = all();
        assert_eq!(records.len(), 1, "same message recorded once");
        assert_eq!(
            records[0].entry,
            json!({ "title": "T", "link": "https://a/1", "contentSnippet": "x" })
        );
        // Not written after every post, but at the end, as serde_json would.
        save_if_due();
        assert!(!path.exists());
        flush();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            serde_json::to_string(&records).unwrap()
        );
        init(path.clone(), true);
        assert_eq!(all(), records, "reloaded from disk");
        update_entry("1", &json!({ "title": "New \"q\"", "secret": 1 }));
        assert_eq!(all()[0].entry, json!({ "title": "New \"q\"" }));
        assert!(select(|r| r.channel == "other" || !r.entry.is_null()).is_empty());
        // A channel under a new key: of some feeds, or all.
        let feeds = |feed: &str| Some(std::collections::HashSet::from([feed.to_string()]));
        take_over("ch", "other", feeds("https://b/feed").as_ref());
        assert_eq!(all()[0].channel, "ch");
        take_over("ch", "other", feeds("https://a/feed").as_ref());
        assert_eq!(all()[0].channel, "other");
        take_over("other", "ch", None);
        assert_eq!(all()[0].channel, "ch");
        // Two channels exchanged their names: nothing goes there and back.
        let names = |a: &str, b: &str| (a.to_string(), b.to_string());
        rename(&[names("ch", "x"), names("x", "ch")].into());
        assert_eq!(all()[0].channel, "x");
        rename(&[names("ch", "x"), names("x", "ch")].into());
        assert_eq!(all()[0].channel, "ch");
        assert_eq!(to_json(&[]), b"[]");
        let long_ago = std::time::Instant::now().checked_sub(SAVE_EVERY).unwrap();
        STORE.lock().unwrap().as_mut().unwrap().written = long_ago;
        save_if_due();
        assert!(
            std::fs::read_to_string(&path)
                .unwrap()
                .contains(r#"New \"q\""#)
        );
        for i in 0..(LIMIT + 5) {
            let m = SentMessage {
                id: i.to_string(),
                channel_id: "9".into(),
            };
            STORE.lock().unwrap().as_mut().unwrap().persist = false;
            record("ch", "s", &i.to_string(), &m, &entry);
        }
        let records = all();
        assert_eq!(records.len(), LIMIT);
        assert_eq!(records[0].message_id, "5", "oldest dropped first");
        let _ = std::fs::remove_dir_all(dir);
    }
}
