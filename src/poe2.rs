//! Posts in the forum of Path of Exile 2 (Grinding Gear Games): its patch
//! notes and news.
//!
//! ```text
//! https://pathofexile2.com/internal-api/community/posts?limit=20&offset=0&sort=new&tags%5B%5D=patch-notes
//! ```
//!
//! Since its full release in December 2026 the game has a forum of its own;
//! the thread that had the patch notes on www.pathofexile.com says that all
//! of them are there now. It is a program without a feed, whose pages read
//! this list. Tags: `patch-notes` and `announcement` (the news) are the
//! developer's, `discussion`, `feedback`, `support` and others the players'.
//!
//! A post has its number, title, time, author, tags, in news a picture
//! (`thumbnail`) and a first paragraph (`leadIn`), and its text as the
//! document of an editor (ProseMirror): nodes with a type, attributes and
//! what is in them, which become HTML here.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

const SITE: &str = "https://pathofexile2.com";
const GAME: &str = "Path of Exile 2";
/// How deep the nodes of a document may be nested.
const DEEPEST: usize = 40;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|url| {
        let host = url.host_str().unwrap_or("");
        host.trim_start_matches("www.") == "pathofexile2.com"
            && url.path().trim_end_matches('/') == "/internal-api/community/posts"
    })
}

/// The list of posts with a tag (none: all posts), newest first.
pub fn list(tag: Option<&str>) -> String {
    let tag = tag.map_or(String::new(), |tag| format!("&tags%5B%5D={tag}"));
    format!("{SITE}/internal-api/community/posts?limit=20&offset=0&sort=new{tag}")
}

/// The forum answered with a list (maybe empty).
pub fn answered(body: &Body) -> bool {
    let list = body.json.as_ref();
    list.is_some_and(|json| get(json, "data").is_array())
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let posts = get(json, "data").as_array().into_iter().flatten();
    let mut entries: Vec<(String, Value)> = posts.filter_map(entry).collect();
    // (A pinned one would stand on top.)
    entries.sort_by(|a, b| b.0.cmp(&a.0));
    entries.into_iter().map(|(_, entry)| entry).collect()
}

fn entry(post: &Value) -> Option<(String, Value)> {
    let id = get(post, "id").as_u64()?;
    let title = js::trimmed_str(get(post, "title"))?;
    let date = js::trimmed_str(get(post, "createTime")).and_then(crate::text::parse_date_str);
    let date = date.map(crate::text::iso);
    let mut html = String::new();
    write(get(post, "content"), &mut html, 0);
    let lead = js::trimmed_str(get(post, "leadIn"));
    let picture = |address: &str| address.starts_with("https://").then(|| address.to_string());
    let image = js::trimmed_str(get(post, "thumbnail"))
        .and_then(picture)
        .or_else(|| crate::text::first_image_in_html(&html));
    // "Natalia_GGG#0000"
    let author = js::trimmed_str(path(post, &["author", "name"])).map(|name| {
        let (own, number) = name.split_once('#').unwrap_or((name, ""));
        match number.bytes().all(|b| b.is_ascii_digit()) {
            true => own,
            false => name,
        }
    });
    let tags = get(post, "tags").as_array().into_iter().flatten();
    let tags: Vec<&str> = tags
        .filter_map(|tag| js::trimmed_str(get(tag, "title")))
        .collect();
    let link = format!("{SITE}/community/post/{id}");
    let entry = json!({
        "title": title,
        "link": link,
        "identityKey": format!("poe2:{id}"),
        "contentSnippet": match lead {
            Some(lead) => crate::parsers::snippet(&escape(lead), 500),
            None => crate::parsers::snippet(&html, 500),
        },
        "contentText": crate::parsers::rich(&html),
        "whole": true,
        "isoDate": date,
        "enclosure": image,
        "author": author,
        "guid": link,
        "subject": GAME,
        "categories": tags,
    });
    Some((date.unwrap_or_default(), entry))
}

/// A node of a document, with all in it, as HTML.
fn write(node: &Value, out: &mut String, depth: usize) {
    if depth > DEEPEST {
        return;
    }
    let attribute = |name: &str| js::trimmed_str(path(node, &["attrs", name]));
    let inside = |out: &mut String| {
        for node in get(node, "content").as_array().into_iter().flatten() {
            write(node, out, depth + 1);
        }
    };
    let mut around = |open: &str, close: &str| {
        out.push_str(open);
        inside(out);
        out.push_str(close);
    };
    match get(node, "type").as_str().unwrap_or("") {
        "paragraph" => around("<p>", "</p>"),
        "heading" => {
            let level = path(node, &["attrs", "level"]).as_u64().unwrap_or(2);
            let level = level.clamp(1, 6);
            around(&format!("<h{level}>"), &format!("</h{level}>"));
        }
        "bulletList" => around("<ul>", "</ul>"),
        "orderedList" => {
            let start = path(node, &["attrs", "start"]).as_u64().unwrap_or(1);
            around(&format!("<ol start=\"{start}\">"), "</ol>");
        }
        "listItem" => around("<li>", "</li>"),
        "blockquote" => around("<blockquote>", "</blockquote>"),
        "codeBlock" => around("<pre>", "</pre>"),
        "table" => around("<table>", "</table>"),
        "tableRow" => around("<tr>", "</tr>"),
        "tableHeader" => around("<th>", "</th>"),
        "tableCell" => around("<td>", "</td>"),
        "hardBreak" => out.push_str("<br>"),
        "horizontalRule" => out.push_str("<hr>"),
        "image" => {
            if let Some(address) = attribute("src") {
                out.push_str(&format!("<img src=\"{}\">", escape(address)));
            }
        }
        "youtube" => {
            if let Some(id) = attribute("src").and_then(video) {
                let player = format!("https://www.youtube.com/embed/{id}");
                out.push_str(&format!("<iframe src=\"{player}\"></iframe>"));
            }
        }
        // The page shows it in the reader's own time.
        "datetime" => {
            if let Some(date) = attribute("date").and_then(crate::text::parse_date_str) {
                out.push_str(&date.format("%Y-%m-%d %H:%M UTC").to_string());
            }
        }
        "text" => {
            let text = escape(get(node, "text").as_str().unwrap_or(""));
            let marks = get(node, "marks").as_array().into_iter().flatten();
            out.push_str(&marks.fold(text, marked));
        }
        // The document itself, a part that the reader opens, and what there
        // may be one day.
        _ => inside(out),
    }
}

fn marked(text: String, mark: &Value) -> String {
    let tag = match get(mark, "type").as_str().unwrap_or("") {
        "bold" => "b",
        "italic" => "i",
        "underline" => "u",
        "strike" => "s",
        "code" => "code",
        "link" => {
            return match js::trimmed_str(path(mark, &["attrs", "href"])) {
                Some(address) => format!("<a href=\"{}\">{text}</a>", escape(address)),
                None => text,
            };
        }
        _ => return text,
    };
    format!("<{tag}>{text}</{tag}>")
}

/// The id of a video: "https://youtu.be/DxPKg25nyac", also with something
/// behind it that is no part of the address.
fn video(address: &str) -> Option<&str> {
    let places = ["youtu.be/", "watch?v=", "/embed/", "/shorts/", "/live/"];
    let (_, id) = places.iter().find_map(|at| address.split_once(at))?;
    let part = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    let id = id.get(..11)?;
    id.bytes().all(part).then_some(id)
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Value {
        json!({ "type": "text", "text": text })
    }

    fn with(kind: &str, inside: Value) -> Value {
        json!({ "type": kind, "attrs": { "textAlign": null }, "content": inside })
    }

    // Posts of December 2026, shortened.
    fn posts() -> Body {
        let item = |said: Value| with("listItem", json!([with("paragraph", json!([said]))]));
        let hotfix = with(
            "doc",
            json!([
                { "type": "heading", "attrs": { "id": null, "level": 2 }, "content": [text("1.0.1 Hotfix 5")] },
                with("bulletList", json!([item(text("Fixed a crash with <Rage>.")), item(text("Fixed a tent."))])),
                { "type": "paragraph", "attrs": { "textAlign": null } },
                { "type": "spoiler", "content": [with("paragraph", json!([
                    { "type": "text", "text": "Unique Items", "marks": [{ "type": "bold" }] }]))] },
            ]),
        );
        let gift = with(
            "doc",
            json!([
                with("paragraph", json!([
                    text("Free until "),
                    { "type": "datetime", "attrs": { "date": "2027-01-08T10:59:00.000Z", "timezone": null } },
                    { "type": "hardBreak" },
                    { "type": "text", "text": "the shop", "marks": [
                        { "type": "bold" }, { "type": "link", "attrs": { "href": "https://pathofexile2.com/purchase" } }] },
                    text(".")])),
                { "type": "image", "attrs": { "src": "https://web.poecdn.com/public/news/Knight1.png " } },
                { "type": "youtube", "attrs": { "src": "https://youtu.be/uZ6XjYw4bS4\u{fffc}http" } },
            ]),
        );
        let author = json!({ "name": "Natalia_GGG#0000", "staff": true });
        let list = json!({ "data": [
            { "id": 23006, "title": "Happy Holidays!", "type": "announcement", "author": author,
              "createTime": "2026-12-24T21:05:07+00:00", "leadIn": "A box & more.",
              "thumbnail": "https://web.poecdn.com/public/news/Xmas.jpg", "content": gift,
              "tags": [{ "id": "announcement", "title": "News" }], "commentCount": 132 },
            { "id": 26966, "title": "1.0.1 Hotfix 5", "type": "patch_notes", "author": author,
              "createTime": "2026-12-25T00:29:12+00:00", "content": hotfix,
              "tags": [{ "id": "patch-notes", "title": "Patch Notes" }], "commentCount": 78 },
            { "id": null, "title": "none" }
        ], "meta": { "pagination": { "total": 2 } } });
        Body::new(list.to_string())
    }

    #[test]
    fn patch_notes_and_news() {
        let url = list(Some("patch-notes"));
        assert_eq!(
            url,
            "https://pathofexile2.com/internal-api/community/posts?limit=20&offset=0&sort=new&tags%5B%5D=patch-notes"
        );
        let items = crate::parsers::finish(&url, parse(&url, &posts()));
        assert_eq!(items.len(), 2);
        let (hotfix, news) = (&items[0], &items[1]);
        assert_eq!(hotfix["title"], "1.0.1 Hotfix 5");
        assert_eq!(
            hotfix["link"],
            "https://pathofexile2.com/community/post/26966"
        );
        assert_eq!(hotfix["identityKey"], "poe2:26966");
        assert_eq!(hotfix["isoDate"], "2026-12-25T00:29:12.000Z");
        assert_eq!(hotfix["author"], "Natalia_GGG");
        assert_eq!(hotfix["categories"], json!(["Patch Notes"]));
        assert_eq!(hotfix["subject"], GAME);
        assert_eq!(
            hotfix["contentText"],
            "• Fixed a crash with <Rage>.\n• Fixed a tent.\n\n**Unique Items**"
        );
        assert_eq!(hotfix["enclosure"], Value::Null);
        assert_eq!(news["contentSnippet"], "A box & more.");
        assert_eq!(
            news["enclosure"],
            "https://web.poecdn.com/public/news/Xmas.jpg"
        );
        assert_eq!(
            news["contentText"],
            "Free until 2027-01-08 10:59 UTC\n\
             [the shop](https://pathofexile2.com/purchase).\n\
             [YouTube video](https://youtu.be/uZ6XjYw4bS4)"
        );
        assert!(answered(&posts()));
        assert!(!answered(&Body::new("{\"error\":1}".into())));
    }

    #[test]
    fn documents_without_end_and_other_addresses() {
        let mut node = text("x");
        for _ in 0..200 {
            node = with("blockquote", json!([node]));
        }
        let mut out = String::new();
        write(&node, &mut out, 0);
        assert!(!out.contains('x') && out.len() < 2_000);
        assert_eq!(
            video("https://www.youtube.com/watch?v=DxPKg25nyac&t=1"),
            Some("DxPKg25nyac")
        );
        assert_eq!(video("https://youtu.be/short"), None);
        assert_eq!(video("https://vimeo.com/1"), None);
        assert!(!is_api("https://pathofexile2.com/community/post/1"));
        assert!(!is_api("https://example.com/internal-api/community/posts"));
        assert!(parse("https://example.com/x.json", &posts()).is_empty());
    }
}
