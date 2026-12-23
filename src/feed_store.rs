//! `cache.feeds.json`: per feed what saves a download or a parse. Its last
//! answer's validators, its health, the feed a page led to, and the entries
//! it had. The worker can go on without it: a damaged file is put aside, a
//! failed write is tried again.
//!
//! The entries are nearly all of it (25 MB for 460 feeds of the test corpus)
//! and seldom read: most checks find a feed unchanged. A running worker keeps
//! them deflated ([`Keep::Packed`], a third), and the file is read and written
//! feed by feed, so that neither needs all of it at once.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::ops::Bound;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::de::{DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::{Map, Value, json};

use crate::js::Obj;
use crate::state::{META_KEY, UnsafeState, put_aside, replace};

const SNAPSHOTS: &str = "feedSnapshots";

/// How the entries of a feed are kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Keep {
    Packed,
    Plain,
    /// Only when they were published (`isoDate`).
    Dates,
    Nothing,
}

/// The saved entries of a feed: a JSON array, as text.
#[derive(Clone)]
pub enum Entries {
    Plain(Arc<str>),
    /// Deflated: 25.5 MB became 7.9 MB at level 2 in 0.4 ms per feed, and are
    /// read again in 0.14 ms (level 1: 9.5 MB; 6: 7.2 MB in 1.3 ms).
    Packed {
        bytes: Arc<[u8]>,
        length: usize,
        hash: u64,
    },
}

/// Shorter ones are not worth a deflated block of their own.
const PACK_FROM: usize = 512;

fn hash(text: &str) -> u64 {
    use std::hash::{DefaultHasher, Hasher};
    let mut hash = DefaultHasher::new();
    hash.write(text.as_bytes());
    hash.finish()
}

impl Entries {
    fn new(text: String, keep: Keep) -> Self {
        if keep != Keep::Packed || text.len() < PACK_FROM {
            return Self::Plain(text.into());
        }
        let room = Vec::with_capacity(text.len() / 3);
        let mut deflate = flate2::write::DeflateEncoder::new(room, flate2::Compression::new(2));
        // A `Vec` takes every byte.
        match deflate
            .write_all(text.as_bytes())
            .and_then(|()| deflate.finish())
        {
            Ok(bytes) => Self::Packed {
                bytes: bytes.into(),
                length: text.len(),
                hash: hash(&text),
            },
            Err(_) => Self::Plain(text.into()),
        }
    }

    fn is(&self, text: &str) -> bool {
        match self {
            Self::Plain(own) => **own == *text,
            Self::Packed {
                length, hash: own, ..
            } => *length == text.len() && *own == hash(text),
        }
    }

    fn is_empty(&self) -> bool {
        matches!(self, Self::Plain(text) if **text == *"[]")
    }

    fn write_to(&self, out: &mut impl Write) -> std::io::Result<()> {
        match self {
            Self::Plain(text) => out.write_all(text.as_bytes()),
            Self::Packed { bytes, .. } => {
                std::io::copy(&mut flate2::bufread::DeflateDecoder::new(&bytes[..]), out)?;
                Ok(())
            }
        }
    }

    /// The entries themselves.
    fn read(&self) -> Vec<Value> {
        match self {
            Self::Plain(text) => serde_json::from_str(text).unwrap_or_default(),
            Self::Packed { bytes, length, .. } => {
                let mut text = Vec::with_capacity(*length);
                flate2::bufread::DeflateDecoder::new(&bytes[..])
                    .read_to_end(&mut text)
                    .ok()
                    .and_then(|_| serde_json::from_slice(&text).ok())
                    .unwrap_or_default()
            }
        }
    }
}

#[derive(Clone)]
pub struct Feed {
    /// Everything but the entries: a JSON object.
    pub state: Value,
    entries: Option<Entries>,
}

impl Default for Feed {
    fn default() -> Self {
        Self {
            state: Value::Object(Map::new()),
            entries: None,
        }
    }
}

impl Feed {
    pub fn fields(&mut self) -> &mut Obj {
        if !self.state.is_object() {
            self.state = Value::Object(Map::new());
        }
        self.state.as_object_mut().expect("an object")
    }

    /// Forgets the entries.
    pub fn clear(&mut self) {
        self.entries = None;
    }

    /// The record as it is in the file.
    pub fn whole(mut self) -> Value {
        if let Some(entries) = self.entries.take() {
            let entries = Value::Array(entries.read());
            self.fields().insert("items".into(), entries);
        }
        self.state
    }
}

pub type Feeds = BTreeMap<String, Feed>;

/// The content of the file.
#[derive(Default)]
struct Content {
    /// What else it holds, beside `__xfeeder` and in it.
    root: Obj,
    meta: Obj,
    feeds: Feeds,
}

// ---------------------------------------------------------------- reading --

/// Takes the values of a JSON object one by one. Anything else is as good as
/// an empty object.
trait Fields {
    fn field<'de, A: MapAccess<'de>>(&mut self, key: String, map: &mut A) -> Result<(), A::Error>;
}

struct Object<'a, F>(&'a mut F);

impl<'de, F: Fields> DeserializeSeed<'de> for Object<'_, F> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de, F: Fields> Visitor<'de> for Object<'_, F> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            self.0.field(key, &mut map)?;
        }
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<(), A::Error> {
        while list.next_element::<IgnoredAny>()?.is_some() {}
        Ok(())
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
}

type KeepOf<'a> = &'a dyn Fn(&str) -> Keep;

struct ReadRoot<'a>(&'a mut Content, KeepOf<'a>);
struct ReadMeta<'a>(&'a mut Content, KeepOf<'a>);
struct ReadFeeds<'a>(&'a mut Feeds, KeepOf<'a>);
struct ReadFeed<'a>(&'a mut Feed, Keep);

impl Fields for ReadRoot<'_> {
    fn field<'de, A: MapAccess<'de>>(&mut self, key: String, map: &mut A) -> Result<(), A::Error> {
        if key == META_KEY {
            return map.next_value_seed(Object(&mut ReadMeta(self.0, self.1)));
        }
        self.0.root.insert(key, map.next_value()?);
        Ok(())
    }
}

impl Fields for ReadMeta<'_> {
    fn field<'de, A: MapAccess<'de>>(&mut self, key: String, map: &mut A) -> Result<(), A::Error> {
        if key == SNAPSHOTS {
            return map.next_value_seed(Object(&mut ReadFeeds(&mut self.0.feeds, self.1)));
        }
        self.0.meta.insert(key, map.next_value()?);
        Ok(())
    }
}

impl Fields for ReadFeeds<'_> {
    fn field<'de, A: MapAccess<'de>>(&mut self, url: String, map: &mut A) -> Result<(), A::Error> {
        let mut feed = Feed::default();
        let keep = (self.1)(&url);
        map.next_value_seed(Object(&mut ReadFeed(&mut feed, keep)))?;
        self.0.insert(url, feed);
        Ok(())
    }
}

impl Fields for ReadFeed<'_> {
    fn field<'de, A: MapAccess<'de>>(&mut self, key: String, map: &mut A) -> Result<(), A::Error> {
        if key != "items" {
            self.0.fields().insert(key, map.next_value()?);
        } else if self.1 == Keep::Nothing {
            map.next_value::<IgnoredAny>()?;
        } else {
            let mut text = Vec::new();
            map.next_value_seed(Copy(&mut text))?;
            // Anything but a list would be no entries.
            if text.first() != Some(&b'[') {
                text = b"[]".to_vec();
            }
            self.0.entries = Some(match self.1 {
                Keep::Dates => {
                    let list: Vec<Value> = serde_json::from_slice(&text).unwrap_or_default();
                    let dates = list.iter().map(|e| json!({ "isoDate": e["isoDate"] }));
                    Entries::new(Value::Array(dates.collect()).to_string(), Keep::Plain)
                }
                keep => Entries::new(String::from_utf8(text).unwrap_or_default(), keep),
            });
        }
        Ok(())
    }
}

/// Copies a value as compact JSON, without a tree of it in between.
/// (`RawValue` would be shorter, but its feature changes how serde_json reads
/// every feed, too.)
struct Copy<'a>(&'a mut Vec<u8>);

impl Copy<'_> {
    fn put<E>(self, value: impl serde::Serialize) -> Result<(), E> {
        // A `Vec` takes every byte.
        let _ = serde_json::to_writer(self.0, &value);
        Ok(())
    }

    /// Ends a list or an object: no comma after the last value.
    fn end(&mut self, with: u8) {
        if self.0.last() == Some(&b',') {
            self.0.pop();
        }
        self.0.push(with);
    }
}

impl<'de> DeserializeSeed<'de> for Copy<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Copy<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        self.put(())
    }
    fn visit_bool<E>(self, value: bool) -> Result<(), E> {
        self.put(value)
    }
    fn visit_i64<E>(self, value: i64) -> Result<(), E> {
        self.put(value)
    }
    fn visit_u64<E>(self, value: u64) -> Result<(), E> {
        self.put(value)
    }
    fn visit_f64<E>(self, value: f64) -> Result<(), E> {
        self.put(value)
    }
    fn visit_str<E>(self, value: &str) -> Result<(), E> {
        self.put(value)
    }
    fn visit_seq<A: SeqAccess<'de>>(mut self, mut list: A) -> Result<(), A::Error> {
        self.0.push(b'[');
        while list.next_element_seed(Copy(self.0))?.is_some() {
            self.0.push(b',');
        }
        self.end(b']');
        Ok(())
    }
    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<(), A::Error> {
        self.0.push(b'{');
        while map.next_key_seed(Copy(self.0))?.is_some() {
            self.0.push(b':');
            map.next_value_seed(Copy(self.0))?;
            self.0.push(b',');
        }
        self.end(b'}');
        Ok(())
    }
}

fn read(input: impl BufRead, keep: KeepOf) -> serde_json::Result<Content> {
    let mut content = Content::default();
    let mut input = serde_json::Deserializer::from_reader(input);
    // The file is an object; what is in it may be odd.
    let mut whole = ReadRoot(&mut content, keep);
    input.deserialize_map(Object(&mut whole))?;
    input.end()?;
    Ok(content)
}

/// The feeds of the store at `path` for the dashboard, each with as much of
/// its entries as `keep` says. None when the file is not there or damaged.
pub fn feeds_of(path: &Path, keep: impl Fn(&str) -> Keep) -> Feeds {
    std::fs::File::open(path)
        .ok()
        .and_then(|file| read(BufReader::with_capacity(BUFFER, file), &keep).ok())
        .unwrap_or_default()
        .feeds
}

const BUFFER: usize = 64 * 1024;

// ----------------------------------------------------------------- store --

pub struct FeedStore {
    path: PathBuf,
    content: Arc<Mutex<Content>>,
    keep: Keep,
    /// One writer at a time.
    write_lock: tokio::sync::Mutex<()>,
    /// The length of the file as last read or written.
    size: AtomicU64,
}

fn locked(content: &Mutex<Content>) -> MutexGuard<'_, Content> {
    content.lock().unwrap_or_else(PoisonError::into_inner)
}

impl FeedStore {
    /// `keep`: `Packed` for a worker that stays, `Plain` for one check.
    pub fn open(path: &Path, keep: Keep) -> Result<Self, UnsafeState> {
        let cannot_read = |error: &std::io::Error| {
            UnsafeState(format!(
                "Cannot read {}; refusing to start or overwrite it: {error}",
                path.display()
            ))
        };
        let mut size = 0;
        let content = match std::fs::File::open(path) {
            Ok(file) => {
                size = file.metadata().map_or(0, |meta| meta.len());
                match read(BufReader::with_capacity(BUFFER, file), &|_| keep) {
                    Ok(content) => content,
                    Err(error) if error.is_io() => return Err(cannot_read(&error.into())),
                    Err(_) => {
                        report_damaged(path);
                        Content::default()
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Content::default(),
            Err(error) => return Err(cannot_read(&error)),
        };
        Ok(Self {
            path: path.to_path_buf(),
            content: Arc::new(Mutex::new(content)),
            keep,
            write_lock: tokio::sync::Mutex::new(()),
            size: AtomicU64::new(size),
        })
    }

    /// The length of the file as last read or written.
    pub fn size(&self) -> u64 {
        self.size.load(Ordering::Relaxed)
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut Feeds) -> R) -> R {
        f(&mut locked(&self.content).feeds)
    }

    /// The saved entries of a feed.
    pub fn entries(&self, url: &str) -> Vec<Value> {
        let entries = self.with(|feeds| feeds.get(url)?.entries.clone());
        entries.map(|entries| entries.read()).unwrap_or_default()
    }

    pub fn has_entries(&self, url: &str) -> bool {
        self.with(|feeds| {
            let entries = feeds.get(url).and_then(|feed| feed.entries.as_ref());
            entries.is_some_and(|entries| !entries.is_empty())
        })
    }

    /// Gives a feed that has no entries those of another one.
    pub fn copy_entries(&self, from: &str, to: &str) {
        self.with(|feeds| {
            let Some(entries) = feeds.get(from).and_then(|feed| feed.entries.clone()) else {
                return;
            };
            let feed = feeds.entry(to.to_string()).or_default();
            feed.entries.get_or_insert(entries);
        });
    }

    /// Puts these entries into the feed's record, with what `change` makes of
    /// the rest of it. Returns whether they are other entries, and whether
    /// anything else changed.
    pub fn put(&self, url: &str, items: &[Value], change: impl FnOnce(&mut Obj)) -> (bool, bool) {
        let text = serde_json::to_string(items).unwrap_or_else(|_| "[]".into());
        let known = self.with(
            |feeds| match feeds.get(url).and_then(|f| f.entries.as_ref()) {
                Some(entries) => entries.is(&text),
                None => items.is_empty(),
            },
        );
        // Packed before the lock is taken again: only this check of the feed
        // writes its record.
        let entries = (!known).then(|| Entries::new(text, self.keep));
        self.with(|feeds| {
            let feed = feeds.entry(url.to_string()).or_default();
            let before = feed.state.clone();
            change(feed.fields());
            match entries {
                Some(entries) => feed.entries = Some(entries),
                None if feed.entries.is_none() => {
                    feed.entries = Some(Entries::new("[]".into(), Keep::Plain));
                }
                None => {}
            }
            (!known, feed.state != before)
        })
    }

    /// Adds a record as an older version kept it, unless the feed has one.
    pub fn adopt(&self, url: String, record: Value) -> bool {
        let Value::Object(mut fields) = record else {
            return false;
        };
        let entries = fields.remove("items").map(|items| {
            let list = Some(&items).filter(|items| items.is_array());
            Entries::new(list.map_or("[]".into(), Value::to_string), self.keep)
        });
        let state = Value::Object(fields);
        self.with(|feeds| match feeds.entry(url) {
            std::collections::btree_map::Entry::Vacant(place) => {
                place.insert(Feed { state, entries });
                true
            }
            std::collections::btree_map::Entry::Occupied(_) => false,
        })
    }

    pub async fn save(&self) -> Result<(), UnsafeState> {
        let _turn = self.write_lock.lock().await;
        let (content, path) = (self.content.clone(), self.path.clone());
        let written = tokio::task::spawn_blocking(move || write(&content, &path)).await;
        self.saved(match written {
            Ok(result) => result,
            Err(error) => Err(std::io::Error::other(error)),
        })
    }

    pub fn save_blocking(&self) -> Result<(), UnsafeState> {
        self.saved(write(&self.content, &self.path))
    }

    fn saved(&self, written: std::io::Result<u64>) -> Result<(), UnsafeState> {
        let failed = |error| format!("Cannot save {}: {error}", self.path.display());
        let size = written.map_err(|error| UnsafeState(failed(error)))?;
        self.size.store(size, Ordering::Relaxed);
        Ok(())
    }
}

fn report_damaged(path: &Path) {
    let kept = std::fs::read(path)
        .map_err(|error| error.to_string())
        .and_then(|content| put_aside(path, &content));
    crate::warn!(
        "Cache",
        "Invalid {}: every feed is downloaded once in full, nothing is posted again. {}",
        path.display(),
        match kept {
            Ok(copy) => format!("The damaged file was copied to {}.", copy.display()),
            Err(error) => format!("The damaged file is replaced ({error})."),
        }
    );
}

/// Replaces the file, some feeds at a time: the worker goes on between them.
/// A record is taken whole, so its entries are those of its validators.
/// Returns the length of the file.
fn write(content: &Mutex<Content>, path: &Path) -> std::io::Result<u64> {
    const AT_ONCE: usize = 16;
    let mut size = 0;
    replace(path, 0o600, true, |file| {
        let mut out = BufWriter::with_capacity(4 * BUFFER, &mut *file);
        out.write_all(b"{")?;
        {
            let content = locked(content);
            for (key, value) in &content.root {
                field(&mut out, "", key, value)?;
                out.write_all(b",")?;
            }
            write!(out, "\"{META_KEY}\":{{")?;
            for (key, value) in &content.meta {
                field(&mut out, "", key, value)?;
                out.write_all(b",")?;
            }
            write!(out, "\"{SNAPSHOTS}\":{{")?;
        }
        let mut last: Option<String> = None;
        loop {
            let from = last.as_deref().map_or(Bound::Unbounded, Bound::Excluded);
            let some: Vec<(String, Feed)> = locked(content)
                .feeds
                .range::<str, _>((from, Bound::Unbounded))
                .take(AT_ONCE)
                .map(|(url, feed)| (url.clone(), feed.clone()))
                .collect();
            if some.is_empty() {
                break;
            }
            for (url, mut feed) in some {
                if last.is_some() {
                    out.write_all(b",")?;
                }
                serde_json::to_writer(&mut out, &url)?;
                out.write_all(b":{")?;
                let mut comma = "";
                for (key, value) in feed.fields().iter() {
                    field(&mut out, comma, key, value)?;
                    comma = ",";
                }
                if let Some(entries) = &feed.entries {
                    write!(out, "{comma}\"items\":")?;
                    entries.write_to(&mut out)?;
                }
                out.write_all(b"}")?;
                last = Some(url);
            }
        }
        out.write_all(b"}}}")?;
        out.flush()?;
        drop(out);
        size = file.metadata()?.len();
        Ok(())
    })?;
    Ok(size)
}

fn field(out: &mut impl Write, before: &str, key: &str, value: &Value) -> std::io::Result<()> {
    out.write_all(before.as_bytes())?;
    serde_json::to_writer(&mut *out, key)?;
    out.write_all(b":")?;
    serde_json::to_writer(out, value)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xfeeder-feeds-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn json_of(path: &Path) -> Value {
        serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
    }

    fn items(count: usize) -> Vec<Value> {
        let entry = |n: usize| {
            json!({
                "title": format!("Zażółć \"gęślą\" \\ jaźń \u{1F600} {n}"),
                "link": format!("https://a/{n}?x=1&y=<2>"),
                "isoDate": format!("2026-12-23T08:{:02}:00.000Z", n % 60),
                "contentText": format!("line {n}\nbreak\ttab </script>\u{2028} \u{1}"),
                "n": 1.5, "big": 12345678901234567890u64, "neg": -3, "none": null,
                "nested": { "b": [1, "2", { "c": true }], "a": "" }, "categories": [],
            })
        };
        (0..count).map(entry).collect()
    }

    /// Whatever the file holds comes back, however the entries are kept.
    #[test]
    fn the_file_holds_what_it_held() {
        let dir = temp_dir("roundtrip");
        let path = dir.join("cache.feeds.json");
        let file = json!({
            "other": { "feedSnapshots": { "u": { "items": "text" } } },
            META_KEY: {
                "version": 3,
                "feedSnapshots": {
                    "https://a/\"feed\"": { "etag": "\"a\\b\"", "items": items(40), "lastModified": "",
                        "health": { "items": "x", "failures": 3 } },
                    "https://b/feed": { "etag": "", "items": [] },
                    "https://c/feed": { "health": { "fails": 2 } },
                    "https://d/feed": { "items": items(1) },
                    "https://e/feed": {},
                },
            },
        });
        for text in [
            serde_json::to_string(&file).unwrap(),
            serde_json::to_string_pretty(&file).unwrap(),
        ] {
            for keep in [Keep::Packed, Keep::Plain] {
                std::fs::write(&path, &text).unwrap();
                let store = FeedStore::open(&path, keep).unwrap();
                assert_eq!(store.size(), text.len() as u64);
                assert_eq!(store.entries("https://a/\"feed\""), items(40));
                assert_eq!(store.entries("https://d/feed"), items(1));
                for (url, some) in [
                    ("https://a/\"feed\"", true),
                    ("https://b/feed", false),
                    ("https://c/feed", false),
                    ("https://x", false),
                ] {
                    assert_eq!(store.has_entries(url), some, "{url}");
                }
                store.save_blocking().unwrap();
                assert_eq!(json_of(&path), file);
                assert_eq!(store.size(), std::fs::metadata(&path).unwrap().len());
                // Compact, whatever it was.
                assert!(store.size() <= serde_json::to_string(&file).unwrap().len() as u64);
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// Odd values are no reason to lose the others.
    #[test]
    fn odd_values_are_as_good_as_none() {
        let dir = temp_dir("odd");
        let path = dir.join("cache.feeds.json");
        for odd in [
            "\"text\"",
            "\"\"",
            "null",
            "3",
            "-1",
            "1.5",
            "true",
            "{\"a\":[1]}",
        ] {
            let text = format!(
                r#"{{"__xfeeder":{{"feedSnapshots":{{"a":{{"etag":"1","items":{odd}}},"b":{odd},"c":{{"items":[{{"title":"c"}}]}}}}}}}}"#
            );
            std::fs::write(&path, text).unwrap();
            let store = FeedStore::open(&path, Keep::Packed).unwrap();
            assert!(store.entries("a").is_empty() && store.entries("b").is_empty());
            assert_eq!(
                store.with(|feeds| feeds["a"].state["etag"].clone()),
                json!("1")
            );
            assert_eq!(store.entries("c"), [json!({ "title": "c" })], "{odd}");
            store.save_blocking().unwrap();
            let read = &json_of(&path)[META_KEY]["feedSnapshots"];
            assert_eq!(read["a"]["items"], json!([]));
        }
        for text in [
            r#"{"__xfeeder":null}"#,
            r#"{"__xfeeder":{"feedSnapshots":[1,[2]]}}"#,
            r#"{"__xfeeder":[],"x":1}"#,
            "{}",
        ] {
            std::fs::write(&path, text).unwrap();
            let store = FeedStore::open(&path, Keep::Plain).unwrap();
            assert!(store.with(|feeds| feeds.is_empty()), "{text}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn entries_are_packed_and_known_again() {
        let long = serde_json::to_string(&items(200)).unwrap();
        let packed = Entries::new(long.clone(), Keep::Packed);
        let Entries::Packed { bytes, length, .. } = &packed else {
            panic!("a long text is packed");
        };
        assert!(*length == long.len() && bytes.len() * 3 < long.len());
        let plain = Entries::new(long.clone(), Keep::Plain);
        for entries in [&packed, &plain] {
            assert_eq!(entries.read(), items(200));
            let mut out = Vec::new();
            entries.write_to(&mut out).unwrap();
            assert_eq!(out, long.as_bytes());
            assert!(entries.is(&long) && !entries.is(&long[1..]));
            assert!(!entries.is(&long.replacen("line 7", "line 8", 1)));
        }
        let short = Entries::new("[]".into(), Keep::Packed);
        assert!(short.is_empty() && matches!(short, Entries::Plain(_)));
    }

    #[test]
    fn a_page_of_the_dashboard_reads_what_it_shows() {
        let dir = temp_dir("dashboard");
        let path = dir.join("cache.feeds.json");
        let store = FeedStore::open(&path, Keep::Packed).unwrap();
        for url in ["a", "b", "c"] {
            store.put(url, &items(3), |state| {
                state.insert("etag".into(), json!(url));
            });
        }
        store.save_blocking().unwrap();
        let mut feeds = feeds_of(&path, |url| match url {
            "a" => Keep::Plain,
            "b" => Keep::Dates,
            _ => Keep::Nothing,
        });
        let mut whole = |url| feeds.remove(url).unwrap().whole();
        assert_eq!(whole("a"), json!({ "etag": "a", "items": items(3) }));
        let dates = |n| json!({ "isoDate": format!("2026-12-23T08:0{n}:00.000Z") });
        assert_eq!(
            whole("b"),
            json!({ "etag": "b", "items": [dates(0), dates(1), dates(2)] })
        );
        assert_eq!(whole("c"), json!({ "etag": "c" }));
        assert!(feeds_of(&dir.join("none"), |_| Keep::Plain).is_empty());
        std::fs::write(&path, "{\"__xfeeder\":{").unwrap();
        assert!(feeds_of(&path, |_| Keep::Plain).is_empty());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_record_says_what_changed() {
        let dir = temp_dir("put");
        let store = FeedStore::open(&dir.join("cache.feeds.json"), Keep::Packed).unwrap();
        let put = |items: &[Value], etag: &str| {
            store.put("a", items, |state| {
                state.insert("etag".into(), json!(etag));
            })
        };
        assert_eq!(put(&items(30), "1"), (true, true));
        assert_eq!(put(&items(30), "1"), (false, false));
        assert_eq!(put(&items(30), "2"), (false, true));
        assert_eq!(put(&items(29), "2"), (true, false));
        assert_eq!(put(&[], "2"), (true, false));
        // A new feed without entries has nothing worth writing at once.
        assert_eq!(store.put("b", &[], |_| ()), (false, false));
        assert!(store.with(|feeds| feeds["b"].clone().whole()) == json!({ "items": [] }));
        // A record of an older version is taken over once.
        assert!(store.adopt("c".into(), json!({ "etag": "c", "items": items(9) })));
        assert!(!store.adopt("c".into(), json!({ "items": [] })));
        assert!(!store.adopt("d".into(), json!("odd")));
        assert_eq!(store.entries("c"), items(9));
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The worker goes on while the file is written: each record is taken
    /// whole, and none is lost or written twice.
    #[test]
    fn a_file_written_while_feeds_change_is_whole() {
        let dir = temp_dir("while");
        let path = dir.join("cache.feeds.json");
        let store = FeedStore::open(&path, Keep::Packed).unwrap();
        let put = |url: &str, n: usize| {
            store.put(url, &items(n), |state| {
                state.insert("etag".into(), json!(n));
            });
        };
        for n in 0..60 {
            put(&format!("feed {n:02}"), 1 + n % 7);
        }
        let stop = std::sync::atomic::AtomicBool::new(false);
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    n += 1;
                    put(&format!("feed {:02}", n % 60), 1 + n % 9);
                    put(&format!("new {}", n % 50), 1 + n % 5);
                    let gone = format!("new {}", (n + 25) % 50);
                    store.with(|feeds| feeds.remove(&gone));
                }
            });
            for _ in 0..20 {
                store.save_blocking().unwrap();
                let read = json_of(&path);
                let feeds = read[META_KEY]["feedSnapshots"].as_object().unwrap();
                let old = feeds.keys().filter(|url| url.starts_with("feed ")).count();
                assert_eq!(old, 60);
                for (url, feed) in feeds {
                    let count = feed["items"].as_array().unwrap().len();
                    assert_eq!(feed["etag"], json!(count), "{url}");
                }
            }
            stop.store(true, Ordering::Relaxed);
        });
        std::fs::remove_dir_all(&dir).ok();
    }
}
