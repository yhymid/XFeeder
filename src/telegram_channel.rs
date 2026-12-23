//! Posts of a public Telegram channel, from the page Telegram shows to a
//! browser, without an account or a bot:
//!
//! ```text
//! https://t.me/s/durov      (or https://t.me/durov)
//! ```
//!
//! The page has the newest 20 posts or so; `?q=%23tag` (or any words) gives
//! only the ones that match. Groups, private channels and those that turned
//! the preview off have no such page.
//!
//! One entry per post. Telegram posts have no title: the first line is the
//! title, or what the post is when it has no text (the link card's title, a
//! file's name, a poll's question, "Channel: video"). The first picture is
//! the image, the others of an album follow it. A link card, a file and a
//! poll's answers are added under the text; what a spoiler hides stays
//! hidden. Categories mark `Forwarded`, `Reply`, `Video`, `Poll` and `File`,
//! so `Filters` can drop them. Messages of the channel itself (a new photo,
//! a pinned post) are left out.
use std::sync::OnceLock;

use regex::Regex;
use scraper::{ElementRef, Html, Selector};
use serde_json::{Value, json};
use url::Url;

use crate::js;
use crate::parsers::Body;

/// First parts of a `t.me` address that are no channels.
const NOT_NAMES: [&str; 22] = [
    "addemoji",
    "addlist",
    "addstickers",
    "addtheme",
    "boost",
    "call",
    "confirmphone",
    "contact",
    "giftcode",
    "invoice",
    "joinchat",
    "login",
    "nft",
    "proxy",
    "setlanguage",
    "share",
    "socks",
    "stars",
    "store",
    "story",
    "telegrampassport",
    "username",
];

/// The channel's name and whether the address is its page (`/s/…`).
fn channel(url: &Url) -> Option<(&str, bool)> {
    if !matches!(url.scheme(), "https" | "http") {
        return None;
    }
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host);
    let parts: Vec<&str> = url
        .path_segments()?
        .filter(|part| !part.is_empty())
        .collect();
    let (name, page) = match (host, parts.as_slice()) {
        ("t.me" | "telegram.me", ["s", name]) => (*name, true),
        ("t.me" | "telegram.me", [name]) => (*name, false),
        (host, []) => (host.strip_suffix(".t.me")?, false),
        _ => return None,
    };
    let known = name.len() >= 4
        && name.starts_with(|c: char| c.is_ascii_alphabetic())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !NOT_NAMES.contains(&name.to_ascii_lowercase().as_str());
    known.then_some((name, page))
}

pub fn is_page(url: &str) -> bool {
    Url::parse(url).is_ok_and(|url| channel(&url).is_some())
}

/// The address of the page with the posts, for a channel's other addresses.
pub fn feed_url(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    let (name, page) = channel(&parsed)?;
    if page && parsed.host_str() == Some("t.me") {
        return None;
    }
    let query = parsed.query().filter(|query| query.starts_with("q="));
    Some(match query {
        Some(query) => format!("https://t.me/s/{name}?{query}"),
        None => format!("https://t.me/s/{name}"),
    })
}

/// Telegram answered with the channel's page. Without one it leads to the
/// "open in Telegram" page of the name.
pub fn answered(body: &Body) -> bool {
    body.text.contains("tgme_channel_info") || body.text.contains("tgme_channel_history")
}

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

fn find<'a>(element: ElementRef<'a>, selector: &str) -> Vec<ElementRef<'a>> {
    Selector::parse(selector)
        .map(|selector| element.select(&selector).collect())
        .unwrap_or_default()
}

fn text(element: ElementRef, selector: &str) -> Option<String> {
    let found = find(element, selector).into_iter().next()?;
    let text = js::collapse_ws(&found.text().collect::<String>());
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The address in an element's `background-image`.
fn picture(element: ElementRef) -> Option<String> {
    static URL: OnceLock<Regex> = OnceLock::new();
    let style = element.value().attr("style")?;
    let found = re(&URL, r#"background-image:\s*url\(['"]?([^'")]+)"#).captures(style)?;
    let address = found.get(1)?.as_str();
    match address.strip_prefix("//") {
        Some(rest) => Some(format!("https://{rest}")),
        None => address.starts_with("https://").then(|| address.to_string()),
    }
}

/// A post's text as plain HTML: emoji are pictures with the character behind
/// them in bold, hashtags link to a search of the page.
fn cleaned(html: &str) -> String {
    static EMOJI: OnceLock<Regex> = OnceLock::new();
    static CUSTOM: OnceLock<Regex> = OnceLock::new();
    static SPOILER: OnceLock<Regex> = OnceLock::new();
    static HASHTAG: OnceLock<Regex> = OnceLock::new();
    let html = re(&SPOILER, r"(?s)<tg-spoiler[^>]*>.*?</tg-spoiler>").replace_all(html, "▮▮▮");
    let html = re(
        &EMOJI,
        r#"(?s)<i class="emoji"[^>]*>(?:<b>)?(.*?)(?:</b>)?</i>"#,
    )
    .replace_all(&html, "$1");
    let html = re(&CUSTOM, r"</?tg-emoji[^>]*>").replace_all(&html, "");
    re(&HASHTAG, r#"(?s)<a href="\?q=[^>]*>(.*?)</a>"#)
        .replace_all(&html, "$1")
        .into_owned()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The first line that says something: not only hashtags or a date.
fn first_line(text: &str, max: usize) -> Option<String> {
    static DATE: OnceLock<Regex> = OnceLock::new();
    let date = re(
        &DATE,
        r"(?i)^(?:[a-z]{3,9}\.? [0-9]{1,2}|[0-9]{1,2} [a-z]{3,9}\.?),?(?: [0-9]{4})?,?(?: [-–])? ?[0-9]{1,2}:[0-9]{2}(?: ?[ap]m)?(?: [a-z]{2,4})?$",
    );
    let lines = || text.lines().map(str::trim).filter(|line| !line.is_empty());
    let says = |line: &&str| {
        !date.is_match(line) && !line.split_whitespace().all(|word| word.starts_with('#'))
    };
    let line = lines().find(says).or_else(|| lines().next())?;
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

fn entry(message: ElementRef) -> Option<Value> {
    if message.value().classes().any(|c| c == "service_message") {
        return None;
    }
    let link = format!("https://t.me/{}", message.value().attr("data-post")?);
    let date = find(message, ".tgme_widget_message_date time[datetime]")
        .first()
        .and_then(|time| time.value().attr("datetime"))
        .and_then(crate::text::parse_date_str)
        .map(crate::text::iso);
    let owner = text(message, ".tgme_widget_message_owner_name").unwrap_or_default();
    // (A reply shows the text it answers with another class.)
    let mut html = find(message, ".tgme_widget_message_text.js-message_text")
        .first()
        .map(|text| cleaned(&text.inner_html()))
        .unwrap_or_default();
    let said = crate::text::html_to_text(&html);
    let mut title = first_line(&said, 120);

    let card = find(message, "a.tgme_widget_message_link_preview[href]")
        .into_iter()
        .next();
    if let Some(card) = card {
        let target = card.value().attr("href").unwrap_or_default();
        let name = text(card, ".link_preview_title")
            .or_else(|| text(card, ".link_preview_site_name"))
            .unwrap_or_else(|| target.to_string());
        // Only an address was posted: the card says what is there.
        let bare = said.split_whitespace().all(|word| word.contains("://"));
        if bare {
            title = Some(name.clone());
            html = text(card, ".link_preview_description")
                .map(|text| format!("<p>{}</p>", escape(&text)))
                .unwrap_or_default();
        }
        let web = target.starts_with("https://") || target.starts_with("http://");
        // The text may have the address with `www.` or a slash at the end.
        let address = target.split_once("://").map_or("", |(_, rest)| rest);
        let address = address.strip_prefix("www.").unwrap_or(address);
        let linked = html.contains(&escape(address.trim_end_matches('/')));
        if web && (bare || !linked) {
            html.push_str(&format!(
                "<p><a href=\"{}\">{}</a></p>",
                escape(target),
                escape(&name)
            ));
        }
    }

    let mut categories = Vec::new();
    for file in find(message, ".tgme_widget_message_document_wrap") {
        let Some(name) = text(file, ".tgme_widget_message_document_title") else {
            continue;
        };
        let size = text(file, ".tgme_widget_message_document_extra");
        let line = match size {
            Some(size) => format!("📎 {name} ({size})"),
            None => format!("📎 {name}"),
        };
        html.push_str(&format!("<p>{}</p>", escape(&line)));
        title = title.or(Some(name));
        categories.push("File");
    }
    if let Some(question) = text(message, ".tgme_widget_message_poll_question") {
        let answers: String = find(message, ".tgme_widget_message_poll_option_text")
            .into_iter()
            .map(|answer| js::collapse_ws(&answer.text().collect::<String>()))
            .map(|answer| format!("<li>{}</li>", escape(answer.trim())))
            .collect();
        html.push_str(&format!("<p>{}</p><ul>{answers}</ul>", escape(&question)));
        title = title.or(Some(question));
        categories.push("Poll");
    }

    let shown = "a.tgme_widget_message_photo_wrap, i.tgme_widget_message_video_thumb, \
                 i.tgme_widget_message_roundvideo_thumb, i.tgme_widget_message_sticker";
    let mut images: Vec<String> = find(message, shown)
        .into_iter()
        .filter_map(picture)
        .collect();
    if let Some(card) = card.filter(|_| images.is_empty()) {
        let on_card =
            "i.link_preview_image, i.link_preview_right_image, i.link_preview_video_thumb";
        images.extend(find(card, on_card).into_iter().find_map(picture));
    }
    let has = |selector: &str| !find(message, selector).is_empty();
    let video = has(".tgme_widget_message_video_player, .tgme_widget_message_roundvideo_player");
    let forwarded = text(message, ".tgme_widget_message_forwarded_from");
    for (on, name) in [
        (forwarded.is_some(), "Forwarded"),
        (has(".tgme_widget_message_reply"), "Reply"),
        (video, "Video"),
    ] {
        if on {
            categories.push(name);
        }
    }
    let voice = has(".tgme_widget_message_voice_player");
    let sticker = has(".tgme_widget_message_sticker_wrap");
    // "Please open Telegram to view this post" is all that the page says.
    // (It says so in posts that it shows, too.)
    let elsewhere = title.is_none()
        && html.is_empty()
        && images.is_empty()
        && !(video || voice || sticker)
        && has(".message_media_not_supported");
    if elsewhere {
        categories.push("Telegram only");
        html.push_str("<p>Only Telegram itself shows this post.</p>");
    }
    let title = title.unwrap_or_else(|| {
        let what = if video {
            "video"
        } else if voice {
            "voice message"
        } else if sticker {
            "sticker"
        } else if images.len() > 1 {
            "photos"
        } else if !images.is_empty() {
            "photo"
        } else {
            "post"
        };
        format!("{owner}: {what}")
    });
    // "Forwarded from NASA": the author line says who wrote it.
    let from = forwarded
        .as_deref()
        .and_then(|from| from.strip_prefix("Forwarded from"))
        .map(str::trim)
        .filter(|from| !from.is_empty());
    let signed = text(message, ".tgme_widget_message_from_author").filter(|name| *name != owner);
    let author = match (from, signed) {
        (Some(from), _) => format!("{owner} · ↪ {from}"),
        (None, Some(signed)) => format!("{owner} · {signed}"),
        (None, None) => owner,
    };
    let mut images = images.into_iter();
    let mut entry = json!({
        "title": title,
        "link": link,
        "guid": link,
        "contentSnippet": crate::parsers::snippet(&html, 800),
        "contentText": crate::parsers::rich(&html),
        "isoDate": date,
        "enclosure": images.next(),
        "author": author,
        "categories": categories,
    });
    let more: Vec<String> = images.collect();
    if !more.is_empty() {
        entry["images"] = json!(more);
    }
    Some(entry)
}

/// What changes in the page without a new post: views, reactions,
/// subscribers, tokens of links and the time it took to make.
pub const VOLATILE: &str = concat!(
    r#"(?s) data-view="[^"]*"|\?tme=\w+|<!-- page generated [^>]*-->"#,
    r#"|<span class="(?:tgme_widget_message_views|counter_value)">[^<]*</span>"#,
    r#"|<div class="tgme_widget_message_reactions.*?</div>"#,
    r#"|<div class="tgme_header_counter">[^<]*</div>"#,
);

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) || !body.text.contains("tgme_widget_message") {
        return Vec::new();
    }
    let page = Html::parse_document(&body.text);
    // The page has the newest post last.
    find(page.root_element(), ".tgme_widget_message[data-post]")
        .into_iter()
        .rev()
        .filter_map(entry)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://t.me/s/example";

    /// A post as the page of 23.12.2026 has it (shortened).
    fn message(id: u32, inside: &str) -> String {
        format!(
            r##"<div class="tgme_widget_message_wrap js-widget_message_wrap"><div class="tgme_widget_message text_not_supported_wrap js-widget_message" data-post="Example/{id}" data-view="eyJj{id}">
  <div class="tgme_widget_message_bubble">
    <div class="tgme_widget_message_author accent_color"><a class="tgme_widget_message_owner_name" href="https://t.me/Example"><span dir="auto">Example &amp; Co</span></a></div>{inside}
    <div class="tgme_widget_message_footer"><div class="tgme_widget_message_info short"><span class="tgme_widget_message_views">4.2{id}K</span><a class="tgme_widget_message_date" href="https://t.me/Example/{id}"><time class="time" datetime="2026-12-20T10:{id:02}:05+00:00">10:00</time></a></div></div>
  </div></div></div>"##
        )
    }

    fn text(html: &str) -> String {
        format!(r#"<div class="tgme_widget_message_text js-message_text" dir="auto">{html}</div>"#)
    }

    fn page(messages: &[String]) -> Body {
        Body::new(format!(
            r#"<!DOCTYPE html><html><head><title>Example – Telegram</title></head><body><div class="tgme_header_counter">12.3K subscribers</div><section class="tgme_channel_history js-message_history">{}</section></body></html><!-- page generated in 67.52ms -->"#,
            messages.concat()
        ))
    }

    const EMOJI: &str = r#"<tg-emoji emoji-id="5388755604976186348"><i class="emoji" style="background-image:url('//telegram.org/img/emoji/40/F09F92AA.png')"><b>💪</b></i></tg-emoji>"#;

    fn photo(name: &str) -> String {
        format!(
            r#"<a class="tgme_widget_message_photo_wrap 5377 1252" href="https://t.me/Example/1" style="width:800px;background-image:url('https://cdn4.telesco.pe/file/{name}.jpg')"><div class="tgme_widget_message_photo"></div></a>"#
        )
    }

    #[test]
    fn posts_become_entries() {
        let messages = [
            message(
                1,
                &text(&format!(
                    r##"<b>Version 2.0 is out {EMOJI}</b><br/><br/>With <a href="https://example.com/x" onclick="return confirm('Open this link?')" target="_blank">many things</a> and <tg-spoiler>a secret</tg-spoiler>.<br/><a href="?q=%23release">#release</a>"##
                )),
            ),
            message(
                2,
                &format!(
                    "{}{}{}",
                    photo("one"),
                    photo("two"),
                    text("#news #photos<br/>Two pictures")
                ),
            ),
            message(
                3,
                r#"<a class="tgme_widget_message_document_wrap" href="https://t.me/Example/3"><div class="tgme_widget_message_document"><div class="tgme_widget_message_document_title accent_color" dir="auto">App_4.3.apk</div><div class="tgme_widget_message_document_extra" dir="auto">6 MB</div></div></a>"#,
            ),
            message(
                4,
                r#"<div class="tgme_widget_message_poll js-poll"><div class="tgme_widget_message_poll_question">Tabs or spaces?</div><div class="tgme_widget_message_poll_type">Anonymous Poll</div><div class="tgme_widget_message_poll_option"><div class="tgme_widget_message_poll_option_percent">62%</div><div class="tgme_widget_message_poll_option_text">Tabs</div></div><div class="tgme_widget_message_poll_option"><div class="tgme_widget_message_poll_option_text">Spaces</div></div></div>"#,
            ),
            message(
                5,
                r#"<div class="tgme_widget_message_forwarded_from accent_color">Forwarded from <a class="tgme_widget_message_forwarded_from_name" href="https://t.me/nasa/9"><span dir="auto">NASA</span></a></div><a class="tgme_widget_message_video_player js-message_video_player" href="https://t.me/Example/5"><i class="tgme_widget_message_video_thumb" style="background-image:url('https://cdn4.telesco.pe/file/thumb.jpg')"></i></a>"#,
            ),
            message(6, &text("Channel photo updated")).replace(
                "js-widget_message\" data-post",
                "service_message js-widget_message\" data-post",
            ),
        ];
        let items = parse(PAGE, &page(&messages));
        assert_eq!(items.len(), 5, "without the service message");
        let get = |index: usize, name: &str| items[4 - index][name].clone();
        assert_eq!(get(0, "title"), "Version 2.0 is out 💪");
        assert_eq!(get(0, "link"), "https://t.me/Example/1");
        assert_eq!(get(0, "isoDate"), "2026-12-20T10:01:05.000Z");
        assert_eq!(get(0, "author"), "Example & Co");
        let body = get(0, "contentText");
        let body = body.as_str().unwrap();
        assert!(
            body.contains("[many things](https://example.com/x)"),
            "{body}"
        );
        assert!(
            body.contains("and ▮▮▮.") && !body.contains("secret"),
            "{body}"
        );
        assert!(body.contains("\n#release"), "{body}");

        assert_eq!(get(1, "title"), "Two pictures");
        assert_eq!(get(1, "enclosure"), "https://cdn4.telesco.pe/file/one.jpg");
        assert_eq!(
            get(1, "images"),
            json!(["https://cdn4.telesco.pe/file/two.jpg"])
        );

        assert_eq!(get(2, "title"), "App_4.3.apk");
        assert_eq!(get(2, "contentText"), "📎 App\\_4.3.apk (6 MB)");
        assert_eq!(get(2, "categories"), json!(["File"]));

        assert_eq!(get(3, "title"), "Tabs or spaces?");
        let poll = get(3, "contentText");
        assert_eq!(poll, "Tabs or spaces?\n• Tabs\n• Spaces");

        assert_eq!(get(4, "title"), "Example & Co: video");
        assert_eq!(get(4, "author"), "Example & Co · ↪ NASA");
        assert_eq!(get(4, "categories"), json!(["Forwarded", "Video"]));
        assert_eq!(
            get(4, "enclosure"),
            "https://cdn4.telesco.pe/file/thumb.jpg"
        );
    }

    #[test]
    fn what_the_page_cannot_show() {
        let nothing = r#"<div class="message_media_not_supported_wrap"><div class="message_media_not_supported"><div class="message_media_not_supported_label">Please open Telegram to view this post</div><a href="https://t.me/Example/1" class="message_media_view_in_telegram">VIEW IN TELEGRAM</a></div></div>"#;
        let some = format!(
            r#"<div class="tgme_widget_message_text js-message_text" dir="auto">A text</div>{nothing}"#
        );
        let items = parse(PAGE, &page(&[message(1, nothing), message(2, &some)]));
        assert_eq!(items[1]["title"], "Example & Co: post");
        assert_eq!(items[1]["categories"], json!(["Telegram only"]));
        assert_eq!(
            items[1]["contentText"],
            "Only Telegram itself shows this post."
        );
        assert_eq!(items[0]["title"], "A text");
        assert_eq!(items[0]["categories"], json!([]));
        assert!(!items[0]["contentText"].as_str().unwrap().contains("Only"));
    }

    #[test]
    fn a_link_card_tells_what_an_address_is() {
        let card = r#"<a class="tgme_widget_message_link_preview" href="https://example.com/news/"><i class="link_preview_right_image" style="background-image:url('https://cdn4.telesco.pe/file/card.jpg')"></i><div class="link_preview_site_name accent_color" dir="auto">Example News</div><div class="link_preview_title" dir="auto">A &lt;big&gt; thing</div><div class="link_preview_description" dir="auto">What it is about.</div></a>"#;
        let reply = r##"<a class="tgme_widget_message_reply" href="https://t.me/Example/1"><div class="tgme_widget_message_text js-message_reply_text" dir="auto">The post before</div></a>"##;
        let address = r#"<a href="https://www.example.com/news">https://www.example.com/news</a>"#;
        let items = parse(
            PAGE,
            &page(&[
                message(1, &format!("{}{card}", text(address))),
                message(
                    2,
                    &format!("{reply}{}{card}", text(&format!("Look: {address}"))),
                ),
                message(3, &format!("{}{card}", text("Look at this"))),
            ]),
        );
        assert_eq!(items[2]["title"], "A <big> thing");
        let link = "[A <big> thing](https://example.com/news/)";
        assert_eq!(
            items[2]["contentText"],
            format!("What it is about.\n{link}")
        );
        assert_eq!(
            items[2]["enclosure"],
            "https://cdn4.telesco.pe/file/card.jpg"
        );
        assert_eq!(items[1]["title"], "Look: https://www.example.com/news");
        assert_eq!(items[1]["categories"], json!(["Reply"]));
        assert!(!items[1]["contentText"].as_str().unwrap().contains("big"));
        assert_eq!(items[0]["contentText"], format!("Look at this\n{link}"));
    }

    #[test]
    fn the_first_line_that_says_something() {
        let title = |text: &str| first_line(text, 120).unwrap();
        assert_eq!(title("Dec 11, 02:28 UTC\nScheduled"), "Scheduled");
        assert_eq!(title("#a #b\n\nText"), "Text");
        assert_eq!(title("#only"), "#only");
        assert_eq!(title("May 5 is the day"), "May 5 is the day");
        assert_eq!(first_line(" \n", 120), None);
    }

    #[test]
    fn addresses_of_channels() {
        let page = Some("https://t.me/s/durov".to_string());
        for url in [
            "https://t.me/durov",
            "http://www.t.me/durov/",
            "https://telegram.me/s/durov",
            "https://durov.t.me",
        ] {
            assert!(is_page(url), "{url}");
            assert_eq!(feed_url(url), page, "{url}");
        }
        assert!(is_page("https://t.me/s/durov?q=%23ton"));
        assert_eq!(feed_url("https://t.me/s/durov?q=%23ton"), None);
        assert_eq!(
            feed_url("https://t.me/durov?q=%23ton").unwrap(),
            "https://t.me/s/durov?q=%23ton"
        );
        for url in [
            "https://t.me/+AbCdEf123",
            "https://t.me/joinchat/AAAA",
            "https://t.me/durov/563",
            "https://t.me/share/url?url=x",
            "https://t.me/proxy?server=x",
            "https://t.me/",
            "https://example.com/s/durov",
            "tg://resolve?domain=durov",
        ] {
            assert!(!is_page(url), "{url}");
            assert_eq!(feed_url(url), None);
        }
    }

    #[test]
    fn a_page_without_news_is_the_same() {
        let kept = |body: &Body| {
            let mut out = String::new();
            crate::essence::parts(PAGE, &body.text, &mut |part| out.push_str(part));
            out
        };
        let one = page(&[message(1, &text("Hi"))]);
        let later = Body::new(
            one.text
                .replace("eyJj1", "eyJj2")
                .replace("4.21K", "4.9K")
                .replace("12.3K", "12.4K")
                .replace("67.52ms", "80.1ms"),
        );
        assert_ne!(one.text, later.text);
        assert_eq!(kept(&one), kept(&later));
        assert_ne!(kept(&one), kept(&page(&[message(1, &text("Ho"))])));
        assert!(answered(&one));
        assert!(!answered(&Body::new(
            "<html>open in Telegram</html>".into()
        )));
    }
}
