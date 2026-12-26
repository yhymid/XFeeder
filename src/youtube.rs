//! YouTube channel and playlist addresses as feeds.
//!
//! YouTube's feeds live at `https://www.youtube.com/feeds/videos.xml`, but
//! people copy a channel's or a playlist's page. Pages that name their
//! channel are read as its feed without fetching them:
//!
//! ```text
//! https://www.youtube.com/channel/UC…           → ?channel_id=UC…  (all uploads)
//! https://www.youtube.com/channel/UC…/videos    → ?playlist_id=UULF…  (videos, no Shorts)
//! https://www.youtube.com/channel/UC…/shorts    → ?playlist_id=UUSH…  (Shorts)
//! https://www.youtube.com/channel/UC…/streams   → ?playlist_id=UULV…  (live streams)
//! https://www.youtube.com/playlist?list=PL…     → ?playlist_id=PL…
//! ```
//!
//! An `@handle`, `/c/…` or `/user/…` page does not show its channel's id in
//! the address: the page is fetched once, its feed link (far past the
//! `<head>` the usual feed discovery reads) gives the id, and the answer is
//! kept with the feed's saved state, so later checks read the feed directly
//! (a channel page is about 2.5 MB, its feed about 20 KB). With
//! `Settings.FindFeeds: false` it is remembered only while XFeeder runs.
//!
//! The feed's own address is the entry history's key, as with any feed
//! found through its page.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const FEED: &str = "https://www.youtube.com/feeds/videos.xml";

/// Which uploads of a channel a page shows, and so which feed holds them.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Tab {
    All,
    Videos,
    Shorts,
    Live,
}

fn tab(segment: Option<&str>) -> Option<Tab> {
    match segment {
        None | Some("featured") => Some(Tab::All),
        Some("videos") => Some(Tab::Videos),
        Some("shorts") => Some(Tab::Shorts),
        Some("streams") => Some(Tab::Live),
        // Playlists, posts, …: no feed of uploads.
        _ => None,
    }
}

fn channel_id(id: &str) -> bool {
    id.len() == 24
        && id.starts_with("UC")
        && id[2..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn feed_of(id: &str, tab: Tab) -> String {
    let rest = &id[2..];
    match tab {
        Tab::All => format!("{FEED}?channel_id={id}"),
        Tab::Videos => format!("{FEED}?playlist_id=UULF{rest}"),
        Tab::Shorts => format!("{FEED}?playlist_id=UUSH{rest}"),
        Tab::Live => format!("{FEED}?playlist_id=UULV{rest}"),
    }
}

/// The path segments of a YouTube page address, or `None` for any other.
fn segments(url: &url::Url) -> Option<Vec<&str>> {
    if !matches!(url.scheme(), "http" | "https")
        || !matches!(
            url.host_str(),
            Some("www.youtube.com" | "youtube.com" | "m.youtube.com")
        )
    {
        return None;
    }
    Some(url.path_segments()?.filter(|s| !s.is_empty()).collect())
}

/// The tab of a channel page named by handle or name (`@handle`, `/c/…`,
/// `/user/…`), whose id only the page itself shows.
fn named_page(url: &str) -> Option<Tab> {
    let parsed = url::Url::parse(url).ok()?;
    let parts = segments(&parsed)?;
    match parts.as_slice() {
        [handle, rest @ ..] if handle.starts_with('@') && handle.len() > 1 && rest.len() <= 1 => {
            tab(rest.first().copied())
        }
        ["c" | "user", name, rest @ ..] if !name.is_empty() && rest.len() <= 1 => {
            tab(rest.first().copied())
        }
        _ => None,
    }
}

/// Whether `url` is a channel page whose feed only the page itself shows.
pub fn is_named_page(url: &str) -> bool {
    named_page(url).is_some()
}

static REMEMBERED: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);

/// The feed of a YouTube page address that names its channel or playlist,
/// or of a named channel page already looked up; `None` for any other
/// address (and for a named page not looked up yet: its page is fetched).
pub fn feed_url(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let parts = segments(&parsed)?;
    match parts.as_slice() {
        ["playlist"] => {
            let list = parsed
                .query_pairs()
                .find(|(key, _)| key == "list")
                .map(|(_, value)| value.into_owned())?;
            (!list.is_empty()
                && list
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'))
            .then(|| format!("{FEED}?playlist_id={list}"))
        }
        ["channel", id, rest @ ..] if channel_id(id) && rest.len() <= 1 => {
            Some(feed_of(id, tab(rest.first().copied())?))
        }
        _ => REMEMBERED
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(url)
            .cloned(),
    }
}

/// The feed of a named channel page (`@handle`, `/c/…`, `/user/…`) from
/// the page itself: its feed link names the channel's id.
pub fn feed_in_page(url: &str, html: &str) -> Option<String> {
    static ID: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"feeds/videos\.xml\?channel_id=(UC[A-Za-z0-9_-]{22})(?-u:\b)")
            .expect("static regex")
    });
    let tab = named_page(url)?;
    let id = ID.captures(html)?.get(1)?.as_str();
    Some(feed_of(id, tab))
}

/// Remember the feed a named channel page led to, so the next check reads
/// the feed directly. Other addresses are not kept.
pub fn remember(url: &str, feed: &str) {
    if !is_named_page(url) {
        return;
    }
    let mut remembered = REMEMBERED.lock().unwrap_or_else(|e| e.into_inner());
    // A config names a few channels; a thousand means pages that come and go.
    if remembered.len() >= 1_000 {
        remembered.clear();
    }
    remembered.insert(url.to_string(), feed.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "UCBR8-60-B28hp2BmDPdntcQ";

    #[test]
    fn channel_and_playlist_pages_are_their_feeds() {
        assert_eq!(
            feed_url(&format!("https://www.youtube.com/channel/{ID}")).as_deref(),
            Some("https://www.youtube.com/feeds/videos.xml?channel_id=UCBR8-60-B28hp2BmDPdntcQ")
        );
        for (tab, playlist) in [("videos", "UULF"), ("shorts", "UUSH"), ("streams", "UULV")] {
            assert_eq!(
                feed_url(&format!("https://m.youtube.com/channel/{ID}/{tab}/")),
                Some(format!(
                    "https://www.youtube.com/feeds/videos.xml?playlist_id={playlist}BR8-60-B28hp2BmDPdntcQ"
                ))
            );
        }
        assert_eq!(
            feed_url("https://www.youtube.com/playlist?list=PLbpi6ZahtOH6Blw3RGYpWkSByi_T7Rygb")
                .as_deref(),
            Some(
                "https://www.youtube.com/feeds/videos.xml?playlist_id=PLbpi6ZahtOH6Blw3RGYpWkSByi_T7Rygb"
            )
        );
        // Not a feed of uploads, not a channel id, not YouTube, the feed itself.
        assert!(feed_url(&format!("https://www.youtube.com/channel/{ID}/playlists")).is_none());
        assert!(feed_url("https://www.youtube.com/channel/UCshort").is_none());
        assert!(feed_url(&format!("https://example.com/channel/{ID}")).is_none());
        assert!(feed_url("https://www.youtube.com/playlist?list=a%26b").is_none());
        assert!(
            feed_url(&format!(
                "https://www.youtube.com/feeds/videos.xml?channel_id={ID}"
            ))
            .is_none()
        );
        assert!(feed_url("https://www.youtube.com/watch?v=89N5SRdfMGA").is_none());
    }

    #[test]
    fn named_pages_are_looked_up_once() {
        let page = "https://www.youtube.com/@NamedTest/videos";
        let html = format!(
            "<html><head></head><body>{}<link rel=\"alternate\" type=\"application/rss+xml\" title=\"RSS\" href=\"https://www.youtube.com/feeds/videos.xml?channel_id={ID}\"></body></html>",
            "x".repeat(300_000)
        );
        assert!(feed_url(page).is_none());
        let feed = feed_in_page(page, &html).unwrap();
        assert_eq!(
            feed,
            "https://www.youtube.com/feeds/videos.xml?playlist_id=UULFBR8-60-B28hp2BmDPdntcQ"
        );
        remember(page, &feed);
        assert_eq!(feed_url(page).as_deref(), Some(feed.as_str()));
        // /c/ and /user/ pages too; other pages are neither read nor kept.
        assert!(feed_in_page("https://www.youtube.com/c/Name", &html).is_some());
        assert!(feed_in_page("https://www.youtube.com/user/Name/shorts", &html).is_some());
        assert!(feed_in_page("https://www.youtube.com/@Name/community", &html).is_none());
        assert!(feed_in_page("https://www.youtube.com/watch?v=x", &html).is_none());
        remember("https://example.com/blog", "https://example.com/feed");
        assert!(feed_url("https://example.com/blog").is_none());
    }
}
