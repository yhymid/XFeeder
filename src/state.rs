//! Durable state. `cache.json` holds delivery identities per channel and
//! target bucket; `cache.feeds.json` holds conditional-request validators,
//! replay snapshots and per-feed health. Both are compatible with XFeeder
//! 2.x/3.0 files. A store that cannot be read or written safely is latched
//! "unsafe" and all further delivery stops (no silent resets → no duplicates).

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::Deserialize as _;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::feed_store::{Feed, FeedStore, Keep};
use crate::js::Obj;

pub const META_KEY: &str = "__xfeeder";

#[derive(Debug, Clone)]
pub struct UnsafeState(pub String);

impl std::fmt::Display for UnsafeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for UnsafeState {}

pub struct JsonStore {
    path: PathBuf,
    data: Mutex<Obj>,
    blocked: Mutex<Option<String>>,
    /// Serializes writers; each takes its snapshot while holding it, so an
    /// older snapshot never overwrites a newer one.
    write_lock: tokio::sync::Mutex<u64>,
    /// The delivery store keeps its history buckets packed (`pack`) and
    /// writes them back as the arrays they stand for (`history_json`).
    packed: std::sync::atomic::AtomicBool,
}

fn sync_dir(dir: &Path) -> std::io::Result<()> {
    match std::fs::File::open(dir).and_then(|f| f.sync_all()) {
        Ok(()) => Ok(()),
        Err(e)
            if matches!(
                e.raw_os_error(),
                Some(libc::EINVAL | libc::ENOTSUP | libc::EISDIR | libc::EBADF | libc::EPERM)
            ) =>
        {
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Copies a state file that cannot be parsed to `<path>.corrupt-<sha256>`.
/// Named after its content, so restarts never multiply copies; the original
/// is left alone.
pub fn put_aside(path: &Path, content: &[u8]) -> Result<PathBuf, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let copy = PathBuf::from(format!(
        "{}.corrupt-{}",
        path.display(),
        hex::encode(Sha256::digest(content))
    ));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&copy)
        .and_then(|mut file| file.write_all(content));
    match written {
        Ok(()) => Ok(copy),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            if std::fs::read(&copy).ok().as_deref() != Some(content) {
                return Err("quarantine collision, original retained".into());
            }
            Ok(copy)
        }
        Err(e) => Err(format!("quarantine could not be preserved ({e})")),
    }
}

/// Atomic replace: exclusive temp file (0600), fsync, rename, fsync dir.
pub fn write_atomic(path: &Path, content: &[u8], mode: u32) -> std::io::Result<()> {
    replace(path, mode, true, |file| file.write_all(content))
}

/// [`write_atomic`] for a file that `fill` writes itself. Without `lasting` a
/// reader still finds the old file or the new one, but nobody waits for the
/// disk: for what is worth nothing after a crash.
pub fn replace(
    path: &Path,
    mode: u32,
    lasting: bool,
    fill: impl FnOnce(&mut std::fs::File) -> std::io::Result<()>,
) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("state");
    let temp = dir.join(format!(
        "{name}.{}.{}.tmp",
        std::process::id(),
        hex::encode(rand::random::<[u8; 6]>())
    ));
    let result = (|| {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&temp)?;
        fill(&mut file)?;
        if lasting {
            file.sync_all()?;
        }
        drop(file);
        std::fs::rename(&temp, path)?;
        if lasting { sync_dir(dir) } else { Ok(()) }
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

impl JsonStore {
    #[cfg(test)]
    fn open(path: &Path) -> Result<Self, UnsafeState> {
        Self::open_history(path, false)
    }

    /// `cache.json`. `packed`: the history buckets are packed while the file
    /// is parsed (`PackedRoot`), so the whole history never exists as
    /// `Value`s.
    fn open_history(path: &Path, packed: bool) -> Result<Self, UnsafeState> {
        Ok(Self {
            path: path.to_path_buf(),
            data: Mutex::new(Self::load(path, packed)?),
            blocked: Mutex::new(None),
            write_lock: tokio::sync::Mutex::new(0),
            packed: std::sync::atomic::AtomicBool::new(packed),
        })
    }

    fn load(path: &Path, packed: bool) -> Result<Obj, UnsafeState> {
        let display = path.display();
        let original = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                let dir = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let prefix = format!(
                    "{}.corrupt-",
                    path.file_name().and_then(|n| n.to_str()).unwrap_or("")
                );
                let quarantined = std::fs::read_dir(dir)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|entry| entry.file_name().to_string_lossy().starts_with(&prefix));
                if quarantined {
                    return Err(UnsafeState(format!(
                        "Missing {display} with quarantined state present; restore a verified cache before restarting."
                    )));
                }
                return Ok(Obj::new());
            }
            Err(error) => {
                return Err(UnsafeState(format!(
                    "Cannot read {display}; refusing to start or overwrite delivery state: {error}"
                )));
            }
        };
        let parsed = if packed {
            use serde::de::DeserializeSeed;
            let mut reader = serde_json::Deserializer::from_slice(&original);
            PackedRoot
                .deserialize(&mut reader)
                .and_then(|map| reader.end().map(|()| map))
                .ok()
        } else {
            match serde_json::from_slice::<Value>(&original) {
                Ok(Value::Object(map)) => Some(map),
                _ => None,
            }
        };
        match parsed {
            Some(map) => Ok(map),
            None => Err(UnsafeState(match put_aside(path, &original) {
                Ok(copy) => format!(
                    "Invalid {display}; original retained and quarantined at {}. Restore a verified cache before restarting; delivery is blocked to prevent duplicates.",
                    copy.display()
                ),
                Err(error) => format!("Invalid {display}; {error}. Startup blocked."),
            })),
        }
    }

    /// Whether history buckets are packed (`StateStore::pack_history`).
    pub fn packs(&self) -> bool {
        self.packed.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn check(&self) -> Result<(), UnsafeState> {
        match self.blocked.lock().expect("lock").as_ref() {
            Some(message) => Err(UnsafeState(message.clone())),
            None => Ok(()),
        }
    }

    pub fn with<R>(&self, f: impl FnOnce(&mut Obj) -> R) -> Result<R, UnsafeState> {
        self.check()?;
        Ok(f(&mut self.data.lock().expect("lock")))
    }

    pub fn read<R>(&self, f: impl FnOnce(&Obj) -> R) -> R {
        f(&self.data.lock().expect("lock"))
    }

    fn snapshot(&self) -> Vec<u8> {
        let data = self.data.lock().expect("lock");
        if self.packs() {
            history_json(&data)
        } else {
            serde_json::to_vec_pretty(&*data).unwrap_or_default()
        }
    }

    fn block(&self, message: String) -> UnsafeState {
        crate::error!("Cache", "{message}");
        *self.blocked.lock().expect("lock") = Some(message.clone());
        UnsafeState(message)
    }

    /// Write in order; a failure latches the store as unsafe. The snapshot is
    /// taken once this writer holds the write lock: taken before, a writer
    /// that waited (or was descheduled between the two) wrote state older
    /// than the write before it, so a send could vanish from disk.
    pub async fn save(&self) -> Result<(), UnsafeState> {
        self.check()?;
        let mut guard = self.write_lock.lock().await;
        *guard += 1;
        self.check()?;
        let snapshot = self.snapshot();
        let path = self.path.clone();
        let result =
            tokio::task::spawn_blocking(move || write_atomic(&path, &snapshot, 0o600)).await;
        match result {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => Err(self.block(format!("Cannot persist {}; delivery state is now unsafe. Refusing further operation. ({e})", self.path.display()))),
            Err(e) => Err(self.block(format!("Cannot persist {}: {e}", self.path.display()))),
        }
    }

    pub fn save_blocking(&self) -> Result<(), UnsafeState> {
        self.check()?;
        let snapshot = self.snapshot();
        write_atomic(&self.path, &snapshot, 0o600).map_err(|e| {
            self.block(format!(
                "Cannot persist {}; delivery state is now unsafe. ({e})",
                self.path.display()
            ))
        })
    }
}

/// Delivery history buckets (the arrays of ids under each channel of
/// `cache.json`) can be kept in memory as one string each: a NUL, then every
/// id as its length (`push_len`) and its text. A tree of `Value`s took 2.3
/// times the ids (25.5 MB for the 11.2 MB of a 102-feed history with 2,000
/// ids per feed, massif 18.12). They are written back as the same arrays
/// (`history_json`).
const PACK: char = '\0';

/// A length in base 32, low digits first, as ASCII: `@`..`_` for a digit with
/// more to come, `` ` ``..DEL for the last one (2 bytes for an id of 32 to
/// 1,023 bytes). Never a NUL, and read without searching the ids.
fn push_len(out: &mut String, mut len: usize) {
    loop {
        let digit = (len & 31) as u8;
        len >>= 5;
        if len == 0 {
            out.push(char::from(0x60 + digit));
            return;
        }
        out.push(char::from(0x40 + digit));
    }
}

/// A history bucket packed, when it is a non-empty list of strings; anything
/// else is returned as it is.
pub fn pack(value: Value) -> Value {
    match packed_copy(&value) {
        Some(packed) => packed,
        None => value,
    }
}

/// `pack` without taking the value: `None` when it would stay as it is.
pub fn packed_copy(value: &Value) -> Option<Value> {
    let ids = value.as_array().filter(|ids| !ids.is_empty())?;
    let mut size = 1;
    for id in ids {
        size += id.as_str()?.len() + 2;
    }
    let mut packed = String::with_capacity(size);
    packed.push(PACK);
    for id in ids {
        let id = id.as_str().unwrap_or_default();
        push_len(&mut packed, id.len());
        packed.push_str(id);
    }
    Some(Value::String(packed))
}

/// The ids of a packed bucket (`None` for any other value).
pub fn packed_ids(value: &Value) -> Option<PackedIds<'_>> {
    match value {
        Value::String(text) if text.starts_with(PACK) => Some(PackedIds(&text[PACK.len_utf8()..])),
        _ => None,
    }
}

/// The ids of a packed bucket, in order.
pub struct PackedIds<'a>(&'a str);

impl<'a> Iterator for PackedIds<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        let bytes = self.0.as_bytes();
        let (mut len, mut shift, mut at) = (0usize, 0u32, 0);
        loop {
            let byte = *bytes.get(at)?;
            at += 1;
            match byte {
                0x40..=0x5F if shift < 40 => {
                    len |= usize::from(byte - 0x40) << shift;
                    shift += 5;
                }
                0x60..=0x7F => {
                    len |= usize::from(byte - 0x60) << shift;
                    break;
                }
                _ => return None,
            }
        }
        let id = self.0.get(at..at.checked_add(len)?)?;
        self.0 = &self.0[at + len..];
        Some(id)
    }
}

/// A history bucket as the array it stands for (a copy).
pub fn unpacked(value: &Value) -> Value {
    match packed_ids(value) {
        Some(ids) => Value::Array(ids.map(|id| Value::String(id.to_string())).collect()),
        None => value.clone(),
    }
}

/// Appends `value` as compact JSON.
fn json_into(out: &mut Vec<u8>, value: &impl serde::Serialize) {
    // Cannot fail: a `Vec` takes every byte and all keys are strings.
    let _ = serde_json::to_writer(out, value);
}

/// `cache.json`, byte for byte what `serde_json::to_vec_pretty` writes, with
/// each channel's packed buckets as the arrays of strings they stand for. It
/// is written after every send and is nearly all ids, so an id with nothing
/// to escape is copied whole.
fn history_json(root: &Obj) -> Vec<u8> {
    const LINE: [&[u8]; 4] = [b"\n", b"\n  ", b"\n    ", b"\n      "];
    fn list(out: &mut Vec<u8>, ids: PackedIds<'_>) {
        let start = out.len();
        for id in ids {
            out.push(if out.len() == start { b'[' } else { b',' });
            out.extend_from_slice(LINE[3]);
            // What serde_json escapes. No early exit, so it is vectorised.
            let escape = |b: u8| (b < b' ') | (b == b'"') | (b == b'\\');
            if id.bytes().fold(false, |found, b| found | escape(b)) {
                json_into(out, &id);
            } else {
                out.push(b'"');
                out.extend_from_slice(id.as_bytes());
                out.push(b'"');
            }
        }
        if out.len() == start {
            out.push(b'[');
        } else {
            out.extend_from_slice(LINE[2]);
        }
        out.push(b']');
    }
    fn object(out: &mut Vec<u8>, map: &Obj, depth: usize) {
        out.push(b'{');
        for (at, (key, value)) in map.iter().enumerate() {
            if at > 0 {
                out.push(b',');
            }
            out.extend_from_slice(LINE[depth + 1]);
            json_into(out, key);
            out.extend_from_slice(b": ");
            if let (0, Value::Object(channel)) = (depth, value)
                && key != META_KEY
            {
                object(out, channel, 1);
            } else if let (1, Some(ids)) = (depth, packed_ids(value)) {
                list(out, ids);
            } else {
                // A line break inside a string is escaped: every one here is
                // layout, and moves in with the value.
                let text = serde_json::to_vec_pretty(value).unwrap_or_default();
                for (at, line) in text.split(|&b| b == b'\n').enumerate() {
                    if at > 0 {
                        out.extend_from_slice(LINE[depth + 1]);
                    }
                    out.extend_from_slice(line);
                }
            }
        }
        if !map.is_empty() {
            out.extend_from_slice(LINE[depth]);
        }
        out.push(b'}');
    }
    let mut out = Vec::with_capacity(room(root) / 4 * 5);
    object(&mut out, root, 0);
    out
}

/// About how long the JSON of a store gets: its long texts, and something
/// for the rest. A buffer of that size need not grow by copying itself.
fn room(map: &Obj) -> usize {
    let size = |value: &Value| match value {
        Value::Object(inner) => room(inner),
        Value::String(text) => text.len(),
        _ => 0,
    };
    map.iter()
        .map(|(key, value)| key.len() + size(value) + 64)
        .sum()
}

/// `cache.json` read with each history bucket packed as it is parsed (what
/// `StateStore::pack_history` does after a plain parse): the channels'
/// arrays of strings become packed strings without a `Value` per id, so the
/// start needs the file and the packed history, not the file and a tree 2.3
/// times the ids. Everything else (`__xfeeder`, a channel that is not an
/// object, a list holding anything but strings) is read as it is.
struct PackedRoot;

/// What a value in a channel becomes: a packed bucket for a non-empty list of
/// strings, otherwise the value itself.
struct BucketSeed;

/// A channel: an object of buckets, or any other value as it is.
struct ChannelSeed;

/// How `ValueVisitor` reads a value (serde_json's own visitor is private):
/// `Bucket` packs a list of strings, `Channel` reads an object's values as
/// buckets; anything else inside is a plain `Value`.
enum Shape {
    Bucket,
    Channel,
}

struct ValueVisitor(Shape);

impl<'de> serde::de::Visitor<'de> for ValueVisitor {
    type Value = Value;

    fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_bool<E>(self, v: bool) -> Result<Value, E> {
        Ok(Value::Bool(v))
    }
    fn visit_i64<E>(self, v: i64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_u64<E>(self, v: u64) -> Result<Value, E> {
        Ok(Value::from(v))
    }
    fn visit_f64<E>(self, v: f64) -> Result<Value, E> {
        Ok(serde_json::Number::from_f64(v).map_or(Value::Null, Value::Number))
    }
    fn visit_str<E>(self, v: &str) -> Result<Value, E> {
        Ok(Value::String(v.to_string()))
    }
    fn visit_string<E>(self, v: String) -> Result<Value, E> {
        Ok(Value::String(v))
    }
    fn visit_unit<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_none<E>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        if !matches!(self.0, Shape::Bucket) {
            let mut items = Vec::new();
            while let Some(item) = seq.next_element::<Value>()? {
                items.push(item);
            }
            return Ok(Value::Array(items));
        }
        // Strings go straight into the packed text; the first other value
        // turns the list back into plain values.
        let mut packed = String::from(PACK);
        let mut count = 0usize;
        loop {
            match seq.next_element::<Value>()? {
                None if count == 0 => return Ok(Value::Array(Vec::new())),
                None => return Ok(Value::String(packed)),
                Some(Value::String(id)) => {
                    push_len(&mut packed, id.len());
                    packed.push_str(&id);
                    count += 1;
                }
                Some(other) => {
                    let mut items: Vec<Value> = packed_ids(&Value::String(packed))
                        .into_iter()
                        .flatten()
                        .map(|id| Value::String(id.to_string()))
                        .collect();
                    items.push(other);
                    while let Some(item) = seq.next_element::<Value>()? {
                        items.push(item);
                    }
                    return Ok(Value::Array(items));
                }
            }
        }
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let mut out = Obj::new();
        while let Some(key) = map.next_key::<String>()? {
            let value = match self.0 {
                Shape::Channel => map.next_value_seed(BucketSeed)?,
                _ => map.next_value::<Value>()?,
            };
            out.insert(key, value);
        }
        Ok(Value::Object(out))
    }
}

impl<'de> serde::de::DeserializeSeed<'de> for BucketSeed {
    type Value = Value;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(ValueVisitor(Shape::Bucket))
    }
}

impl<'de> serde::de::DeserializeSeed<'de> for ChannelSeed {
    type Value = Value;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(ValueVisitor(Shape::Channel))
    }
}

impl<'de> serde::de::DeserializeSeed<'de> for PackedRoot {
    type Value = Obj;
    fn deserialize<D: serde::Deserializer<'de>>(self, d: D) -> Result<Obj, D::Error> {
        struct Root;
        impl<'de> serde::de::Visitor<'de> for Root {
            type Value = Obj;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("the cache object")
            }
            fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Obj, A::Error> {
                let mut out = Obj::new();
                while let Some(key) = map.next_key::<String>()? {
                    let value = if key == META_KEY {
                        map.next_value::<Value>()?
                    } else {
                        map.next_value_seed(ChannelSeed)?
                    };
                    out.insert(key, value);
                }
                Ok(out)
            }
        }
        d.deserialize_map(Root)
    }
}

/// The build a saved body key belongs to: version and commit (`None` for a
/// build without a known commit, whose keys are neither saved nor read).
fn body_key_build() -> Option<String> {
    let commit = env!("XFEEDER_GIT_COMMIT");
    (commit != "unknown").then(|| format!("{}+{commit}", env!("CARGO_PKG_VERSION")))
}

/// In the state of a feed: [`StateStore::newest_entry`].
const NEWEST: &str = "newestAt";

pub fn feed_state_path(cache_path: &Path) -> PathBuf {
    let stem = cache_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("cache");
    cache_path.with_file_name(format!("{stem}.feeds.json"))
}

pub struct StateStore {
    pub delivery: JsonStore,
    feeds: FeedStore,
    pub persist: bool,
    /// What changed since the feed store was written (by [`Changed`]).
    feeds_changed: [AtomicBool; Changed::KINDS],
    feeds_saved: Mutex<Instant>,
    /// Per feed, the key of the 200 body its snapshot was parsed from
    /// (`feed::body_key`), also kept in the snapshot for the same build
    /// (`load_body_keys`).
    body_keys: Mutex<std::collections::HashMap<String, BodyKey>>,
}

/// See `feed::body_key`.
pub type BodyKey = u64;

/// The feed a web page led to, saved in the page's snapshot (`feed`): the
/// saved entries are that feed's, and so is their history.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct FoundFeed {
    /// Its address; empty when the page was searched in vain.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub url: String,
    /// When the page was read for it (ms). 0: at every check
    /// (`Settings.FindFeeds: false`), or never (the page's address tells the
    /// feed, as YouTube's do); its validators are then the snapshot's own.
    #[serde(skip_serializing_if = "is_zero")]
    pub at: u64,
    /// Found by searching the page, not named in its head.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub searched: bool,
    /// When the page was last searched (ms), also in vain.
    #[serde(skip_serializing_if = "is_zero")]
    pub search_at: u64,
    /// The feed the page led to before this one, whose history goes on under
    /// the new address (`App::follow_feed`). Kept by the store: whoever
    /// finds a feed need not know the last one.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub former: String,
    /// The feed's validators. They are not kept where the page's are: an
    /// older XFeeder would send them to the page.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub etag: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub last_modified: String,
}

impl FoundFeed {
    /// This feed, found after what the store has of the page (`old`).
    fn after(&self, old: Option<&Value>) -> Self {
        let old = old
            .and_then(|old| Self::deserialize(old).ok())
            .unwrap_or_default();
        Self {
            former: if old.url.is_empty() || old.url == self.url {
                old.former
            } else {
                old.url
            },
            ..self.clone()
        }
    }
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// What changed in the feed store, by how soon it is written for it. The file
/// is rewritten whole: 6 MB a minute with 100 feeds that seldom change at the
/// same time. Losing the last minutes in a crash costs downloads and parses,
/// never delivery history (`cache.json` is written after every send).
#[derive(Clone, Copy)]
enum Changed {
    /// Something was done in the dashboard, which shows what the file says.
    Asked,
    /// A feed's health: the dashboard lists the feeds with problems.
    Health,
    Entries,
    /// Only what an answer is recognised by: Steam dates its feeds anew at
    /// every request.
    Validators,
}

impl Changed {
    const KINDS: usize = 4;
    const ALL: [Self; Self::KINDS] = [Self::Asked, Self::Health, Self::Entries, Self::Validators];

    /// How long after the last write, for a file of `size` bytes: a minute,
    /// and one more for each megabyte. `minutes`: `Settings.FeedsSaveMinutes`.
    fn waits(self, size: u64, minutes: Option<u64>) -> Duration {
        let by_size = |most: u64| minutes.unwrap_or((size / 1_000_000).clamp(1, most));
        Duration::from_secs(
            60 * match self {
                Self::Asked => 0,
                Self::Health => by_size(3),
                Self::Entries => by_size(15),
                Self::Validators => minutes.unwrap_or(15).max(15),
            },
        )
    }
}

/// How long the state of a feed is kept that is in no channel any more, and
/// the field that says since when it is in none.
const UNUSED_MS: u64 = 30 * 24 * 60 * 60 * 1000;
const UNUSED_SINCE: &str = "unusedSince";

fn left_lately(state: &Value, now: u64) -> bool {
    const DAY_MS: u64 = 24 * 60 * 60 * 1000;
    let since = state[UNUSED_SINCE].as_u64();
    since.is_some_and(|since| now.saturating_sub(since) < DAY_MS)
}

/// Whether two addresses differ at most in `http`, `www.` and the last slash,
/// or in the language of a feed of Steam: `?l=polish` has the same entries.
fn same_address(a: &str, b: &str) -> bool {
    let plain = |address: &str| {
        let mut url = url::Url::parse(address).ok()?;
        let host = url.host_str()?.trim_start_matches("www.").to_string();
        let path = url.path().trim_end_matches('/').to_string();
        url.set_path(&path);
        let steam = host == "store.steampowered.com";
        let query = url.query().map(|query| {
            let parts = query.split('&');
            let parts = parts.filter(|part| !(steam && part.starts_with("l=")));
            parts.collect::<Vec<_>>().join("&")
        });
        Some((
            host,
            url.port(),
            url.path().to_string(),
            query.filter(|query| !steam || !query.is_empty()),
            url.fragment().map(str::to_string),
        ))
    };
    a == b || plain(a).is_some_and(|a| Some(a) == plain(b))
}

/// `Settings.FeedsSaveMinutes` (1 to 60): the feed store is written that often
/// at most, whatever its size. Not set: by its size.
pub fn feeds_save_minutes(root: &Value) -> Option<u64> {
    crate::js::get(crate::js::get(root, "Settings"), "FeedsSaveMinutes")
        .as_u64()
        .filter(|minutes| (1..=60).contains(minutes))
}

impl StateStore {
    pub fn open(cache_path: &Path, persist: bool) -> Result<Self, UnsafeState> {
        Self::open_with(cache_path, persist, false, Keep::Plain)
    }

    /// `packed`: `cache.json`'s history is packed while it is read, as
    /// `pack_history` would pack it after a plain read
    /// (`Settings.PackedLoad`, with `Settings.CompactHistory`). `entries`:
    /// how the feeds' saved entries are kept in memory.
    pub fn open_with(
        cache_path: &Path,
        persist: bool,
        packed: bool,
        entries: Keep,
    ) -> Result<Self, UnsafeState> {
        let feeds_path = feed_state_path(cache_path);
        if crate::config::absolute(cache_path) == crate::config::absolute(&feeds_path) {
            return Err(UnsafeState(
                "Feed state must not share the delivery cache path".into(),
            ));
        }
        let store = Self {
            delivery: JsonStore::open_history(cache_path, packed)?,
            feeds: FeedStore::open(&feeds_path, entries)?,
            persist,
            feeds_changed: Default::default(),
            feeds_saved: Mutex::new(Instant::now()),
            body_keys: Mutex::new(std::collections::HashMap::new()),
        };
        store.migrate_legacy_snapshots()?;
        store.load_body_keys();
        if persist {
            let channels = store
                .delivery
                .read(|m| m.keys().filter(|k| *k != META_KEY).count());
            crate::info!("Cache", "Loaded ({channels} channels)");
        }
        Ok(store)
    }

    /// 2.x kept feed snapshots inside cache.json; move them to the feed store
    /// (written first, so an interrupted migration never loses them).
    fn migrate_legacy_snapshots(&self) -> Result<(), UnsafeState> {
        let legacy = self.delivery.read(|m| {
            m.get(META_KEY)
                .and_then(|meta| meta.get("feedSnapshots"))
                .and_then(Value::as_object)
                .cloned()
        });
        let Some(legacy) = legacy else { return Ok(()) };
        let mut added = false;
        for (url, snapshot) in legacy {
            added |= self.feeds.adopt(url, snapshot);
        }
        if added && self.persist {
            self.feeds.save_blocking()?;
        }
        self.delivery.with(|map| {
            if let Some(Value::Object(meta)) = map.get_mut(META_KEY) {
                meta.remove("feedSnapshots");
                if meta.is_empty() {
                    map.remove(META_KEY);
                }
            }
        })?;
        if self.persist {
            self.delivery.save_blocking()?;
        }
        Ok(())
    }

    /// Keep the delivery history packed from now on (`pack`); off by
    /// `Settings.CompactHistory: false`.
    pub fn pack_history(&self) -> Result<(), UnsafeState> {
        self.delivery.with(|root| {
            for (key, channel) in root.iter_mut() {
                if key == META_KEY {
                    continue;
                }
                if let Value::Object(buckets) = channel {
                    for bucket in buckets.values_mut() {
                        *bucket = pack(std::mem::take(bucket));
                    }
                }
            }
        })?;
        self.delivery
            .packed
            .store(true, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    pub fn usable(&self) -> bool {
        self.delivery.check().is_ok()
    }

    /// A feed's saved state without its entries (`Null`: none).
    pub fn feed_state(&self, url: &str) -> Value {
        self.with_feed_state(url, Value::clone)
    }

    /// Reads the feed's saved state without copying it.
    pub fn with_feed_state<R>(&self, url: &str, read: impl FnOnce(&Value) -> R) -> R {
        let none = Value::Null;
        self.feeds
            .with(|feeds| read(feeds.get(url).map_or(&none, |feed| &feed.state)))
    }

    /// Replaces the feed's saved state; its entries stay.
    pub fn set_feed_state(&self, url: &str, state: Value) {
        self.feeds
            .with(|feeds| feeds.entry(url.to_string()).or_default().state = state);
        self.feeds_changed(Changed::Health);
    }

    fn feeds_changed(&self, what: Changed) {
        self.feeds_changed[what as usize].store(true, Ordering::SeqCst);
    }

    /// Writes the feed store at the next chance, if anything changed: somebody
    /// is looking.
    pub fn save_feeds_soon(&self) {
        if self
            .feeds_changed
            .iter()
            .any(|changed| changed.load(Ordering::SeqCst))
        {
            self.feeds_changed(Changed::Asked);
        }
    }

    /// Writes the feed store when it changed and the last write is long enough
    /// ago ([`Changed::waits`]; `minutes`: `Settings.FeedsSaveMinutes`).
    /// Called every few seconds by the worker; `flush` writes it at the end.
    pub async fn save_feeds_if_due(&self, minutes: Option<u64>) -> Result<(), UnsafeState> {
        let first = Changed::ALL
            .into_iter()
            .find(|what| self.feeds_changed[*what as usize].load(Ordering::SeqCst));
        let Some(first) = first.filter(|_| self.persist) else {
            return Ok(());
        };
        let wait = first.waits(self.feeds.size(), minutes);
        if self.feeds_saved.lock().expect("lock").elapsed() < wait {
            return Ok(());
        }
        // What changes from here on is for the next write, even if this one
        // still takes it in.
        for changed in &self.feeds_changed {
            changed.store(false, Ordering::SeqCst);
        }
        *self.feeds_saved.lock().expect("lock") = Instant::now();
        let result = self.feeds.save().await;
        if result.is_err() {
            self.feeds_changed(Changed::Health);
        }
        result
    }

    pub fn validator(&self, url: &str) -> Option<(String, String)> {
        self.with_feed_state(url, |state| {
            state.is_object().then(|| {
                (
                    crate::js::to_string_or_empty(&state["etag"]),
                    crate::js::to_string_or_empty(&state["lastModified"]),
                )
            })
        })
    }

    /// Whether the saved validators are of an answer in `language`
    /// (`words::steam_news`; none for nearly all feeds).
    pub fn is_asked_in(&self, url: &str, language: Option<&str>) -> bool {
        self.with_feed_state(url, |state| state["askedIn"].as_str() == language)
    }

    /// Remembers the language of the last answer.
    pub fn set_asked_in(&self, url: &str, language: Option<&str>) {
        self.feeds.with(|feeds| {
            let Some(state) = feeds.get_mut(url).map(Feed::fields) else {
                return;
            };
            match language {
                Some(language) => state.insert("askedIn".into(), json!(language)),
                None => state.remove("askedIn"),
            };
        });
        self.feeds_changed(Changed::Validators);
    }

    /// Keeps that a source answers which has no entries now (nobody is live, no
    /// warning is in force, a studio has nothing new), and of a calendar its
    /// name and next event: for the dashboard, which said "not looked at yet"
    /// for ever.
    pub fn note_answer(&self, url: &str, calendar: Option<Value>) {
        let changed = self.feeds.with(|feeds| {
            let feed = feeds.entry(url.to_string()).or_default();
            let first = feed
                .fields()
                .insert("answers".into(), json!(true))
                .is_none();
            let before = match &calendar {
                Some(calendar) => feed.fields().insert("calendar".into(), calendar.clone()),
                None => feed.fields().remove("calendar"),
            };
            first || before != calendar
        });
        if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    pub fn feed_items(&self, url: &str) -> Vec<Value> {
        self.feeds.entries(url)
    }

    pub fn has_feed_items(&self, url: &str) -> bool {
        self.feeds.has_entries(url)
    }

    /// The feed that the saved entries of the page `url` came from.
    pub fn found_feed(&self, url: &str) -> Option<FoundFeed> {
        self.feed_search(url).filter(|found| !found.url.is_empty())
    }

    /// What is known of the feed of the page `url`, also that it has none.
    pub fn feed_search(&self, url: &str) -> Option<FoundFeed> {
        self.with_feed_state(url, |state| FoundFeed::deserialize(&state["feed"]).ok())
    }

    /// Keeps what the page `url` led to. The entries saved from another feed
    /// go: they must never be replayed as this one's, whose history does not
    /// know them.
    pub fn set_found_feed(&self, url: &str, found: &FoundFeed) {
        let (changed, another) = self.feeds.with(|feeds| {
            let feed = feeds.entry(url.to_string()).or_default();
            let fields = feed.fields();
            let new = json!(found.after(fields.get("feed")));
            let old = fields.insert("feed".into(), new.clone());
            let another = old
                .as_ref()
                .and_then(|old| old["url"].as_str())
                .unwrap_or("")
                != found.url;
            if another {
                for field in ["etag", "lastModified", "bodyKey", "bodyKeyBuild"] {
                    fields.remove(field);
                }
                feed.clear();
            }
            (old != Some(new), another)
        });
        if another {
            self.body_keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .remove(url);
        }
        if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    /// Remembers where a feed's address leads for good (`None`: nowhere else).
    pub fn set_moved(&self, url: &str, to: Option<&str>) {
        const FIELD: &str = "movedTo";
        let changed = self.feeds.with(|feeds| match to {
            Some(to) => {
                let fields = feeds.entry(url.to_string()).or_default().fields();
                let new = json!(to);
                fields.insert(FIELD.into(), new.clone()) != Some(new)
            }
            None => feeds
                .get_mut(url)
                .is_some_and(|feed| feed.fields().remove(FIELD).is_some()),
        });
        if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    /// Whether `old`, a feed that left the config less than a day ago, is the
    /// same as `new` at a corrected address: one of the two leads to the
    /// other for good, or only `http`, `www.` or the last slash differ.
    pub fn is_corrected(&self, old: &str, new: &str, now: u64) -> bool {
        let leads = |from: &str, to: &str| {
            let moved = |state: &Value| state["movedTo"].as_str().map(str::to_string);
            self.with_feed_state(from, moved)
                .is_some_and(|moved| same_address(&moved, to))
        };
        self.with_feed_state(old, |state| left_lately(state, now))
            && (same_address(old, new) || leads(old, new) || leads(new, old))
    }

    /// The feeds that left the config less than a day ago.
    pub fn lately_left(&self, now: u64) -> Vec<String> {
        self.feeds_where(|_, state| left_lately(state, now))
    }

    /// Keeps the entries that wait at `place` (`held.rs`); none: it is empty.
    pub fn hold(&self, place: &str, entries: &[Value]) {
        let changed = if entries.is_empty() {
            self.feeds.with(|feeds| feeds.remove(place).is_some())
        } else {
            self.feeds.put(place, entries, |_| ()).0
        };
        if changed {
            self.feeds_changed(Changed::Entries);
        }
    }

    /// The entries saved from `old` are those of `new`, too.
    pub fn copy_feed_items(&self, old: &str, new: &str) {
        self.feeds.copy_entries(old, new);
        self.feeds_changed(Changed::Entries);
    }

    /// The feeds whose saved state `pick` accepts (address, state).
    pub fn feeds_where(&self, pick: impl Fn(&str, &Value) -> bool) -> Vec<String> {
        self.feeds.with(|feeds| {
            feeds
                .iter()
                .filter(|(url, feed)| pick(url, &feed.state))
                .map(|(url, _)| url.clone())
                .collect()
        })
    }

    /// Forgets the feeds that no channel has had for `UNUSED_MS`: what was
    /// saved of them would only be asked for again. (Their histories stay: a
    /// feed that comes back posts nothing twice.) `used`: the feeds of the
    /// config that is now in use.
    pub fn keep_feeds(&self, used: &std::collections::HashSet<&str>, now: u64) {
        let changed = self.feeds.with(|feeds| {
            let mut changed = false;
            feeds.retain(|url, feed| {
                let fields = feed.fields();
                let since = fields.get(UNUSED_SINCE).and_then(Value::as_u64);
                let keep = match since {
                    _ if used.contains(url.as_str()) => {
                        changed |= fields.remove(UNUSED_SINCE).is_some();
                        return true;
                    }
                    None => {
                        fields.insert(UNUSED_SINCE.into(), json!(now));
                        changed = true;
                        true
                    }
                    Some(since) => now.saturating_sub(since) < UNUSED_MS,
                };
                changed |= !keep;
                keep
            });
            changed
        });
        if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    /// Body keys saved with the snapshots by this build (`body_key_build`)
    /// are trusted again after a restart; another build may parse the same
    /// body differently, so its keys are not.
    fn load_body_keys(&self) {
        let Some(build) = body_key_build() else {
            return;
        };
        let keys: Vec<(String, BodyKey)> = self.feeds.with(|feeds| {
            feeds
                .iter()
                .filter(|(_, feed)| feed.state["bodyKeyBuild"].as_str() == Some(build.as_str()))
                .filter_map(|(url, feed)| {
                    let key = feed.state["bodyKey"].as_str().filter(|k| k.len() == 16)?;
                    Some((url.clone(), BodyKey::from_str_radix(key, 16).ok()?))
                })
                .collect()
        });
        self.body_keys
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .extend(keys);
    }

    /// The key of the body the feed's snapshot was parsed from, when known.
    pub fn saved_body(&self, url: &str) -> Option<BodyKey> {
        self.body_keys
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get(url)
            .copied()
    }

    /// The validators of an answer whose body the snapshot was already parsed
    /// from; its entries stay as they are.
    pub fn set_validators(&self, url: &str, etag: &str, last_modified: &str) {
        let changed = self.feeds.with(|feeds| {
            let Some(snapshot) = feeds.get_mut(url).map(Feed::fields) else {
                return false;
            };
            let mut changed = false;
            // A feed found through its page keeps its own (`FoundFeed`, whose
            // empty fields are left out).
            let through_page = snapshot.get("feed").is_some_and(|feed| feed["at"].is_u64());
            let fields = match snapshot.get_mut("feed") {
                Some(Value::Object(feed)) if through_page => feed,
                _ => snapshot,
            };
            for (name, value) in [("etag", etag), ("lastModified", last_modified)] {
                if fields.get(name).and_then(Value::as_str).unwrap_or("") != value {
                    if through_page && value.is_empty() {
                        fields.remove(name);
                    } else {
                        fields.insert(name.into(), json!(value));
                    }
                    changed = true;
                }
            }
            changed
        });
        if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    /// Store a 200 response snapshot, keeping health metadata.
    /// `body_key`: the key of the body `items` were parsed from (`None`: not
    /// known). It is kept with the snapshot (and in memory, `same_body`) only
    /// when there are items; any other snapshot drops the key it replaces.
    /// `found`: the feed that the page `url` led to, when `items` are its.
    pub fn set_feed_snapshot(
        &self,
        url: &str,
        etag: &str,
        last_modified: &str,
        items: &[Value],
        body_key: Option<BodyKey>,
        found: Option<&FoundFeed>,
    ) {
        let body_key = body_key.filter(|_| !items.is_empty());
        {
            let mut keys = self
                .body_keys
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            match body_key {
                Some(key) => keys.insert(url.to_string(), key),
                None => keys.remove(url),
            };
        }
        let now = chrono::Utc::now().timestamp_millis();
        let newest = crate::adaptive::dates(items);
        let newest = newest.into_iter().filter(|at| *at <= now).max();
        let (other_entries, changed) = self.feeds.put(url, items, |state| {
            // An old version of the feed, which some caches give now and then,
            // does not make it an old feed (`trouble`).
            let before = state.get(NEWEST).and_then(Value::as_i64).unwrap_or(0);
            if let Some(newest) = newest.filter(|newest| *newest > before) {
                state.insert(NEWEST.into(), json!(newest));
            }
            let found = found.map(|found| found.after(state.get("feed")));
            let through_page = found.as_ref().is_some_and(|found| found.at > 0);
            let own = |validator| if through_page { "" } else { validator };
            state.insert("etag".into(), json!(own(etag)));
            state.insert("lastModified".into(), json!(own(last_modified)));
            match found {
                Some(found) if through_page => state.insert(
                    "feed".into(),
                    json!(FoundFeed {
                        etag: etag.to_string(),
                        last_modified: last_modified.to_string(),
                        ..found
                    }),
                ),
                Some(found) => state.insert("feed".into(), json!(found)),
                None => state.remove("feed"),
            };
            state.remove("bodyKey");
            state.remove("bodyKeyBuild");
            if let (Some(key), Some(build)) = (body_key, body_key_build()) {
                state.insert("bodyKey".into(), json!(format!("{key:016x}")));
                state.insert("bodyKeyBuild".into(), json!(build));
            }
        });
        // The same entries under another key or date are kept, but are not
        // worth writing the store for.
        if other_entries {
            self.feeds_changed(Changed::Entries);
        } else if changed {
            self.feeds_changed(Changed::Validators);
        }
    }

    /// When the newest entry was that the feed ever had, in milliseconds.
    pub fn newest_entry(&self, url: &str) -> Option<i64> {
        self.with_feed_state(url, |saved| saved[NEWEST].as_i64())
    }

    pub async fn flush(&self) -> Result<(), UnsafeState> {
        if !self.persist {
            return Ok(());
        }
        self.delivery.save().await?;
        for changed in &self.feeds_changed {
            changed.store(false, Ordering::SeqCst);
        }
        self.feeds.save().await
    }
}

/// Newest-first list capped at `limit` (`pushCache`).
pub fn push_cache(existing: &[Value], ids: &[Value], limit: usize) -> Vec<Value> {
    let mut merged: Vec<Value> = ids.to_vec();
    merged.extend(existing.iter().cloned());
    merged.truncate(limit);
    merged
}

/// Like `push_cache`, but an id in `keep` (the entries the feed lists right
/// now) is never dropped: a feed longer than `limit` would otherwise lose
/// the ids of entries it still lists and send them again. The list can
/// grow past `limit` by as many kept ids as that.
pub fn push_cache_keeping(
    existing: &[Value],
    ids: &[Value],
    limit: usize,
    keep: &std::collections::HashSet<String>,
) -> Vec<Value> {
    let mut merged: Vec<Value> = ids.to_vec();
    merged.extend(existing.iter().cloned());
    let mut excess = merged.len().saturating_sub(limit);
    if excess == 0 {
        return merged;
    }
    let mut out: Vec<Value> = Vec::with_capacity(merged.len());
    for value in merged.into_iter().rev() {
        if excess > 0 && !value.as_str().is_some_and(|id| keep.contains(id)) {
            excess -= 1;
            continue;
        }
        out.push(value);
    }
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("xfeeder-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn addresses_that_are_the_same() {
        for (a, b) in [
            ("http://a.example/feed", "https://a.example/feed"),
            ("https://www.a.example/feed", "https://a.example/feed/"),
            ("https://a.example/", "http://www.a.example"),
            (
                "https://a.example/%7Eme/?x=1",
                "https://a.example/%7Eme?x=1",
            ),
            (
                "https://store.steampowered.com/feeds/news/app/730",
                "https://store.steampowered.com/feeds/news/app/730/?l=polish",
            ),
            (
                "https://store.steampowered.com/app/730/?l=polish&cc=pl#sales",
                "https://store.steampowered.com/app/730/?cc=pl#sales",
            ),
        ] {
            assert!(same_address(a, b) && same_address(b, a), "{a} {b}");
        }
        for (a, b) in [
            ("https://a.example/feed", "https://a.example/feed.xml"),
            ("https://a.example/feed", "https://b.example/feed"),
            ("https://a.example/feed", "https://a.example/feed?tag=x"),
            ("https://a.example/feed", "https://a.example/feed?l=polish"),
            (
                "https://store.steampowered.com/app/730/?cc=us#sales",
                "https://store.steampowered.com/app/730/?cc=pl#sales",
            ),
            ("https://a.example/app/1#sales", "https://a.example/app/1"),
            ("https://a.example:81/feed", "https://a.example/feed"),
            ("rsshub://a/b", "https://a.example/b"),
        ] {
            assert!(!same_address(a, b), "{a} {b}");
        }
    }

    #[test]
    fn buckets_pack_and_unpack() {
        let long = |n: usize| "é".repeat(n / 2) + &"x".repeat(n % 2);
        let ids = json!([
            "https://a/1",
            "",
            "zażółć \"q\" \\ \n\t\u{1F600}",
            "a\u{0}b",
            "guid:7",
            long(31),
            long(32),
            long(1023),
            long(1024),
            long(40_000),
        ]);
        let packed = pack(ids.clone());
        assert!(packed_ids(&packed).is_some());
        assert_eq!(unpacked(&packed), ids);
        assert_eq!(unpacked(&pack(json!([""]))), json!([""]));
        // Lengths: one digit below 32, two below 1,024, never a NUL.
        let len = |n| {
            let mut out = String::new();
            push_len(&mut out, n);
            out
        };
        assert_eq!(
            [len(0), len(31), len(32), len(1023), len(1024)],
            ["`", "\u{7f}", "@a", "_\u{7f}", "@@a"]
        );
        // Not packed: empty, a non-string, not an array.
        for value in [
            json!([]),
            json!(["a", 1]),
            json!(["a", null]),
            json!("x"),
            json!(3),
        ] {
            assert_eq!(pack(value.clone()), value);
            assert_eq!(unpacked(&value), value);
        }
        // A broken packed text stops at the break.
        for broken in ["\u{0}c", "\u{0}ca", "\u{0}!", "\u{0}@"] {
            let value = Value::String(broken.into());
            assert!(packed_ids(&value).is_some());
            assert_eq!(packed_ids(&value).unwrap().count(), 0, "{broken:?}");
        }
        assert_eq!(
            packed_ids(&Value::String("\u{0}aac".into()))
                .unwrap()
                .collect::<Vec<_>>(),
            ["a"]
        );
    }

    #[test]
    fn packed_history_is_written_as_before() {
        let mut ids: Vec<Value> = (0..300)
            .map(|i| json!(format!("https://example.com/post/{i}?a=1&b=\"{i}\"")))
            .collect();
        ids.push(json!("unicode ü 😀 \u{7} tab\t"));
        let root: Obj = serde_json::from_value(json!({
            META_KEY: { "channelKeys": { "channels#0": "channels:abc" }, "list": ["x", "y"] },
            "channels:abc": {
                "https://a/feed::webhook": ids,
                "https://a/feed::telegram": ["t1"],
                "https://b/feed::webhook": [],
                "https://c/feed": ["legacy", 5, null],
                "https://d/feed::webhook": ["a\u{0}b", "c"],
                "nested": { "k": ["v"] },
                "n": 1,
            },
            "channels:empty": {},
            "odd": ["p", "q"],
            "scalar": "s",
        }))
        .unwrap();
        let mut packed = root.clone();
        for (key, channel) in packed.iter_mut() {
            if key == META_KEY {
                continue;
            }
            if let Value::Object(buckets) = channel {
                for bucket in buckets.values_mut() {
                    *bucket = pack(std::mem::take(bucket));
                }
            }
        }
        assert!(packed_ids(&packed["channels:abc"]["https://a/feed::webhook"]).is_some());
        assert_eq!(
            packed["odd"],
            json!(["p", "q"]),
            "only channel buckets are packed"
        );
        assert_eq!(packed[META_KEY]["list"], json!(["x", "y"]));
        assert_eq!(
            history_json(&packed),
            serde_json::to_vec_pretty(&root).unwrap()
        );
        assert_eq!(history_json(&Obj::new()), b"{}");
    }

    #[test]
    fn every_character_is_written_as_serde_json_writes_it() {
        // Each character alone, and at each place of a longer id: the check
        // for something to escape looks at 16 bytes at once.
        let mut ids: Vec<String> = (0..0x180)
            .filter_map(char::from_u32)
            .map(String::from)
            .collect();
        for at in 0..40 {
            for odd in ["\"", "\\", "\n", "\u{1f}", "\u{7f}", "ż", " "] {
                let mut id = "x".repeat(40);
                id.insert_str(at, odd);
                ids.push(id);
            }
        }
        let root = |ids: Value| -> Obj {
            serde_json::from_value(json!({ "channels:a\"b": { "https://a/\\::webhook": ids } }))
                .unwrap()
        };
        assert_eq!(
            String::from_utf8(history_json(&root(pack(json!(ids))))).unwrap(),
            serde_json::to_string_pretty(&root(json!(ids))).unwrap()
        );
    }

    #[test]
    fn a_packed_store_saves_the_same_file() {
        let dir = temp_dir("packed");
        let cache = dir.join("cache.json");
        let root = json!({
            "channels:abc": { "https://a/feed::webhook": ["https://a/2", "https://a/1"], "https://b/feed::webhook": [] },
            META_KEY: { "channelKeys": { "channels#0": "channels:abc" } },
        });
        let original = serde_json::to_vec_pretty(&root).unwrap();
        std::fs::write(&cache, &original).unwrap();
        let store = StateStore::open(&cache, true).unwrap();
        store.pack_history().unwrap();
        assert!(store.delivery.packs());
        store.delivery.save_blocking().unwrap();
        assert_eq!(std::fs::read(&cache).unwrap(), original);
        drop(store);
        let again = StateStore::open(&cache, true).unwrap();
        assert_eq!(Value::Object(again.delivery.read(Obj::clone)), root);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn packing_while_reading_gives_what_packing_after_gives() {
        let dir = temp_dir("packed-load");
        let cache = dir.join("cache.json");
        let mut ids: Vec<Value> = (0..300)
            .map(|i| json!(format!("https://example.com/post/{i}?a=1&b=\"{i}\"")))
            .collect();
        ids.push(json!("unicode ü 😀 \u{7} tab\t"));
        let root = json!({
            META_KEY: { "channelKeys": { "channels#0": "channels:abc" }, "list": ["x", "y"] },
            "channels:abc": {
                "https://a/feed::webhook": ids,
                "https://a/feed::telegram": ["t1"],
                "https://b/feed::webhook": [],
                "https://c/feed": ["legacy", 5, null],
                "https://e/feed": [1, "x"],
                "https://d/feed::webhook": ["a\u{0}b", "c"],
                "nested": { "k": ["v"] },
                "n": 1.5,
                "big": 18446744073709551615u64,
                "neg": -3,
                "t": true,
            },
            "channels:empty": {},
            "odd": ["p", "q"],
            "scalar": "s",
            "none": null,
        });
        let original = serde_json::to_vec_pretty(&root).unwrap();
        std::fs::write(&cache, &original).unwrap();
        let after = StateStore::open(&cache, true).unwrap();
        after.pack_history().unwrap();
        let during = StateStore::open_with(&cache, true, true, Keep::Plain).unwrap();
        assert!(during.delivery.packs());
        assert_eq!(
            during.delivery.read(Obj::clone),
            after.delivery.read(Obj::clone)
        );
        assert!(
            packed_ids(
                &during
                    .delivery
                    .read(|m| m["channels:abc"]["https://a/feed::webhook"].clone())
            )
            .is_some()
        );
        during.delivery.save_blocking().unwrap();
        assert_eq!(std::fs::read(&cache).unwrap(), original);
        drop((after, during));
        // A broken file is still refused and kept aside, never read as empty.
        std::fs::write(&cache, b"{\"channels:abc\": {\"x\": [\"a\",").unwrap();
        assert!(StateStore::open_with(&cache, true, true, Keep::Plain).is_err());
        std::fs::write(&cache, b"[1, 2]").unwrap();
        assert!(StateStore::open_with(&cache, true, true, Keep::Plain).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn history_never_drops_what_the_feed_still_lists() {
        let ids: Vec<Value> = (0..5).map(|i| Value::String(format!("e{i}"))).collect();
        let keep: std::collections::HashSet<String> =
            ["e3", "e4"].iter().map(|s| s.to_string()).collect();
        let out = push_cache_keeping(&ids, &[Value::String("new".into())], 3, &keep);
        let out: Vec<&str> = out.iter().filter_map(Value::as_str).collect();
        assert_eq!(out, ["new", "e3", "e4"]);
    }

    #[test]
    fn corrupt_cache_is_quarantined_and_blocks() {
        let dir = temp_dir("corrupt");
        let cache = dir.join("cache.json");
        std::fs::write(&cache, b"{broken").unwrap();
        assert!(StateStore::open(&cache, true).is_err());
        assert_eq!(std::fs::read(&cache).unwrap(), b"{broken");
        let quarantined = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".corrupt-"))
            .count();
        assert_eq!(quarantined, 1);
        // A second start does not create another copy and stays blocked.
        assert!(StateStore::open(&cache, true).is_err());
        std::fs::remove_file(&cache).unwrap();
        assert!(
            StateStore::open(&cache, true).is_err(),
            "missing cache with quarantine present must block"
        );
    }

    /// A save that had to wait for an earlier write writes the state it finds
    /// once it may write, never one taken before it waited: otherwise a
    /// queued older snapshot could land after a newer one and drop a send
    /// from disk (repost after a crash).
    #[tokio::test]
    async fn a_waiting_save_writes_the_state_it_finds() {
        let dir = temp_dir("save-order");
        let path = dir.join("cache.json");
        let store = std::sync::Arc::new(JsonStore::open(&path).unwrap());
        let held = store.write_lock.lock().await;
        let first = store.clone();
        let waiting = tokio::spawn(async move {
            first.with(|root| {
                root.insert("a".into(), json!(1));
            })?;
            first.save().await
        });
        // The spawned save runs until it waits for the held write lock.
        tokio::task::yield_now().await;
        store
            .with(|root| {
                root.insert("b".into(), json!(2));
            })
            .unwrap();
        drop(held);
        waiting.await.unwrap().unwrap();
        let saved: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(
            (&saved["a"], &saved["b"]),
            (&json!(1), &json!(2)),
            "{saved}"
        );
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The worker goes on without the feeds' state; without the history it
    /// must not.
    #[tokio::test]
    async fn only_the_history_stops_the_worker() {
        let dir = temp_dir("damaged");
        let cache = dir.join("cache.json");
        let feeds = dir.join("cache.feeds.json");
        let copies = || {
            let names = std::fs::read_dir(&dir).unwrap().flatten();
            names
                .filter(|f| f.file_name().to_string_lossy().contains(".corrupt-"))
                .count()
        };
        for damaged in ["", "[]", "{\"__xfeeder\":{\"feedSn"] {
            std::fs::write(&feeds, damaged).unwrap();
            for _ in 0..2 {
                let store = StateStore::open(&cache, true).unwrap();
                assert_eq!(store.feed_state("https://a"), Value::Null);
                assert_eq!(std::fs::read_to_string(&feeds).unwrap(), damaged);
            }
        }
        assert_eq!(copies(), 3, "one copy of each");
        // Deleted, with a copy still there.
        std::fs::remove_file(&feeds).unwrap();
        let store = StateStore::open(&cache, true).unwrap();
        let etag = json!({ "etag": "1" });
        store.set_feed_state("https://a", etag);

        // A write that fails is tried again; the history's is final.
        let away = dir.with_extension("away");
        let _ = std::fs::remove_dir_all(&away);
        std::fs::rename(&dir, &away).unwrap();
        let minute = Duration::from_secs(60);
        *store.feeds_saved.lock().unwrap() -= minute;
        assert!(store.save_feeds_if_due(None).await.is_err());
        assert!(store.usable());
        std::fs::rename(&away, &dir).unwrap();
        *store.feeds_saved.lock().unwrap() -= minute;
        store.save_feeds_if_due(None).await.unwrap();
        assert!(std::fs::read_to_string(&feeds).unwrap().contains("etag"));
        std::fs::rename(&dir, &away).unwrap();
        assert!(store.delivery.save().await.is_err());
        assert!(!store.usable());
        std::fs::rename(&away, &dir).unwrap();

        std::fs::write(&cache, "[]").unwrap();
        assert!(StateStore::open(&cache, true).is_err());
        std::fs::remove_file(&cache).unwrap();
        assert!(StateStore::open(&cache, true).is_err(), "restore a copy");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn feed_store_writes_are_batched_and_flushed() {
        let dir = temp_dir("batched");
        let cache = dir.join("cache.json");
        let store = StateStore::open(&cache, true).unwrap();
        let feeds = dir.join("cache.feeds.json");
        let on_disk = |url: &str| {
            std::fs::read(&feeds)
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .is_some_and(|v| v[META_KEY]["feedSnapshots"].get(url).is_some())
        };
        store.set_feed_state("https://a", json!({ "etag": "1" }));
        store.set_feed_state("https://b", json!({ "etag": "2" }));
        // Not written per change, and not at once.
        assert!(!on_disk("https://a"));
        store.save_feeds_if_due(None).await.unwrap();
        assert!(!on_disk("https://a"));
        // Due: written once, with both changes.
        let minute = Duration::from_secs(60);
        *store.feeds_saved.lock().unwrap() -= minute;
        store.save_feeds_if_due(None).await.unwrap();
        assert!(on_disk("https://a") && on_disk("https://b"));
        // The final flush writes what is left.
        store.set_feed_state("https://c", json!({ "etag": "3" }));
        store.flush().await.unwrap();
        assert!(on_disk("https://c"));
        assert_eq!(store.feed_state("https://c")["etag"], json!("3"));
        // New validators or a new key for the same entries wait longer; new
        // entries do not.
        let etag = || {
            let saved: Value = serde_json::from_slice(&std::fs::read(&feeds).unwrap()).unwrap();
            saved[META_KEY]["feedSnapshots"]["https://d"]["etag"].clone()
        };
        let one = [json!({ "title": "one" })];
        let two = [json!({ "title": "two" })];
        let due = |minutes: u32| *store.feeds_saved.lock().unwrap() -= minute * minutes;
        for (tag, items, key, written) in [
            ("1", &one, 1, true),
            ("2", &one, 1, false),
            ("2", &one, 2, false),
            ("3", &two, 2, true),
        ] {
            store.set_feed_snapshot("https://d", tag, "", items, Some(key), None);
            due(1);
            store.save_feeds_if_due(None).await.unwrap();
            assert_eq!(etag() == json!(tag), written, "{tag} {key}");
            assert_eq!(store.saved_body("https://d"), Some(key));
        }
        store.set_validators("https://d", "4", "");
        due(1);
        store.save_feeds_if_due(None).await.unwrap();
        assert_eq!(etag(), json!("3"));
        due(15);
        store.save_feeds_if_due(None).await.unwrap();
        assert_eq!(etag(), json!("4"));
        // Somebody looks: at once, if there is anything.
        store.set_validators("https://d", "4a", "");
        store.save_feeds_soon();
        store.save_feeds_if_due(None).await.unwrap();
        assert_eq!(etag(), json!("4a"));
        std::fs::remove_file(&feeds).unwrap();
        store.save_feeds_soon();
        store.save_feeds_if_due(None).await.unwrap();
        assert!(!feeds.exists());
        store.set_validators("https://d", "5", "");
        store.flush().await.unwrap();
        assert_eq!(etag(), json!("5"));
    }

    #[test]
    fn feeds_that_no_channel_has_are_forgotten_after_a_month() {
        let dir = temp_dir("unused");
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        for url in ["a", "b", "c"] {
            state.set_feed_state(url, json!({ "etag": url }));
        }
        let left = |used: &[&str], days: u64| {
            state.keep_feeds(&used.iter().copied().collect(), days * 86_400_000);
            state.feeds_where(|_, _| true).join(" ")
        };
        assert_eq!(left(&["a", "b", "c"], 1), "a b c");
        assert_eq!(state.feed_state("a"), json!({ "etag": "a" }));
        assert_eq!(left(&["a"], 2), "a b c");
        assert_eq!(left(&["a"], 31), "a b c");
        // Back in time, and as it was.
        assert_eq!(left(&["a", "c"], 31), "a b c");
        assert_eq!(state.feed_state("c"), json!({ "etag": "c" }));
        assert_eq!(left(&["a", "c"], 32), "a c");
        assert_eq!(left(&["a"], 33), "a c");
        assert_eq!(left(&["a"], 62), "a c", "a month from when it went");
        assert_eq!(left(&["a"], 63), "a");
        // A clock that was ahead.
        assert_eq!(left(&[], 900), "a");
        assert_eq!(left(&[], 64), "a");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_large_feed_store_is_written_less_often() {
        let minutes = |what: Changed, megabytes: u64, set| {
            what.waits(megabytes * 1_000_000, set).as_secs_f64() / 60.0
        };
        for (megabytes, health, entries) in
            [(0, 1.0, 1.0), (1, 1.0, 1.0), (6, 3.0, 6.0), (25, 3.0, 15.0)]
        {
            assert_eq!(minutes(Changed::Asked, megabytes, None), 0.0);
            assert_eq!(minutes(Changed::Health, megabytes, None), health);
            assert_eq!(minutes(Changed::Entries, megabytes, None), entries);
            assert_eq!(minutes(Changed::Validators, megabytes, None), 15.0);
            // `Settings.FeedsSaveMinutes`.
            assert_eq!(minutes(Changed::Asked, megabytes, Some(1)), 0.0);
            assert_eq!(minutes(Changed::Entries, megabytes, Some(1)), 1.0);
            assert_eq!(minutes(Changed::Health, megabytes, Some(30)), 30.0);
            assert_eq!(minutes(Changed::Validators, megabytes, Some(30)), 30.0);
        }
        for (set, minutes) in [
            (json!(1), Some(1)),
            (json!(60), Some(60)),
            (json!(0), None),
            (json!(61), None),
            (json!("5"), None),
            (json!(null), None),
        ] {
            let root = json!({ "Settings": { "FeedsSaveMinutes": set } });
            assert_eq!(feeds_save_minutes(&root), minutes);
        }
    }

    #[test]
    fn legacy_snapshots_move_to_feed_store() {
        let dir = temp_dir("migrate");
        let cache = dir.join("cache.json");
        std::fs::write(&cache, br#"{"0":{"u":["a"]},"__xfeeder":{"feedSnapshots":{"https://f":{"etag":"e","items":[]}}}}"#).unwrap();
        let store = StateStore::open(&cache, true).unwrap();
        assert_eq!(
            store.validator("https://f"),
            Some(("e".into(), String::new()))
        );
        let delivery: Value = serde_json::from_slice(&std::fs::read(&cache).unwrap()).unwrap();
        assert!(delivery.get(META_KEY).is_none());
        assert!(dir.join("cache.feeds.json").exists());
    }

    /// The feed a page led to keeps its validators to itself, and its saved
    /// entries go when the page leads to another.
    #[tokio::test]
    async fn a_page_and_the_feed_it_led_to() {
        let dir = std::env::temp_dir().join(format!("xfeeder-found-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let state = StateStore::open(&dir.join("cache.json"), true).unwrap();
        let (page, items) = ("https://a/", [json!({ "title": "One" })]);
        let found = FoundFeed {
            url: "https://a/feed".into(),
            at: 5,
            ..Default::default()
        };
        state.set_feed_snapshot(page, "e1", "m1", &items, Some(7), Some(&found));
        // Nothing to send to the page, also by an older XFeeder.
        assert_eq!(state.validator(page), Some((String::new(), String::new())));
        let kept = state.found_feed(page).unwrap();
        assert_eq!((kept.at, kept.etag.as_str()), (5, "e1"));
        assert_eq!(kept.last_modified, "m1");
        state.set_validators(page, "e2", "m1");
        assert_eq!(state.found_feed(page).unwrap().etag, "e2");
        // Without validators nothing changes from check to check.
        state.set_validators(page, "", "");
        let kept = state.found_feed(page).unwrap();
        assert_eq!(state.feed_state(page)["feed"], json!(kept));
        assert_eq!(state.validator(page).unwrap().0, "");
        // The page was read again and leads to the same feed.
        let again = FoundFeed { at: 9, ..kept };
        state.set_found_feed(page, &again);
        assert_eq!(state.found_feed(page), Some(again));
        assert_eq!(state.feed_items(page).len(), 1);
        assert_eq!(state.saved_body(page), Some(7));
        // To another: what was saved is not its.
        let other = FoundFeed {
            url: "https://a/new".into(),
            ..Default::default()
        };
        state.set_found_feed(page, &other);
        assert!(state.feed_items(page).is_empty());
        assert_eq!(state.saved_body(page), None);
        // The one before is remembered, whoever writes the record next.
        let former = || state.found_feed(page).unwrap().former;
        assert_eq!(former(), "https://a/feed");
        // A feed whose address the page's own tells (`at` 0): the validators
        // are the snapshot's, as for any feed.
        state.set_feed_snapshot(page, "e3", "", &items, None, Some(&other));
        assert_eq!(former(), "https://a/feed");
        assert_eq!(state.validator(page).unwrap().0, "e3");
        state.set_validators(page, "e4", "");
        assert_eq!(state.validator(page).unwrap().0, "e4");
        // A search in vain is kept too, and nothing is saved for it.
        let none = FoundFeed {
            search_at: 3,
            ..Default::default()
        };
        state.set_found_feed("https://b/", &none);
        assert_eq!(state.found_feed("https://b/"), None);
        assert_eq!(state.feed_search("https://b/"), Some(none));
        assert_eq!(state.feed_search("https://c/"), None);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[tokio::test]
    async fn body_keys_are_kept_with_their_snapshots() {
        let dir = temp_dir("bodykeys");
        let cache = dir.join("cache.json");
        let store = StateStore::open(&cache, true).unwrap();
        let items = vec![json!({ "title": "a", "link": "https://f/1" })];
        let key = 0x0707_0000_0000_0001;
        store.set_feed_snapshot("https://f", "e", "", &items, Some(key), None);
        store.set_feed_snapshot("https://g", "", "", &items, None, None);
        store.set_feed_snapshot("https://h", "", "", &[], Some(9), None);
        assert_eq!(store.saved_body("https://f"), Some(key));
        assert_eq!(store.saved_body("https://g"), None);
        assert_eq!(store.saved_body("https://h"), None, "no items, no key");
        // New validators of the same body: the entries and the key stay.
        store.set_validators("https://f", "e1", "lm");
        store.set_validators("https://unknown", "e1", "lm");
        assert_eq!(
            store.validator("https://f"),
            Some(("e1".into(), "lm".into()))
        );
        assert_eq!(store.validator("https://unknown"), None);
        assert_eq!(store.feed_items("https://f"), items);
        assert_eq!(store.saved_body("https://f"), Some(key));
        store.flush().await.unwrap();
        drop(store);
        // A build without a known commit neither saves nor reads keys.
        let Some(build) = body_key_build() else {
            return;
        };
        // After a restart of the same build the key is trusted again.
        let again = StateStore::open(&cache, true).unwrap();
        assert_eq!(again.saved_body("https://f"), Some(key));
        assert_eq!(again.saved_body("https://g"), None);
        let record = again.feed_state("https://f");
        assert_eq!(record["bodyKey"], json!("0707000000000001"));
        assert_eq!(record["bodyKeyBuild"], json!(build));
        assert!(again.feed_state("https://h").get("bodyKey").is_none());
        // A snapshot without a key drops the old one, in memory and on disk.
        again.set_feed_snapshot("https://f", "e2", "", &items, None, None);
        assert_eq!(again.saved_body("https://f"), None);
        assert!(again.feed_state("https://f").get("bodyKey").is_none());
        // The keys of another build are not trusted.
        again.set_feed_snapshot("https://f", "e", "", &items, Some(key), None);
        again.flush().await.unwrap();
        drop(again);
        let path = feed_state_path(&cache);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains(&build));
        std::fs::write(&path, text.replace(&build, "0.0.0+0000000")).unwrap();
        let other = StateStore::open(&cache, true).unwrap();
        assert_eq!(other.saved_body("https://f"), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn push_cache_caps() {
        let out = push_cache(&[json!("b"), json!("c")], &[json!("a")], 2);
        assert_eq!(out, vec![json!("a"), json!("b")]);
    }
}
