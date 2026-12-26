//! The saved samples broken at random: cut off, with parts missing, twice or
//! in the wrong place, with stray markup, marks, dates and characters. Nothing
//! may panic (that ends the worker), and every message made from it keeps the
//! rules of Discord and Telegram: a post that is refused is tried again at
//! every check.
//!
//! The same 12 rounds in every run (a few seconds). More, or other feeds:
//!
//! ```sh
//! XFEEDER_BROKEN=2000 cargo test --release broken
//! XFEEDER_BROKEN=100 XFEEDER_BROKEN_FEEDS=~/feeds cargo test --release broken
//! ```
//!
//! `XFEEDER_BROKEN_FEEDS` is a folder, or a file with a line for each sample:
//! its path, a space and the address it came from.
//!
//! A finding names its round and sample and leaves the broken text in a file.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::js::{get, len16};
use crate::parsers::{self, Body};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 11
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.below(list.len())]
    }
}

/// What gets into a text: separated by spaces, so each is one word here.
const WORDS: &str = "é 🙂 👨‍👩‍👧 İ ẞ Ⱥ & &amp; &amp;amp; &#x0; &#55296; &nbsp; &foo; < > </ --> <!-- <![CDATA[ ]]> \
    <p> </p> <br> <b> </b> <strong> </strong> <i> <s> <h2> </h2> <ul> </ul> <ol> <li> </li> <table> </table> <tr> <td> </td> <th> \
    <pre> </pre> <code> </code> <blockquote> </blockquote> <figure> </figure> <figcaption> <svg> </svg> <button> </button> <nav> \
    <script> </script> <style> <iframe> <video> </video> <a> </a> <img> <span> </span> <div> </div> <item> </item> <entry> </entry> \
    <title> </title> <link> </link> <guid> </guid> <pubDate> </pubDate> <description> </description> <channel> </channel> \
    [b] [/b] [list] [*] [/list] [h1] [/h1] [url=https://a.example] [/url] [img] [/img] [ ] ]( ) ( * ** _ __ ~~ ` ``` | || \\ \
    > # -# - • 1. --- @everyone <@1> <t:1:R> https:/a.example https://a.example/é?q=İ www.a.example a.b.c llama.cpp \
    javascript:x data:, 0 -1 99999999999999999999 1e999 null {} [] \" ' \\u0000 \\ud83d , : 2026-13-45T99:99:99Z 1797928631000";

/// Pieces with spaces, quotes or characters that no one sees.
const PIECES: &[&str] = &[
    "\u{200b}",
    "\u{202e}",
    "\u{feff}",
    "\u{e012}",
    "\u{e021}0\u{e021}",
    "\0",
    "\r\n",
    "\n",
    "\n\n",
    "\t",
    " ",
    "<a href=\"https://b.example/x\">",
    "<a\nhref=\"/x\">",
    "<a href=\"//x\">",
    "<img src=\"https://i.example/a-150x150.jpg\" width=\"1\">",
    "<img alt=\"é\">",
    "<iframe src=\"https://www.youtube.com/embed/abcdefghijk\">",
    "<div class=\"bb_h2\">",
    "<span class=\"bb_spoiler\">",
    "* * *",
    "Article URL: ",
    "# Comments: 12",
    "The post ",
    " appeared first on ",
    "3 min read",
    "By é · December 22, 2026",
    "Sat, 31 Dec 262142 23:59:59 HST",
];

/// Put in many times over, one in another.
const DEEP: &[&str] = &[
    "<div>",
    "<ul><li>",
    "<table><tr><td>",
    "<pre>",
    "<blockquote>",
    "[",
    "*",
    "&amp;",
    "> ",
    "é",
    "[list][*]",
    "<a href=\"x\">",
    "a ",
    "\n",
];

fn piece(r: &mut Rng) -> String {
    static LIST: std::sync::LazyLock<Vec<&str>> =
        std::sync::LazyLock::new(|| WORDS.split_whitespace().collect());
    let piece = match r.below(20) {
        0 => r.pick(DEEP).repeat([3, 40, 1500][r.below(3)]),
        1..=6 => r.pick(PIECES).to_string(),
        _ => r.pick(&LIST).to_string(),
    };
    match r.below(3) {
        0 => piece.replace('&', "&amp;").replace('<', "&lt;"),
        _ => piece,
    }
}

fn boundary(text: &str, at: usize) -> usize {
    (0..=at.min(text.len()))
        .rev()
        .find(|&i| text.is_char_boundary(i))
        .unwrap_or(0)
}

fn broken(text: &str, r: &mut Rng) -> String {
    let mut text = text.to_string();
    for _ in 0..1 + r.below(8) {
        let at = boundary(&text, r.below(text.len() + 1));
        let end = boundary(&text, at + 1 + r.below(60)).max(at);
        match r.below(12) {
            0 | 1 => text.replace_range(at..end, ""),
            2 => {
                let copy = text[at..end].to_string();
                let to = boundary(&text, r.below(text.len() + 1));
                text.insert_str(to, &copy);
            }
            3 if r.below(6) == 0 => text.truncate(at),
            _ => text.insert_str(at, &piece(r)),
        }
    }
    text
}

fn address(value: &Value, max: usize) -> Result<(), String> {
    let url = value.as_str().ok_or("no address")?;
    let whole = ["https://", "http://", "HTTPS://", "HTTP://"]
        .iter()
        .any(|scheme| url.starts_with(scheme));
    let clean = !url.contains(|c: char| c.is_whitespace() || c.is_control());
    match whole && clean && url.chars().count() <= max {
        true => Ok(()),
        false => Err(format!("address {url:.200?}")),
    }
}

/// Discord's rules for a message of components (or an embed).
fn discord(part: &Value, room: &mut usize) -> Result<(), String> {
    match part["type"].as_u64() {
        Some(10) => {
            let text = part["content"].as_str().unwrap_or("");
            if text.trim().is_empty() || len16(text) > *room {
                return Err(format!("text of {} characters", len16(text)));
            }
            *room -= len16(text);
        }
        Some(2) => address(&part["url"], 512)?,
        _ => {}
    }
    if let Some(items) = part["items"].as_array() {
        if !(1..=10).contains(&items.len()) {
            return Err(format!("{} pictures", items.len()));
        }
        for item in items {
            address(&item["media"]["url"], 2048)?;
        }
    }
    for list in ["components", "embeds"] {
        if let Some(parts) = part[list].as_array() {
            if parts.is_empty() {
                return Err(format!("no {list}"));
            }
            parts.iter().try_for_each(|part| discord(part, room))?;
        }
    }
    Ok(())
}

/// Telegram's rules for HTML: known tags in order, `&` and `<` escaped, 4096
/// characters.
fn telegram(text: &str) -> Result<(), String> {
    const TAGS: [&str; 10] = [
        "a",
        "b",
        "i",
        "u",
        "s",
        "code",
        "pre",
        "blockquote",
        "tg-spoiler",
        "tg-time",
    ];
    let (mut open, mut shown, mut rest) = (Vec::new(), 0, text);
    while let Some(c) = rest.chars().next() {
        let part = match c {
            '<' => &rest[..=rest.find('>').ok_or("a tag without an end")?],
            '&' => {
                let end = rest.find(';').filter(|end| *end < 8);
                &rest[..=end.ok_or_else(|| format!("a bare & in {rest:.40?}"))?]
            }
            _ => &rest[..c.len_utf8()],
        };
        rest = &rest[part.len()..];
        if c != '<' {
            shown += part.chars().next().map_or(0, char::len_utf16);
            continue;
        }
        let name = part[1..part.len() - 1].split(' ').next().unwrap_or("");
        match name.strip_prefix('/') {
            Some(name) if open.pop() == Some(name) => {}
            None if TAGS.contains(&name) => open.push(name),
            _ => return Err(format!("{part:.80} in the wrong place")),
        }
    }
    match open.is_empty() && shown <= 4096 && !text.trim().is_empty() {
        true => Ok(()),
        false => Err(format!("{shown} characters, tags left open: {open:?}")),
    }
}

/// Everything that reads a page for what it is: a list, an article, a head.
fn page(url: &str, text: &str) -> Vec<Value> {
    let now = chrono::DateTime::UNIX_EPOCH + chrono::TimeDelta::days(20_800);
    let plan = crate::find_feed::plan(url, text);
    let found = [plan.named, plan.linked, plan.usual, plan.others].concat();
    assert!(found.iter().all(|feed| url::Url::parse(feed).is_ok()));
    crate::find_feed::is_single_post(text);
    crate::og_image::metas(text, &["og:title", "og:image"]);
    crate::og_image::canonical(text);
    crate::og_image::Head::of(text, url, true);
    parsers::is_blocked_page(text, 200, &serde_json::Map::new());
    crate::about::page(text, url);
    if let Some(article) = crate::full_text::article(text, url, &mut Vec::new(), None) {
        parsers::rich(&article);
    }
    let mut items = crate::page_list::parse(url, url, text, &[]).unwrap_or_default();
    items.extend(crate::page_links::parse(url, text, now).unwrap_or_default());
    items
}

/// Everything from the body of an answer to the messages.
fn go(url: &str, text: String) -> Result<(), String> {
    let marks = |c: char| ('\u{e010}'..='\u{e022}').contains(&c);
    let marked = text.contains(marks) || text.contains("\\ue0");
    let body = Body::new(text);
    let read = |(_, parser): &(&str, parsers::Parser)| Some(parser(url, &body));
    let items = parsers::PARSERS
        .iter()
        .filter_map(read)
        .find(|i| !i.is_empty());
    let items = items.unwrap_or_else(|| parsers::regex_items(&body.text));
    let mut items = parsers::finish(url, items);
    if !parsers::starts_as_feed(body.text.trim_start()) && body.text.contains("</a>") {
        items.truncate(4);
        items.extend(parsers::finish(url, page(url, &body.text)));
    }
    let template = json!({ "Template": {
        "Discord": "{title} {link}\n{text}\n{site} {author} {date} {categories} {subject}",
        "Telegram": "<b>{title}</b> <a href=\"{link}\">{author}</a>\n{text}\n{date} {categories}",
    }});
    for entry in items.iter().take(8) {
        if crate::text::entry_identity(entry, false).is_empty() {
            return Err("no identity".into());
        }
        for entry in [
            entry.clone(),
            crate::template::attach(&template, entry).ok_or("no template")?,
        ] {
            let post = crate::deliver::preview_payload(&entry);
            discord(&post, &mut 4000).map_err(|e| format!("Discord: {e}"))?;
            let message = crate::deliver::telegram_text(&entry)?;
            telegram(&message).map_err(|e| format!("Telegram: {e}"))?;
            if !marked && (post.to_string().contains(marks) || message.contains(marks)) {
                return Err("a mark of `text` is in a message".into());
            }
        }
    }
    let list: Vec<&Value> = items.iter().collect();
    if !list.is_empty() {
        for (text, _) in crate::deliver::digest_telegram(&list, crate::deliver::Heading::Many, &[])
        {
            telegram(&text).map_err(|e| format!("Telegram's digest: {e}"))?;
        }
        crate::deliver::digest_discord(&list, crate::deliver::Heading::Many, &[]);
    }
    Ok(())
}

/// The samples in the repository, each with the address it came from.
fn samples(root: &Path) -> Vec<(String, String)> {
    let read = |path: PathBuf| std::fs::read_to_string(&path).expect("a sample");
    let parsed = |path: PathBuf| serde_json::from_str::<Value>(&read(path)).expect("JSON");
    let mut all = Vec::new();
    for name in ["news", "games", "dev"] {
        let profile = parsed(root.join(format!("profiles/{name}.json")));
        for feed in profile["feeds"].as_array().expect("feeds") {
            let field = |key: &str| get(feed, key).as_str().expect("text").to_string();
            all.push((field("url"), read(root.join(field("sample")))));
        }
    }
    // Answers of Steam and Mojang, which have their own readers.
    for (file, url) in [
        (
            "steam-lists/messages.json",
            "https://api.steampowered.com/IMarketingMessagesService/GetActiveMarketingMessages/v1/?country=PL&anonymous_user=true&l=polish",
        ),
        (
            "steam-lists/most-played.json",
            "https://store.steampowered.com/charts/mostplayed?l=polish",
        ),
        (
            "steam-lists/top-sellers.json",
            "https://store.steampowered.com/charts/topselling/PL?l=polish",
        ),
        (
            "steam-lists/achievements.json",
            "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid=1245620&language=polish",
        ),
        (
            "steam-new/games.json",
            "https://store.steampowered.com/search/?filter=popularwishlist&l=polish#new",
        ),
        (
            "mojang/javaPatchNotes.json",
            "https://launchercontent.mojang.com/v2/javaPatchNotes.json",
        ),
    ] {
        let text = read(root.join("tests/fixtures").join(file));
        // (Whole, each has entries.)
        let body = Body::new(text.clone());
        let mut found = parsers::PARSERS
            .iter()
            .map(|(_, parser)| parser(url, &body));
        assert!(found.any(|items| !items.is_empty()), "{file}");
        all.push((url.to_string(), text));
    }
    for entry in std::fs::read_dir(root.join("tests/fixtures/render")).expect("samples") {
        let path = entry.expect("a sample").path();
        if path.extension().is_none_or(|end| end != "json") {
            continue;
        }
        let sample = parsed(path);
        let item = |tag: &str| sample[tag].as_str().unwrap_or("").replace('&', "&amp;");
        all.push((
            item("link"),
            format!(
                "<rss><channel><title>Site</title><item><title>{}</title><link>{}</link><description><![CDATA[{}]]></description></item></channel></rss>",
                item("title").replace('<', "&lt;"),
                item("link"),
                sample["raw"].as_str().unwrap_or("")
            ),
        ));
    }
    all.push(("https://news.example/news".to_string(), news()));
    all.sort();
    all
}

/// A page of news as sites write them: lists with days of several kinds, a
/// menu, an article, data for search engines.
fn news() -> String {
    let card = |n: usize| {
        let day = ["Dec 21, 2026", "2 days ago", "21 / 12 / 2026", "21 grudnia"][n % 4];
        format!(
            "<article class=\"card\"><a href=\"/news/story-number-{n}\"><img src=\"/i/{n}.jpg\" alt=\"Story\"><h3>Story number {n}: żółw &amp; friends</h3></a>
             <p>By <a href=\"/author/ann\">Ann</a> · <time>{day}</time></p><p>What it is about, in {n} words.</p></article>"
        )
    };
    let cards: String = (1..9).map(card).collect();
    format!(
        "<!doctype html><html lang=\"pl\"><head><title>News</title><link rel=canonical href=https://news.example/news>
         <meta property=\"og:title\" content=\"News > all\"><meta name=description content='All that is new'>
         <link rel=\"alternate\" type=\"application/rss+xml\" href=\"/feed.xml\">
         <script type=\"application/ld+json\">{{\"@type\":\"ItemList\",\"itemListElement\":[{{\"@type\":\"ListItem\",\"position\":1,\"item\":{{\"@type\":\"NewsArticle\",\"headline\":\"Story number 1\",\"url\":\"/news/story-number-1\",\"datePublished\":\"2026-12-21\"}}}}]}}</script></head>
         <body><nav><a href=\"/\">Home</a><a href=\"/news\">News</a></nav><main>{cards}</main>
         <article><h1>The whole story</h1><p>{}</p><figure><img src=\"/b.jpg\"><figcaption>A caption</figcaption></figure><video controls poster=\"/p.jpg\"><source src=\"/v.mp4\"></video><iframe src=\"https://www.youtube.com/embed/abcdefghijk\"></iframe></article>
         <footer><a href=\"/about\">About</a></footer></body></html>",
        "It is long enough to be read. ".repeat(20)
    )
}

/// Saved feeds and pages of one's own (`XFEEDER_BROKEN_FEEDS`).
fn own_samples(dir: &str) -> Vec<(String, String)> {
    if let Ok(list) = std::fs::read_to_string(dir) {
        let lines = list.lines().filter_map(|line| line.split_once(' '));
        let read = |(path, url): (&str, &str)| {
            let bytes = std::fs::read(path).ok()?;
            Some((
                url.to_string(),
                String::from_utf8_lossy(&bytes).into_owned(),
            ))
        };
        return lines.filter_map(read).collect();
    }
    let files = std::fs::read_dir(dir).expect("XFEEDER_BROKEN_FEEDS is a folder");
    let mut all: Vec<_> = files
        .flatten()
        .filter_map(|file| {
            let bytes = std::fs::read(file.path()).ok()?;
            let name = file.file_name().to_string_lossy().into_owned();
            let text = String::from_utf8_lossy(&bytes).into_owned();
            Some((format!("https://feeds.example/{name}"), text))
        })
        .collect();
    all.sort();
    all
}

/// Says where a panic was.
struct Case(String);

impl Drop for Case {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let _ = writeln!(std::io::stderr(), "in {}", self.0);
        }
    }
}

#[test]
fn broken_feeds_make_no_broken_messages() {
    let setting = |name: &str| std::env::var(name).ok();
    let rounds = setting("XFEEDER_BROKEN")
        .and_then(|n| n.parse().ok())
        .unwrap_or(12);
    let samples = match setting("XFEEDER_BROKEN_FEEDS") {
        Some(dir) => own_samples(&dir),
        None => samples(Path::new(env!("CARGO_MANIFEST_DIR"))),
    };
    assert!(!samples.is_empty());
    let mut findings = Vec::new();
    for round in 0..rounds {
        for (number, (url, text)) in samples.iter().enumerate() {
            let seed: u64 = round << 16 | number as u64;
            let mut r = Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
            (0..4).for_each(|_| _ = r.next());
            let text = broken(text, &mut r);
            let case = Case(format!("round {round}, sample {number} ({url})"));
            let start = std::time::Instant::now();
            let done = std::panic::catch_unwind(|| go(url, text.clone()));
            let mut done = done.unwrap_or_else(|_| Err("a panic (above)".into()));
            // (Large pages take a tenth of a second; twenty seconds are a loop
            // over and over the same text.)
            if done.is_ok() && start.elapsed().as_secs() >= 20 {
                done = Err(format!("{:?}", start.elapsed()));
            }
            if let Err(what) = done {
                let file = std::env::temp_dir().join(format!("xfeeder-broken-{round}-{number}"));
                let _ = std::fs::write(&file, &text);
                findings.push(format!(
                    "{}: {what}; the text is in {}",
                    case.0,
                    file.display()
                ));
            }
        }
    }
    let count = findings.len();
    findings.truncate(10);
    assert!(count == 0, "{count} findings\n{}", findings.join("\n"));
}
