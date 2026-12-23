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
//! So a channel is known again by what it is (`Channel::nature`): the same
//! feeds posted to the same places under another key are the same channel,
//! also when its new name was another's or was in use long ago. One that was
//! edited as well takes over what the keys of the config before the change
//! hold for its feeds, first of all those that posted to where it posts. Only
//! keys of that config: one that went out of use longer ago (`FORMER_MS`)
//! knows nothing of what its feeds published since, and all of it would be
//! posted at once. A feed that is new to a channel with a history is a new
//! feed, as always.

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
    /// The same channel under another key.
    pub renamed: bool,
}

/// What an old key has for a new channel.
#[derive(Default)]
struct Share {
    /// Of how many of its sources.
    sources: usize,
    names: HashSet<String>,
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
    let natures = meta("channelIs");
    let former = meta("formerKeys");
    let last: HashSet<&str> = places.values().filter_map(Value::as_str).collect();
    let lately = |since: &Value| {
        since
            .as_u64()
            .is_some_and(|since| now.saturating_sub(since) < FORMER_MS)
    };
    let was: BTreeMap<&str, &str> = natures
        .iter()
        .filter(|(key, _)| last.contains(key.as_str()) || former.get(*key).is_some_and(lately))
        .filter_map(|(key, nature)| Some((key.as_str(), nature.as_str()?)))
        .collect();
    let is: Vec<String> = channels.iter().map(Channel::nature).collect();
    let mut moved = rename(root, channels, &is, keys, &was);
    let used: HashSet<&str> = channels
        .iter()
        .flat_map(|c| std::iter::once(&c.cache_key).chain(&c.legacy_cache_key))
        .map(String::as_str)
        .collect();
    // The keys no channel uses any more, and since when.
    let mut former: BTreeMap<String, u64> = former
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

    // Which channels find feeds of theirs under which old key.
    let mut takers: BTreeMap<String, BTreeMap<usize, Share>> = BTreeMap::new();
    for (index, channel) in channels.iter().enumerate() {
        if keys.contains_key(&channel.cache_key) {
            continue;
        }
        let key = key_of(root, channel);
        // A key the last config did not have may still be there from a
        // channel of long ago.
        let known = root.contains_key(&key) && (last.is_empty() || last.contains(key.as_str()));
        keys.insert(channel.cache_key.clone(), key);
        if known {
            continue;
        }
        // The key its place had may be another channel's now: a channel was
        // there twice, and one of the two was edited.
        let twin = before(channel).filter(|old| used.contains(old) && root.contains_key(*old));
        let olds: Vec<&str> = former.keys().map(String::as_str).chain(twin).collect();
        let own = &keys[&channel.cache_key];
        let here = |old: &str| goes_to(was.get(old), &is[index]);
        for names in &names[index] {
            let knows = |old: &str| {
                let has = |ids: &Value| names.iter().any(|name| has_ids(ids.get(name)));
                root.get(old).is_some_and(has)
            };
            let mut have: Vec<&str> = olds.iter().copied().filter(|old| knows(old)).collect();
            // Two channels had the feed: what the other one sent elsewhere
            // was not sent here.
            if have.iter().any(|old| here(old)) || here(own) && knows(own) {
                have.retain(|old| here(old));
            }
            for old in have {
                let share = takers.entry(old.to_string()).or_default();
                let share = share.entry(index).or_default();
                share.sources += 1;
                share.names.extend(names.iter().cloned());
            }
        }
    }

    for (old, takers) in takers {
        // The last one gets everything, also of feeds it does not have (any
        // more): the channel in the old place, or with most of the feeds.
        let mut takers: Vec<(usize, Share)> = takers.into_iter().collect();
        takers.sort_by_key(|(index, share)| {
            let in_place = before(&channels[*index]) == Some(old.as_str());
            (in_place, share.sources, Reverse(*index))
        });
        let heir = former
            .remove(&old)
            .and_then(|_| takers.last().map(|(index, _)| *index));
        for (index, Share { names: share, .. }) in takers {
            let whole = heir == Some(index);
            let history = if whole {
                root.shift_remove(&old)
            } else {
                root.get(&old).cloned()
            };
            let Some(Value::Object(mut history)) = history else {
                continue;
            };
            let other = |name: &String| !names[index].iter().flatten().any(|own| own == name);
            history.retain(|name, _| share.contains(name) || whole && other(name));
            let own = root
                .entry(keys[&channels[index].cache_key].clone())
                .or_insert_with(|| json!({}));
            for (name, ids) in history {
                add(&mut own[name], ids);
            }
            moved.push(Moved {
                channel: index,
                from: old.clone(),
                names: (!whole).then_some(share),
                renamed: false,
            });
        }
    }

    let places: Map<String, Value> = channels
        .iter()
        .map(|channel| (place(channel), json!(keys[&channel.cache_key])))
        .collect();
    let mut natures: Map<String, Value> = former
        .keys()
        .filter_map(|key| Some((key.clone(), json!(was.get(key.as_str())?))))
        .collect();
    natures.extend(
        channels
            .iter()
            .zip(is)
            .map(|(channel, is)| (keys[&channel.cache_key].clone(), json!(is))),
    );
    let meta = root.entry(META_KEY).or_insert_with(|| json!({}));
    if !meta.is_object() {
        *meta = json!({});
    }
    meta["channelKeys"] = Value::Object(places);
    meta["channelIs"] = Value::Object(natures);
    if former.is_empty() {
        meta.as_object_mut().map(|m| m.shift_remove("formerKeys"));
    } else {
        meta["formerKeys"] = json!(former);
    }
    moved
}

/// Whether two natures post to the same places.
fn goes_to(was: Option<&&str>, is: &str) -> bool {
    was.is_some_and(|was| was.split('-').next() == is.split('-').next())
}

/// Channels that are the same under another key: renamed, moved to another
/// group, two that exchanged their names. Each keeps its whole history; what
/// its new key has for the same feeds is another channel's.
fn rename(
    root: &mut Map<String, Value>,
    channels: &[Channel],
    is: &[String],
    keys: &mut HashMap<String, String>,
    was: &BTreeMap<&str, &str>,
) -> Vec<Moved> {
    let mut histories = Vec::new();
    for (index, channel) in channels.iter().enumerate() {
        let (key, nature) = (channel.cache_key.as_str(), is[index].as_str());
        let twins = is.iter().filter(|is| *is == nature).count();
        if twins > 1 || keys.contains_key(key) || was.get(key) == Some(&nature) {
            continue;
        }
        let mut before = was.iter().filter(|(_, was)| **was == nature);
        if let (Some((from, _)), None) = (before.next(), before.next())
            && root.get(*from).is_some_and(Value::is_object)
        {
            histories.push((index, *from, root.shift_remove(*from)));
        }
    }
    let mut moved = Vec::new();
    for (index, from, history) in histories {
        let key = channels[index].cache_key.clone();
        let own = root.entry(key.clone()).or_insert_with(|| json!({}));
        if let (Some(own), Some(Value::Object(history))) = (own.as_object_mut(), history) {
            own.extend(history);
        }
        keys.insert(key.clone(), key);
        moved.push(Moved {
            channel: index,
            from: from.to_string(),
            names: None,
            renamed: true,
        });
    }
    moved
}

/// Whether two configs give one key to different channels, one of which is
/// still there, or was, under another. The checks of the old ones have to end
/// before the histories change hands.
pub fn trades(old: &[Channel], new: &[Channel]) -> bool {
    let natures = |channels: &[Channel]| -> HashMap<String, String> {
        let nature = |c: &Channel| (c.cache_key.clone(), c.nature());
        channels.iter().map(nature).collect()
    };
    let (old, new) = (natures(old), natures(new));
    old.iter().any(|(key, was)| {
        new.get(key).is_some_and(|is| {
            is != was && (new.values().any(|v| v == was) || old.values().any(|v| v == is))
        })
    })
}

/// An entry that a feed lists now.
pub struct Listed {
    /// What it can be known by, its own identity first.
    pub ids: Vec<String>,
    /// Its `isoDate`.
    pub date: Option<String>,
}

/// The history of a feed that a page led to at another address before: the
/// ids of both, up to `limit`. `former`: the list kept under that address,
/// `own`: under the new one, `listed`: what the feed lists now. `None` when
/// the new one has no history yet (`!real`) and less than half of what is
/// listed was known: then it is another feed of the site, and starts anew.
///
/// An unknown entry that is older than one that was known counts as seen: a
/// section's feed goes farther back than the site's did.
pub fn follow(
    former: &Value,
    own: &Value,
    real: bool,
    listed: &[Listed],
    limit: usize,
) -> Option<Value> {
    let packed = former.is_string() || own.is_string();
    let Value::Array(former) = unpacked(former) else {
        return None;
    };
    let own = unpacked(own).as_array().cloned().unwrap_or_default();
    let then: HashSet<&str> = former.iter().filter_map(Value::as_str).collect();
    let known: Vec<bool> = listed
        .iter()
        .map(|entry| entry.ids.iter().any(|id| then.contains(id.as_str())))
        .collect();
    if !real && known.iter().filter(|known| **known).count() * 2 < listed.len() {
        return None;
    }
    let newest = listed
        .iter()
        .zip(&known)
        .filter(|(_, known)| **known)
        .filter_map(|(entry, _)| entry.date.as_deref())
        .max();
    let before = |entry: &Listed| {
        let date = entry.date.as_deref();
        date.zip(newest).is_some_and(|(date, newest)| date < newest)
    };
    let mut seen = HashSet::new();
    let list: Vec<Value> = listed
        .iter()
        .zip(&known)
        .filter(|(entry, known)| **known || before(entry))
        .filter_map(|(entry, _)| entry.ids.first())
        .map(|id| json!(id))
        .chain(own)
        .chain(former.iter().cloned())
        .filter(|id| seen.insert(id.as_str().unwrap_or("").to_string()))
        .take(limit)
        .collect();
    let list = Value::Array(list);
    Some(packed.then(|| packed_copy(&list)).flatten().unwrap_or(list))
}

/// The history of the feed `old`, whose address is `new` now. An entry with no
/// link of its own is known by the feed's: `old` or `old#<something>`.
pub fn readdressed(ids: Value, old: &str, new: &str) -> Value {
    let [old, new] = [old, new].map(crate::text::normalize_link);
    let own = |id: &str| {
        id.strip_prefix(old.as_str())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('#'))
    };
    let packed = ids.is_string();
    let Value::Array(mut list) = unpacked(&ids) else {
        return ids;
    };
    if !list.iter().filter_map(Value::as_str).any(own) {
        return ids;
    }
    for id in &mut list {
        if let Some(text) = id.as_str().filter(|id| own(id)) {
            *id = json!(format!("{new}{}", &text[old.len()..]));
        }
    }
    let list = Value::Array(list);
    packed.then(|| packed_copy(&list)).flatten().unwrap_or(list)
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

    /// Channels that post somewhere else: `("ab", 2)` posts to webhook 2.
    fn to(feeds: &str, hook: u8) -> Value {
        let mut channel = channel(feeds);
        channel["Webhook"] = json!(format!("https://discord.com/api/webhooks/{hook}/x"));
        channel
    }

    /// The lists of a config's channels, by feed.
    fn lists(worker: &Worker, config: &Value) -> Vec<Vec<Value>> {
        let bucket = |c: &Channel| worker.0[&key_of(&worker.0, c)].clone();
        collect_channels(config)
            .iter()
            .map(|c| {
                let bucket = bucket(c);
                let list = |f: &String| unpacked(&bucket[format!("{f}::webhook")]);
                c.feeds.iter().map(list).collect()
            })
            .collect()
    }

    /// Gives every list of a worker an id that says where it was sent:
    /// `a1` for the feed `a` in the channel that posts to webhook 1.
    fn mark(worker: &mut Worker, config: &Value) {
        for channel in collect_channels(config) {
            let hook = channel.webhook.chars().nth(33).unwrap();
            let key = key_of(&worker.0, &channel);
            for feed in &channel.feeds {
                worker.0[&key][format!("{feed}::webhook")] =
                    json!([format!("{}{hook}", &feed[8..9])]);
            }
        }
    }

    #[test]
    fn channels_are_known_by_what_they_are() {
        let named = |one: (&str, Value), two: (&str, Value)| json!({ "channels": { one.0: one.1, two.0: two.1 } });
        let before = named(("x", to("ab", 1)), ("y", to("ac", 2)));
        for (name, config) in [
            (
                "names exchanged",
                named(("y", to("ab", 1)), ("x", to("ac", 2))),
            ),
            ("places too", named(("x", to("ac", 2)), ("y", to("ab", 1)))),
            (
                "one gets the other's",
                named(("y", to("ab", 1)), ("z", to("ac", 2))),
            ),
            (
                "a list, in another order",
                json!({ "channels": [to("ac", 2), to("ab", 1)] }),
            ),
            (
                "other groups",
                json!({ "channels": { "x": to("ca", 2) }, "channelsB": [to("ba", 1)] }),
            ),
        ] {
            let mut worker = Worker(Map::new());
            worker.run(before.clone(), NOW);
            mark(&mut worker, &before);
            let moved = worker.run(config.clone(), NOW + DAY);
            assert!(
                moved.iter().all(|m| m.renamed) && moved.len() == 2,
                "{name}"
            );
            // Each has its own, also of the feed that both read.
            for (channel, lists) in collect_channels(&config)
                .iter()
                .zip(lists(&worker, &config))
            {
                let hook = channel.webhook.chars().nth(33).unwrap();
                let own = channel
                    .feeds
                    .iter()
                    .map(|f| json!([format!("{}{hook}", &f[8..9])]));
                assert_eq!(lists, own.collect::<Vec<_>>(), "{name}");
            }
            assert_eq!(worker.histories(), 2, "{name}");
            assert_eq!(worker.run(config, NOW + DAY), [], "{name}");
        }
    }

    /// A name that was in use long ago has a history that ended then.
    #[test]
    fn an_old_name_does_not_bring_its_old_history() {
        let named = |name: &str, feeds: &str| json!({ "channels": { name: to(feeds, 1) } });
        for feeds in ["ab", "abx"] {
            let mut worker = Worker(Map::new());
            worker.run(named("test", "ax"), NOW);
            worker.0["channels:test"] = json!({ "https://a.example/feed::webhook": ["old"], "https://z.example/feed::webhook": ["old"] });
            let other = json!({ "channels": { "other": to("q", 3) } });
            worker.run(other, NOW + DAY);
            let news = named("news", "ab");
            worker.run(news.clone(), NOW + 9 * DAY);
            mark(&mut worker, &news);
            let config = named("test", feeds);
            worker.run(config.clone(), NOW + 9 * DAY);
            let lists = lists(&worker, &config);
            assert!(
                lists[0][0].as_array().unwrap().contains(&json!("a1")),
                "{lists:?}"
            );
            assert_eq!(lists[0][1], json!(["b1"]));
            assert!(!worker.0.contains_key("channels:news"));
        }
    }

    /// Two channels that read one feed are edited at once: what one has not
    /// sent yet is not taken for sent because the other one has.
    #[test]
    fn a_shared_feed_keeps_its_lists_apart() {
        let before = json!({ "channels": [to("ab", 1), to("ac", 2)] });
        let mut worker = Worker(Map::new());
        worker.run(before.clone(), NOW);
        mark(&mut worker, &before);
        let config = json!({ "channels": [to("acx", 2), to("aby", 1)] });
        worker.run(config.clone(), NOW + DAY);
        assert_eq!(
            lists(&worker, &config),
            [
                [json!(["a2"]), json!(["c2"]), json!(["new x"])],
                [json!(["a1"]), json!(["b1"]), json!(["new y"])]
            ]
        );
        assert_eq!(worker.histories(), 2);
        // One webhook for both now: what either has sent.
        let config = json!({ "channels": [to("abcxyz", 2)] });
        worker.run(config.clone(), NOW + DAY);
        assert_eq!(lists(&worker, &config)[0][0], json!(["a2"]));
        assert_eq!(lists(&worker, &config)[0][1], json!(["b1"]));
    }

    #[test]
    fn when_two_configs_trade_keys() {
        let trade = |old: Value, new: Value| {
            trades(
                &collect_channels(&json!({ "channels": old })),
                &collect_channels(&json!({ "channels": new })),
            )
        };
        let old = json!({ "x": to("ab", 1), "y": to("ac", 2) });
        assert!(trade(
            old.clone(),
            json!({ "y": to("ab", 1), "x": to("ac", 2) })
        ));
        assert!(
            trade(old.clone(), json!({ "y": to("ab", 1) })),
            "a name taken over"
        );
        assert!(
            trade(old.clone(), json!({ "z": to("ab", 1), "x": to("q", 2) })),
            "a name given away"
        );
        assert!(!trade(old.clone(), old.clone()));
        assert!(
            !trade(old.clone(), json!({ "y": to("ac", 2), "x": to("ab", 1) })),
            "only moved"
        );
        assert!(
            !trade(old.clone(), json!({ "z": to("ab", 1), "y": to("ac", 2) })),
            "renamed"
        );
        assert!(
            !trade(old, json!({ "x": to("abq", 1), "y": to("ac", 3) })),
            "edited"
        );
        let list = json!([to("ab", 1), to("ac", 2)]);
        assert!(!trade(list, json!([to("ac", 2), to("ab", 1), to("q", 1)])));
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
        assert_eq!(
            moved[0].names.as_ref().unwrap().len(),
            2,
            "of the feed both have"
        );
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
        // `id=former@date`
        let listed = |entries: &[&str]| -> Vec<Listed> {
            let entry = |text: &&str| {
                let (ids, date) = text.split_once('@').unwrap_or((text, ""));
                Listed {
                    ids: ids.split('=').map(str::to_string).collect(),
                    date: (!date.is_empty()).then(|| date.to_string()),
                }
            };
            entries.iter().map(entry).collect()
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
        // A section's feed goes farther back than the site's: "0" is older
        // than what was known, "4" and the undated one are new.
        let section = listed(&[
            "4@2026-12-09",
            "3@2026-12-08",
            "2@2026-12-05",
            "0@2026-12-01",
            "x",
        ]);
        assert_eq!(
            follow(&old, &json!([]), true, &section, 9),
            Some(json!(["3", "2", "0", "1"]))
        );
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

    #[test]
    fn ids_made_of_the_address_follow_it() {
        let (old, new) = ("http://a.example/feed", "https://a.example/feed/");
        let ids = json!([
            "https://a.example/1",
            "http://a.example/feed#x1",
            "http://a.example/feed",
            "http://a.example/feeds"
        ]);
        let then = json!([
            "https://a.example/1",
            "https://a.example/feed/#x1",
            "https://a.example/feed/",
            "http://a.example/feeds"
        ]);
        assert_eq!(readdressed(ids.clone(), old, new), then);
        let packed = readdressed(packed_copy(&ids).unwrap(), old, new);
        assert!(packed.is_string());
        assert_eq!(unpacked(&packed), then);
        let other = json!(["https://a.example/1"]);
        assert_eq!(readdressed(other.clone(), old, new), other);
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
                names: None,
                renamed: false,
            }]
        );
        assert!(!worker.0.contains_key(&legacy));
    }
}
