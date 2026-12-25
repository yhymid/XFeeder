//! Videos that play in a Discord post (`Settings.PostVideos`), and the sound
//! files of podcasts behind a button.
//!
//! Discord's gallery plays a video from its address as it shows a picture:
//! MP4, WebM and MOV, not HLS and Ogg. Tried on 2026-12-23: 31 of 36 videos
//! from 27 feeds and 9 of 9 from Bluesky, up to 249 MB; the others are kept
//! from Discord by their sites.
//!
//! An entry gets a `video` when that is what it has to show: it has no
//! picture, or its picture is the video's still. An article with a picture
//! keeps it, and its videos are links in the text (`text::players`). When
//! Discord cannot load a video, its still takes the place again
//! (`deliver::watch_pictures`).
//!
//! Discord plays no sound from an address, so an episode, or an article read
//! aloud, has a second button: "Listen (52 min)".

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use regex::Regex;
use serde_json::{Value, json};
use url::Url;

use crate::js::{self, get, path};
use crate::xmltree::as_list;

static ON: AtomicBool = AtomicBool::new(true);

/// `Settings.PostVideos` (on unless `false`).
pub fn set(root: &Value) {
    let on = get(get(root, "Settings"), "PostVideos") != &json!(false);
    ON.store(on, Ordering::Relaxed);
}

/// The video of an entry, when posts show videos.
pub fn of_entry(entry: &Value) -> Option<&str> {
    js::trimmed_str(get(entry, "video")).filter(|_| ON.load(Ordering::Relaxed))
}

/// Larger ones than this are films (a video podcast, PeerTube).
const LARGEST: f64 = 250e6;

/// Whether Discord plays what is at an address, going by its ending, or by
/// the type the feed gives for one without.
fn plays(address: &str, kind: &str) -> bool {
    const FILES: [&str; 4] = ["mp4", "webm", "mov", "m4v"];
    const TYPES: [&str; 3] = ["video/mp4", "video/webm", "video/quicktime"];
    Url::parse(address).is_ok_and(|url| {
        let file = url.path().rsplit('/').next().unwrap_or("");
        matches!(url.scheme(), "http" | "https")
            && match file.rsplit_once('.') {
                Some((_, end)) => FILES.iter().any(|file| end.eq_ignore_ascii_case(file)),
                // Not a page with a player.
                None => TYPES.contains(&kind) && !crate::parsers::on_youtube(address),
            }
    })
}

/// The first video of a text (`<video>`, its addresses complete) and its
/// still.
pub fn of_html(html: &str) -> Option<(String, Option<String>)> {
    static OPEN: OnceLock<Regex> = OnceLock::new();
    static STILL: OnceLock<Regex> = OnceLock::new();
    let open = OPEN.get_or_init(|| Regex::new(r"(?i)<video(?-u:\b)[^>]*>").expect("static regex"));
    // Ghost has the still as the player's background.
    let still = STILL.get_or_init(|| {
        Regex::new(r#"(?i)\sposter\s*=\s*["']([^"']+)|url\(["']?(https?:[^"')]+)"#)
            .expect("static regex")
    });
    open.find_iter(html).find_map(|tag| {
        let rest = &html[tag.start()..];
        let end = rest.to_ascii_lowercase().find("</video").unwrap_or(0);
        let file = crate::text::media_file(&rest[..end.max(tag.len())], None)?;
        let picture = still.captures_iter(tag.as_str()).find_map(|found| {
            let address = found.iter().skip(1).flatten().next()?.as_str();
            crate::text::first_image_in_html(&format!("<img src=\"{address}\">"))
                .filter(|address| !address.contains("spacer"))
        });
        plays(&file, "").then_some((file, picture))
    })
}

/// The video an entry's own elements name: `<media:content>` (Mastodon),
/// `<enclosure>`, or Atom's link to one.
pub fn of_elements(e: &Value) -> Option<String> {
    let group = get(e, "media:group");
    [
        (get(e, "media:content"), "url"),
        (get(group, "media:content"), "url"),
        (get(e, "enclosure"), "url"),
        (get(e, "link"), "href"),
    ]
    .into_iter()
    .flat_map(|(value, address)| {
        as_list(value).into_iter().filter_map(move |node| {
            let attr = |name: &str| js::trimmed_str(path(node, &["ATTR", name]));
            let kind = attr("type").unwrap_or("").to_ascii_lowercase();
            let video = kind.starts_with("video/")
                || kind.is_empty() && attr("medium").is_some_and(|m| m == "video");
            let size = attr("fileSize").or(attr("length"));
            let size = size.and_then(|size| size.parse::<f64>().ok());
            let address = attr(address)?;
            (video && size.unwrap_or(0.0) <= LARGEST && plays(address, &kind))
                .then(|| address.to_string())
        })
    })
    .next()
}

/// The still of a YouTube video the entry's elements name (Yoast's
/// `<media:content url="https://www.youtube.com/embed/…">`).
pub fn still_of_elements(e: &Value) -> Option<String> {
    as_list(get(e, "media:content"))
        .into_iter()
        .find_map(|node| {
            let player = js::trimmed_str(path(node, &["ATTR", "url"]))?;
            crate::text::first_video_still(&format!("<iframe src=\"{player}\">"))
        })
}

/// The sound file an entry's elements name, `{ "url": …, "seconds": 632 }`.
fn sound(e: &Value) -> Option<Value> {
    let files = [
        (get(e, "enclosure"), "url"),
        (get(e, "media:content"), "url"),
        (get(e, "link"), "href"),
    ];
    let address = files.into_iter().find_map(|(value, address)| {
        as_list(value).into_iter().find_map(|node| {
            let attr = |name: &str| js::trimmed_str(path(node, &["ATTR", name]));
            let kind = attr("type").unwrap_or("").to_ascii_lowercase();
            let file = attr(address).filter(|_| kind.starts_with("audio/"))?;
            let url = Url::parse(file).ok()?;
            matches!(url.scheme(), "http" | "https").then(|| url.to_string())
        })
    })?;
    // "632", "10:32", "01:08:40".
    let length = crate::text::node_text(get(e, "itunes:duration"));
    let seconds = length.trim().split(':').try_fold(0u32, |all, part| {
        all.checked_mul(60)?.checked_add(part.parse().ok()?)
    });
    Some(json!({ "url": address, "seconds": seconds.filter(|s| (1..360_000).contains(s)) }))
}

/// What the button of an entry's sound file says, and its address.
pub fn listen(entry: &Value) -> Option<(String, &Value)> {
    let audio = get(entry, "audio");
    let url = get(audio, "url");
    if !ON.load(Ordering::Relaxed) || !js::truthy(url) {
        return None;
    }
    let minutes = get(audio, "seconds").as_u64().map(|s| (s + 30) / 60);
    let listen = crate::words::pick("Listen", "Posłuchaj");
    let label = match minutes.map(|minutes| (minutes / 60, minutes % 60)) {
        None => listen.to_string(),
        Some((0, minutes)) => format!("{listen} ({} min)", minutes.max(1)),
        Some((hours, 0)) => format!("{listen} ({hours} h)"),
        Some((hours, minutes)) => format!("{listen} ({hours} h {minutes} min)"),
    };
    Some((label, url))
}

/// Sets the `video` of an entry without a picture to the one its elements
/// name, and its `audio`.
pub fn attach_elements(entry: &mut Value, e: &Value) {
    if entry.get("audio").is_none()
        && let Some(file) = sound(e)
    {
        entry["audio"] = file;
    }
    if entry.get("video").is_none()
        && !js::truthy(get(entry, "enclosure"))
        && let Some(file) = of_elements(e)
    {
        entry["video"] = json!(file);
    }
}

/// Sets an entry's `video`, when it has no picture or that of the video.
pub fn attach(entry: &mut Value, html: &str) {
    if entry.get("video").is_some() || !html.contains("<video") && !html.contains("<VIDEO") {
        return;
    }
    let Some((file, still)) = of_html(html) else {
        return;
    };
    let picture = js::trimmed_str(get(entry, "enclosure")).map(str::to_string);
    if picture.is_some() && picture != still {
        return;
    }
    entry["video"] = json!(file);
    if picture.is_none()
        && let Some(still) = still.filter(|_| ON.load(Ordering::Relaxed))
    {
        entry["enclosure"] = json!(still);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_file_and_its_length() {
        let of = |file: Value, length: Value| {
            let mut entry = json!({});
            attach_elements(
                &mut entry,
                &json!({ "enclosure": { "ATTR": file }, "itunes:duration": length }),
            );
            listen(&entry).map(|(label, url)| (label, url.as_str().unwrap_or("").to_string()))
        };
        let file = || json!({ "url": "https://a.example/1.mp3?x=1", "type": "audio/mpeg" });
        let found = |label: &str| Some((label.into(), "https://a.example/1.mp3?x=1".to_string()));
        for (length, label) in [
            (json!("632"), "Listen (11 min)"),
            (json!("01:08:40"), "Listen (1 h 9 min)"),
            (json!("2:00:10"), "Listen (2 h)"),
            (json!("0:20"), "Listen (1 min)"),
            (json!("0"), "Listen"),
            (json!("an hour"), "Listen"),
            (Value::Null, "Listen"),
        ] {
            assert_eq!(of(file(), length), found(label));
        }
        let none = |file: Value| assert_eq!(of(file, Value::Null), None);
        none(json!({ "url": "https://a.example/1.jpg", "type": "image/jpeg" }));
        none(json!({ "url": "ftp://a.example/1.mp3", "type": "audio/mpeg" }));
        none(json!({ "type": "audio/mpeg" }));
    }

    #[test]
    fn a_video_in_the_text() {
        let of = |html: &str| of_html(html).map(|(file, still)| (file, still.unwrap_or_default()));
        let found = |file: &str, still: &str| Some((file.to_string(), still.to_string()));
        for (html, expected) in [
            (
                r#"<p>A</p><video poster="https://a.example/1.jpg" controls><source src="https://a.example/1.mp4"></video>"#,
                found("https://a.example/1.mp4", "https://a.example/1.jpg"),
            ),
            // It's FOSS (Ghost): a spacer, and the still behind it.
            (
                r#"<video src="https://a.example/2.mp4" poster="data:image/gif;base64,R0lGODlhAQAB" style="background: transparent url('https://a.example/2_thumb.jpg') 50% 50% / cover no-repeat;"></video>"#,
                found("https://a.example/2.mp4", "https://a.example/2_thumb.jpg"),
            ),
            (
                r#"<video src="https://a.example/3.webm" poster="https://img.example/v1/1280x720/0a/spacer.png">"#,
                found("https://a.example/3.webm", ""),
            ),
            // The second one is a file Discord plays.
            (
                r#"<video src="https://a.example/4.m3u8"></video><video><source src="https://a.example/5.mp4"></video>"#,
                found("https://a.example/5.mp4", ""),
            ),
            (r#"<video src="5.mp4"></video>"#, None),
            (
                r#"<video></video><source src="https://a.example/6.mp4">"#,
                None,
            ),
        ] {
            assert_eq!(of(html), expected, "{html}");
        }
    }

    #[test]
    fn an_article_keeps_its_picture() {
        let html =
            r#"<video poster="https://a.example/1.jpg" src="https://a.example/1.mp4"></video>"#;
        for (picture, video, after) in [
            (Value::Null, true, json!("https://a.example/1.jpg")),
            (
                json!("https://a.example/1.jpg"),
                true,
                json!("https://a.example/1.jpg"),
            ),
            (
                json!("https://a.example/0.jpg"),
                false,
                json!("https://a.example/0.jpg"),
            ),
        ] {
            let mut entry = json!({ "title": "T", "enclosure": picture });
            attach(&mut entry, html);
            assert_eq!(entry.get("video").is_some(), video, "{picture}");
            assert_eq!(entry["enclosure"], after);
        }
    }

    #[test]
    fn a_video_of_the_entry() {
        let feed = |item: &str| {
            let xml = format!(
                r#"<rss version="2.0" xmlns:media="http://search.yahoo.com/mrss/"><channel><item><title>T</title><link>https://a.example/1</link>{item}</item></channel></rss>"#
            );
            crate::parsers::parse_xml("https://a.example/rss", &crate::parsers::Body::new(xml))
                .remove(0)
        };
        // Mastodon.
        let mastodon = r#"<media:content url="https://files.example/original/1.mp4" type="video/mp4" fileSize="8131232" medium="video"><media:rating scheme="urn:simple">nonadult</media:rating></media:content>"#;
        assert_eq!(
            feed(mastodon)["video"],
            "https://files.example/original/1.mp4"
        );
        let picture =
            r#"<media:content url="https://files.example/2.png" type="image/png" medium="image"/>"#;
        assert!(feed(&format!("{mastodon}{picture}")).get("video").is_none());
        for (item, video) in [
            (
                r#"<enclosure url="https://a.example/2.mp4" type="video/mp4" length="1000"/>"#,
                true,
            ),
            // A film, sound, and what Discord does not play.
            (
                r#"<enclosure url="https://a.example/2.mp4" type="video/mp4" length="900000000"/>"#,
                false,
            ),
            (
                r#"<enclosure url="https://a.example/2.mp3" type="audio/mpeg" length="1000"/>"#,
                false,
            ),
            (
                r#"<enclosure url="https://a.example/2.m3u8" type="video/mp2t" length="0"/>"#,
                false,
            ),
            (
                r#"<media:content url="https://a.example/file/2" type="video/mp4"/>"#,
                true,
            ),
            // Steam Deck HQ: a player, not a file.
            (
                r#"<media:content url="https://www.youtube.com/embed/30QIOR-kMHE" medium="video"/>"#,
                false,
            ),
            (
                r#"<media:content url="https://www.youtube.com/embed/30QIOR-kMHE" type="video/mp4"/>"#,
                false,
            ),
        ] {
            assert_eq!(feed(item).get("video").is_some(), video, "{item}");
        }
        let embed = r#"<media:content url="https://www.youtube.com/embed/30QIOR-kMHE" medium="video"><media:player url="https://www.youtube.com/embed/30QIOR-kMHE"/></media:content>"#;
        assert_eq!(
            feed(embed)["enclosure"],
            "https://i.ytimg.com/vi/30QIOR-kMHE/hqdefault.jpg"
        );
        let atom = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title>T</title><id>1</id><link href="https://a.example/1"/><link rel="enclosure" type="video/mp4" href="https://a.example/3.mp4"/></entry></feed>"#;
        let entry = crate::parsers::parse_atom(
            "https://a.example/atom",
            &crate::parsers::Body::new(atom.into()),
        )
        .remove(0);
        assert_eq!(entry["video"], "https://a.example/3.mp4");
    }
}
