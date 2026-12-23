//! Bluesky posts from the public AppView API, without signing in:
//!
//! ```text
//! https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=bsky.app&filter=posts_no_replies
//! ```
//!
//! `getAuthorFeed` (an account's posts; `filter` = `posts_no_replies`,
//! `posts_with_media`, `posts_and_author_threads` or `posts_with_replies`),
//! `getFeed` (a custom feed, `feed=at://…/app.bsky.feed.generator/…`) and
//! `getListFeed` (`list=at://…/app.bsky.graph.list/…`) all answer
//! `{ "feed": [{ "post", "reason"?, "reply"? }] }`.
//!
//! One entry per post, or per repost with the time of the repost. Bluesky
//! posts have no title: the first line of the text is the title, the text
//! with its links (facets) the body, and the first image (else the video's
//! or the link card's picture) the image. The link card and a quoted post
//! are added under the text. Categories mark `Repost`, `Reply`, `Quote`,
//! `Pinned`, `Video` and `Sensitive` (a moderation label: no image), so
//! `Filters` can drop them.
//!
//! Accounts labelled `!no-unauthenticated` asked apps not to show their
//! posts to people who are not signed in, which is what a Discord or
//! Telegram channel is: their posts are skipped and their quoted text left
//! out.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const METHODS: [&str; 3] = [
    "app.bsky.feed.getAuthorFeed",
    "app.bsky.feed.getFeed",
    "app.bsky.feed.getListFeed",
];

/// Labels after which a post's picture is not shown.
const SENSITIVE: [&str; 5] = ["porn", "sexual", "nudity", "graphic-media", "gore"];

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        matches!(u.scheme(), "https" | "http")
            && u.path()
                .strip_prefix("/xrpc/")
                .is_some_and(|method| METHODS.contains(&method))
    })
}

/// The API answered with a feed (maybe empty).
pub fn answered(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| get(json, "feed").is_array())
}

fn labelled(value: &Value, names: &[&str]) -> bool {
    get(value, "labels")
        .as_array()
        .into_iter()
        .flatten()
        .any(|label| {
            get(label, "val")
                .as_str()
                .is_some_and(|v| names.contains(&v))
        })
}

/// The account asked not to be shown to people who are not signed in.
fn hidden(author: &Value) -> bool {
    labelled(author, &["!no-unauthenticated"])
}

fn http_url(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    let url = url::Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| text.to_string())
}

/// `2026-12-18T18:27:26.546Z`, whatever offset the record used.
fn iso(value: &Value) -> Option<String> {
    let date = chrono::DateTime::parse_from_rfc3339(js::trimmed_str(value)?).ok()?;
    Some(
        date.with_timezone(&chrono::Utc)
            .format("%Y-%m-%dT%H:%M:%S%.3fZ")
            .to_string(),
    )
}

fn handle(author: &Value) -> Option<&str> {
    js::trimmed_str(get(author, "handle"))
        .filter(|h| *h != "handle.invalid")
        .or_else(|| js::trimmed_str(get(author, "did")))
}

/// `Display Name (@handle)`, or `@handle`.
fn name(author: &Value) -> String {
    let at = handle(author).unwrap_or("unknown");
    match js::trimmed_str(get(author, "displayName")) {
        Some(display) => format!("{display} (@{at})"),
        None => format!("@{at}"),
    }
}

/// The web address of a post (`at://did/app.bsky.feed.post/rkey`).
fn post_link(uri: &str, author: &Value) -> Option<String> {
    let rkey = uri.rsplit('/').next().filter(|k| !k.is_empty())?;
    Some(format!(
        "https://bsky.app/profile/{}/post/{rkey}",
        handle(author)?
    ))
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The facets that link somewhere, by byte range, in order and apart.
fn links(text: &str, facets: &Value) -> Vec<(usize, usize, String, bool)> {
    let mut spans: Vec<(usize, usize, String, bool)> = facets
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|facet| {
            let index = get(facet, "index");
            let start = usize::try_from(get(index, "byteStart").as_u64()?).ok()?;
            let end = usize::try_from(get(index, "byteEnd").as_u64()?).ok()?;
            if start >= end
                || end > text.len()
                || !text.is_char_boundary(start)
                || !text.is_char_boundary(end)
            {
                return None;
            }
            let feature = get(facet, "features").as_array()?.first()?;
            let kind = get(feature, "$type").as_str()?;
            let (href, is_link) = match kind {
                "app.bsky.richtext.facet#link" => (http_url(get(feature, "uri"))?, true),
                "app.bsky.richtext.facet#mention" => (
                    format!(
                        "https://bsky.app/profile/{}",
                        js::trimmed_str(get(feature, "did"))?
                    ),
                    false,
                ),
                "app.bsky.richtext.facet#tag" => (
                    format!(
                        "https://bsky.app/hashtag/{}",
                        url::form_urlencoded::byte_serialize(
                            js::trimmed_str(get(feature, "tag"))?.as_bytes()
                        )
                        .collect::<String>()
                    ),
                    false,
                ),
                _ => return None,
            };
            Some((start, end, href, is_link))
        })
        .collect();
    spans.sort_by_key(|s| s.0);
    let mut at = 0;
    spans.retain(|(start, end, ..)| {
        let keep = *start >= at;
        if keep {
            at = *end;
        }
        keep
    });
    spans
}

/// The text as HTML, its facets as links (for `contentText`).
fn html(text: &str, facets: &Value) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (start, end, href, _) in links(text, facets) {
        out.push_str(&escape(&text[at..start]));
        out.push_str(&format!(
            "<a href=\"{}\">{}</a>",
            escape(&href),
            escape(&text[start..end])
        ));
        at = end;
    }
    out.push_str(&escape(&text[at..]));
    out.replace('\n', "<br>")
}

/// The text with shortened links written out (for `contentSnippet`).
fn plain(text: &str, facets: &Value) -> String {
    let mut out = String::with_capacity(text.len() + 64);
    let mut at = 0;
    for (start, end, href, is_link) in links(text, facets) {
        out.push_str(&text[at..start]);
        out.push_str(if is_link { &href } else { &text[start..end] });
        at = end;
    }
    out.push_str(&text[at..]);
    out
}

/// The first picture of an embed view.
fn picture(embed: &Value) -> Option<String> {
    match get(embed, "$type").as_str()? {
        "app.bsky.embed.images#view" => get(embed, "images").as_array()?.iter().find_map(|image| {
            http_url(get(image, "fullsize")).or_else(|| http_url(get(image, "thumb")))
        }),
        "app.bsky.embed.video#view" => http_url(get(embed, "thumbnail")),
        "app.bsky.embed.external#view" => http_url(path(embed, &["external", "thumb"])),
        "app.bsky.embed.recordWithMedia#view" => picture(get(embed, "media")),
        _ => None,
    }
}

/// The other pictures of an images embed (a post has up to four), after
/// the first, which is the entry image: they go in the same gallery.
fn more_pictures(embed: &Value) -> Vec<String> {
    match get(embed, "$type").as_str() {
        Some("app.bsky.embed.images#view") => get(embed, "images")
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|image| {
                http_url(get(image, "fullsize")).or_else(|| http_url(get(image, "thumb")))
            })
            .skip(1)
            .collect(),
        Some("app.bsky.embed.recordWithMedia#view") => more_pictures(get(embed, "media")),
        _ => Vec::new(),
    }
}

/// The quoted post of an embed view (`viewRecord`), if it can be shown.
fn quoted(embed: &Value) -> Option<&Value> {
    let record = match get(embed, "$type").as_str()? {
        "app.bsky.embed.record#view" => get(embed, "record"),
        "app.bsky.embed.recordWithMedia#view" => path(embed, &["record", "record"]),
        _ => return None,
    };
    (get(record, "$type").as_str() == Some("app.bsky.embed.record#viewRecord")).then_some(record)
}

fn external(embed: &Value) -> Option<&Value> {
    match get(embed, "$type").as_str()? {
        "app.bsky.embed.external#view" => Some(get(embed, "external")),
        "app.bsky.embed.recordWithMedia#view" => external(get(embed, "media")),
        _ => None,
    }
}

fn first_line(text: &str, max: usize) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let cut = js::prefix16(line, max);
    Some(if cut.len() == line.len() {
        line.to_string()
    } else {
        let cut = cut
            .rfind(char::is_whitespace)
            .filter(|&i| i > cut.len() / 2)
            .map_or(cut, |i| &cut[..i]);
        format!("{}…", js::trim_end(cut))
    })
}

fn entry(item: &Value) -> Option<(String, Value)> {
    let post = get(item, "post");
    let uri = js::trimmed_str(get(post, "uri"))?;
    let author = get(post, "author");
    if hidden(author) {
        return None;
    }
    let record = get(post, "record");
    let text = js::to_string_or_empty(get(record, "text"));
    let facets = get(record, "facets");
    let embed = get(post, "embed");
    let reason = get(item, "reason");
    let reason_kind = get(reason, "$type").as_str().unwrap_or_default();
    let repost = reason_kind == "app.bsky.feed.defs#reasonRepost";
    let pinned = reason_kind == "app.bsky.feed.defs#reasonPin";
    let link = post_link(uri, author)?;

    let indexed = iso(get(post, "indexedAt"));
    let date = if repost {
        iso(get(reason, "indexedAt")).or(indexed)
    } else {
        // A client may write any createdAt; a future one is the server's.
        match (iso(get(record, "createdAt")), indexed) {
            (Some(created), Some(indexed)) if created > indexed => Some(indexed),
            (created, indexed) => created.or(indexed),
        }
    };

    let mut body = html(&text, facets);
    let mut snippet = plain(&text, facets);
    if let Some(card) = external(embed)
        && let Some(target) = http_url(get(card, "uri"))
        && !snippet.contains(&target)
    {
        let label = js::trimmed_str(get(card, "title")).unwrap_or(&target);
        body.push_str(&format!(
            "<p><a href=\"{}\">{}</a></p>",
            escape(&target),
            escape(label)
        ));
        snippet.push_str(&format!("\n\n{label}: {target}"));
    }
    let quote = quoted(embed);
    if let Some(quote) = quote {
        let quoted_author = get(quote, "author");
        let quoted_uri = js::trimmed_str(get(quote, "uri")).unwrap_or_default();
        if let Some(quoted_link) = post_link(quoted_uri, quoted_author) {
            let who = name(quoted_author);
            let said = if hidden(quoted_author) {
                String::new()
            } else {
                first_line(
                    &js::to_string_or_empty(path(quote, &["value", "text"])),
                    200,
                )
                .unwrap_or_default()
            };
            body.push_str(&format!(
                "<p>↪ <a href=\"{}\">{}</a>{}</p>",
                escape(&quoted_link),
                escape(&who),
                if said.is_empty() {
                    String::new()
                } else {
                    format!(": {}", escape(&said))
                }
            ));
            snippet.push_str(&format!(
                "\n\n↪ {who}{}",
                if said.is_empty() {
                    String::new()
                } else {
                    format!(": {said}")
                }
            ));
        }
    }

    let sensitive = labelled(post, &SENSITIVE);
    let is_video = |e: &Value| get(e, "$type").as_str() == Some("app.bsky.embed.video#view");
    let video = is_video(embed) || is_video(get(embed, "media"));
    let mut categories = Vec::new();
    for (on, name) in [
        (repost, "Repost"),
        (pinned, "Pinned"),
        (!get(record, "reply").is_null(), "Reply"),
        (quote.is_some(), "Quote"),
        (video, "Video"),
        (sensitive, "Sensitive"),
    ] {
        if on {
            categories.push(name);
        }
    }

    let who = name(author);
    let author_line = if repost {
        format!("{who} · 🔁 {}", name(get(reason, "by")))
    } else {
        who.clone()
    };
    // The repost shows in the author line; the title stays the text's first
    // line, which the post then does not repeat.
    let title = first_line(&text, 120).unwrap_or_else(|| format!("Post by {who}"));
    let identity = if repost {
        match js::trimmed_str(get(reason, "uri")) {
            Some(repost_uri) => format!("bluesky:{repost_uri}"),
            None => format!(
                "bluesky:repost:{}:{uri}",
                js::trimmed_str(path(reason, &["by", "did"])).unwrap_or("?")
            ),
        }
    } else {
        format!("bluesky:{uri}")
    };
    let image = (!sensitive).then(|| picture(embed)).flatten();
    let mut entry = json!({
        "title": title,
        "link": link,
        "identityKey": identity,
        "contentSnippet": crate::parsers::snippet(&escape(&snippet).replace('\n', "<br>"), 800),
        "contentText": crate::parsers::rich(&body),
        "isoDate": date,
        "enclosure": image,
        "author": author_line,
        "guid": uri,
        "categories": categories,
    });
    // The file itself: `playlist` is HLS, which Discord does not play. An
    // account on a server of its own keeps the still.
    let film = if is_video(embed) {
        embed
    } else {
        get(embed, "media")
    };
    if video
        && !sensitive
        && let Some(did) = js::trimmed_str(get(author, "did"))
        && let Some(cid) = js::trimmed_str(get(film, "cid"))
    {
        entry["video"] = json!(format!(
            "https://bsky.social/xrpc/com.atproto.sync.getBlob?did={did}&cid={cid}"
        ));
    }
    if image.is_some() {
        let more = more_pictures(embed);
        if !more.is_empty() {
            entry["images"] = json!(more);
        }
    }
    Some((date.unwrap_or_default(), entry))
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let mut entries: Vec<(String, Value)> = get(json, "feed")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(entry)
        .collect();
    // Newest first, as feeds are (a pinned post comes first in the answer).
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = "https://public.api.bsky.app/xrpc/app.bsky.feed.getAuthorFeed?actor=bsky.app&filter=posts_no_replies";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    fn author(handle: &str, name: &str) -> Value {
        json!({ "did": format!("did:plc:{}", handle.replace('.', "")), "handle": handle,
                "displayName": name, "labels": [] })
    }

    // Shaped like the answer of 18.12.2026 (shortened).
    fn answer() -> Value {
        json!({ "feed": [
            { "post": {
                "uri": "at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.post/3n4xmoj7k2c26",
                "author": author("bsky.app", "Bluesky"),
                "record": { "$type": "app.bsky.feed.post", "createdAt": "2026-12-18T18:27:26.546Z",
                    "text": "No cheating. Share the last photo of the sky from your camera roll." },
                "embed": { "$type": "app.bsky.embed.recordWithMedia#view",
                    "media": { "$type": "app.bsky.embed.images#view", "images": [
                        { "thumb": "https://cdn.bsky.app/img/feed_thumbnail/plain/a/b",
                          "fullsize": "https://cdn.bsky.app/img/feed_fullsize/plain/a/b", "alt": "A sunset" }] },
                    "record": { "record": { "$type": "app.bsky.embed.record#viewRecord",
                        "uri": "at://did:plc:v4oh/app.bsky.feed.post/3n4xa7dpjls2r",
                        "author": { "did": "did:plc:v4oh", "handle": "boozybadger.example.com",
                            "displayName": "Col. Boozy Badger",
                            "labels": [{ "val": "!no-unauthenticated" }] },
                        "value": { "text": "No cheating. Share the last photo of the sky." } } } },
                "indexedAt": "2026-12-18T18:27:28.952Z", "labels": [] } },
            { "post": {
                "uri": "at://did:plc:cz73r7iyiqn26upot4jtjdhk/app.bsky.feed.post/3n4swkrfzrs2x",
                "author": author("xkcd.com", "Randall Munroe"),
                "record": { "$type": "app.bsky.feed.post", "createdAt": "2026-12-16T21:40:59.656Z",
                    "facets": [{ "features": [{ "$type": "app.bsky.richtext.facet#link",
                        "uri": "https://xkcd.com/3338/" }], "index": { "byteEnd": 53, "byteStart": 39 } }],
                    "text": "Internet Friends\n\nView full comic at: \nxkcd.com/3338/" },
                "embed": { "$type": "app.bsky.embed.images#view", "images": [
                    { "thumb": "https://cdn.bsky.app/img/feed_thumbnail/plain/c/d",
                      "fullsize": "https://cdn.bsky.app/img/feed_fullsize/plain/c/d", "alt": "Comic" }] },
                "indexedAt": "2026-12-16T21:41:00.042Z", "labels": [] },
              "reason": { "$type": "app.bsky.feed.defs#reasonRepost", "by": author("bsky.app", "Bluesky"),
                "uri": "at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.repost/3n4sxguvf7r2v",
                "indexedAt": "2026-12-16T21:56:42.946Z" } },
            { "post": {
                "uri": "at://did:plc:hidden/app.bsky.feed.post/1",
                "author": { "did": "did:plc:hidden", "handle": "hidden.example.com",
                    "labels": [{ "val": "!no-unauthenticated" }] },
                "record": { "text": "Not for logged-out apps", "createdAt": "2026-12-17T10:00:00Z" },
                "indexedAt": "2026-12-17T10:00:01Z" } }
        ], "cursor": "2026-12-16T21:56:42.783Z" })
    }

    #[test]
    fn posts_reposts_and_quotes() {
        let items = parse(FEED, &body(answer()));
        assert_eq!(items.len(), 2, "the hidden account's post is skipped");
        let post = &items[0];
        assert_eq!(
            post["title"],
            "No cheating. Share the last photo of the sky from your camera roll."
        );
        assert_eq!(
            post["link"],
            "https://bsky.app/profile/bsky.app/post/3n4xmoj7k2c26"
        );
        assert_eq!(
            post["identityKey"],
            "bluesky:at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.post/3n4xmoj7k2c26"
        );
        assert_eq!(post["isoDate"], "2026-12-18T18:27:26.546Z");
        assert_eq!(
            post["enclosure"],
            "https://cdn.bsky.app/img/feed_fullsize/plain/a/b"
        );
        assert_eq!(post["author"], "Bluesky (@bsky.app)");
        assert_eq!(post["categories"], json!(["Quote"]));
        // The quoted account asked not to be shown: its words are left out.
        let snippet = post["contentSnippet"].as_str().unwrap();
        assert!(
            snippet.contains("↪ Col. Boozy Badger (@boozybadger.example.com)"),
            "{snippet}"
        );
        assert!(!snippet.contains("sky."), "{snippet}");

        let repost = &items[1];
        assert_eq!(repost["title"], "Internet Friends");
        assert_eq!(
            repost["identityKey"],
            "bluesky:at://did:plc:z72i7hdynmk6r22z27h6tvur/app.bsky.feed.repost/3n4sxguvf7r2v"
        );
        assert_eq!(repost["isoDate"], "2026-12-16T21:56:42.946Z");
        assert_eq!(
            repost["author"],
            "Randall Munroe (@xkcd.com) · 🔁 Bluesky (@bsky.app)"
        );
        assert_eq!(repost["categories"], json!(["Repost"]));
        let snippet = repost["contentSnippet"].as_str().unwrap();
        assert!(snippet.contains("https://xkcd.com/3338/"), "{snippet}");
        let text = repost["contentText"].as_str().unwrap();
        assert!(text.contains("(https://xkcd.com/3338/)"), "{text}");
    }

    #[test]
    fn cards_videos_labels_and_dates() {
        let item = |post: Value| json!({ "feed": [{ "post": post }] });
        let base = |embed: Value, labels: Value, created: &str| {
            json!({ "uri": "at://did:plc:a/app.bsky.feed.post/k1", "author": author("a.example.com", "A"),
                "record": { "text": "Look at this", "createdAt": created,
                            "reply": null },
                "embed": embed, "indexedAt": "2026-12-18T10:00:00.000Z", "labels": labels })
        };
        let card = json!({ "$type": "app.bsky.embed.external#view", "external": {
            "uri": "https://example.com/story", "title": "A story", "thumb": "https://cdn.bsky.app/t" } });
        let items = parse(
            FEED,
            &body(item(base(card, json!([]), "2026-12-18T09:00:00Z"))),
        );
        assert_eq!(items[0]["enclosure"], "https://cdn.bsky.app/t");
        assert!(
            items[0]["contentSnippet"]
                .as_str()
                .unwrap()
                .contains("A story: https://example.com/story")
        );
        assert_eq!(items[0]["isoDate"], "2026-12-18T09:00:00.000Z");
        // A date ahead of the server's is the server's.
        let video = json!({ "$type": "app.bsky.embed.video#view", "cid": "bafk1",
            "playlist": "https://video.bsky.app/p.m3u8", "thumbnail": "https://video.bsky.app/t.jpg" });
        let quoting =
            json!({ "$type": "app.bsky.embed.recordWithMedia#view", "media": video, "record": {} });
        for embed in [&video, &quoting] {
            let post = base(embed.clone(), json!([]), "2026-12-18T09:00:00Z");
            let items = parse(FEED, &body(item(post)));
            assert_eq!(items[0]["enclosure"], "https://video.bsky.app/t.jpg");
            assert_eq!(
                items[0]["video"],
                "https://bsky.social/xrpc/com.atproto.sync.getBlob?did=did:plc:aexamplecom&cid=bafk1"
            );
        }
        let items = parse(
            FEED,
            &body(item(base(
                video,
                json!([{ "val": "graphic-media" }]),
                "2030-01-01T00:00:00Z",
            ))),
        );
        assert_eq!(items[0]["isoDate"], "2026-12-18T10:00:00.000Z");
        assert_eq!(items[0]["categories"], json!(["Video", "Sensitive"]));
        assert!(
            items[0]["enclosure"].is_null() && items[0].get("video").is_none(),
            "no picture for a labelled post"
        );
    }

    #[test]
    fn broken_facets_are_ignored() {
        let text = "Zażółć gęślą jaźń https://a.example";
        // 1..3 ends inside "ż" (not a char boundary), 0..400 is past the end,
        // 27..44 is the address and 30..44 overlaps it.
        let facets = json!([
            { "index": { "byteStart": 1, "byteEnd": 3 }, "features": [{ "$type": "app.bsky.richtext.facet#link", "uri": "https://x.example" }] },
            { "index": { "byteStart": 0, "byteEnd": 400 }, "features": [{ "$type": "app.bsky.richtext.facet#link", "uri": "https://y.example" }] },
            { "index": { "byteStart": 27, "byteEnd": 44 }, "features": [{ "$type": "app.bsky.richtext.facet#link", "uri": "https://a.example" }] },
            { "index": { "byteStart": 30, "byteEnd": 44 }, "features": [{ "$type": "app.bsky.richtext.facet#link", "uri": "https://z.example" }] }
        ]);
        assert_eq!(plain(text, &facets), text);
        assert!(
            html(text, &facets).contains("<a href=\"https://a.example\">https://a.example</a>")
        );
        assert!(!html(text, &facets).contains("z.example"));
    }

    #[test]
    fn every_picture_of_a_post_is_kept() {
        let images = |n: usize| -> Value {
            (1..=n)
                .map(|i| {
                    json!({ "thumb": format!("https://cdn.bsky.app/t/{i}"),
                                 "fullsize": format!("https://cdn.bsky.app/f/{i}") })
                })
                .collect()
        };
        let item = |embed: Value, labels: Value| {
            json!({ "post": { "uri": "at://did:plc:a/app.bsky.feed.post/1",
                "author": author("a.example", "A"),
                "record": { "text": "Photos", "createdAt": "2026-12-18T10:00:00Z" },
                "embed": embed, "labels": labels } })
        };
        let three = json!({ "$type": "app.bsky.embed.images#view", "images": images(3) });
        let (_, post) = entry(&item(three.clone(), json!([]))).unwrap();
        assert_eq!(post["enclosure"], "https://cdn.bsky.app/f/1");
        assert_eq!(
            post["images"],
            json!(["https://cdn.bsky.app/f/2", "https://cdn.bsky.app/f/3"])
        );
        // With a quote around them, too.
        let quoted = json!({ "$type": "app.bsky.embed.recordWithMedia#view", "media": three });
        assert_eq!(
            entry(&item(quoted, json!([]))).unwrap().1["images"]
                .as_array()
                .unwrap()
                .len(),
            2
        );
        // One picture: only the image. A sensitive post: none.
        let one = json!({ "$type": "app.bsky.embed.images#view", "images": images(1) });
        assert!(
            entry(&item(one, json!([])))
                .unwrap()
                .1
                .get("images")
                .is_none()
        );
        let porn = json!([{ "val": "porn" }]);
        let hidden = entry(&item(
            json!({ "$type": "app.bsky.embed.images#view", "images": images(2) }),
            porn,
        ))
        .unwrap()
        .1;
        assert!(hidden["enclosure"].is_null() && hidden.get("images").is_none());
    }

    #[test]
    fn only_the_feed_methods() {
        assert!(is_api(FEED));
        assert!(is_api(
            "https://public.api.bsky.app/xrpc/app.bsky.feed.getFeed?feed=at://did:plc:x/app.bsky.feed.generator/y"
        ));
        assert!(is_api(
            "https://public.api.bsky.app/xrpc/app.bsky.feed.getListFeed?list=at://did:plc:x/app.bsky.graph.list/y"
        ));
        assert!(!is_api(
            "https://public.api.bsky.app/xrpc/app.bsky.actor.getProfile?actor=bsky.app"
        ));
        assert!(!is_api("https://bsky.app/profile/bsky.app"));
        assert!(!is_api("https://bsky.app/profile/bsky.app/rss"));
        let empty = body(json!({ "feed": [] }));
        assert!(answered(&empty));
        assert!(parse(FEED, &empty).is_empty());
        assert!(!answered(&body(
            json!({ "error": "InvalidRequest", "message": "Profile not found" })
        )));
    }
}
