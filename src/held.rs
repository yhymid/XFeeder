//! What comes in during a channel's quiet hours (`QuietHours.Collect`).
//!
//! Without it the channel is not checked in the window, and a feed that keeps
//! only its last entries has dropped some when the window ends: on 26 December
//! 2026 the lists of deals of mydealz, dealabs, hotukdeals, Slickdeals and
//! Pepper went back 1 to 4 hours. With it the feeds are checked as always,
//! nothing is posted, and what they have waits next to their saved entries,
//! for each channel, until the first check after the window has posted it.
use std::collections::HashMap;

use serde_json::{Value, json};

use crate::text::entry_identity;

/// So many entries of a feed wait in one channel, the latest ones.
const MOST: usize = 1_000;

/// Under which name the entries wait in the store of feeds.
pub fn place(channel: &str, url: &str) -> String {
    format!("held:{channel}|{url}")
}

/// Whether a source tells what came in, one after the other. What is the
/// case now (giveaways, warnings in force, who is live) is asked for when the
/// window ends: what is over by then is no news. Steam's own lists and the
/// builds of a game remember what they had.
pub fn is_log(url: &str) -> bool {
    !(crate::free_games::is_api(url)
        || crate::free_games::sale_page(url).is_some()
        || crate::gog::ask(url).is_some()
        || crate::steam_wishlist::is_url(url)
        || crate::steam_lists::chart_page(url).is_some()
        || crate::steam_lists::is_api(url)
        || crate::steam_new::is_studio(url)
        || crate::steam_new::is_api(url)
        || crate::steam_new::api_address(url).is_some()
        || crate::steam_calendar::is_page(url)
        || crate::calendar::is_known(url)
        || crate::steam_pics::is_url(url)
        || crate::steam_free::country(url).is_some()
        || crate::alarms::is_warnings(url)
        || crate::service_status::is_status(url)
        || crate::twitch::channel(url).is_some()
        || crate::gamepass::is_list(url)
        || crate::trouble::is_url(url))
}

/// What a feed has now, and what it had earlier and has no more. An entry
/// that is in both is the new one; what an earlier check noted on it (an old
/// one that came back, another address than before) stays.
pub fn joined(mut now: Vec<Value>, before: Vec<Value>) -> Vec<Value> {
    if before.is_empty() {
        return now;
    }
    let mut places: HashMap<String, usize> = HashMap::new();
    for (index, entry) in now.iter().enumerate() {
        for known in crate::moved::former_identities(entry) {
            places.entry(known.to_string()).or_insert(index);
        }
        places.insert(entry_identity(entry, false), index);
    }
    for entry in before {
        let place = places.get(&entry_identity(&entry, false));
        let Some(same) = place.and_then(|index| now.get_mut(*index)) else {
            now.push(entry);
            continue;
        };
        if let (Some(same), Value::Object(entry)) = (same.as_object_mut(), entry) {
            for (name, value) in entry {
                same.entry(name).or_insert(value);
            }
        }
    }
    now.truncate(MOST);
    now
}

/// When an entry came in (ms).
const CAME_IN: &str = "cameIn";

/// The entries as they wait: each with the time it came in.
pub fn noted(mut entries: Vec<Value>, now: i64) -> Vec<Value> {
    for entry in entries.iter_mut().filter_map(Value::as_object_mut) {
        entry.entry(CAME_IN).or_insert(json!(now));
    }
    entries
}

/// The moment at which rules about the age of an entry look at it
/// (`Filters.MaxAgeHours`, `Settings.RepostGuard`): what was fresh when it came
/// in is not old because the digest is on Friday.
pub fn looked_at(entry: &Value, now: i64) -> i64 {
    entry.get(CAME_IN).and_then(Value::as_i64).unwrap_or(now)
}

/// The entries of a feed whose address was corrected: an identity made with
/// the address (`json_list`) has the new one, as in the history.
pub fn readdressed(mut entries: Vec<Value>, old: &str, new: &str) -> Vec<Value> {
    for entry in &mut entries {
        if let Some(key) = entry.get_mut("identityKey") {
            *key = crate::histories::readdressed(json!([key]), old, new)[0].take();
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_there_is_kept() {
        let entry = |n: u32, title: &str| json!({ "link": format!("https://a.example/{n}"), "title": title });
        let mut old = entry(2, "Two");
        old["oldEntry"] = json!(true);
        let mut elsewhere = json!({ "link": "https://a.example/moved/1", "title": "One" });
        elsewhere["formerIdentity"] = json!(["https://a.example/1"]);
        let had = vec![old, entry(1, "One"), entry(0, "Zero")];
        let all = joined(
            vec![entry(3, "Three"), entry(2, "Two, again"), elsewhere],
            had,
        );
        let titles: Vec<&str> = all.iter().filter_map(|e| e["title"].as_str()).collect();
        assert_eq!(titles, ["Three", "Two, again", "One", "Zero"]);
        assert_eq!(all[1]["oldEntry"], true);
        assert_eq!(all[2]["link"], "https://a.example/moved/1");
        // Nothing waits: as it came.
        assert_eq!(joined(vec![entry(1, "One")], Vec::new()).len(), 1);
        let many = |from: u32| (from..from + 800).map(|n| entry(n, "")).collect::<Vec<_>>();
        let all = joined(many(1_000), many(1));
        assert_eq!((all.len(), &all[800]), (MOST, &entry(1, "")));
    }

    #[test]
    fn when_an_entry_came_in() {
        let entry = json!({ "link": "https://a.example/1" });
        let first = noted(vec![entry.clone()], 1_000);
        assert_eq!(looked_at(&first[0], 5_000), 1_000);
        // It is still listed at the next check.
        let next = noted(joined(vec![entry.clone()], first), 2_000);
        assert_eq!(looked_at(&next[0], 5_000), 1_000);
        assert_eq!(looked_at(&entry, 5_000), 5_000);
    }

    #[test]
    fn a_feed_at_a_corrected_address() {
        let entries = vec![
            json!({ "title": "One", "identityKey": "https://a.example/v1/list#7" }),
            json!({ "title": "Two", "link": "https://a.example/v1/list/2" }),
        ];
        let entries = readdressed(entries, "https://a.example/v1/list", "https://b.example/v2");
        assert_eq!(entries[0]["identityKey"], "https://b.example/v2#7");
        assert_eq!(entries[1]["link"], "https://a.example/v1/list/2");
    }

    #[test]
    fn a_list_of_what_is_now_is_no_log() {
        for url in [
            "https://www.pepper.pl/rss/hot",
            "https://github.com/a/b/releases.atom",
            "https://store.steampowered.com/feeds/news/app/730/",
            "https://www.youtube.com/@somebody",
            "https://www.olx.pl/elektronika/",
            "https://archlinux.org/packages/extra/x86_64/mesa/",
        ] {
            assert!(is_log(url), "{url}");
        }
        for url in [
            "https://store-site-backend-static.ak.epicgames.com/freeGamesPromotions",
            "https://www.gog.com/#giveaway",
            "https://danepubliczne.imgw.pl/api/data/warningsmeteo",
            "https://discordstatus.com/api/v2/summary.json",
            "https://www.twitch.tv/somebody",
            "https://partner.steamgames.com/doc/marketing/upcoming_events",
            "https://store.steampowered.com/search/?filter=popularnew#new",
            "steampics://730",
            "steampics://free",
            "xfeeder://problems",
        ] {
            assert!(!is_log(url), "{url}");
        }
    }
}
