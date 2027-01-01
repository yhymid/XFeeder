//! What the last list of a feed says about the new one: entries whose address
//! changed (`Settings.MovedEntries`), old ones it never had
//! (`Settings.SkipOldEntries`), and what all of them lost (`lost`).
//!
//! An entry is known by its link. When a site changed its links (https, a new
//! domain, another scheme of permalinks, one slug corrected), the feed's
//! entries looked new and were posted again: 494 releases of Mesa on
//! 2026-11-25. A guid that is not an address tells such entries from new ones
//! (`app::guid_aliases`), but many feeds have the link for a guid, or none.
//!
//! The entries a feed listed last are saved. One at an address that was not
//! among them is the same as one that is gone from the feed when both have
//! the same title and date, or addresses that differ only in what sites
//! change (`plain`) and the same title or date, or guid, title and date all
//! the same. When a list as a whole lost its dates, or has some for the first
//! time, title and text decide: the site, or XFeeder, writes them in another
//! way. It is marked with
//! `formerIdentity`, and every history that knows the old identity takes in
//! the new one instead of the post going out (`app::adopt_former_identities`).
//!
//! When a feed gets longer (ten entries become a hundred, an archive is
//! imported) the entries behind its old end look new as well. They are older
//! than everything it had: marked with `oldEntry`, histories take them in as
//! seen. So are those of an old version of the whole feed, which a cache in
//! front of the site can give (thisiscolossal.com answered with its feed of
//! February on 2026-12-25), and the one that comes in for a deleted entry.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, TimeDelta, Utc};
use serde_json::{Value, json};
use url::Url;

/// How many earlier identities an entry keeps: a channel checked rarely may
/// have seen none of the last ones.
const FORMER_MAX: usize = 4;

/// In lists shorter than this only the guid tells an entry.
const LIST_MIN: usize = 3;

/// `Settings.MovedEntries` (on unless `false`).
pub fn enabled(root: &Value) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "MovedEntries") != &json!(false)
}

/// `Settings.SkipOldEntries` (on unless `false`). Not for lists that somebody
/// puts together, where an old entry can be news: a YouTube playlist, the
/// stores' free games.
pub fn skips_old(root: &Value, url: &str) -> bool {
    crate::js::get(crate::js::get(root, "Settings"), "SkipOldEntries") != &json!(false)
        && !url.contains("playlist_id=PL")
        && !url.contains("playlist?list=PL")
        && !crate::free_games::is_api(url)
}

/// How many old entries at once are a longer list: one or two may be posts
/// with an old date.
const OLD_MIN: usize = 3;

/// In a list that did not get longer, an entry has to be this old. The front
/// page of Hacker News has stories come and go, and an older one that gets
/// there is news.
const OLD_DAYS: i64 = 7;

/// Marks the entries of `items` that are older than all of `before`, the
/// feed's last list, and no news. Returns how many were not marked before.
pub fn mark_old(before: &[Value], items: &mut [Value], now: DateTime<Utc>) -> usize {
    let had: HashMap<&str, bool> = before
        .iter()
        .map(|entry| (field(entry, "link"), is_old(entry)))
        .collect();
    let mut old = Vec::new();
    let oldest = before.iter().filter_map(date).min();
    for (index, item) in items.iter_mut().enumerate() {
        match had.get(field(item, "link")) {
            Some(true) => item["oldEntry"] = json!(true),
            Some(false) => {}
            None if oldest.is_some_and(|oldest| date(item).is_some_and(|d| d < oldest)) => {
                old.push(index);
            }
            None => {}
        }
    }
    let got_longer = old.len() >= OLD_MIN && items.len() >= before.len() + OLD_MIN;
    if !got_longer {
        // Where the newest are always first, an older one gets into a list as
        // long as before only when another is gone; and one whose newest entry
        // is older than before, or all of whose entries are, is an old version.
        if old.is_empty() || !by_date(before) || !by_date(items) {
            return 0;
        }
        let all = old.len() == items.len();
        let room = items.len() <= before.len() || date(&items[0]) < date(&before[0]);
        let since = now - TimeDelta::days(OLD_DAYS);
        old.retain(|&index| {
            let item = &items[index];
            // (An offer that runs is news whenever it began.)
            item.get("offer").is_none_or(Value::is_null)
                && (all || room && date(item).is_some_and(|date| date < since))
        });
    }
    for &index in &old {
        items[index]["oldEntry"] = json!(true);
    }
    old.len()
}

fn date(entry: &Value) -> Option<DateTime<Utc>> {
    crate::text::parse_date_str(field(entry, "isoDate"))
}

/// Whether a list has its newest entries first.
fn by_date(list: &[Value]) -> bool {
    let dates: Vec<_> = list.iter().map_while(date).collect();
    dates.len() == list.len() && list.len() >= LIST_MIN && dates.is_sorted_by(|a, b| a >= b)
}

pub fn is_old(entry: &Value) -> bool {
    crate::js::get(entry, "oldEntry") == &json!(true)
}

fn field<'a>(entry: &'a Value, name: &str) -> &'a str {
    entry
        .get(name)
        .and_then(Value::as_str)
        .map_or("", str::trim)
}

/// Query parameters that say where a reader came from, more than
/// `text::normalize_link` leaves out.
fn tracks(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    ["utm_", "at_", "ns_", "mtm_", "pk_"]
        .iter()
        .any(|start| name.starts_with(start))
        || [
            "fbclid", "gclid", "msclkid", "yclid", "mc_cid", "mc_eid", "ref", "cmpid", "xtor",
        ]
        .contains(&name.as_str())
}

/// An address without what sites change in all their links: the scheme,
/// `www.`, capitals in the host, a slash at the end, how letters are encoded,
/// the order of the query, tracking, the fragment.
fn plain(link: &str) -> Option<String> {
    let url = Url::parse(&link.replace("&amp;", "&")).ok()?;
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = url.host_str()?;
    let path = crate::text::percent_decode_lossy(url.path());
    let mut query: Vec<String> = url
        .query_pairs()
        .filter(|(name, _)| !tracks(name))
        .map(|(name, value)| format!("{name}={value}"))
        .collect();
    query.sort();
    Some(format!(
        "{}{}?{}",
        host.strip_prefix("www.").unwrap_or(host),
        path.trim_end_matches('/'),
        query.join("&")
    ))
}

/// What most entries of the last list had and none of the new one has: the
/// site writes them in another way now. (On 20.12.2026 the Gemini API's
/// changelog lost its dates like that, OpenAI's on the same days.)
pub fn lost(before: &[Value], items: &[Value]) -> Vec<&'static str> {
    const LEAST: usize = 5;
    const PARTS: [(&str, &str); 4] = [
        ("isoDate", "a date"),
        ("link", "a link"),
        ("title", "a title"),
        ("contentSnippet", "a text"),
    ];
    let gone = |name: &str| {
        let with = |list: &[Value]| list.iter().filter(|e| !field(e, name).is_empty()).count();
        with(items) == 0 && with(before) * 5 >= before.len() * 4
    };
    let long = before.len() >= LEAST && items.len() >= LEAST;
    let parts = PARTS.iter().filter(|(name, _)| long && gone(name));
    parts.map(|(_, shown)| *shown).collect()
}

/// The entries of a list by a key; `None` where several have it.
fn by_key<K: Eq + std::hash::Hash>(
    list: &[Value],
    key: impl Fn(&Value) -> Option<K>,
) -> HashMap<K, Option<usize>> {
    let mut found = HashMap::new();
    for (index, entry) in list.iter().enumerate() {
        if let Some(key) = key(entry) {
            found
                .entry(key)
                .and_modify(|only| *only = None)
                .or_insert(Some(index));
        }
    }
    found
}

/// As much of an entry's text as two versions of it have in common.
fn text_start(entry: &Value) -> String {
    const START: usize = 80;
    let text = [field(entry, "contentSnippet"), field(entry, "contentText")]
        .into_iter()
        .find(|text| !text.is_empty())
        .unwrap_or("");
    let letters = text.chars().filter(|c| c.is_alphanumeric());
    letters.take(START).collect()
}

/// Whether two entries at different addresses, with the same title and date,
/// have the same text, or without a text the same last part of the address
/// (a day's entries of release notes can share title and date, xeiaso.net's
/// "No way to prevent this" too).
fn same_text(a: &Value, b: &Value) -> bool {
    let slug = |entry: &Value| {
        plain(field(entry, "link")).and_then(|address| {
            let last = address
                .rsplit('/')
                .next()?
                .trim_end_matches('?')
                .to_string();
            (last.len() > 3).then_some(last)
        })
    };
    match (text_start(a), text_start(b)) {
        (a, b) if !a.is_empty() && !b.is_empty() => a == b,
        _ => slug(a).is_some_and(|last| slug(b) == Some(last)),
    }
}

/// Marks the entries of `items` that `before`, the feed's last list, had
/// under another identity. Both as the parsers gave them. Returns how many
/// were not marked before.
pub fn mark(source: &str, before: &[Value], items: &mut [Value]) -> usize {
    let link = |entry: &Value| field(entry, "link").to_string();
    // Marked at an earlier check, and still listed. Entries may share their
    // link (kernel.org's releases): a mark that went to a new one there would
    // keep it, and every later one, from being sent.
    let mut marked: HashMap<&str, Vec<&Value>> = HashMap::new();
    for entry in before.iter().filter(|e| e.get("formerIdentity").is_some()) {
        marked.entry(field(entry, "link")).or_default().push(entry);
    }
    for item in items.iter_mut().filter(|_| !marked.is_empty()) {
        let same = |entry: &&&Value| {
            let equal = |name| field(entry, name) == field(item, name);
            equal("identityKey") && (equal("guid") || equal("title"))
        };
        let there = marked.get(field(item, "link"));
        if let Some(entry) = there.and_then(|entries| entries.iter().find(same))
            && item.get("formerIdentity").is_none()
        {
            item["formerIdentity"] = entry["formerIdentity"].clone();
        }
    }

    let had: HashSet<String> = before.iter().map(link).collect();
    let has: HashSet<String> = items.iter().map(link).collect();
    let new = |entry: &Value| !field(entry, "link").is_empty() && !had.contains(&link(entry));
    let gone = |entry: &Value| !field(entry, "link").is_empty() && !has.contains(&link(entry));
    if !items.iter().any(new) || !before.iter().any(gone) {
        return 0;
    }
    // In a list of one or two, nothing says that a title is the entry's own.
    let short = before.len().min(items.len()) < LIST_MIN;
    let title = |entry: &Value| crate::js::collapse_ws(field(entry, "title"));
    let date = |entry: &Value| field(entry, "isoDate").to_string();
    let same = |a: String, b: String| !a.is_empty() && a == b;
    let dated = |entry: &Value| {
        let (title, date) = (title(entry), date(entry));
        (!title.is_empty() && !date.is_empty()).then_some((title, date))
    };
    let address = |entry: &Value| plain(field(entry, "link"));
    let named = |entry: &Value| {
        let guid = field(entry, "guid").to_string();
        dated(entry)
            .filter(|_| !guid.is_empty())
            .map(|dated| (guid, dated))
    };
    let (named_then, named_now) = (by_key(before, named), by_key(items, named));
    let (dated_then, dated_now) = (by_key(before, dated), by_key(items, dated));
    // Only one of the lists has dates.
    let undated = |list: &[Value]| list.iter().all(|entry| date(entry).is_empty());
    let rewritten = !short && undated(before) != undated(items);
    let titled = |entry: &Value| {
        let title = Some(title(entry)).filter(|title| !title.is_empty());
        title.map(|title| (title, text_start(entry)))
    };
    let titles = |list: &[Value]| match rewritten {
        true => by_key(list, titled),
        false => HashMap::new(),
    };
    let (titled_then, titled_now) = (titles(before), titles(items));
    let (plain_then, plain_now) = (by_key(before, address), by_key(items, address));
    let mut taken = HashSet::new();
    let mut pairs = Vec::new();
    for (index, item) in items.iter().enumerate().filter(|(_, item)| new(item)) {
        let by_guid = || {
            named(item)
                .filter(|key| named_now.get(key) == Some(&Some(index)))
                .and_then(|key| *named_then.get(&key)?)
        };
        let by_address = address(item)
            .filter(|key| !short && plain_now.get(key) == Some(&Some(index)))
            .and_then(|key| *plain_then.get(&key)?)
            .filter(|&old| {
                let old = &before[old];
                same(title(item), title(old)) || same(date(item), date(old))
            });
        let by_date = || {
            dated(item)
                .filter(|key| !short && dated_now.get(key) == Some(&Some(index)))
                .and_then(|key| *dated_then.get(&key)?)
                .filter(|&old| same_text(item, &before[old]))
        };
        let by_title = || {
            titled(item)
                .filter(|key| titled_now.get(key) == Some(&Some(index)))
                .and_then(|key| *titled_then.get(&key)?)
                .filter(|&old| same_text(item, &before[old]))
        };
        if let Some(old) = by_address
            .filter(|&old| gone(&before[old]))
            .or_else(|| by_date().filter(|&old| gone(&before[old])))
            .or_else(|| by_guid().filter(|&old| gone(&before[old])))
            .or_else(|| by_title().filter(|&old| gone(&before[old])))
            && taken.insert(old)
        {
            pairs.push((index, old));
        }
    }
    if pairs.is_empty() {
        return 0;
    }
    let finished = |list: &[Value]| crate::parsers::finish(source, list.to_vec());
    let identities = |list: &[Value]| -> Vec<String> {
        let identities = list.iter();
        identities
            .map(|entry| crate::text::entry_identity(entry, false))
            .collect()
    };
    let last = finished(before);
    let (then, now) = (identities(&last), identities(&finished(items)));
    let known: HashSet<&String> = then.iter().collect();
    let mut count = 0;
    for (index, old) in pairs {
        let (Some(id), Some(former)) = (now.get(index), then.get(old)) else {
            continue;
        };
        if id.is_empty() || former.is_empty() || known.contains(id) {
            continue;
        }
        let mut all = vec![former.clone()];
        let earlier = former_identities(&last[old]).chain(former_identities(&items[index]));
        all.extend(earlier.map(str::to_string));
        all.retain(|former| former != id);
        all.truncate(FORMER_MAX);
        items[index]["formerIdentity"] = json!(all);
        count += 1;
    }
    count
}

/// The identities an entry had before: one, or a list, the latest first.
pub fn former_identities(entry: &Value) -> impl Iterator<Item = &str> {
    let former = crate::js::get(entry, "formerIdentity");
    former
        .as_array()
        .map_or(std::slice::from_ref(former), Vec::as_slice)
        .iter()
        .filter_map(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = "https://site.example/feed";

    fn entry(link: &str, title: &str, day: u32, text: &str) -> Value {
        json!({
            "title": title, "link": link, "guid": link, "contentSnippet": text,
            "isoDate": format!("2026-12-{day:02}T08:30:12.000Z"),
        })
    }

    /// Five posts under `base`, the newest first.
    fn posts(base: &str, days: std::ops::Range<u32>) -> Vec<Value> {
        days.rev()
            .map(|day| {
                entry(
                    &format!("{base}/post-{day}"),
                    &format!("Post of day {day}"),
                    day,
                    &format!("What happened on day {day}."),
                )
            })
            .collect()
    }

    fn former(items: &[Value]) -> Vec<Vec<&str>> {
        items
            .iter()
            .map(|item| former_identities(item).collect())
            .collect()
    }

    #[test]
    fn a_site_that_moved_lists_the_same_entries() {
        for (then, now) in [
            ("http://site.example/a", "https://site.example/a"),
            ("https://site.example/a", "https://www.site.example/a"),
            ("https://site.example/a", "https://new.example/blog/2026"),
        ] {
            let before = posts(then, 1..6);
            // Two days later: two new ones, two that left the list.
            let mut items = posts(now, 3..8);
            assert_eq!(mark(FEED, &before, &mut items), 3, "{now}");
            let old = |day: u32| vec![format!("{then}/post-{day}")];
            let none: Vec<String> = Vec::new();
            assert_eq!(former(&items), [none.clone(), none, old(5), old(4), old(3)]);
            // The next list: still marked, without counting again.
            let mut next = posts(now, 4..9);
            assert_eq!(mark(FEED, &items, &mut next), 0);
            assert_eq!(former(&next)[3..], [old(5), old(4)]);
            // It moves again: both earlier identities are kept.
            let mut again = posts("https://third.example", 4..9);
            assert_eq!(mark(FEED, &next, &mut again), 5);
            assert_eq!(
                former(&again)[4],
                [format!("{now}/post-4"), format!("{then}/post-4")]
            );
            // And back, as a site with two addresses does.
            let mut back = posts(then, 4..9);
            assert_eq!(mark(FEED, &next, &mut back), 5);
            assert_eq!(former(&back)[4], [format!("{now}/post-4")]);
        }
    }

    #[test]
    fn one_corrected_address_among_the_others() {
        let before = posts("https://site.example", 1..8);
        let mut items = before.clone();
        items[2]["link"] = json!("https://site.example/post-5-corrected");
        assert_eq!(mark(FEED, &before, &mut items), 1);
        assert_eq!(former(&items)[2], ["https://site.example/post-5"]);
        assert_eq!(former(&items).concat().len(), 1);
    }

    #[test]
    fn a_guid_tells_an_entry_in_a_short_list() {
        let post = |link: &str, guid: &str, title: &str, day: u32| {
            let mut post = entry(link, title, day, "Text");
            post["guid"] = json!(guid);
            post
        };
        let (site, guid) = ("https://site.example", "https://site.example/?p=1");
        let before = [post(FEED, guid, "One", 1)];
        let mut items = [post(&format!("{site}/one"), guid, "One", 1)];
        assert_eq!(mark(FEED, &before, &mut items), 1);
        assert_eq!(former(&items), [[FEED]]);
        // In a longer one as well, where slug and text changed, too.
        let mut before = posts(site, 1..6);
        before[2]["guid"] = json!("tag:3");
        let mut items = before.clone();
        items[2]["link"] = json!("https://site.example/another-slug");
        items[2]["contentSnippet"] = json!("Written anew.");
        assert_eq!(mark(FEED, &before, &mut items), 1);
        assert_eq!(former(&items)[2], ["https://site.example/post-3"]);
        // One guid for everything says nothing, and neither does a title.
        let before = [post(FEED, guid, "One", 1)];
        for other in [
            post(&format!("{site}/2"), guid, "One", 2),
            post(&format!("{site}/2"), guid, "Two", 1),
            post(&format!("{site}/2"), "https://site.example/?p=2", "One", 1),
        ] {
            assert_eq!(mark(FEED, &before, &mut [other]), 0);
        }
        let two = |a: &str, b: &str| [a, b].map(|n| post(&format!("{site}/{n}"), guid, "One", 1));
        assert_eq!(mark(FEED, &two("a", "b"), &mut two("c", "d")), 0);
    }

    /// Entries that share an address (kernel.org's releases) are told by
    /// their guid: a new one there is not the one that moved.
    #[test]
    fn a_mark_stays_with_its_entry() {
        let release = |link: &str, version: &str, day: u32| {
            let mut entry = entry(link, version, day, "");
            entry["guid"] = json!(format!("kernel.org,{version}"));
            entry
        };
        let (then, now) = ("https://www.kernel.org/", "https://kernel.org/");
        let before = [release(then, "7.3.2", 2), release(then, "7.4-rc4", 1)];
        let mut moved = [release(now, "7.3.2", 2), release(now, "7.4-rc4", 1)];
        assert_eq!(mark(FEED, &before, &mut moved), 2);
        let was = |version: &str| vec![format!("{then}#kernel.org,{version}")];
        assert_eq!(former(&moved), [was("7.3.2"), was("7.4-rc4")]);
        let mut next = [
            release(now, "7.3.3", 9),
            release(now, "7.3.2", 2),
            release(now, "7.4-rc4", 1),
        ];
        assert_eq!(mark(FEED, &moved, &mut next), 0);
        assert_eq!(former(&next), [vec![], was("7.3.2"), was("7.4-rc4")]);
        // The same with one entry in the list, and with a key of the parser.
        let latest = |link: &str, version: &str, day: u32| {
            let mut entry = release(link, version, day);
            entry["identityKey"] = json!(format!("kernel:{version}:{link}"));
            entry
        };
        let mut moved = [latest(now, "7.3.2", 2)];
        assert_eq!(mark(FEED, &[latest(then, "7.3.2", 2)], &mut moved), 1);
        let mut next = [latest(now, "7.3.3", 9)];
        assert_eq!(mark(FEED, &moved, &mut next), 0);
        assert_eq!(former(&next), [Vec::<&str>::new()]);
        // A guid that is another at every check says nothing.
        let mut same = [latest(now, "7.3.2", 2)];
        same[0]["guid"] = json!("0817");
        assert_eq!(mark(FEED, &moved, &mut same), 0);
        assert_eq!(former(&same), former(&moved));
    }

    #[test]
    fn a_new_entry_is_never_an_old_one() {
        let site = "https://site.example";
        let before = posts(site, 1..8);
        // The usual next list: one more, one less.
        assert_eq!(mark(FEED, &before, &mut posts(site, 2..9)), 0);
        // The same title every week, another date; or the same day, another text.
        let weekly = |days: std::ops::Range<u32>, text: &str| -> Vec<Value> {
            days.map(|day| entry(&format!("{site}/{day}"), "Weekly thread", day, text))
                .collect()
        };
        assert_eq!(
            mark(FEED, &weekly(1..6, "Hi"), &mut weekly(2..7, "Hi")),
            0,
            "the date is another"
        );
        // MOVED-002 of the audit of 31.12.2026: one introduction for all, longer
        // than what is compared. Title and time have to be the same as well.
        let always = "We are pleased to share the latest update. This release includes many \
                      improvements and fixes for everybody who uses it, above all in ";
        let notes = |day: u32, title: &str, part: &str| {
            entry(
                &format!("{site}/{part}"),
                title,
                day,
                &format!("{always}{part}"),
            )
        };
        let others = || [notes(3, "C", "c"), notes(2, "B", "b"), notes(1, "A", "a")];
        for new in [
            notes(5, "Release notes", "part-5"),
            notes(4, "Release notes 5", "part-5"),
        ] {
            let mut before = vec![notes(4, "Release notes", "part-4")];
            let mut items = vec![new];
            before.extend(others());
            items.extend(others());
            assert_eq!(mark(FEED, &before, &mut items), 0);
        }
        let same_day = |ids: [u32; 3]| -> Vec<Value> {
            ids.iter()
                .map(|id| {
                    let title = if *id == 2 { "Another" } else { "Release notes" };
                    entry(&format!("{site}/{id}"), title, 1, &format!("Part {id}"))
                })
                .collect()
        };
        assert_eq!(
            mark(FEED, &same_day([1, 2, 4]), &mut same_day([3, 2, 4])),
            0
        );
        // Without a text the addresses have to end alike.
        let plain = |base: &str, end: &str| -> Vec<Value> {
            (1..6)
                .map(|day| entry(&format!("{base}/{day}{end}"), &format!("T{day}"), day, ""))
                .collect()
        };
        let before = plain("https://a.example", "-post");
        assert_eq!(
            mark(FEED, &before, &mut plain("https://b.example/x", "-post")),
            5
        );
        assert_eq!(
            mark(FEED, &before, &mut plain("https://b.example/x", "-other")),
            0
        );
        // One that is still listed cannot have moved.
        let mut both = posts(site, 1..8);
        both.insert(0, posts("https://new.example", 7..8).remove(0));
        let before = posts(site, 1..8);
        assert_eq!(mark(FEED, &before, &mut both), 0);
        // An address that only looks alike: title and date are others.
        let numbered = |ids: std::ops::Range<u32>| -> Vec<Value> {
            ids.map(|id| {
                let link = format!("{site}/show?ref={id}");
                entry(&link, &format!("No. {id}"), id, &format!("Text {id}"))
            })
            .collect()
        };
        assert_eq!(mark(FEED, &numbered(1..6), &mut numbered(6..11)), 0);
    }

    fn on(day: u32) -> DateTime<Utc> {
        let day = format!("2026-12-{day:02}T12:00:00Z");
        crate::text::parse_date_str(&day).expect("a date")
    }

    #[test]
    fn a_longer_list_brings_old_entries() {
        let site = "https://site.example";
        let old = |items: &[Value]| items.iter().filter(|item| is_old(item)).count();
        let mark_old = |before: &[Value], items: &mut [Value]| mark_old(before, items, on(23));
        let before = posts(site, 11..21);
        // Two new ones, eight from behind the old end.
        let mut items = posts(site, 3..23);
        assert_eq!(mark_old(&before, &mut items), 8);
        assert!(!is_old(&items[0]) && !is_old(&items[1]) && is_old(&items[19]));
        // Still marked in the next list, also when it is short again.
        let mut next = posts(site, 4..24);
        assert_eq!(mark_old(&items, &mut next), 0);
        assert_eq!(old(&next), 7);
        let mut short = posts(site, 8..18);
        assert_eq!(mark_old(&next, &mut short), 0);
        assert_eq!(old(&short), 3);
        // A few posts with an old date are posts.
        let mut items = posts(site, 9..21);
        assert_eq!(mark_old(&before, &mut items), 0);
        // So is a list that did not get longer and is sorted by something else.
        let mut items = [posts(site, 1..4), posts(site, 14..21)].concat();
        assert_eq!(mark_old(&before, &mut items), 0);
        assert_eq!(old(&items), 0);
        // The first list, and one without dates, say nothing.
        assert_eq!(mark_old(&[], &mut posts(site, 1..20)), 0);
        let undated = |mut items: Vec<Value>| {
            for item in &mut items {
                item["isoDate"] = json!("");
            }
            items
        };
        let before = undated(posts(site, 11..21));
        assert_eq!(mark_old(&before, &mut undated(posts(site, 1..21))), 0);
    }

    #[test]
    fn an_old_version_of_a_feed_has_no_news() {
        let site = "https://site.example";
        let marked = |items: &[Value]| -> Vec<bool> { items.iter().map(is_old).collect() };
        let before = posts(site, 11..21);
        // All of it is older than what the feed had, however old that is.
        for (days, today) in [(1..11, 21), (1..11, 11), (2..6, 21), (1..12, 21)] {
            let mut items = posts(site, days);
            let unknown = items.len().min(10);
            assert_eq!(mark_old(&before, &mut items, on(today)), unknown, "{today}");
            // Then the site gives its own again: nothing of that is old.
            let mut next = posts(site, 13..23);
            assert_eq!(mark_old(&items, &mut next, on(23)), 0);
            assert!(!next.iter().any(is_old));
        }
        // One was deleted, and an older one takes the last place.
        let deleted = || {
            let mut items = posts(site, 10..21);
            items.remove(4);
            items
        };
        let mut items = deleted();
        assert_eq!(mark_old(&before, &mut items, on(21)), 1);
        assert_eq!(marked(&items)[8..], [false, true]);
        // Within a week it is posted: a front page has stories come and go.
        assert_eq!(mark_old(&before, &mut deleted(), on(16)), 0);
        // One that is not sorted by date has older ones for its own reasons.
        let mut items = deleted();
        items.swap(0, 1);
        assert_eq!(mark_old(&before, &mut items, on(21)), 0);
        let mut mixed = before.clone();
        mixed.swap(0, 1);
        assert_eq!(mark_old(&mixed, &mut deleted(), on(21)), 0);
        // An offer that began earlier and runs.
        let mut items = deleted();
        items[9]["offer"] = json!({ "status": "active" });
        assert_eq!(mark_old(&before, &mut items, on(21)), 0);
        // Nothing older, and lists too short to tell their order.
        assert_eq!(mark_old(&before, &mut posts(site, 12..22), on(23)), 0);
        assert_eq!(
            mark_old(&posts(site, 11..13), &mut posts(site, 1..3), on(23)),
            0
        );
    }

    /// A list whose site, or whose reader, writes addresses and dates in
    /// another way: the Gemini API's changelog in December 2026.
    #[test]
    fn a_list_that_lost_its_dates_or_got_them() {
        let page = "https://site.example/log";
        let list = |anchor: &str, dates: bool| {
            let mut items = posts(page, 1..8);
            for (item, day) in items.iter_mut().zip((1..8).rev()) {
                let link = format!("{page}#{anchor}-{day}");
                item["identityKey"] = json!(format!("log:{anchor}:{day}"));
                item["link"] = json!(link);
                item["guid"] = json!(link);
                if !dates {
                    item["isoDate"] = Value::Null;
                }
            }
            items
        };
        for (then, now) in [(false, true), (true, false)] {
            let (before, mut items) = (list("a", then), list("b", now));
            items.insert(0, entry(&format!("{page}#b-9"), "A new one", 9, "More."));
            if !now {
                items[0]["isoDate"] = Value::Null;
            }
            assert_eq!(mark(page, &before, &mut items), 7, "{then} {now}");
            assert_eq!(former(&items)[0], Vec::<&str>::new());
            // The key, and the one that it had before keys of parsers stayed.
            let known = vec!["log:a:7".to_string(), format!("{page}#{page}#a-7")];
            assert_eq!(former(&items)[1], known);
        }
        // Without dates in both, a title says too little.
        let mut items = list("b", false);
        assert_eq!(mark(page, &list("a", false), &mut items), 0);
        // Two of the same title are told by their texts, and another text
        // under the same title is another entry.
        let (mut before, mut items) = (list("a", false), list("b", true));
        for list in [&mut before, &mut items] {
            list[4]["title"] = list[5]["title"].clone();
        }
        items[2]["contentSnippet"] = json!("Something else happened there.");
        assert_eq!(mark(page, &before, &mut items), 6);
        assert_eq!(former(&items)[4][0], "log:a:3");
    }

    #[test]
    fn what_all_entries_lost() {
        let site = "https://site.example";
        let without = |name: &str, from: usize| {
            let mut items = posts(site, 1..11);
            for item in &mut items[from..] {
                item[name] = Value::Null;
            }
            items
        };
        let before = posts(site, 2..12);
        assert_eq!(lost(&before, &without("isoDate", 0)), ["a date"]);
        assert_eq!(lost(&before, &without("link", 0)), ["a link"]);
        // Said once: the next list is compared with this one.
        assert!(lost(&without("isoDate", 0), &without("isoDate", 0)).is_empty());
        // One has it, half of them had it, or there are too few.
        assert!(lost(&before, &without("isoDate", 1)).is_empty());
        assert!(lost(&without("isoDate", 5), &without("isoDate", 0)).is_empty());
        assert!(lost(&before, &without("isoDate", 0)[..4]).is_empty());
        assert!(lost(&[], &without("isoDate", 0)).is_empty());
    }

    #[test]
    fn plain_addresses() {
        let same = |a: &str, b: &str| {
            assert_eq!(plain(a), plain(b), "{a} {b}");
            assert!(plain(a).is_some());
        };
        same("http://www.Site.example/a/", "https://site.example/a");
        same("https://a.b/?x=1&amp;y=2", "https://a.b/?y=2&x=1#top");
        same("https://a.b/za%C5%BC", "https://a.b/za%c5%bc");
        same("https://a.b/zaż", "https://a.b/za%C5%BC");
        same(
            "https://a.b/c?at_medium=RSS&at_campaign=rss",
            "https://a.b/c?utm_source=x",
        );
        assert_ne!(plain("https://a.b/c?id=1"), plain("https://a.b/c?id=2"));
        assert_ne!(plain("https://a.b/A"), plain("https://a.b/a"));
        assert_eq!(plain("magnet:?xt=urn:btih:1"), None);
        assert_eq!(plain("#514"), None);
    }

    #[test]
    fn on_unless_false() {
        assert!(enabled(&json!({})));
        assert!(enabled(&json!({ "Settings": { "MovedEntries": true } })));
        assert!(!enabled(&json!({ "Settings": { "MovedEntries": false } })));
        let playlist = "https://www.youtube.com/feeds/videos.xml?playlist_id=PLabc";
        assert!(skips_old(&json!({}), FEED));
        assert!(!skips_old(&json!({}), playlist));
        assert!(skips_old(&json!({}), &playlist.replace("PLabc", "UULFabc")));
        let off = json!({ "Settings": { "SkipOldEntries": false } });
        assert!(!skips_old(&off, FEED));
    }
}
