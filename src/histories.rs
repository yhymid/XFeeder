//! Which history in `cache.json` is whose.
//!
//! A channel's history is kept under its key: `group:name` for a named
//! channel, a hash of its group, webhook, thread and feeds in a list. A hand
//! edit of config.json can change the key: a feed added to a list channel, a
//! channel renamed, moved to another group, merged or split, a whole group
//! renamed. Under a new key every feed would be seen for the first time:
//! entries that came in since the last check marked as seen (lost), and with
//! `FirstRunSend` the newest of every feed posted again (F07-5).
//!
//! So a channel without a history takes over what the keys of the config
//! before the change hold for its feeds. Only those: a key that went out of
//! use longer ago (`FORMER_MS`) knows nothing of what its feeds published
//! since, and all of it would be posted at once. A feed that is new to a
//! channel with a history is a new feed, as always.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, HashSet};

use serde_json::{Map, Value, json};

use crate::config::Channel;
use crate::state::{META_KEY, packed_copy, push_cache, unpacked};

/// How long a key that no channel uses any more can still be taken over: an
/// edit saved in several steps, a channel left out for a while because its
/// webhook could not be read.
const FORMER_MS: u64 = 24 * 3_600_000;

/// For each source of a channel, the names its history can have.
pub type Names = Vec<Vec<String>>;

/// A history taken over.
#[derive(Debug, PartialEq)]
pub struct Moved {
    /// Index of the channel in the config.
    pub channel: usize,
    /// The key it was under.
    pub from: String,
    /// What of it: these names, or everything (`None`).
    pub names: Option<HashSet<String>>,
}

/// The place of a channel in the config, as `channelKeys` names it.
fn place(channel: &Channel) -> String {
    format!("{}#{}", channel.source_key, channel.position)
}

/// Whether a list of ids (or one packed) has any.
fn has_ids(list: Option<&Value>) -> bool {
    match list {
        Some(Value::Array(ids)) => !ids.is_empty(),
        Some(Value::String(packed)) => !packed.is_empty(),
        _ => false,
    }
}

/// The key a channel's history is under now: its own, or the one XFeeder 2.x
/// gave it.
pub fn key_of(root: &Map<String, Value>, channel: &Channel) -> String {
    match &channel.legacy_cache_key {
        Some(legacy) if !root.contains_key(&channel.cache_key) && root.contains_key(legacy) => {
            legacy.clone()
        }
        _ => channel.cache_key.clone(),
    }
}

/// Finds the history of every channel of the config: `keys` gets its key, by
/// `Channel::cache_key`. A channel that is not there yet and has no history
/// takes over the one its feeds had before the config changed; no check of
/// its former self may be running then. `root` is `cache.json`, which also
/// remembers the keys of the last config by place (`channelKeys`) and those
/// that went out of use lately (`formerKeys`). `names`: by channel, may be
/// empty for one in `keys`.
pub fn settle(
    root: &mut Map<String, Value>,
    channels: &[Channel],
    keys: &mut HashMap<String, String>,
    names: &[Names],
    now: u64,
) -> Vec<Moved> {
    let meta = |field: &str| {
        root.get(META_KEY)
            .and_then(|meta| meta.get(field))
            .and_then(Value::as_object)
            .cloned()
            .unwrap_or_default()
    };
    let places = meta("channelKeys");
    let before = |channel: &Channel| places.get(&place(channel)).and_then(Value::as_str);
    let used: HashSet<&str> = channels
        .iter()
        .flat_map(|c| std::iter::once(&c.cache_key).chain(&c.legacy_cache_key))
        .map(String::as_str)
        .collect();
    // The keys no channel uses any more, and since when.
    let mut former: BTreeMap<String, u64> = meta("formerKeys")
        .into_iter()
        .filter_map(|(key, since)| Some((key, since.as_u64()?)))
        .collect();
    for key in places.values().filter_map(Value::as_str) {
        former.entry(key.to_string()).or_insert(now);
    }
    former.retain(|key, since| {
        !used.contains(key.as_str())
            && root.contains_key(key)
            && now.saturating_sub(*since) < FORMER_MS
    });

    // Which channels share feeds with which old key, and how many.
    let mut takers: BTreeMap<String, Vec<(usize, usize)>> = BTreeMap::new();
    for (index, channel) in channels.iter().enumerate() {
        if keys.contains_key(&channel.cache_key) {
            continue;
        }
        let key = key_of(root, channel);
        let known = root.contains_key(&key);
        keys.insert(channel.cache_key.clone(), key);
        if known {
            continue;
        }
        // The key its place had may be another channel's now: a channel was
        // there twice, and one of the two was edited.
        let twin = before(channel).filter(|old| used.contains(old) && root.contains_key(*old));
        for old in former.keys().map(String::as_str).chain(twin) {
            let shared = names[index]
                .iter()
                .filter(|names| names.iter().any(|name| has_ids(root[old].get(name))))
                .count();
            if shared > 0 {
                takers
                    .entry(old.to_string())
                    .or_default()
                    .push((index, shared));
            }
        }
    }

    let mut moved = Vec::new();
    for (old, mut takers) in takers {
        // The last one gets everything, also of feeds it does not have (any
        // more): the channel in the old place, or with most of the feeds.
        takers.sort_by_key(|&(index, shared)| {
            let in_place = before(&channels[index]) == Some(old.as_str());
            (in_place, shared, Reverse(index))
        });
        let heir = former
            .remove(&old)
            .and_then(|_| takers.last().map(|(index, _)| *index));
        for (index, _) in takers {
            let whole = heir == Some(index);
            let history = if whole {
                root.shift_remove(&old)
            } else {
                root.get(&old).cloned()
            };
            let Some(Value::Object(mut history)) = history else {
                continue;
            };
            let names: HashSet<String> = names[index].iter().flatten().cloned().collect();
            if !whole {
                history.retain(|name, _| names.contains(name));
            }
            let own = root
                .entry(keys[&channels[index].cache_key].clone())
                .or_insert_with(|| json!({}));
            for (name, ids) in history {
                add(&mut own[name], ids);
            }
            moved.push(Moved {
                channel: index,
                from: old.clone(),
                names: (!whole).then_some(names),
            });
        }
    }

    let places: Map<String, Value> = channels
        .iter()
        .map(|channel| (place(channel), json!(keys[&channel.cache_key])))
        .collect();
    let meta = root.entry(META_KEY).or_insert_with(|| json!({}));
    if !meta.is_object() {
        *meta = json!({});
    }
    meta["channelKeys"] = Value::Object(places);
    if former.is_empty() {
        meta.as_object_mut().map(|m| m.shift_remove("formerKeys"));
    } else {
        meta["formerKeys"] = json!(former);
    }
    moved
}

/// The history of a feed that a page led to at another address before: the
/// ids of both, up to `limit`. `former`: the list kept under that address,
/// `own`: under the new one, `listed`: for each entry the feed lists now the
/// ids it can be known by, its own first. `None` when the new one has no
/// history yet (`!real`) and less than half of what is listed was known: then
/// it is another feed of the site, and starts anew.
pub fn follow(
    former: &Value,
    own: &Value,
    real: bool,
    listed: &[Vec<String>],
    limit: usize,
) -> Option<Value> {
    let packed = former.is_string() || own.is_string();
    let Value::Array(former) = unpacked(former) else {
        return None;
    };
    let own = unpacked(own).as_array().cloned().unwrap_or_default();
    let then: HashSet<&str> = former.iter().filter_map(Value::as_str).collect();
    let known: Vec<&String> = listed
        .iter()
        .filter(|ids| ids.iter().any(|id| then.contains(id.as_str())))
        .filter_map(|ids| ids.first())
        .collect();
    if !real && known.len() * 2 < listed.len() {
        return None;
    }
    let mut seen = HashSet::new();
    let list: Vec<Value> = known
        .into_iter()
        .map(|id| json!(id))
        .chain(own)
        .chain(former.iter().cloned())
        .filter(|id| seen.insert(id.as_str().unwrap_or("").to_string()))
        .take(limit)
        .collect();
    let list = Value::Array(list);
    Some(packed.then(|| packed_copy(&list)).flatten().unwrap_or(list))
}

/// Adds the ids of another history to a list that may have some: what either
/// channel sent counts as sent.
fn add(list: &mut Value, others: Value) {
    if !has_ids(Some(list)) {
        *list = others;
        return;
    }
    let packed = list.is_string();
    let (Value::Array(own), Value::Array(others)) = (unpacked(list), unpacked(&others)) else {
        return;
    };
    let known: HashSet<&str> = own.iter().filter_map(Value::as_str).collect();
    let more: Vec<Value> = others
        .into_iter()
        .filter(|id| id.as_str().is_none_or(|id| !known.contains(id)))
        .collect();
    let both = Value::Array(push_cache(&more, &own, own.len() + more.len()));
    *list = packed.then(|| packed_copy(&both)).flatten().unwrap_or(both);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::collect_channels;

    const NOW: u64 = 1_800_000_000_000;
    const DAY: u64 = 24 * 3_600_000;

    /// A channel of a list: `"ab"` has the feeds `a` and `b`.
    fn channel(feeds: &str) -> Value {
        let feeds: Vec<String> = feeds.chars().map(|f| f.to_string()).map(url).collect();
        json!({ "RSS": feeds, "Webhook": "https://discord.com/api/webhooks/1/x" })
    }

    fn url(feed: String) -> String {
        format!("https://{feed}.example/feed")
    }

    struct Worker(Map<String, Value>);

    impl Worker {
        /// Starts with a config and marks every feed of each channel with an
        /// id of its own where it has no history.
        fn run(&mut self, config: Value, now: u64) -> Vec<Moved> {
            self.with(config, &mut HashMap::new(), now)
        }

        fn with(
            &mut self,
            config: Value,
            keys: &mut HashMap<String, String>,
            now: u64,
        ) -> Vec<Moved> {
            let channels = collect_channels(&config);
            let names: Vec<Names> = channels
                .iter()
                .map(|c| {
                    c.feeds
                        .iter()
                        .map(|f| vec![f.clone(), format!("{f}::webhook")])
                        .collect()
                })
                .collect();
            let moved = settle(&mut self.0, &channels, keys, &names, now);
            for channel in &channels {
                let bucket = self
                    .0
                    .entry(keys[&channel.cache_key].clone())
                    .or_insert_with(|| json!({}));
                for feed in &channel.feeds {
                    let list = &mut bucket[format!("{feed}::webhook")];
                    if list.is_null() {
                        *list = json!([format!("new {}", &feed[8..9])]);
                    }
                }
            }
            moved
        }

        /// What each channel has: `a` a history from before, `a*` a new one.
        fn seen(&self, config: Value) -> Vec<String> {
            collect_channels(&config)
                .iter()
                .map(|channel| {
                    let bucket = &self.0[&key_of(&self.0, channel)];
                    let feeds = channel.feeds.iter().map(|feed| {
                        let ids = unpacked(&bucket[format!("{feed}::webhook")]);
                        let new = ids[0].as_str().unwrap().starts_with("new ");
                        format!("{}{}", &feed[8..9], if new { "*" } else { "" })
                    });
                    feeds.collect()
                })
                .collect()
        }

        fn histories(&self) -> usize {
            self.0.keys().filter(|key| *key != META_KEY).count()
        }
    }

    /// A worker that knows the channels `ab` and `cd` of a list.
    fn worker() -> Worker {
        let mut worker = Worker(Map::new());
        let config = json!({ "channels": [channel("ab"), channel("cd")] });
        assert_eq!(worker.run(config.clone(), NOW), []);
        for (_, bucket) in worker.0.iter_mut().filter(|(key, _)| *key != META_KEY) {
            for (_, ids) in bucket.as_object_mut().unwrap() {
                *ids = json!(["old"]);
            }
        }
        assert_eq!(worker.seen(config), ["ab", "cd"]);
        worker
    }

    #[test]
    fn channels_keep_their_history_wherever_they_go() {
        let hook = |mut c: Value| {
            c["Webhook"] = json!("https://discord.com/api/webhooks/2/y");
            c
        };
        for (name, config, seen) in [
            (
                "a feed added",
                json!({ "channels": [channel("abx"), channel("cd")] }),
                vec!["abx*", "cd"],
            ),
            (
                "another webhook",
                json!({ "channels": [hook(channel("ab")), channel("cd")] }),
                vec!["ab", "cd"],
            ),
            (
                "the group renamed",
                json!({ "games": [channel("ab"), channel("cd")] }),
                vec!["ab", "cd"],
            ),
            (
                "one moved to another group",
                json!({ "channels": [channel("ab")], "games": [channel("cd")] }),
                vec!["ab", "cd"],
            ),
            (
                "swapped and edited",
                json!({ "channels": [channel("cdx"), channel("aby")] }),
                vec!["cdx*", "aby*"],
            ),
            (
                "a new one before an edited one",
                json!({ "channels": [channel("x"), channel("aby"), channel("cd")] }),
                vec!["x*", "aby*", "cd"],
            ),
            (
                "merged",
                json!({ "channels": [channel("cabd")] }),
                vec!["cabd"],
            ),
            (
                "split",
                json!({ "channels": [channel("b"), channel("cd"), channel("a")] }),
                vec!["b", "cd", "a"],
            ),
            (
                "feeds exchanged",
                json!({ "channels": [channel("ac"), channel("bd")] }),
                vec!["ac", "bd"],
            ),
            (
                "made into named channels",
                json!({ "channels": { "one": channel("ab"), "two": channel("cd") } }),
                vec!["ab", "cd"],
            ),
        ] {
            let mut worker = worker();
            assert!(!worker.run(config.clone(), NOW + 9 * DAY).is_empty());
            assert_eq!(worker.seen(config.clone()), seen, "{name}");
            assert_eq!(worker.histories(), seen.len(), "{name}: moved, not copied");
            let meta = &worker.0[META_KEY];
            assert_eq!(meta["channelKeys"].as_object().unwrap().len(), seen.len());
            assert!(meta.get("formerKeys").is_none(), "{name}");
            // Settled once.
            assert_eq!(worker.run(config.clone(), NOW + 9 * DAY), [], "{name}");
            assert_eq!(worker.seen(config), seen, "{name}");
        }
    }

    #[test]
    fn a_channel_that_was_out_for_long_starts_anew() {
        let without = json!({ "channels": [channel("cd")] });
        let back = json!({ "channels": [channel("cd"), channel("abx")] });
        for (after, seen) in [(DAY - 1, "abx*"), (DAY, "a*b*x*")] {
            let mut worker = worker();
            // Out of use from here on, however long the worker stood before.
            assert_eq!(worker.run(without.clone(), NOW + 30 * DAY), []);
            assert_eq!(
                worker.0[META_KEY]["formerKeys"].as_object().unwrap().len(),
                1
            );
            worker.run(without.clone(), NOW + 30 * DAY + after / 2);
            worker.run(back.clone(), NOW + 30 * DAY + after);
            assert_eq!(worker.seen(back.clone()), ["cd", seen]);
        }
        // Back as it was: its key has its history.
        let mut worker = worker();
        worker.run(without, NOW);
        let before = json!({ "channels": [channel("ab"), channel("cd")] });
        assert_eq!(worker.run(before.clone(), NOW + 9 * DAY), []);
        assert_eq!(worker.seen(before), ["ab", "cd"]);
        assert!(worker.0[META_KEY].get("formerKeys").is_none());
    }

    /// While the worker runs, only a channel new to it takes anything over:
    /// the others are known, also one whose feeds have never answered.
    #[test]
    fn known_channels_are_left_alone() {
        let mut worker = worker();
        let mut keys = HashMap::new();
        let config = json!({ "channels": [channel("ab"), channel("cd"), channel("xa")] });
        worker.with(config.clone(), &mut keys, NOW);
        assert_eq!(keys.len(), 3);
        let empty = keys[&collect_channels(&config)[2].cache_key].clone();
        worker.0.shift_remove(&empty);
        let config = json!({ "channels": [channel("cd"), channel("xa")] });
        assert_eq!(worker.with(config.clone(), &mut keys, NOW), []);
        assert_eq!(worker.seen(config), ["cd", "x*a*"]);
    }

    /// Two equal channels share a history; one of them edited keeps a copy.
    #[test]
    fn a_twin_gets_a_copy() {
        let mut worker = Worker(Map::new());
        let twins = json!({ "channels": [channel("ab"), channel("ab")] });
        worker.run(twins, NOW);
        let config = json!({ "channels": [channel("ab"), channel("axc")] });
        let moved = worker.run(config.clone(), NOW);
        assert_eq!(moved.len(), 1);
        assert!(moved[0].names.as_ref().unwrap().len() == 6);
        let bucket = &worker.0[&collect_channels(&config)[1].cache_key];
        assert_eq!(bucket["https://a.example/feed::webhook"], json!(["new a"]));
        assert!(bucket.get("https://b.example/feed::webhook").is_none());
        assert_eq!(worker.histories(), 2);
    }

    #[test]
    fn merged_channels_count_what_either_sent() {
        let mut list = json!(["3", "1"]);
        add(&mut list, json!(["2", "1"]));
        assert_eq!(list, json!(["3", "1", "2"]));
        let mut packed = packed_copy(&json!(["3", "1"])).unwrap();
        add(&mut packed, packed_copy(&json!(["2", "1"])).unwrap());
        assert!(packed.is_string());
        assert_eq!(unpacked(&packed), json!(["3", "1", "2"]));
        let mut nothing = Value::Null;
        add(&mut nothing, json!(["1"]));
        assert_eq!(nothing, json!(["1"]));
    }

    #[test]
    fn a_feed_at_a_new_address_goes_on() {
        let listed = |ids: &[&str]| -> Vec<Vec<String>> {
            ids.iter()
                .map(|id| id.split('=').map(str::to_string).collect())
                .collect()
        };
        let old = json!(["3", "2", "1"]);
        let none = Value::Null;
        // One new entry; one known by an earlier identity.
        assert_eq!(
            follow(&old, &none, false, &listed(&["4", "3", "2"]), 9),
            Some(old.clone())
        );
        assert_eq!(
            follow(&old, &none, false, &listed(&["4", "3b=3", "2"]), 9),
            Some(json!(["3b", "2", "3", "1"]))
        );
        // Another feed of the site.
        let other = listed(&["8", "7", "3"]);
        assert_eq!(follow(&old, &none, false, &other, 9), None);
        // Both addresses have been in use: what was sent under either.
        assert_eq!(
            follow(&old, &json!(["1", "0"]), true, &listed(&["4", "3", "1"]), 9),
            Some(json!(["3", "1", "0", "2"]))
        );
        assert_eq!(
            follow(&old, &json!(["8", "7"]), true, &other, 4),
            Some(json!(["3", "8", "7", "2"])),
            "no more than the limit"
        );
        // Packed as they are kept in memory.
        let packed = packed_copy(&old).unwrap();
        let packed = follow(&packed, &none, false, &listed(&["3"]), 9).unwrap();
        assert!(packed.is_string());
        assert_eq!(unpacked(&packed), old);
    }

    /// A key of XFeeder 2.x is used on, and taken over like any other.
    #[test]
    fn a_history_of_2x_moves_too() {
        let config = json!({ "channels": [channel("ab")] });
        let old = &collect_channels(&config)[0];
        let legacy = old.legacy_cache_key.clone().unwrap();
        let mut worker = Worker(Map::new());
        worker.0.insert(
            legacy.clone(),
            json!({ "https://a.example/feed": ["old"], "https://b.example/feed::webhook": ["old"] }),
        );
        let mut keys = HashMap::new();
        assert_eq!(worker.with(config, &mut keys, NOW), []);
        assert_eq!(keys[&old.cache_key], legacy);
        let config = json!({ "channels": [channel("abx")] });
        let moved = worker.run(config, NOW);
        assert_eq!(
            moved,
            [Moved {
                channel: 0,
                from: legacy.clone(),
                names: None
            }]
        );
        assert!(!worker.0.contains_key(&legacy));
    }
}
