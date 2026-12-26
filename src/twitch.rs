//! Who is live on Twitch: `https://www.twitch.tv/NAME`, the page of a channel.
//!
//! Twitch has no feeds, and its API wants an application of one's own. But
//! the page of a channel says for search engines whether it is on the air
//! (`BroadcastEvent` with `isLiveBroadcast`), since when and with which title,
//! and for those who share it which game: "RERUN: The MongolZ vs. MOUZ |
//! Streaming counter-strike for 279 viewers." A broadcast is one entry, from
//! its beginning. When the connection of a streamer breaks and is back within
//! half an hour, it is the same broadcast.
//!
//! The same page has its last videos or clips: `https://www.twitch.tv/NAME#list`
//! (`page_list.rs`). The page of its videos says nothing (2026-12-26).

use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::js::{self, get};
use crate::ld;
use crate::parsers::Body;
use crate::words::pick;

/// So long after it was seen on the air last, a channel that is there again
/// goes on with the same broadcast.
const BREAK_MINUTES: i64 = 30;

/// The channel whose page this is.
pub fn channel(url: &str) -> Option<String> {
    // Pages of the site, not of anybody.
    const PAGES: [&str; 24] = [
        "about",
        "activate",
        "bits",
        "clips",
        "directory",
        "downloads",
        "drops",
        "friends",
        "inventory",
        "jobs",
        "login",
        "p",
        "prime",
        "products",
        "search",
        "settings",
        "signup",
        "store",
        "subscriptions",
        "team",
        "turbo",
        "user",
        "videos",
        "wallet",
    ];
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?;
    // (Its last videos are asked for: `page_list.rs`.)
    if url.fragment() == Some("list") {
        return None;
    }
    if !matches!(host, "twitch.tv" | "www.twitch.tv" | "m.twitch.tv") {
        return None;
    }
    let mut parts = url.path_segments()?.filter(|part| !part.is_empty());
    let name = parts.next()?.to_ascii_lowercase();
    let is_name = (2..=25).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !PAGES.contains(&name.as_str());
    (is_name && parts.next().is_none()).then_some(name)
}

fn is_live(event: &Value) -> bool {
    match get(event, "isLiveBroadcast") {
        Value::Bool(live) => *live,
        said => said
            .as_str()
            .is_some_and(|said| said.to_ascii_lowercase().ends_with("true")),
    }
}

/// Whether the page of a channel came without the words for search engines.
/// Twitch gives such a one now and then (4 of 26 on 2026-12-26), and the whole
/// one a moment later.
pub fn is_bare(url: &str, html: &str) -> bool {
    channel(url).is_some() && crate::og_image::metas(html, &["og:url"]).is_empty()
}

/// The page of a channel, whether it is on the air or not.
pub fn answered(url: &str, body: &Body) -> bool {
    let Some(name) = channel(url) else {
        return false;
    };
    let owns = |property: &str, value: &str| {
        let said = crate::og_image::metas(&body.text, &[property]);
        said.iter()
            .any(|said| said.to_ascii_lowercase().ends_with(value))
    };
    owns("og:url", &format!("twitch.tv/{name}")) || owns("og:profile:username", &name)
}

/// The game in "TITLE | Streaming counter-strike for 279 viewers.", which has
/// it in small letters.
fn game(shared: &str) -> Option<String> {
    static GAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\| Streaming (.+?)(?: for [0-9][0-9.,]* viewers?)?\.?$").expect("static regex")
    });
    const SMALL: [&str; 9] = ["a", "an", "and", "for", "in", "of", "on", "the", "to"];
    let shared = crate::text::decode_entities(shared);
    let name = GAME.captures(shared.trim())?[1].to_string();
    let words = name.split(' ').enumerate().map(|(at, word)| {
        if at > 0 && SMALL.contains(&word) {
            return word.to_string();
        }
        // "counter-strike", "(im)possible"
        let mut begins = true;
        let letters = word.chars().map(|c| {
            let c = if begins {
                c.to_uppercase().next().unwrap_or(c)
            } else {
                c
            };
            begins = !(c.is_alphanumeric() || matches!(c, '\'' | '’'));
            c
        });
        letters.collect()
    });
    let name = words.collect::<Vec<String>>().join(" ");
    // (Numbers of Rome: "hades ii".)
    let ends = [
        " Ii", " Iii", " Iv", " Vi", " Vii", " Viii", " Ix", " Xi", " Xii", " Xiv", " Xvi",
    ];
    Some(match ends.iter().find(|end| name.ends_with(**end)) {
        Some(end) => format!("{}{}", &name[..name.len() - end.len()], end.to_uppercase()),
        None => name,
    })
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    let Some(name) = channel(url) else {
        return Vec::new();
    };
    let data: Vec<Value> = ld::in_page(&body.text).collect();
    let live = data.iter().find_map(|value| {
        ld::find(value, &|thing: &Value| {
            is_live(thing) || is_live(ld::first(get(thing, "publication")))
        })
    });
    let Some(video) = live else {
        return Vec::new();
    };
    let event = match ld::first(get(video, "publication")) {
        event if is_live(event) => event,
        _ => video,
    };
    let start = [get(event, "startDate"), get(video, "uploadDate")];
    let start = start
        .into_iter()
        .filter_map(js::trimmed_str)
        .find_map(crate::text::parse_date_str);
    let Some(start) = start.map(crate::text::iso) else {
        return Vec::new();
    };
    // Whose channel it is, as written by its owner.
    let owner = data
        .iter()
        .find_map(|value| ld::find(value, &|thing: &Value| ld::is(thing, &["ProfilePage"])));
    let owner = owner.map(|page| ld::name(ld::first(get(page, "mainEntity"))));
    let owner = owner
        .filter(|owner| !owner.is_empty())
        .unwrap_or_else(|| name.clone());
    let shared = crate::og_image::metas(&body.text, &["og:description", "description"]);
    let game = shared.first().and_then(|said| game(said));
    // (Its name is the channel's, and its description the title.)
    let title = ld::text(get(video, "description"));
    let on_air = pick("is live", "nadaje na żywo");
    let title = match title.is_empty() {
        true => format!("{owner} {on_air}"),
        false => format!("{owner} {on_air}: {title}"),
    };
    let key = format!("https://www.twitch.tv/{name}#{start}");
    let text = game
        .as_ref()
        .map(|game| format!("**{}:** {game}", pick("Category", "Kategoria")));
    let at = crate::text::parse_date_str(&start).map_or(0, |at| at.timestamp());
    let mut categories = vec![json!("Live")];
    categories.extend(game.iter().map(|game| json!(game)));
    vec![json!({
        "title": title,
        "link": format!("https://www.twitch.tv/{name}"),
        "guid": key,
        "identityKey": key,
        "isoDate": start,
        "author": owner,
        "contentSnippet": game.clone().unwrap_or_default(),
        "contentText": text.unwrap_or_default(),
        "categories": categories,
        // (A picture of now: another one with every broadcast.)
        "enclosure": format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{name}-1280x720.jpg?start={at}"),
        "sign": "🔴",
    })]
}

/// The broadcast of now next to the one of the last check that had one
/// (off the air nothing is saved): after a short break it is still that.
pub fn since(before: &[Value], mut items: Vec<Value>, now: &str) -> Vec<Value> {
    let time = |entry: &Value, field: &str| {
        let time = js::trimmed_str(get(entry, field))?;
        crate::text::parse_date_str(time).map(|time| time.timestamp())
    };
    let Some(item) = items.first_mut() else {
        return items;
    };
    if let Some(last) = before.first()
        && let (Some(seen), Some(start)) = (time(last, "seenAt"), time(item, "isoDate"))
        && start - seen < BREAK_MINUTES * 60
    {
        for field in ["guid", "identityKey", "isoDate"] {
            item[field] = last[field].clone();
        }
    }
    item["seenAt"] = json!(now);
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    const URL: &str = "https://www.twitch.tv/Somebody";

    fn page(shared: &str, more: &str) -> Body {
        Body::new(format!(
            r#"<html><head><title>Somebody - Twitch</title><meta property="og:url" content="https://www.twitch.tv/somebody"/>
            <meta name="description" content="{shared}"/><meta property="og:description" content="{shared}"/>
            <script type="application/ld+json">{{"@context":"http://schema.org","@graph":[
            {{"@type":"ProfilePage","name":"SomeBody - Twitch","mainEntity":{{"@type":"Person","name":"SomeBody","alternateName":"somebody"}}}},
            {{"@type":"ItemList","itemListElement":[{{"@type":"VideoObject","name":"Vibes","description":"Watch SomeBody's clip of Music on Twitch!","uploadDate":"2026-12-01T00:00:00Z"}}]}}{more}]}}</script></head></html>"#
        ))
    }

    /// As on 2026-12-26 (eslcs, lofigirl).
    fn live(title: &str, game: &str, start: &str) -> Body {
        page(
            &format!("{title} | Streaming {game}."),
            &format!(
                r#",{{"@type":"VideoObject","name":"SomeBody - Twitch","description":"{title}","uploadDate":"{start}",
                "thumbnailUrl":["https://static-cdn.jtvnw.net/previews-ttv/live_user_somebody-80x45.jpg"],
                "publication":{{"@type":"BroadcastEvent","isLiveBroadcast":true,"startDate":"{start}","endDate":"2027-01-01T00:00:00Z"}}}}"#
            ),
        )
    }

    #[test]
    fn a_page_without_its_words() {
        let bare = "<!DOCTYPE html><html><head><title>Twitch</title></head><body></body></html>";
        assert!(is_bare(URL, bare) && !is_bare(&format!("{URL}/videos"), bare));
        assert!(!is_bare(URL, &page("About me", "").text));
    }

    #[test]
    fn pages_of_channels() {
        for (url, name) in [
            (URL, Some("somebody")),
            ("https://m.twitch.tv/some_body1/", Some("some_body1")),
            ("https://www.twitch.tv/directory", None),
            ("https://www.twitch.tv/somebody/videos", None),
            ("https://www.twitch.tv/somebody#list", None),
            ("https://www.twitch.tv/", None),
            ("https://player.twitch.tv/somebody", None),
        ] {
            assert_eq!(channel(url).as_deref(), name, "{url}");
        }
    }

    #[test]
    fn a_channel_on_the_air_and_off() {
        let off = page(
            "SomeBody streams live on Twitch! Check out their videos",
            "",
        );
        assert!(answered(URL, &off) && parse(URL, &off).is_empty());
        assert!(!answered(URL, &Body::new("<html>Sorry</html>".into())));
        let start = "2026-12-26T18:00:00Z";
        let title = "Christmas marathon! | Day 2";
        let read = parse(
            URL,
            &live(title, "baldur&#x27;s gate 3 for 1,279 viewers", start),
        );
        assert_eq!(
            read,
            [json!({
                "title": "SomeBody is live: Christmas marathon! | Day 2",
                "link": "https://www.twitch.tv/somebody",
                "guid": "https://www.twitch.tv/somebody#2026-12-26T18:00:00.000Z",
                "identityKey": "https://www.twitch.tv/somebody#2026-12-26T18:00:00.000Z",
                "isoDate": "2026-12-26T18:00:00.000Z",
                "author": "SomeBody",
                "contentSnippet": "Baldur's Gate 3",
                "contentText": "**Category:** Baldur's Gate 3",
                "categories": ["Live", "Baldur's Gate 3"],
                "enclosure": "https://static-cdn.jtvnw.net/previews-ttv/live_user_somebody-1280x720.jpg?start=1798308000",
                "sign": "🔴",
            })]
        );
        crate::words::in_polish(|| {
            let read = parse(URL, &live("", "music", start));
            assert_eq!(read[0]["title"], "SomeBody nadaje na żywo");
        });
    }

    #[test]
    fn games_in_small_letters() {
        for (shared, name) in [
            (
                "A | Streaming counter-strike for 279 viewers.",
                Some("Counter-Strike"),
            ),
            (
                "A | Streaming league of legends for 1 viewer.",
                Some("League of Legends"),
            ),
            ("Radio | Streaming music.", Some("Music")),
            ("Run | Streaming hades ii.", Some("Hades II")),
            (
                "A | B | Streaming the last of us part i.",
                Some("The Last of Us Part I"),
            ),
            ("SomeBody streams live on Twitch!", None),
        ] {
            assert_eq!(game(shared).as_deref(), name, "{shared}");
        }
    }

    #[test]
    fn a_short_break_is_the_same_broadcast() {
        let on = |start: &str| parse(URL, &live("Show", "music", start));
        let key = |list: &[Value]| list[0]["identityKey"].as_str().unwrap().to_string();
        let first = since(&[], on("2026-12-26T18:00:00Z"), "2026-12-26T18:03:00Z");
        let still = since(&first, on("2026-12-26T18:00:00Z"), "2026-12-26T20:00:00Z");
        assert_eq!(key(&still), key(&first));
        // Off for some minutes, and back with another beginning.
        let back = since(&still, on("2026-12-26T20:12:00Z"), "2026-12-26T20:15:00Z");
        assert_eq!(key(&back), key(&first));
        assert_eq!(back[0]["isoDate"], "2026-12-26T18:00:00.000Z");
        // The next evening.
        let next = since(&back, on("2026-12-27T18:00:00Z"), "2026-12-27T18:01:00Z");
        assert_ne!(key(&next), key(&first));
        assert_eq!(next.len(), 1);
    }
}
