//! Destinations (Discord webhook in Components V2, Telegram Bot API) and the
//! Discord channel source. Payload formats match the Node.js senders.

use std::time::Duration;

use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::config::Telegram;
use crate::http::{self, HttpError};
use crate::js::{self, get, len16, prefix16, truthy};
use crate::text::discord_time;
use crate::words::pick;

const COMPONENTS_V2: u64 = 1 << 15;
/// The post arrives without a push or desktop notification.
const SUPPRESS_NOTIFICATIONS: u64 = 1 << 12;
/// One text block (Discord allows 4000; `PostText.Length` is at most 3500).
const MAX_TEXT: usize = 3600;
/// All text of one Components V2 message together (Discord: 4000).
const TOTAL_TEXT: usize = 4000;
/// The whole message with its addresses (Discord: 10,240 bytes, else HTTP
/// 413, or 500 for an edit). 4000 characters are too many when each takes
/// three bytes, as in Chinese, Japanese and Korean.
const TOTAL_BYTES: usize = 10_000;
const MAX_BUTTON: usize = 80;
const MAX_BUTTON_URL: usize = 512;
const MAX_MEDIA: usize = 10;
const MAX_MEDIA_URL: usize = 2048;
const MAX_429_RETRIES: u32 = 3;

#[derive(Debug)]
pub enum SendError {
    Cancelled,
    /// Not posted: trying again cannot post twice.
    Failed(String),
    /// Not posted: Discord does not take this message as it is.
    Refused(String),
    /// Sent, but no answer came back: the post may be there or not.
    Unconfirmed(String),
    /// The destination itself is gone or forbidden (deleted thread/webhook,
    /// revoked token, unknown chat); retrying other entries now is pointless.
    Unreachable(String),
    /// Not posted: the destination asked to be left alone for longer than a
    /// post can wait. Everything else for it waits, too.
    Later(String),
    /// The message to edit no longer exists.
    Gone,
}

/// Discord answers that do not depend on the message being sent. For a forum
/// channel also that its posts need a tag (`ForumTags`) or that the server has
/// too many threads.
fn discord_target_gone(status: u16, body: &str) -> bool {
    let code = serde_json::from_str::<Value>(body)
        .ok()
        .and_then(|b| b.get("code").and_then(Value::as_u64));
    matches!(status, 401 | 403 | 404)
        || (status == 400
            && matches!(
                code,
                Some(10003 | 10015 | 40067 | 50001 | 50083 | 160_006 | 220_004)
            ))
}

fn telegram_target_gone(status: u16, description: &str) -> bool {
    let text = description.to_lowercase();
    matches!(status, 401 | 403)
        || (status == 400 && (text.contains("chat not found") || text.contains("thread not found")))
}

impl From<HttpError> for SendError {
    fn from(error: HttpError) -> Self {
        match error {
            HttpError::Cancelled => Self::Cancelled,
            HttpError::Unanswered(why) => Self::Unconfirmed(why),
            other => Self::Failed(other.to_string()),
        }
    }
}

/// `Settings.PostText`: Discord posts show the longer `contentText` (bold
/// headings, named links), cut at the end of a line at `Length` characters
/// (default 1500, 300–3500). `false` or `"Enabled": false` = the previous
/// layout (`contentSnippet`, at most 800 characters).
static POST_TEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(1500);

pub fn set_post_text(root: &Value) {
    POST_TEXT.store(post_text_length(root), std::sync::atomic::Ordering::Relaxed);
}

/// The longest `contentText` a post shows now (0 = the short layout).
pub fn post_text_shown() -> usize {
    POST_TEXT.load(std::sync::atomic::Ordering::Relaxed)
}

fn post_text_length(root: &Value) -> usize {
    let raw = get(get(root, "Settings"), "PostText");
    match raw {
        Value::Bool(false) => 0,
        Value::Object(map) if map.get("Enabled") == Some(&Value::Bool(false)) => 0,
        _ => get(raw, "Length")
            .as_u64()
            .map_or(1500, |n| n.clamp(300, 3500) as usize),
    }
}

/// The plain text of an entry, led by the publisher's own summary (Steam)
/// when there is one and the text does not already start with it.
pub(crate) fn with_summary(entry: &Value) -> String {
    let mut text = js::to_string_or_empty(js::or(&[
        get(entry, "contentSnippet"),
        get(entry, "content"),
    ]));
    // The snippet stays as the feed has it (entries are known by it); it may
    // end inside a tag, and its last line may only name the post again.
    if crate::text::tidy() {
        text = crate::text::without_cut_tag(&text).into_owned();
        text = crate::text::without_shortcodes(&text).into_owned();
    }
    // All of it only said how long the article is or led to it ("Comments").
    if crate::text::tidy()
        && get(entry, "contentText")
            .as_str()
            .is_some_and(|kept| kept.trim().is_empty())
    {
        text.clear();
    }
    if crate::text::tidy()
        && let Some((before, last)) = text.trim_end().rsplit_once('\n')
        && let Some(title) = get(entry, "title").as_str()
        && crate::parsers::ends_with_title(last, title)
    {
        text = before.trim_end().to_string();
    }
    if crate::text::tidy()
        && let Some(score) = crate::discussion::score(&text)
    {
        let line = score.markdown(get(entry, "link").as_str().unwrap_or(""));
        let line = crate::discussion::plain(&line);
        text = format!("{line}\n{}", score.text).trim_end().to_string();
    }
    if crate::text::tidy()
        && let Some(flowing) = crate::wrapped::flowing(&text)
    {
        text = flowing;
    }
    match js::trimmed_str(get(entry, "contentSummary")) {
        Some(summary) if !text.trim_start().starts_with(summary) => {
            if text.trim().is_empty() {
                summary.to_string()
            } else {
                format!("{summary}\n\n{text}")
            }
        }
        _ => text,
    }
}

/// Who wrote it, as a name on one line. RSS asks for an e-mail with the name
/// after it (`jeff@site.example (Jeff Geerling)`), others write `Name <mail>`
/// or spread the name over three lines; an address without a name gives its
/// first part, and one of a whole office nothing. Only for showing: filters
/// read what the feed says.
pub(crate) fn author_name(value: &Value) -> String {
    /// What a program writes where it knows nobody (Zola, WordPress, the
    /// parser of YouTube's feeds).
    const NOBODY: [&str; 10] = [
        "unknown",
        "unknown author",
        "admin",
        "administrator",
        "administrator administrator",
        "webmaster",
        "author",
        "undefined",
        "null",
        "n/a",
    ];
    let name = one_author(value);
    if !crate::text::tidy() {
        return name;
    }
    if NOBODY
        .iter()
        .any(|nobody| name.eq_ignore_ascii_case(nobody))
    {
        return String::new();
    }
    match name.contains(',') {
        true => several_authors(&name),
        false => name,
    }
}

/// "Ann,Bob" (an entry with several `<dc:creator>`) with spaces, and of the
/// seventeen who wrote a paper the first three.
fn several_authors(names: &str) -> String {
    let mut spaced = String::with_capacity(names.len() + 8);
    let mut chars = names.chars().peekable();
    let mut before = ' ';
    while let Some(c) = chars.next() {
        spaced.push(c);
        let letter = chars.peek().is_some_and(|next| next.is_alphabetic());
        if c == ',' && letter && !before.is_ascii_digit() {
            spaced.push(' ');
        }
        before = c;
    }
    let all: Vec<&str> = spaced.split(", ").collect();
    match all.len() {
        0..=4 => spaced,
        count => format!("{} +{}", all[..3].join(", "), count - 3),
    }
}

fn one_author(value: &Value) -> String {
    // (WordPress puts HTML into `<dc:creator>`: "Adam &#38; Eve".)
    let text = crate::text::decode_entities(&js::to_string_or_empty(value));
    let text = js::collapse_ws(&text);
    let text = text.trim();
    let mail = |word: &str| {
        let word = word.trim_matches(['<', '>', '(', ')', ',']);
        word.split_once('@')
            .filter(|(name, host)| !name.is_empty() && host.contains('.') && !host.contains('/'))
            .map(|(name, _)| name.to_string())
    };
    let bare = |name: &str| {
        name.trim()
            .trim_start_matches('(')
            .trim_end_matches(')')
            .trim()
            .to_string()
    };
    match text.split_once(' ') {
        Some((first, name)) if mail(first).is_some() && !bare(name).is_empty() => bare(name),
        Some(_) => match text.rsplit_once(' ') {
            Some((name, last)) if last.starts_with(['<', '(']) && mail(last).is_some() => {
                name.trim().to_string()
            }
            _ => text.to_string(),
        },
        None => match mail(text) {
            Some(name) => {
                let office = [
                    "admin",
                    "contact",
                    "dev",
                    "developers",
                    "editor",
                    "hello",
                    "help",
                    "hey",
                    "info",
                    "kontakt",
                    "maintainers",
                    "mail",
                    "news",
                    "no-reply",
                    "noreply",
                    "office",
                    "opensource",
                    "packages",
                    "redakcja",
                    "rss",
                    "support",
                    "team",
                    "webmaster",
                ];
                if office.contains(&name.to_ascii_lowercase().as_str()) {
                    String::new()
                } else {
                    name
                }
            }
            None => text.to_string(),
        },
    }
}

/// `contentText` as long as a post shows it: `length` characters that are
/// seen. Its links may make it as long as `PostText.Length` can be.
pub fn as_posted(text: &str, length: usize) -> String {
    let text = crate::text::without_icons(text);
    let text = crate::text::compact_lists(&text);
    if !crate::text::tidy() {
        return crate::text::cut_shown(&crate::gaps::spaced(&text), length, 3500);
    }
    let text = crate::breaks::links(&text);
    let text = crate::text::cut_shown(&crate::gaps::spaced(&text), length, 3500);
    crate::breaks::numbers(&text).into_owned()
}

fn post_body(entry: &Value) -> String {
    // (What unfolds takes no room in the channel.)
    let length = match crate::fold::of(entry) {
        Some(_) => crate::fold::LENGTH,
        None => post_text_shown(),
    };
    match get(entry, "contentText").as_str() {
        Some(text) if length > 0 && !text.trim().is_empty() => as_posted(text.trim(), length),
        // The snippet is plain text (Telegram uses it as is): escaped here.
        _ => crate::text::escape_markdown(&truncate(&json!(with_summary(entry)), 800)),
    }
}

/// A title on one line, without HTML (Gitea/Forgejo activity titles carry
/// `<a href>`).
fn one_line_title(title: &Value) -> String {
    let text = js::to_string_or_empty(title);
    let text = if text.contains("</") || text.contains("<a ") {
        crate::text::strip_html(&text)
    } else {
        text
    };
    // Escaped twice: "September in Servo: &lt;progress>".
    let text = match crate::text::tidy() && text.contains('&') && text.contains(';') {
        true => crate::text::decode_entities(&text),
        false => text,
    };
    let text = crate::text::clean_invisible(&text);
    let text = js::collapse_ws(&crate::text::without_icons(&text));
    let text = text.trim().replace('\n', " ");
    match crate::text::tidy() {
        true => crate::breaks::numbers(&without_address(&text)).into_owned(),
        false => text,
    }
}

/// A title without the address in it, which the post leads to anyway:
/// "ISC Stormcast For Tuesday https://isc.sans.edu/podcastdetail/10232, (Tue,
/// Dec 29th)".
fn without_address(title: &str) -> std::borrow::Cow<'_, str> {
    static ADDRESS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"\s*[(\[]?https?://[^\s,()\[\]]+[)\]]?").expect("static")
    });
    if !title.contains("://") {
        return title.into();
    }
    let without = ADDRESS.replace_all(title, "");
    let words = without
        .split(' ')
        .filter(|word| word.contains(char::is_alphabetic));
    match words.count() >= 3 {
        true => without.trim_start().to_string().into(),
        false => title.into(),
    }
}

/// Whether the body of a post starts with all of its title, which is cut off
/// (`text::is_cut_start`), and in words: the heading says nothing then.
fn says_title(title: &Value, body: &str) -> bool {
    let words = body
        .chars()
        .next()
        .is_some_and(|c| !c.is_whitespace() && !"*_~`>#•◦▪-|".contains(c));
    words
        && crate::text::tidy()
        && title
            .as_str()
            .is_some_and(|title| crate::text::is_cut_start(title, body))
}

/// The first line or sentence of a body and the rest, when it is the title
/// with links in it (a hashtag of a Mastodon post): the heading then has them.
fn linked_title(title: &Value, body: &str) -> Option<(String, String)> {
    let title = title.as_str().filter(|_| crate::text::tidy())?;
    if let Some((head, rest)) = crate::parsers::own_title(body, title)
        && head.contains("](")
    {
        let head = head.replace("**", "");
        let head = head.trim_end_matches(['.', ':']).to_string();
        return Some((head, rest.to_string()));
    }
    let (line, rest) = body.split_once('\n').unwrap_or((body, ""));
    let plain = |text: &str| -> String {
        let text = text
            .chars()
            .filter(|c| !"\\*`".contains(*c))
            .collect::<String>();
        js::collapse_ws(&text).trim().to_lowercase()
    };
    let shown = crate::text::without_addresses(line);
    (line.contains("](") && !title.trim().is_empty() && plain(&shown) == plain(title)).then(|| {
        (
            line.replace("**", ""),
            rest.trim_start_matches('\n').to_string(),
        )
    })
}

/// The first line of a post, with one sign: some channels begin their own
/// posts with 📰 (Linuxgram), and what works or does not has a light
/// (`service_status.rs`).
fn news(line: String, entry: &Value) -> String {
    const SIGNS: [char; 6] = ['📰', '🔴', '🟠', '🟡', '🟢', '🔧'];
    let own = line.trim_start_matches(['*', '[']).starts_with(SIGNS);
    if own && crate::text::tidy() {
        return line;
    }
    // An ad, an event, a price that fell (`page_list.rs`).
    let sign = js::trimmed_str(get(entry, "sign")).unwrap_or("📰");
    format!("{sign} {line}")
}

/// The title as Discord markdown that shows it literally.
fn post_title(title: &Value) -> String {
    let title = js::or(&[title, &json!(pick("New entry", "Nowy wpis"))]).clone();
    crate::text::escape_markdown(&one_line_title(&title))
}

fn safe_text(value: &Value, max: usize) -> String {
    if value.is_null() {
        return String::new();
    }
    let text = js::to_string(value).replace('\0', "");
    let text = js::trim(&text);
    if len16(text) <= max {
        return text.to_string();
    }
    format!("{}...", js::trim_end(prefix16(text, max - 3)))
}

fn truncate(value: &Value, max: usize) -> String {
    if !truthy(value) {
        return String::new();
    }
    let text = js::to_string(value);
    if len16(&text) > max {
        format!("{}...", js::trim(prefix16(&text, max)))
    } else {
        text
    }
}

fn http_url(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let parsed = url::Url::parse(text).ok()?;
    // `https:/example.com/a` is one for a browser, which writes it in full.
    let rest = text.trim_start().get(parsed.scheme().len()..);
    let whole = rest
        .and_then(|rest| rest.strip_prefix("://"))
        .is_some_and(|rest| !rest.starts_with(['/', '\\']))
        && !text.contains(char::is_control);
    matches!(parsed.scheme(), "http" | "https").then(|| match whole {
        true => text.to_string(),
        false => parsed.to_string(),
    })
}

/// Whether Discord takes the host of an address: names of letters, digits and
/// inner hyphens with a real ending, `localhost`, IP addresses. (Tried on the
/// API on 22.12.2026; a Tumblr blog may be called `name-.tumblr.com`.)
fn known_host(url: &url::Url) -> bool {
    let name = match url.host() {
        Some(url::Host::Domain(name)) => name.strip_suffix('.').unwrap_or(name),
        Some(_) => return true,
        None => return false,
    };
    let label = |label: &str| {
        (1..=63).contains(&label.len())
            && !label.starts_with('-')
            && !label.ends_with('-')
            && label
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let ending = |end: &str| {
        end.starts_with("xn--") || (end.len() > 1 && end.bytes().all(|b| b.is_ascii_alphabetic()))
    };
    name == "localhost"
        || (name.split('.').all(label) && name.rsplit_once('.').is_some_and(|(_, e)| ending(e)))
}

/// The address of a picture for Discord, without a fragment: with one it
/// takes the address and then loads nothing (tried on 23.12.2026, also with
/// videos).
fn media_url(value: &Value) -> Option<String> {
    let text = value.as_str()?;
    let text = text.split_once('#').map_or(text, |(file, _)| file);
    discord_url(&json!(text), MAX_MEDIA_URL)
}

/// The address of a picture or button, as Discord takes it. One it does not
/// take gets the whole post refused (HTTP 400), at every check again.
fn discord_url(value: &Value, max: usize) -> Option<String> {
    let text = http_url(value)?;
    let url = url::Url::parse(&text).ok()?;
    // Spaces and line breaks are written as a browser sends them.
    let text = if text.contains(char::is_whitespace) {
        url.to_string()
    } else {
        text
    };
    (known_host(&url) && url.port() != Some(0) && text.chars().count() <= max).then_some(text)
}

/// What a message takes of `TOTAL_BYTES`: its texts and addresses, and what
/// Discord adds to each (measured on 22.12.2026).
fn message_bytes(components: &[Value]) -> usize {
    let len = |value: &Value| value.as_str().map_or(0, str::len);
    let picture = |p: &Value| len(&p["media"]["url"]) + len(&p["description"]) + 142;
    let list = |value: &'_ Value| value.as_array().map_or(0, |list| message_bytes(list));
    let one = |c: &Value| {
        let own = match c["type"].as_u64() {
            Some(10) => len(&c["content"]) + 12,
            Some(12) => c["items"]
                .as_array()
                .map_or(0, |i| i.iter().map(picture).sum()),
            Some(11) => picture(c),
            Some(2) => len(&c["label"]) + len(&c["url"]) + 26,
            Some(24) => {
                let items = c["items"].as_array().into_iter().flatten();
                let item = |i: &Value| {
                    len(&i["label"]) + len(&i["description"]) + 60 + list(&i["components"])
                };
                items.map(item).sum::<usize>() + 20
            }
            _ => 20,
        };
        let accessory = c
            .get("accessory")
            .map_or(0, |a| message_bytes(std::slice::from_ref(a)));
        own + list(&c["components"]) + accessory
    };
    components.iter().map(one).sum()
}

/// `text` cut to `max` bytes, at the end of a line like every post text.
fn cut_bytes(text: &str, max: usize) -> String {
    let (mut bytes, mut units) = (0, 0);
    for c in text.chars() {
        bytes += c.len_utf8();
        if bytes > max.saturating_sub(4) {
            return crate::text::cut_text(text, units);
        }
        units += c.len_utf16();
    }
    text.to_string()
}

/// The components of a message made to fit into `TOTAL_BYTES`: the pictures
/// lose their descriptions (each is the title again), then pictures go until
/// they take half of it at most, then the longest text is cut.
fn fit(components: &mut [Value]) {
    let excess = |c: &[Value]| (message_bytes(c) + 100).saturating_sub(TOTAL_BYTES);
    if excess(components) == 0 {
        return;
    }
    for gallery in components.iter_mut().filter(|c| c["type"] == json!(12)) {
        let Some(items) = gallery["items"].as_array_mut() else {
            continue;
        };
        for item in items.iter_mut().filter_map(Value::as_object_mut) {
            item.remove("description");
        }
        while items.len() > 1
            && items
                .iter()
                .map(|i| message_bytes(&[json!({ "type": 11, "media": i["media"] })]))
                .sum::<usize>()
                > TOTAL_BYTES / 2
        {
            items.pop();
        }
    }
    let over = excess(components);
    if over == 0 {
        return;
    }
    let texts = components.iter_mut().flat_map(|c| {
        let inner = match c["type"].as_u64() {
            Some(9) => &mut c["components"],
            Some(24) => &mut c["items"][0]["components"],
            _ => return std::slice::from_mut(c),
        };
        inner.as_array_mut().map_or(&mut [][..], |t| &mut t[..])
    });
    if let Some(Value::String(text)) = texts
        .filter_map(|c| c.get_mut("content"))
        .max_by_key(|t| t.as_str().map_or(0, str::len))
    {
        *text = cut_bytes(text, text.len().saturating_sub(over));
    }
}

fn text_display(text: &str) -> Value {
    json!({ "type": 10, "content": crate::text::link_labels(text) })
}

/// Components of a message and the text length used so far.
struct Container(Vec<Value>, usize);

impl Container {
    fn room(&self) -> usize {
        MAX_TEXT.min(TOTAL_TEXT.saturating_sub(self.1))
    }
    fn text(&mut self, value: impl Into<Value>) {
        let room = self.room();
        if room < 16 {
            return;
        }
        let content = safe_text(&value.into(), room);
        if !content.is_empty() {
            self.1 += len16(&content);
            self.0.push(text_display(&content));
        }
    }
    fn media(&mut self, items: Vec<(Value, Value)>) {
        let items: Vec<Value> = items
            .into_iter()
            .filter_map(|(url, description)| {
                let url = media_url(&url)?;
                let description = safe_text(&description, 200);
                Some(if description.is_empty() {
                    json!({ "media": { "url": url } })
                } else {
                    json!({ "media": { "url": url }, "description": description })
                })
            })
            .take(MAX_MEDIA)
            .collect();
        if !items.is_empty() {
            self.0.push(json!({ "type": 12, "items": items }));
        }
    }
    /// The same for pictures that are not for everybody: a press shows them.
    fn blurred_media(&mut self, items: Vec<(Value, Value)>) {
        let before = self.0.len();
        self.media(items);
        for gallery in &mut self.0[before..] {
            for item in gallery["items"].as_array_mut().into_iter().flatten() {
                item["spoiler"] = json!(true);
            }
        }
    }
    /// The rest of a text, which unfolds.
    fn fold(&mut self, rest: &str) {
        let content = match self.room() {
            room @ 16.. => safe_text(&json!(rest), room),
            _ => return,
        };
        self.1 += len16(&content);
        let more = pick("Read more", "Czytaj dalej");
        let shown = text_display(&content);
        self.0.push(crate::fold::component(more, &content, shown));
    }
    /// Texts with a small picture on the right (Section + Thumbnail).
    fn section(&mut self, texts: Vec<String>, thumbnail: &Value) {
        let mut texts_out: Vec<Value> = Vec::new();
        for t in texts.into_iter().take(3) {
            let room = self.room();
            if room < 16 {
                break;
            }
            let t = safe_text(&json!(t), room);
            if !t.is_empty() {
                self.1 += len16(&t);
                texts_out.push(text_display(&t));
            }
        }
        let texts = texts_out;
        match media_url(thumbnail) {
            Some(url) if !texts.is_empty() => self.0.push(json!({
                "type": 9,
                "components": texts,
                "accessory": { "type": 11, "media": { "url": url } },
            })),
            _ => self.0.extend(texts),
        }
    }
    /// Link buttons side by side in one row.
    fn buttons(&mut self, buttons: &[(&str, &Value)]) {
        let row: Vec<Value> = buttons
            .iter()
            .filter_map(|(label, url)| {
                let url = discord_url(url, MAX_BUTTON_URL)?;
                let label = safe_text(&json!(label), MAX_BUTTON);
                (!label.is_empty())
                    .then(|| json!({ "type": 2, "style": 5, "label": label, "url": url }))
            })
            .collect();
        if !row.is_empty() {
            self.0.push(json!({ "type": 1, "components": row }));
        }
    }

    /// A link button; an address too long for one (Google News, tracking
    /// links) becomes a link in the text.
    fn button(&mut self, label: &str, url: &Value) {
        let label = safe_text(&json!(label), MAX_BUTTON);
        let Some(url) = discord_url(url, MAX_BUTTON_URL) else {
            if let Some(link) = text_link(&label, url)
                && len16(&link) <= self.room()
            {
                self.text(link);
            }
            return;
        };
        if !label.is_empty() {
            self.0.push(json!({ "type": 1, "components": [{ "type": 2, "style": 5, "label": label, "url": url }] }));
        }
    }

    /// One more button, next to the last one.
    fn next_button(&mut self, label: &str, url: &Value) {
        let label = safe_text(&json!(label), MAX_BUTTON);
        let row = self.0.last_mut().filter(|c| c["type"] == json!(1));
        let row = row.and_then(|row| row["components"].as_array_mut());
        match (discord_url(url, MAX_BUTTON_URL), row) {
            (Some(url), Some(row)) => {
                row.push(json!({ "type": 2, "style": 5, "label": label, "url": url }));
            }
            _ => self.button(&label, url),
        }
    }
}

/// A link for the text, for an address no button can have.
fn text_link(label: &str, url: &Value) -> Option<String> {
    let url = http_url(url).filter(|u| len16(u) <= 2000)?;
    Some(format!("[{label}]({})", crate::text::markdown_url(&url)))
}

/// The video a link to YouTube leads to: none for a post of the channel, a
/// playlist or a channel (`/post/UgkxI__lEBF…`).
fn youtube_video(link: &str) -> Option<&str> {
    static ID: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(
            r"(?:[?&]v=|youtu\.be/|/(?:shorts|live|embed|v)/)([A-Za-z0-9_-]{11})(?:[^A-Za-z0-9_-]|$)",
        )
        .expect("static regex")
    });
    ID.captures(link)
        .map(|found| found.get(1).expect("group 1").as_str())
}

fn youtube_thumbnail(link: &str) -> Option<String> {
    youtube_video(link).map(|id| format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"))
}

fn attachments(entry: &Value, username: &Value) -> Vec<(Value, Value)> {
    get(entry, "attachments")
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_MEDIA)
        .map(|u| (u.clone(), username.clone()))
        .collect()
}

/// Markdown text of a Steam PICS entry, SteamDB-bot style: app name linking
/// the changelist, the change number, then what changed.
fn steam_pics_text(p: &Value) -> (String, String, Option<u32>) {
    let s = |k: &str| js::to_string_or_empty(get(p, k)).trim().to_string();
    // Markdown link text must not close the link early.
    let clean = |t: String| t.replace(['[', ']'], "").replace('\n', " ");
    let name = clean(s("name"));
    let branch = clean(s("branch"));
    let build = match (s("buildid"), s("buildLink")) {
        (id, link) if !id.is_empty() && http_url(&json!(link)).is_some() => {
            format!("[build {id}]({link})")
        }
        (id, _) if !id.is_empty() => format!("build {id}"),
        _ => String::new(),
    };
    let (what, accent) = match s("kind").as_str() {
        "Current" => (format!("Current public {build}"), Some(0x5865F2)),
        "Build" => (format!("Depots (public, {build})"), Some(0x66C0F4)),
        "Branch added" => (format!("Depots (Added {branch}, {build})"), Some(0x57F287)),
        "Branch build" => (format!("Depots ({branch}, {build})"), Some(0xE67E22)),
        "Branch removed" => (format!("Depots (Removed {branch})"), Some(0xED4245)),
        // No build or branch change: yellow, with the keys that changed, if any.
        "Changelist" => (clean(s("keys")), Some(0xFEE75C)),
        other => (clean(other.to_string()), None),
    };
    let details: Vec<String> = get(p, "details")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|line| Some((line.get(0)?.as_str()?, line.get(1)?.as_str()?)))
        .map(|(what, values)| {
            let values = crate::text::escape_markdown(&values.replace('\n', " "));
            format!("{what}: **{values}**")
        })
        .collect();
    let mut lines = Vec::new();
    lines.push(format!("Changelist {}", s("change")));
    // The lines say more than the names of what changed.
    if !what.is_empty() && (details.is_empty() || s("kind") != "Changelist") {
        lines.push(format!("Changed: **{what}**"));
    }
    lines.extend(details);
    (name, lines.join("\n"), accent)
}

/// A Steam PICS entry as a classic embed, SteamDB-bot style. Not Components
/// V2: its thumbnail keeps the portrait capsule's shape (V2 crops it square).
/// Discord cannot turn such a message into a V2 one later, so SteamMerge
/// never edits these posts (`steam_merge::find`).
fn steam_pics_embed(entry: &Value, p: &Value) -> (Value, String) {
    let (name, text, accent) = steam_pics_text(p);
    // Author line with the game's own icon: as tall as SteamDB's site line,
    // so the text reaches the bottom of the capsule.
    let author = match js::to_string_or_empty(get(p, "kind")).as_str() {
        "Current" => "Current build",
        "Build" => "New build",
        "Branch added" => "Branch added",
        "Branch build" => "Branch build",
        "Branch removed" => "Branch removed",
        "Changelist" => "Changelist",
        _ => "Steam change",
    };
    let mut embed = json!({
        "author": { "name": author },
        "title": safe_text(&json!(name), 256),
        "description": safe_text(&json!(text), 4000),
    });
    if let Some(icon) = http_url(get(p, "icon")) {
        embed["author"]["icon_url"] = json!(icon);
    }
    if let Some(link) = http_url(get(p, "changeLink")) {
        embed["url"] = json!(link);
    }
    if let Some(color) = accent {
        embed["color"] = json!(color);
    }
    if let Some(thumb) = http_url(get(p, "thumbnail")) {
        embed["thumbnail"] = json!({ "url": thumb });
    }
    let label = js::to_string(js::or(&[
        get(entry, "title"),
        get(entry, "link"),
        &json!("(no title)"),
    ]));
    (json!({ "embeds": [embed] }), label)
}

/// The webhook payload an entry would be posted with (no mention), for
/// `xfeeder preview --payload`.
pub fn preview_payload(entry: &Value) -> Value {
    with_mention(webhook_payload(entry).0, None, true)
}

/// Who wrote it and what it is about, or else which site it is from (feeds
/// like Steam, SteamDB and onet name no author), and when.
fn who_and_when(entry: &Value) -> Option<String> {
    let link = get(entry, "link");
    let author = author_name(get(entry, "author"));
    let about = crate::subject::about(entry).map(|subject| {
        let sign = crate::subject::sign(link);
        format!("{sign} {}", crate::text::escape_markdown(&subject))
    });
    let who = if !author.is_empty() {
        Some(format!("👤 {}", crate::text::escape_markdown(&author)))
    } else if about.is_some() {
        None
    } else {
        link.as_str()
            .and_then(|l| url::Url::parse(l).ok())
            .and_then(|u| {
                u.host_str()
                    .map(|h| h.trim_start_matches("www.").to_string())
            })
            .map(|host| format!("🌐 {host}"))
    };
    let when = truthy(get(entry, "isoDate"))
        .then(|| discord_time(&js::to_string(get(entry, "isoDate"))))
        .filter(|t| !t.is_empty())
        .map(|t| format!("🕒 {t}"));
    let parts: Vec<String> = [who, about, when].into_iter().flatten().collect();
    (!parts.is_empty()).then(|| parts.join(" • "))
}

/// A video that plays in Discord (`YouTubePlayer`): it makes the player
/// itself, a second or so after the post, for a link in a classic message. A
/// message with components gets none.
fn with_player(entry: &Value, title: &Value, link: &str) -> Value {
    let mut lines = vec![format!("📺 **{}**", post_title(title))];
    lines.extend(who_and_when(entry));
    lines.push(link.trim().to_string());
    json!({ "content": lines.join("\n") })
}

/// An episode that plays in Discord (`AudioPlayer`): since 23 November 2026
/// the address of a sound file in a classic message gets a player, but not
/// beside an embed of our own. It is the one address of the message that
/// Discord may look at, the others stand in `<…>`.
fn with_sound(entry: &Value) -> Option<Value> {
    // Of 2,000 characters: a mention of `Ping` goes above it.
    const MOST: usize = 1800;
    let (listen, file) = crate::video::listen(entry)?;
    let player = format!("[{listen}]({})", discord_url(file, 1000)?);
    // (A bracket in the text of a link would end it.)
    let title = digest_title(entry).replace('[', "(").replace(']', ")");
    let title = crate::text::escape_markdown(&title);
    let title = match digest_link(entry) {
        Some(link) => format!("[{title}](<{}>)", crate::text::markdown_url(&link)),
        None => title,
    };
    let sign = js::trimmed_str(get(entry, "sign")).unwrap_or("🎧");
    let heading = format!("{sign} **{title}**");
    let end: Vec<String> = who_and_when(entry).into_iter().chain([player]).collect();
    let end = end.join("\n");
    let room = MOST.saturating_sub(len16(&heading) + len16(&end) + 2);
    let body = post_body(entry);
    let mut length = room;
    let body = loop {
        let text = crate::text::cut_text(&body, length);
        let text = crate::text::without_previews(&text).into_owned();
        match len16(&text).saturating_sub(room) {
            0 => break text,
            over => length = length.saturating_sub(over),
        }
    };
    let parts = [heading, body, end];
    let parts: Vec<&str> = parts.iter().map(|part| part.trim()).collect();
    let parts: Vec<&str> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    Some(json!({ "content": parts.join("\n") }))
}

/// The post of a YouTube video or an episode in the other of its two layouts.
/// A message stays of the kind it was sent as, whatever the channel wants now.
fn other_layout(entry: &Value) -> Option<Value> {
    let link = get(entry, "link").as_str().unwrap_or("");
    let player = match crate::parsers::on_youtube(link) {
        true => crate::template::PLAYER,
        false if truthy(get(entry, "audio")) => crate::template::SOUND,
        false => return None,
    };
    let mut entry = entry.clone();
    entry[player] = json!(!truthy(get(&entry, player)));
    Some(entry)
}

fn webhook_payload(entry: &Value) -> (Value, String) {
    if get(entry, "steamPics").is_object() && !truthy(get(entry, "merged")) {
        return steam_pics_embed(entry, get(entry, "steamPics"));
    }
    let mut c = Container(Vec::new(), 0);
    let open = pick("Open", "Otwórz");
    let link = get(entry, "link");
    let title = get(entry, "title");
    let link_text = link.as_str().unwrap_or("");
    #[allow(clippy::needless_late_init)]
    let label;
    if link_text.contains("youtu") && crate::parsers::on_youtube(link_text) {
        let name = js::or(&[title, &json!(pick("New video", "Nowy film"))]).clone();
        label = format!("YouTube: {}", js::to_string(title));
        if truthy(get(entry, crate::template::PLAYER)) && youtube_video(link_text).is_some() {
            return (with_player(entry, &name, link_text), label);
        }
        // Literally, and whose video it is: a channel may follow fifty.
        let tidy = crate::text::tidy();
        c.text(match tidy {
            true => format!("📺 **{}**", post_title(&name)),
            false => format!("📺 {}", js::to_string(&name)),
        });
        c.text(link.clone());
        let thumb = if truthy(get(entry, "enclosure")) {
            get(entry, "enclosure").clone()
        } else {
            youtube_thumbnail(link_text).map_or(Value::Null, Value::String)
        };
        c.media(vec![(thumb, js::or(&[title, &json!("Thumbnail")]).clone())]);
        let known = ["author", "isoDate"]
            .iter()
            .any(|key| truthy(get(entry, key)));
        if tidy
            && known
            && let Some(line) = who_and_when(entry)
        {
            c.text(line);
        }
        c.button(pick("Open on YouTube", "Otwórz na YouTube"), link);
        // (A video that Hacker News talks about.)
        if let Some(talk) = talk_of(entry).filter(|talk| link != talk.page) {
            c.next_button(&talk.label, &json!(talk.page));
        }
    } else if truthy(get(entry, "discordData")) {
        let username = js::or(&[get(entry, "author"), &json!("User")]).clone();
        let timestamp = if truthy(get(entry, "isoDate")) {
            discord_time(&js::to_string(get(entry, "isoDate")))
        } else {
            String::new()
        };
        c.text(format!(
            "💬 {} **{}**",
            pick("New message from", "Nowa wiadomość od"),
            js::to_string(&username)
        ));
        c.text(get(entry, "contentSnippet").clone());
        let mut media = Vec::new();
        if truthy(get(entry, "enclosure")) {
            media.push((get(entry, "enclosure").clone(), username.clone()));
        }
        if truthy(get(entry, "embedThumbnail")) {
            media.push((get(entry, "embedThumbnail").clone(), json!("Embed")));
        }
        media.extend(attachments(entry, &username));
        c.media(media);
        let referenced = get(entry, "referenced");
        if truthy(referenced) {
            c.text(format!(
                "↪️ *{}: {} — \"{}\"*",
                pick("Reply to", "W odpowiedzi na"),
                js::to_string(js::or(&[get(referenced, "author"), &json!("Anonymous")])),
                truncate(get(referenced, "content"), 100)
            ));
        }
        c.text(format!("👤 {} • 🕒 {timestamp}", js::to_string(&username)));
        c.button(open, link);
        label = format!("Discord message from {}", js::to_string(&username));
    } else if truthy(get(entry, "attachments"))
        || truthy(get(entry, "content"))
        || truthy(get(entry, "referenced"))
    {
        let username = js::or(&[
            js::path(entry, &["author", "username"]),
            get(entry, "author"),
            &json!("User"),
        ])
        .clone();
        let timestamp = if truthy(get(entry, "timestamp")) {
            discord_time(&js::to_string(get(entry, "timestamp")))
        } else {
            String::new()
        };
        c.text(format!(
            "💬 {} **{}**",
            pick("New message from", "Nowa wiadomość od"),
            js::to_string(&username)
        ));
        c.text(get(entry, "content").clone());
        c.media(attachments(entry, &username));
        let referenced = get(entry, "referenced");
        if truthy(referenced) {
            c.text(format!(
                "↪️ *{}: {} — \"{}\"*",
                pick("Reply to", "W odpowiedzi na"),
                js::to_string(js::or(&[get(referenced, "author"), &json!("Anonymous")])),
                truncate(get(referenced, "content"), 100)
            ));
        }
        c.text(format!("👤 {} • 🕒 {timestamp}", js::to_string(&username)));
        c.button(open, link);
        label = format!("Discord message from {}", js::to_string(&username));
    } else {
        // `AudioPlayer`: the episode plays under its post.
        if truthy(get(entry, crate::template::SOUND))
            && crate::template::of(entry, "Discord").is_none()
            && let Some(post) = with_sound(entry)
        {
            let label = js::to_string(js::or(&[title, link, &json!("(no title)")]));
            return (post, label);
        }
        let heading = news(format!("**{}**", post_title(title)), entry);
        // The body gets what the heading and the lines under it leave of the
        // 4000 a message may hold, cut at a line like PostText does.
        let linked = discord_url(link, MAX_BUTTON_URL)
            .is_none()
            .then(|| text_link(open, link))
            .flatten()
            .map_or(0, |l| len16(&l));
        let budget = TOTAL_TEXT.saturating_sub(len16(&heading) + 400 + linked);
        let body = crate::text::cut_text(&post_body(entry), budget);
        let image = get(entry, "enclosure");
        // A video plays where its still would be.
        let video = crate::video::of_entry(entry).map(|video| json!(video));
        let avatar = crate::text::is_avatar(image);
        let description = js::or(&[title, &json!("Media")]).clone();
        // The entry image and the other pictures of the post (`images`, a
        // Bluesky post has up to four) in one gallery.
        let first = video.as_ref().or((!avatar).then_some(image));
        let more = get(entry, "images").as_array().into_iter().flatten();
        let gallery: Vec<(Value, Value)> = first
            .into_iter()
            .chain(more.filter(|_| !avatar))
            .map(|picture| (picture.clone(), description.clone()))
            .collect();
        // The channel's `Template`: its text instead of the heading, body,
        // offer and author lines.
        let templated = crate::template::of(entry, "Discord")
            .map(|template| {
                let site = crate::sender::site(entry);
                let author = crate::text::escape_markdown(&author_name(get(entry, "author")));
                let categories = get(entry, "categories")
                    .as_array()
                    .map(|list| {
                        list.iter()
                            .filter_map(js::trimmed_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_default();
                let date = js::trimmed_str(get(entry, "isoDate"))
                    .map(discord_time)
                    .unwrap_or_default();
                crate::template::fill(
                    template,
                    &[
                        ("title", post_title(title)),
                        ("text", body.clone()),
                        (
                            "link",
                            http_url(link)
                                .map(|l| crate::text::markdown_url(&l).into_owned())
                                .unwrap_or_default(),
                        ),
                        ("author", author.trim().to_string()),
                        ("site", site),
                        (
                            "subject",
                            crate::text::escape_markdown(
                                js::trimmed_str(get(entry, "subject")).unwrap_or(""),
                            ),
                        ),
                        ("date", date),
                        ("categories", crate::text::escape_markdown(&categories)),
                        ("offer", offer_line(entry, false).unwrap_or_default()),
                    ],
                    false,
                )
            })
            .filter(|text| !text.is_empty());
        let talk = crate::discussion::button(&body)
            .filter(|_| templated.is_none() && crate::text::tidy())
            .map(|talk| (talk.text.to_string(), talk.label, json!(talk.page)));
        let (body, talk) = match talk {
            Some((text, label, page)) => (text, Some((label, page))),
            None => (body, None),
        };
        let mut texts = match &templated {
            Some(text) => vec![text.clone()],
            None if says_title(title, &body) => vec![news(body, entry)],
            None => match linked_title(title, &body) {
                Some((line, rest)) => vec![news(format!("**{line}**"), entry), rest],
                None => vec![heading, body],
            },
        };
        // `FoldText`: the rest of a long text unfolds under its beginning.
        let fold = crate::fold::of(entry).filter(|_| templated.is_none());
        let rest = fold.zip(texts.last_mut()).and_then(|(shown, text)| {
            let (start, rest) = crate::fold::split(text, shown)?;
            let (start, rest) = (start.to_string(), rest.to_string());
            *text = start;
            Some(rest)
        });
        if avatar {
            c.section(texts, image);
        } else {
            texts.into_iter().for_each(|text| c.text(text));
        }
        if let Some(rest) = rest {
            c.fold(&rest);
        }
        match crate::adult::hides(entry) {
            true => c.blurred_media(gallery),
            false => c.media(gallery),
        }
        if templated.is_none()
            && let Some(line) = offer_line(entry, false)
        {
            c.text(line);
        }
        if templated.is_none()
            && let Some(line) = who_and_when(entry)
        {
            c.text(line);
        }
        // Steam announcement merged with its SteamDB build (`SteamMerge`).
        let merged = get(entry, "merged");
        if truthy(get(merged, "link")) {
            c.text(format!(
                "🛠️ {}",
                js::to_string(js::or(&[get(merged, "title"), &json!("SteamDB build")]))
            ));
            c.buttons(&[(open, link), ("SteamDB", get(merged, "link"))]);
        } else if truthy(get(get(entry, "offer"), "status"))
            // An upcoming offer cannot be claimed yet, a free weekend, a
            // discounted game and Steam's news (`steam_lists`) at all.
            && get(get(entry, "offer"), "status").as_str().is_none_or(|status| status == "Free now")
            && !is_over(entry)
        {
            c.button(pick("Claim", "Odbierz"), link);
        } else {
            c.button(open, link);
        }
        if let Some((label, page)) = talk.filter(|(_, page)| page != link) {
            c.next_button(&label, &page);
        }
        if let Some((label, file)) = crate::video::listen(entry) {
            c.next_button(&label, file);
        }
        label = js::to_string(js::or(&[title, link, &json!("(no title)")]));
    }
    fit(&mut c.0);
    (
        json!({ "flags": COMPONENTS_V2, "components": [{ "type": 17, "components": c.0 }] }),
        label,
    )
}

/// `Settings.DiscordPacing` (on unless `false`): webhook calls are paced by
/// Discord's own rate-limit headers instead of a fixed pause after every
/// post. With requests left in the webhook's bucket the next post goes at
/// once; with none left it waits `X-RateLimit-Reset-After`; an answer
/// without the headers keeps the old 500 ms gap. `false` = the fixed pause.
static PACING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Per webhook (URL path), what is known of its limits.
static PACE: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Pace>>> =
    std::sync::LazyLock::new(Default::default);

/// Discord takes this many posts into one channel at once, from all webhooks
/// together, and then one every [`CHANNEL_EVERY`]. No header tells it, only a
/// refusal does (429, `X-RateLimit-Scope: shared`, with calls left in the
/// webhook's own limit). Measured on 2026-12-23: 44 posts in the first 30 s,
/// 15 in every 30 s after them.
const CHANNEL_POSTS: u32 = 30;
const CHANNEL_EVERY: Duration = Duration::from_secs(2);

/// How often one post may be refused because its channel is full: other
/// webhooks and other programs post there too.
const CHANNEL_TRIES: u32 = 20;

/// What a webhook takes in one window of its limit, as long as no answer says
/// otherwise.
const WINDOW_CALLS: u32 = 5;
const WINDOW: Duration = Duration::from_secs(2);

/// The calls a webhook still takes in this window of its limit. Those on
/// their way are taken off: posts of several channels go through one webhook,
/// and one is sent before the answer to another says how many are left.
struct Window {
    /// `None`: the answers do not say.
    left: Option<u32>,
    limit: u32,
    /// When all of them are free again.
    reset: tokio::time::Instant,
    on_the_way: u32,
}

impl Window {
    /// Takes a place for a call. `Err`: when to ask again.
    fn take(&mut self, now: tokio::time::Instant) -> Result<(), tokio::time::Instant> {
        if let Some(left) = &mut self.left {
            if now >= self.reset {
                *left = self.limit.saturating_sub(self.on_the_way).max(1);
                self.reset = now + WINDOW;
            }
            match left.checked_sub(1) {
                Some(fewer) => *left = fewer,
                None => return Err(self.reset),
            }
        }
        self.on_the_way += 1;
        Ok(())
    }

    /// What an answer says (its call is no longer on its way).
    fn told(&mut self, now: tokio::time::Instant, response: &http::Response) {
        let number = |name: &str| rate_number(response, name);
        let (Some(left), Some(reset)) = (
            number("x-ratelimit-remaining"),
            number("x-ratelimit-reset-after"),
        ) else {
            self.left = None;
            return;
        };
        let (left, reset) = (left as u32, now + Duration::from_secs_f64(reset.min(60.0)));
        self.limit = number("x-ratelimit-limit").map_or(WINDOW_CALLS, |limit| limit as u32);
        // Of the window the places were taken in, or of the next one.
        let same = self.reset + Duration::from_millis(300) >= reset;
        self.left = Some(match self.left {
            Some(known) if same => known.min(left),
            _ => left.saturating_sub(self.on_the_way),
        });
        self.reset = if same { self.reset.max(reset) } else { reset };
    }
}

struct Pace {
    window: Window,
    /// When the webhook's next call may go, by its rate-limit headers.
    next: tokio::time::Instant,
    /// When its channel takes [`CHANNEL_POSTS`] at once again. Not known
    /// until Discord refuses a post for that.
    whole: Option<tokio::time::Instant>,
    /// [`CHANNEL_EVERY`], shorter in a test.
    every: Duration,
}

impl Pace {
    fn new(now: tokio::time::Instant) -> Self {
        Self {
            window: Window {
                left: Some(WINDOW_CALLS),
                limit: WINDOW_CALLS,
                reset: now + WINDOW,
                on_the_way: 0,
            },
            next: now,
            whole: None,
            every: CHANNEL_EVERY,
        }
    }

    /// When a call may go, asked for `now`. A new post gets a place of its
    /// own: posts of several channels wait for the same webhook.
    fn turn(&mut self, now: tokio::time::Instant, edit: bool) -> tokio::time::Instant {
        let at = self.next.max(now);
        let Some(whole) = self.whole.filter(|_| !edit) else {
            return at;
        };
        let at = whole
            .checked_sub(self.every * (CHANNEL_POSTS - 1))
            .map_or(at, |free| at.max(free));
        self.whole = Some(whole.max(at) + self.every);
        at
    }

    /// The channel is full: its next post may go after `wait`. `true` when
    /// that was not known.
    fn full(&mut self, now: tokio::time::Instant, wait: Duration) -> bool {
        let news = self.whole.is_none_or(|whole| whole <= now);
        let whole = now + wait + self.every * (CHANNEL_POSTS - 1);
        self.whole = Some(self.whole.map_or(whole, |known| known.max(whole)));
        news
    }
}

fn with_pace<T>(key: &str, then: impl FnOnce(&mut Pace, tokio::time::Instant) -> T) -> T {
    let now = tokio::time::Instant::now();
    let mut all = PACE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    then(
        all.entry(key.to_string()).or_insert_with(|| Pace::new(now)),
        now,
    )
}

/// The gap kept after a webhook answer without rate-limit headers (and the
/// fixed pause after every post when pacing is off).
pub const FIXED_GAP: Duration = Duration::from_millis(500);

pub fn set_pacing(root: &Value) {
    let on = get(get(root, "Settings"), "DiscordPacing") != &Value::Bool(false);
    PACING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether webhook calls pace themselves (no fixed pause needed after them).
pub fn pacing() -> bool {
    PACING.load(std::sync::atomic::Ordering::Relaxed)
}

fn rate_number(response: &http::Response, name: &str) -> Option<f64> {
    let number = response.header(name)?.trim().parse::<f64>().ok()?;
    (number.is_finite() && number >= 0.0).then_some(number)
}

/// How long to wait after an answer before the next call to the webhook.
fn pace_after(response: &http::Response) -> Duration {
    let number = |name: &str| rate_number(response, name);
    match (
        number("x-ratelimit-remaining"),
        number("x-ratelimit-reset-after"),
    ) {
        (Some(left), _) if left >= 1.0 => Duration::ZERO,
        (Some(_), Some(reset)) => Duration::from_secs_f64(reset.min(60.0)),
        _ => FIXED_GAP,
    }
}

/// A call that has its place in the window of the webhook (its path), until
/// it is answered or given up.
struct OnTheWay<'a>(&'a str);

impl Drop for OnTheWay<'_> {
    fn drop(&mut self) {
        with_pace(self.0, |pace, _| {
            pace.window.on_the_way = pace.window.on_the_way.saturating_sub(1);
        });
    }
}

async fn wait_turn<'a>(
    key: &'a str,
    edit: bool,
    cancel: &CancellationToken,
) -> Result<OnTheWay<'a>, SendError> {
    loop {
        let turn = with_pace(key, |pace, now| {
            pace.window.take(now).map(|()| pace.turn(now, edit))
        });
        let place = turn.is_ok().then(|| OnTheWay(key));
        let (Ok(at) | Err(at)) = turn;
        if at > tokio::time::Instant::now() {
            tokio::select! {
                () = tokio::time::sleep_until(at) => {}
                () = cancel.cancelled() => return Err(SendError::Cancelled),
            }
        }
        if let Some(place) = place {
            return Ok(place);
        }
    }
}

fn note_turn(key: &str, response: &http::Response) {
    let gap = pace_after(response);
    with_pace(key, |pace, now| {
        pace.next = now + gap;
        pace.window.told(now, response);
    });
}

/// How long until a full channel takes its next post, when that is what a 429
/// says. The body has it to the millisecond, the header in whole seconds.
fn channel_full(response: &http::Response) -> Option<Duration> {
    let seconds = shared_wait(response)?;
    (seconds * 1000.0 <= DISCORD_WAIT_MAX_MS as f64).then(|| Duration::from_secs_f64(seconds))
}

/// The seconds that a 429 for a whole channel asks for.
fn shared_wait(response: &http::Response) -> Option<f64> {
    if response.header("x-ratelimit-scope") != Some("shared") {
        return None;
    }
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let header = response.header("retry-after").and_then(|v| v.parse().ok());
    let seconds = [Some(js::to_number(get(&body, "retry_after"))), header]
        .into_iter()
        .flatten()
        .filter(|s| s.is_finite() && *s > 0.0)
        .fold(f64::INFINITY, f64::min);
    Some(if seconds.is_finite() { seconds } else { 1.0 })
}

/// How long a 429 asks to wait (ms), and whether for all of Discord.
///
/// A webhook's own limit comes with `X-RateLimit-Reset-After`, in seconds.
/// The `retry_after` of an answer without it is in seconds or, for addresses
/// without a version, in milliseconds: at most 15 s are waited then. An
/// answer with neither is the firewall's, for every request from this
/// machine: `Retry-After` in seconds, up to an hour and more.
fn discord_wait(response: &http::Response, attempt: u32) -> (u64, bool) {
    let ms = |seconds: f64| (seconds * 1000.0).ceil().clamp(500.0, 86_400_000.0) as u64;
    let header = |name: &str| {
        response
            .header(name)
            .and_then(|v| v.trim().parse::<f64>().ok())
            .filter(|n| n.is_finite() && *n > 0.0)
    };
    // (Of a full channel the webhook's own count says nothing.)
    if let Some(seconds) = shared_wait(response) {
        return (ms(seconds), false);
    }
    if let Some(reset) = header("x-ratelimit-reset-after") {
        return (ms(reset), false);
    }
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let from_body = js::to_number(get(&body, "retry_after"));
    if from_body.is_finite() && from_body > 0.0 {
        return (ms(from_body).min(15_000), false);
    }
    match header("retry-after") {
        Some(retry) => (ms(retry), true),
        None => (ms(0.5 * 2f64.powi(attempt as i32)), false),
    }
}

/// The longest wait of a 429 taken inside one post. The webhook limits are a
/// minute at most.
const DISCORD_WAIT_MAX_MS: u64 = 60_000;

/// Until when Discord asked not to be called for longer than that: at all
/// (by host), or one webhook (by its path).
static LEFT_ALONE: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, tokio::time::Instant>>,
> = std::sync::LazyLock::new(Default::default);

fn leave_alone(what: &str, ms: u64) {
    LEFT_ALONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .insert(
            what.to_string(),
            tokio::time::Instant::now() + Duration::from_millis(ms),
        );
}

/// `Err` while Discord does not want to be called.
fn may_call(url: &url::Url) -> Result<(), SendError> {
    let now = tokio::time::Instant::now();
    let mut waits = LEFT_ALONE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    waits.retain(|_, until| *until > now);
    let until = [url.host_str().unwrap_or(""), url.path()]
        .iter()
        .filter_map(|what| waits.get(*what))
        .max();
    match until {
        Some(until) => Err(later("Discord", (*until - now).as_secs())),
        None => Ok(()),
    }
}

/// `what` asked for `seconds` without a post.
pub fn later(what: &str, seconds: u64) -> SendError {
    let minutes = seconds.div_ceil(60);
    SendError::Later(format!("{what} takes nothing for another {minutes} min"))
}

/// A message posted through a webhook.
#[derive(Clone, Debug, PartialEq)]
pub struct SentMessage {
    pub id: String,
    /// Channel or thread the message is in.
    pub channel_id: String,
}

/// Webhook URL with `with_components`, `wait` and `thread_id`; with a
/// message id, the URL of that message (for editing).
fn webhook_url(
    webhook: &str,
    thread: Option<&str>,
    message: Option<&str>,
) -> Result<url::Url, SendError> {
    let mut url =
        url::Url::parse(webhook).map_err(|_| SendError::Failed("Invalid webhookUrl.".into()))?;
    if let Some(id) = message {
        if !id.chars().all(|c| c.is_ascii_digit()) || id.is_empty() {
            return Err(SendError::Failed("Invalid message id.".into()));
        }
        url.path_segments_mut()
            .map_err(|_| SendError::Failed("Invalid webhookUrl.".into()))?
            .pop_if_empty()
            .extend(["messages", id]);
    }
    let retained: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(k, _)| !matches!(k.as_ref(), "with_components" | "wait" | "thread_id"))
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    {
        let mut query = url.query_pairs_mut();
        query
            .clear()
            .extend_pairs(retained)
            .append_pair("with_components", "true");
        if message.is_none() {
            query.append_pair("wait", "true");
        }
        if let Some(thread) = thread.filter(|t| !t.is_empty() && *t != "null") {
            query.append_pair("thread_id", thread);
        }
    }
    Ok(url)
}

/// POST (new message) or PATCH (edit) with Discord's 429 handling.
async fn webhook_call(
    url: &url::Url,
    payload: &Value,
    edit: bool,
    label: &str,
    cancel: &CancellationToken,
) -> Result<http::Response, SendError> {
    let pacing = pacing();
    let (mut attempt, mut full, mut kinds) = (0, 0, 0);
    while attempt <= MAX_429_RETRIES {
        may_call(url)?;
        let place = match pacing {
            true => Some(wait_turn(url.path(), edit, cancel).await?),
            false => None,
        };
        let result = if edit {
            http::patch_json(url.as_str(), payload, None, cancel).await
        } else {
            let payload = crate::sender::outgoing(crate::forum::outgoing(payload, url));
            http::post_json(url.as_str(), &payload, None, cancel).await
        };
        drop(place);
        if pacing {
            match &result {
                Ok(response) => note_turn(url.path(), response),
                Err(HttpError::Status(response)) => note_turn(url.path(), response),
                Err(_) => {}
            }
        }
        if let Err(HttpError::Status(response)) = &result
            && response.status == 429
            && pacing
            && full < CHANNEL_TRIES
            && let Some(wait) = channel_full(response)
        {
            full += 1;
            crate::diag::expert(
                "discord.rate_limited",
                json!({ "waitMs": wait.as_millis() as u64, "attempt": full,
                        "global": false, "scope": "shared" }),
            );
            if with_pace(url.path(), |pace, now| pace.full(now, wait)) {
                crate::info!(
                    "Discord delivery",
                    "The channel takes no more posts at once: the next ones go one every {} s",
                    CHANNEL_EVERY.as_secs()
                );
            }
            continue;
        }
        match result {
            Ok(response) => return Ok(response),
            Err(HttpError::Status(response))
                if response.status == 429 && attempt < MAX_429_RETRIES =>
            {
                let (wait, all) = discord_wait(&response, attempt);
                crate::diag::expert(
                    "discord.rate_limited",
                    json!({ "waitMs": wait, "attempt": attempt + 1,
                            "global": response.header("x-ratelimit-global").is_some(),
                            "scope": response.header("x-ratelimit-scope").unwrap_or("") }),
                );
                if wait > DISCORD_WAIT_MAX_MS {
                    leave_alone(
                        if all {
                            url.host_str().unwrap_or("")
                        } else {
                            url.path()
                        },
                        wait,
                    );
                    return Err(later("Discord", wait / 1000));
                }
                crate::warn!(
                    "Discord delivery",
                    "Rate limited (429), attempt {}/{MAX_429_RETRIES}, waiting {wait}ms",
                    attempt + 1
                );
                tokio::select! {
                    () = tokio::time::sleep(Duration::from_millis(wait)) => {}
                    () = cancel.cancelled() => return Err(SendError::Cancelled),
                }
                attempt += 1;
            }
            Err(HttpError::Status(response))
                if !edit
                    && kinds < 3
                    && (crate::forum::other_kind(
                        url,
                        payload,
                        response.status,
                        &response.body,
                    ) || crate::sender::is_refused(
                        payload,
                        response.status,
                        &response.body,
                    )) =>
            {
                kinds += 1;
            }
            Err(HttpError::Cancelled) => return Err(SendError::Cancelled),
            // An edit made twice is the same message: asked once more.
            Err(HttpError::Unanswered(_)) if edit && attempt == 0 && !cancel.is_cancelled() => {
                attempt += 1;
            }
            Err(error) => {
                let detail = error
                    .response()
                    .map(|r| {
                        format!(
                            " status={} response={}",
                            r.status,
                            js::prefix16(&r.body, 300)
                        )
                    })
                    .unwrap_or_default();
                crate::error!(
                    "Discord delivery",
                    "Webhook {} failed for {}: {error}{}",
                    if edit { "edit" } else { "delivery" },
                    crate::diag::sanitize_text(label),
                    crate::diag::sanitize_text(&detail)
                );
                if let Some(r) = error.response() {
                    // Editing a message that was deleted: not a dead target.
                    if edit && r.status == 404 && r.body.contains("10008") {
                        return Err(SendError::Gone);
                    }
                    if discord_target_gone(r.status, &r.body) {
                        return Err(SendError::Unreachable(format!(
                            "{error}{}",
                            crate::diag::sanitize_text(&detail)
                        )));
                    }
                }
                let refused = error
                    .response()
                    .is_some_and(|r| matches!(r.status, 400 | 413));
                return Err(match error.into() {
                    SendError::Failed(why) if refused => SendError::Refused(why),
                    error => error,
                });
            }
        }
    }
    Err(SendError::Failed(
        "Discord rate limit retries exhausted.".into(),
    ))
}

/// Put the `Ping` line above the post and set `allowed_mentions`: only the
/// configured mentions may notify, and only when `notify` (new posts).
fn with_mention(mut payload: Value, mention: Option<&crate::ping::Mention>, notify: bool) -> Value {
    if let Some(mention) = mention {
        if let Some(components) = payload["components"].as_array_mut() {
            components.insert(0, json!({ "type": 10, "content": mention.line }));
        } else if payload["embeds"].is_array() {
            payload["content"] = json!(mention.line);
        } else if let Some(text) = payload["content"].as_str() {
            payload["content"] = json!(format!("{}\n{text}", mention.line));
        }
    }
    payload["allowed_mentions"] = match mention {
        Some(mention) if notify => mention.allowed.clone(),
        _ => crate::ping::silent(),
    };
    payload
}

// ------------------------------------------------------- Pictures in posts --

/// `Settings.DropBrokenImages` (on unless `false`): a picture Discord could
/// not load is taken out of the post again. Discord fetches the pictures of
/// a message itself, within a second or two, and is refused by some sites
/// (4 of 624 pictures of 293 feeds on 22.12.2026, all posts of blender.org).
static DROP_BROKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

pub fn set_drop_broken(root: &Value) {
    let on = get(get(root, "Settings"), "DropBrokenImages") != &Value::Bool(false);
    DROP_BROKEN.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Looks at posts whose pictures were still loading, see `watch_pictures`.
static WATCHES: std::sync::Mutex<Vec<tokio::task::JoinHandle<()>>> =
    std::sync::Mutex::new(Vec::new());

/// Waits for those looks: at the end of a run that does not go on.
pub async fn settle_pictures() {
    loop {
        let watches = std::mem::take(
            &mut *WATCHES
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner),
        );
        if watches.is_empty() {
            return;
        }
        // One may lead to another: the still of a video.
        for watch in watches {
            let _ = watch.await;
        }
    }
}

/// The video a post plays, and its still for when Discord cannot load it.
struct Film {
    file: String,
    still: Option<String>,
}

impl Film {
    fn of(entry: &Value) -> Option<Self> {
        let file = media_url(&json!(crate::video::of_entry(entry)?))?;
        let still = Some(get(entry, "enclosure")).filter(|still| !crate::text::is_avatar(still));
        let still = still.and_then(media_url);
        Some(Self { file, still })
    }
}

/// Puts `still` where the gallery has `video`.
fn put_still(components: &mut [Value], video: &str, still: &str) {
    for c in components {
        for item in c["items"].as_array_mut().into_iter().flatten() {
            if item["media"]["url"] == json!(video) {
                item["media"]["url"] = json!(still);
            }
        }
        if let Some(inner) = c.get_mut("components").and_then(Value::as_array_mut) {
            put_still(inner, video, still);
        }
    }
}

/// Every picture of a message, in order: what a gallery shows, and the small
/// one beside a text.
fn pictures(components: &[Value]) -> Vec<&Value> {
    let mut out = Vec::new();
    for c in components {
        match c["type"].as_u64() {
            Some(12) => out.extend(
                c["items"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|i| &i["media"]),
            ),
            Some(11) => out.push(&c["media"]),
            _ => {}
        }
        for inner in [&c["components"], &c["accessory"]] {
            out.extend(match inner {
                Value::Array(list) => pictures(list),
                Value::Object(_) => pictures(std::slice::from_ref(inner)),
                _ => Vec::new(),
            });
        }
    }
    out
}

/// Which pictures of a message Discord could not load, by position; `None`
/// while it is still loading one, or when it says nothing about them.
fn broken_pictures(message: &Value) -> Option<Vec<usize>> {
    let mut broken = Vec::new();
    for (at, media) in pictures(message["components"].as_array()?)
        .iter()
        .enumerate()
    {
        match media["loading_state"].as_u64() {
            // Loaded, but no picture: a type and size of nothing (amd.com).
            Some(2) if media["width"] == json!(0) => broken.push(at),
            Some(2) => {}
            Some(3) => broken.push(at),
            _ => return None,
        }
    }
    Some(broken)
}

/// The components without the pictures `gone` says are gone (asked for each,
/// in the order of `pictures`).
fn without_pictures(components: &[Value], gone: &mut dyn FnMut() -> bool) -> Vec<Value> {
    let mut out = Vec::new();
    for component in components {
        let mut c = component.clone();
        match c["type"].as_u64() {
            Some(12) => {
                if let Some(items) = c["items"].as_array_mut() {
                    items.retain(|_| !gone());
                    if items.is_empty() {
                        continue;
                    }
                }
            }
            // A text with a small picture beside it: the text stays.
            Some(9) if c["accessory"]["type"] == json!(11) => {
                if gone() {
                    out.extend(c["components"].as_array().cloned().unwrap_or_default());
                    continue;
                }
            }
            _ => {
                if let Some(inner) = component["components"].as_array() {
                    c["components"] = json!(without_pictures(inner, gone));
                }
            }
        }
        out.push(c);
    }
    out
}

/// Asks Discord for a message just posted or edited until its pictures are
/// loaded, and takes out those it could not load; `video`, with its still,
/// becomes that. `url` is the message's own address, `components` what was
/// sent, `answer` the message as Discord returned it: with pictures it knows
/// already there is nothing to ask.
fn watch_pictures(
    url: url::Url,
    components: &Value,
    answer: &Value,
    video: Option<Film>,
    label: &str,
    cancel: &CancellationToken,
) {
    let Some(sent) = components.as_array() else {
        return;
    };
    let told = pictures(answer["components"].as_array().map_or(&[], Vec::as_slice));
    if !DROP_BROKEN.load(std::sync::atomic::Ordering::Relaxed)
        || told.is_empty()
        || told.len() != pictures(sent).len()
        || !told.iter().all(|media| media["loading_state"].is_u64())
    {
        return;
    }
    let mut broken = broken_pictures(answer);
    if broken.as_ref().is_some_and(Vec::is_empty) {
        return;
    }
    let (sent, label, cancel) = (sent.clone(), label.to_string(), cancel.clone());
    let watch = tokio::spawn(async move {
        for wait in [2, 4, 10] {
            if broken.is_some() {
                break;
            }
            tokio::select! {
                () = tokio::time::sleep(Duration::from_secs(wait)) => {}
                () = cancel.cancelled() => return,
            }
            let message = http::get(http::Get {
                url: url.as_str(),
                headers: Vec::new(),
                cancel: &cancel,
                timeout_ms: Some(10_000),
                first: None,
            })
            .await;
            // Deleted meanwhile, or no network: the post stays as it is.
            let Ok(message) = message else { return };
            broken = broken_pictures(&serde_json::from_str(&message.body).unwrap_or(Value::Null));
        }
        let Some(mut broken) = broken.filter(|list| !list.is_empty()) else {
            return;
        };
        // The still of a video that does not play takes its place.
        let mut sent = sent;
        let film = video.filter(|film| {
            let at = pictures(&sent)
                .iter()
                .position(|media| media["url"] == json!(film.file));
            let is_broken = at.is_some_and(|at| broken.contains(&at));
            if is_broken && film.still.is_some() {
                broken.retain(|i| Some(*i) != at);
            }
            is_broken
        });
        if let Some(film) = &film
            && let Some(still) = &film.still
        {
            put_still(&mut sent, &film.file, still);
        }
        let mut at = 0;
        let left = without_pictures(&sent, &mut || {
            at += 1;
            broken.contains(&(at - 1))
        });
        let payload = json!({ "components": left, "allowed_mentions": crate::ping::silent() });
        let edited = webhook_call(&url, &payload, true, &label, &cancel).await;
        if let Ok(response) = edited {
            if let Some(film) = &film {
                let host = url::Url::parse(&film.file).ok();
                crate::info!(
                    "Discord delivery",
                    "Discord could not load the video from {}; {}: {}",
                    host.as_ref().and_then(url::Url::host_str).unwrap_or("?"),
                    match film.still {
                        Some(_) => "its still is in the post instead",
                        None => "taken out of the post",
                    },
                    crate::diag::sanitize_text(&label)
                );
            }
            if film.as_ref().is_some_and(|film| film.still.is_some()) {
                let answer = serde_json::from_str(&response.body).unwrap_or(Value::Null);
                let shown = &payload["components"];
                watch_pictures(url.clone(), shown, &answer, None, &label, &cancel);
            }
            let lost = pictures(&sent);
            let hosts = broken.iter().filter_map(|&i| {
                let url = lost.get(i)?["url"].as_str()?;
                let film = film.as_ref().is_some_and(|film| film.file == url);
                let url = url::Url::parse(url).ok().filter(|_| !film)?;
                url.host_str().map(str::to_string)
            });
            report_broken(&label, hosts.collect());
        }
    });
    let mut watches = WATCHES
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    watches.retain(|watch| !watch.is_finished());
    watches.push(watch);
}

/// Says that pictures were taken out of a post: a warning for a host's first
/// one, as something can be done about it.
fn report_broken(label: &str, hosts: Vec<String>) {
    static HOSTS: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut known = HOSTS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    for host in hosts {
        let label = crate::diag::sanitize_text(label);
        if known.insert(host.clone()) {
            crate::warn!(
                "Discord delivery",
                "Discord could not load a picture from {host}; taken out of the post: {label} (Settings.ImageProxy can help if it happens with all of them)"
            );
        } else {
            crate::info!(
                "Discord delivery",
                "Discord could not load a picture from {host}; taken out of the post: {label}"
            );
        }
    }
}

/// A payload with the flag for no notification, when `silent`.
fn quietly(mut payload: Value, silent: bool) -> Value {
    if silent {
        let flags = payload["flags"].as_u64().unwrap_or(0);
        payload["flags"] = json!(flags | SUPPRESS_NOTIFICATIONS);
    }
    payload
}

/// What is left of a post Discord refused: its texts, shorter, and its
/// buttons as links. No picture, no button: an address it does not take is
/// the usual reason.
fn text_only(payload: &Value) -> Option<Value> {
    fn walk(c: &Value, texts: &mut Vec<String>, links: &mut Vec<String>) {
        match c["type"].as_u64() {
            Some(10) => texts.extend(c["content"].as_str().map(str::to_string)),
            Some(2) => {
                links.extend(text_link(&js::to_string_or_empty(&c["label"]), &c["url"]));
            }
            _ => {}
        }
        for inner in c["components"].as_array().into_iter().flatten() {
            walk(inner, texts, links);
        }
        // What unfolds (`items` of a gallery have none).
        for item in c["items"].as_array().into_iter().flatten() {
            for inner in item["components"].as_array().into_iter().flatten() {
                walk(inner, texts, links);
            }
        }
    }
    let (mut texts, mut links) = (Vec::new(), Vec::new());
    for component in payload["components"].as_array()? {
        walk(component, &mut texts, &mut links);
    }
    let mut c = Container(Vec::new(), 0);
    let links = links.join(" · ");
    for text in texts {
        let room = 2000usize.saturating_sub(c.1 + len16(&links));
        if room > 16 {
            c.text(crate::text::cut_text(&text, room));
        }
    }
    c.text(links);
    (!c.0.is_empty()).then(
        || json!({ "flags": COMPONENTS_V2, "components": [{ "type": 17, "components": c.0 }] }),
    )
}

/// How the posts of a channel come to Discord.
#[derive(Default)]
pub struct Manner {
    /// Whom they ping (`Ping`).
    pub mention: Option<crate::ping::Mention>,
    pub silent: bool,
    /// The tags of the thread a post opens in a forum channel.
    pub tags: Vec<String>,
    pub sender: crate::sender::Sender,
}

impl Manner {
    /// A new post, named `name` where it opens a thread.
    fn dress(&self, payload: Value, name: &str) -> Value {
        let payload = with_mention(payload, self.mention.as_ref(), true);
        let payload = self.sender.sign(quietly(payload, self.silent));
        crate::forum::named(payload, name, &self.tags)
    }
}

pub async fn send_webhook(
    webhook: &str,
    thread: Option<&str>,
    entry: &Value,
    manner: &Manner,
    cancel: &CancellationToken,
) -> Result<Option<SentMessage>, SendError> {
    let url = webhook_url(webhook, thread, None)?;
    let (payload, label) = webhook_payload(entry);
    let title = one_line_title(get(entry, "title"));
    let name = if title.is_empty() { &label } else { &title };
    let empty_embeds = payload["embeds"].as_array().is_none_or(Vec::is_empty);
    if empty_embeds
        && payload["content"].is_null()
        && payload["components"][0]["components"]
            .as_array()
            .is_none_or(Vec::is_empty)
    {
        return Err(SendError::Failed(
            "Components payload is empty after sanitization.".into(),
        ));
    }
    let started = std::time::Instant::now();
    let mut sent = manner.dress(payload.clone(), name);
    let mut answer = webhook_call(&url, &sent, false, &label, cancel).await;
    if matches!(answer, Err(SendError::Refused(_)))
        && let Some(plain) = text_only(&payload)
    {
        crate::warn!(
            "Discord delivery",
            "Discord refused the post, sending its text only: {}",
            crate::diag::sanitize_text(&label)
        );
        sent = manner.dress(plain, name);
        answer = webhook_call(&url, &sent, false, &label, cancel).await;
    }
    let response = answer?;
    let body = serde_json::from_str::<Value>(&response.body).unwrap_or(Value::Null);
    let id = js::to_string_or_empty(get(&body, "id"));
    let channel_id = js::to_string_or_empty(get(&body, "channel_id"));
    crate::info!(
        "ComponentsV2",
        "Sent: {} (HTTP {}, {}ms, confirmed={}, message={id} channel={channel_id})",
        crate::diag::sanitize_text(&label),
        response.status,
        started.elapsed().as_millis(),
        !id.is_empty(),
    );
    let thread = thread.or(crate::forum::thread_of(&id, &channel_id));
    if let Ok(message) = webhook_url(webhook, thread, Some(&id)) {
        let video = Film::of(entry);
        watch_pictures(message, &sent["components"], &body, video, &label, cancel);
    }
    Ok((!id.is_empty()).then_some(SentMessage { id, channel_id }))
}

/// Replace a message this webhook sent earlier with the current layout of
/// `entry` (`xfeeder rerender`, Steam + SteamDB merging).
pub async fn edit_webhook(
    webhook: &str,
    thread: Option<&str>,
    message_id: &str,
    entry: &Value,
    mention: Option<&crate::ping::Mention>,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    let url = webhook_url(webhook, thread, Some(message_id))?;
    // The message already has the Components V2 flag; an edit sends only
    // the new components. Edits never ping.
    let edited = |entry: &Value| {
        let (payload, label) = webhook_payload(entry);
        let part = ["embeds", "content", "components"];
        let part = part.into_iter().find(|part| !payload[*part].is_null());
        let part = part.unwrap_or("components");
        let body = json!({ part: payload[part] });
        (with_mention(body, mention, false), label)
    };
    let (mut payload, label) = edited(entry);
    let started = std::time::Instant::now();
    let mut answer = webhook_call(&url, &payload, true, &label, cancel).await;
    if matches!(answer, Err(SendError::Refused(_)))
        && let Some(entry) = other_layout(entry)
    {
        (payload, _) = edited(&entry);
        answer = webhook_call(&url, &payload, true, &label, cancel).await;
    }
    let response = answer?;
    crate::info!(
        "ComponentsV2",
        "Edited: {} (HTTP {}, {}ms, message={message_id})",
        crate::diag::sanitize_text(&label),
        response.status,
        started.elapsed().as_millis(),
    );
    let answer = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let video = Film::of(entry);
    watch_pictures(url, &payload["components"], &answer, video, &label, cancel);
    Ok(())
}

// ---------------------------------------------------------------- Telegram --

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_limited(value: &Value, max: usize) -> String {
    let input = crate::text::clean_invisible(&js::to_string_or_empty(value));
    let input = js::trim(&js::collapse_ws(&input)).to_string();
    escape_limited_text(&input, max)
}

/// Like `escape_limited`, but line breaks stay (at most one empty line in a
/// row): a Telegram post keeps its paragraphs and list items instead of
/// running them into one block.
fn escape_limited_lines(value: &Value, max: usize) -> String {
    let raw = js::to_string_or_empty(value);
    let mut lines: Vec<String> = Vec::new();
    for line in raw.lines() {
        let line = js::collapse_ws(line).trim().to_string();
        if line.is_empty() && lines.last().is_none_or(String::is_empty) {
            continue;
        }
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    escape_limited_text(&lines.join("\n"), max)
}

fn escape_limited_text(input: &str, max: usize) -> String {
    let (mut output, rest) = escape_start(input, max);
    if !rest.is_empty() && len16(&output) < max {
        output.push('…');
    }
    output
}

/// The start of `input` as HTML of at most `max` UTF-16 units, cut between
/// characters (never inside `&amp;`), and the rest of `input`.
fn escape_start(input: &str, max: usize) -> (String, &str) {
    let mut output = String::with_capacity(input.len().min(max + max / 4));
    // UTF-16 length of `output`, kept as it grows (was recounted per char).
    let mut units = 0;
    for (at, ch) in input.char_indices() {
        let escaped = match ch {
            '&' => "&amp;",
            '<' => "&lt;",
            '>' => "&gt;",
            '"' => "&quot;",
            _ => "",
        };
        let add = if escaped.is_empty() {
            ch.len_utf16()
        } else {
            escaped.len()
        };
        if units + add > max {
            return (output, &input[at..]);
        }
        if escaped.is_empty() {
            output.push(ch);
        } else {
            output.push_str(escaped);
        }
        units += add;
    }
    (output, "")
}

const TELEGRAM_CAPTION_MAX: usize = 1024;
/// Text of one Telegram message (UTF-16 units, after entity parsing; the
/// markup counts too here, which keeps a margin).
const TELEGRAM_TEXT_MAX: usize = 4096;
/// The most of the entry text a usual Telegram message shows.
const TELEGRAM_SNIPPET_MAX: usize = 2600;

/// One line of the post text (Discord markdown, see `text::html_to_rich`)
/// as Telegram HTML: links, `**bold**`, `~~strike~~`, `||spoiler||` and
/// `` `code` ``, also one inside another; an escaped character is itself.
fn rich_inline(line: &str) -> String {
    const SPANS: [(&str, &str); 3] = [("**", "b"), ("~~", "s"), ("||", "tg-spoiler")];
    static LINK: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let link = LINK.get_or_init(|| {
        regex::Regex::new(r"^\[([^\]\n]+)\]\((https?://[^\s)]+)\)").expect("static regex")
    });
    let escaped = |text: &str| {
        let mut chars = text.chars();
        (chars.next() == Some('\\'))
            .then(|| chars.next())
            .flatten()
            .filter(|c| "\\`*_{}[]()#+-.!|>~<:".contains(*c))
    };
    // Where the span a marker opens ends: the same marker again, not escaped
    // and not right after the first one.
    let close = |text: &str, marker: &str| {
        let mut at = 0;
        while at < text.len() {
            let rest = &text[at..];
            if let Some(c) = escaped(rest) {
                at += 1 + c.len_utf8();
            } else if at > 0 && rest.starts_with(marker) {
                return Some(at);
            } else {
                at += rest.chars().next().map_or(1, char::len_utf8);
            }
        }
        None
    };
    let mut out = String::with_capacity(line.len() + 16);
    let mut rest = line;
    while let Some(first) = rest.chars().next() {
        if let Some(c) = escaped(rest) {
            out.push_str(&escape_html(c.encode_utf8(&mut [0; 4])));
            rest = &rest[1 + c.len_utf8()..];
            continue;
        }
        if first == '['
            && let Some(found) = link.captures(rest)
        {
            out.push_str(&format!(
                "<a href=\"{}\">{}</a>",
                escape_html(&found[2]),
                rich_inline(&found[1])
            ));
            rest = &rest[found[0].len()..];
            continue;
        }
        if first == '`'
            && let Some(end) = rest[1..].find('`').filter(|end| *end > 0)
        {
            out.push_str(&format!("<code>{}</code>", escape_html(&rest[1..=end])));
            rest = &rest[end + 2..];
            continue;
        }
        if let Some((marker, tag)) = SPANS.iter().find(|(m, _)| rest.starts_with(m))
            && let Some(end) = close(&rest[marker.len()..], marker)
        {
            let inside = &rest[marker.len()..marker.len() + end];
            out.push_str(&format!("<{tag}>{}</{tag}>", rich_inline(inside)));
            rest = &rest[2 * marker.len() + end..];
            continue;
        }
        out.push_str(&escape_html(first.encode_utf8(&mut [0; 4])));
        rest = &rest[first.len_utf8()..];
    }
    out
}

/// Discord post text (`contentText`, see `text::html_to_rich`) as Telegram
/// HTML blocks: links, bold, strike, spoilers and inline code kept, fenced
/// code as `<pre>`, quote lines as `<blockquote>`, Discord's backslash
/// escapes removed.
fn rich_to_telegram(markdown: &str) -> Vec<String> {
    let mut blocks: Vec<String> = Vec::new();
    let mut paragraph: Vec<String> = Vec::new();
    let flush = |paragraph: &mut Vec<String>, blocks: &mut Vec<String>| {
        if !paragraph.is_empty() {
            blocks.push(paragraph.join("\n"));
            paragraph.clear();
        }
    };
    let mut lines = markdown.lines().peekable();
    while let Some(line) = lines.next() {
        if line.trim_start().starts_with("```") {
            flush(&mut paragraph, &mut blocks);
            let mut code: Vec<&str> = Vec::new();
            for next in lines.by_ref() {
                if next.trim_start().starts_with("```") {
                    break;
                }
                code.push(next);
            }
            blocks.push(format!("<pre>{}</pre>", escape_html(&code.join("\n"))));
            continue;
        }
        if let Some(first) = quoted(line) {
            flush(&mut paragraph, &mut blocks);
            let mut quote = vec![rich_inline(first)];
            while let Some(next) = lines.peek().and_then(|l| quoted(l)) {
                quote.push(rich_inline(next));
                lines.next();
            }
            blocks.push(format!("<blockquote>{}</blockquote>", quote.join("\n")));
            continue;
        }
        if line.trim().is_empty() {
            flush(&mut paragraph, &mut blocks);
            continue;
        }
        paragraph.push(rich_inline(line));
    }
    flush(&mut paragraph, &mut blocks);
    blocks
}

/// A quote line of Discord markdown, without its `> `.
fn quoted(line: &str) -> Option<&str> {
    line.strip_prefix("> ")
        .or_else(|| (line == ">").then_some(""))
}

/// Telegram messages for a long post: the head, then the blocks, then the
/// tail (the article link), each message at most `max` UTF-16 units. A
/// block too long for one message goes as plain text, cut at lines, or at
/// `max` when a line is longer.
fn telegram_chunks(head: &str, blocks: &[String], tail: &str, max: usize) -> Vec<String> {
    let mut pieces: Vec<String> = Vec::new();
    for block in blocks {
        if len16(block) <= max {
            pieces.push(block.clone());
            continue;
        }
        let text = crate::text::html_to_text(&block.replace('\n', "<br>"));
        let mut current = String::new();
        for line in text.lines() {
            let mut rest = line;
            loop {
                let (part, left) = escape_start(rest, max);
                if !current.is_empty() && len16(&current) + 1 + len16(&part) > max {
                    pieces.push(std::mem::take(&mut current));
                }
                if !current.is_empty() {
                    current.push('\n');
                }
                current.push_str(&part);
                if left.is_empty() || part.is_empty() {
                    break;
                }
                // A line too long for one message goes on in the next one.
                pieces.push(std::mem::take(&mut current));
                rest = left;
            }
        }
        if !current.is_empty() {
            pieces.push(current);
        }
    }
    let mut chunks: Vec<String> = vec![head.to_string()];
    for piece in pieces
        .into_iter()
        .chain((!tail.is_empty()).then(|| tail.to_string()))
    {
        let last = chunks.last_mut().expect("a chunk");
        if last.is_empty() || len16(last) + 2 + len16(&piece) <= max {
            if !last.is_empty() {
                last.push_str("\n\n");
            }
            last.push_str(&piece);
        } else {
            chunks.push(piece);
        }
    }
    chunks
}

/// Telegram HTML as the reader sees it: tags left out, the entities
/// `escape_html` writes turned back (only what `rich_to_telegram` writes).
fn shown_text(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut chars = html.chars();
    while let Some(c) = chars.next() {
        match c {
            '<' => chars.by_ref().take_while(|&c| c != '>').for_each(drop),
            '&' => {
                let entity: String = chars.by_ref().take_while(|&c| c != ';').collect();
                text.push(match entity.as_str() {
                    "lt" => '<',
                    "gt" => '>',
                    "quot" => '"',
                    _ => '&',
                });
            }
            c => text.push(c),
        }
    }
    text
}

/// The link to the discussion of an entry that has a line of its own in the
/// text: one of the links of a post.
fn talk_of(entry: &Value) -> Option<crate::discussion::Button<'_>> {
    let text = get(entry, "contentText").as_str()?;
    crate::discussion::button(text).filter(|_| crate::text::tidy())
}

/// The short text of an entry, without the link to its discussion (in a
/// Telegram message that is among those at the end).
pub fn telegram_snippet(entry: &Value) -> String {
    let text = with_summary(entry);
    match talk_of(entry) {
        Some(talk) => talk.out_of(&text).to_string(),
        None => text,
    }
}

/// The messages of a long post (`Telegram.LongPosts`), or `None` when the
/// entry has no text (`contentText`) longer than the usual message shows:
/// a short post (Bluesky, a news ticker) stays one message with its photo.
fn telegram_long(entry: &Value) -> Option<Vec<String>> {
    // Slack for what the two texts write differently (blank lines,
    // links written out in the snippet).
    const SLACK: usize = 50;
    let text = js::trimmed_str(get(entry, "contentText"))?;
    let text = talk_of(entry).map_or(text, |talk| talk.text);
    let blocks = rich_to_telegram(&crate::gaps::spaced(&crate::text::compact_lists(text)));
    let plain = blocks.iter().map(|b| shown_text(b)).collect::<Vec<_>>();
    let plain = plain.join("\n");
    let mut shown = len16(&telegram_snippet(entry)).min(TELEGRAM_SNIPPET_MAX);
    // A text that starts with the title (Bluesky makes its first line the
    // title, and the snippet the rest) shows the title in the usual message.
    let title = js::to_string_or_empty(get(entry, "title"));
    let title = title.trim().trim_end_matches('…').trim_end();
    if !title.is_empty() && plain.trim_start().starts_with(title) {
        shown += len16(title);
    }
    if len16(&plain) <= shown + SLACK {
        return None;
    }
    let title = escape_limited(
        js::or(&[get(entry, "title"), &json!(pick("New entry", "Nowy wpis"))]),
        480,
    );
    let author = escape_limited(&json!(author_name(get(entry, "author"))), 300);
    let meta = telegram_meta(author, entry);
    let offer = offer_line(entry, true).unwrap_or_default();
    let head = [format!("<b>{title}</b>"), offer, meta]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n");
    let tail = telegram_links(entry).unwrap_or_default();
    Some(telegram_chunks(&head, &blocks, &tail, TELEGRAM_TEXT_MAX))
}

/// The line of links at the end of a Telegram message.
fn telegram_links(entry: &Value) -> Option<String> {
    let link = |url: &str, label: &str| format!("<a href=\"{}\">{label}</a>", escape_html(url));
    let article =
        http_url(get(entry, "link")).map(|url| link(&url, pick("Open article", "Otwórz artykuł")));
    let talk = talk_of(entry).filter(|talk| get(entry, "link") != talk.page);
    let talk = talk.map(|talk| link(talk.page, &talk.label));
    let sound = crate::video::listen(entry);
    let sound = sound.and_then(|(label, file)| Some(link(&http_url(file)?, &label)));
    let links: Vec<String> = [article, talk, sound].into_iter().flatten().collect();
    (!links.is_empty()).then(|| links.join(" · "))
}

/// The entry date as Telegram's `<tg-time>` (Bot API "date_time"): each
/// reader sees it in their own time zone and language. The text inside is
/// what older clients show; an unreadable date is shown as it is.
fn telegram_time(value: &Value) -> String {
    let raw = js::to_string_or_empty(value);
    let raw = raw.trim();
    if raw.is_empty() {
        return String::new();
    }
    match chrono::DateTime::parse_from_rfc3339(raw) {
        Ok(t) => {
            let t = t.with_timezone(&chrono::Utc);
            format!(
                r#"<tg-time unix="{}" format="Dt">{}</tg-time>"#,
                t.timestamp(),
                t.format("%Y-%m-%d %H:%M UTC")
            )
        }
        Err(_) => escape_limited_text(raw, 64),
    }
}

/// The same for the date of an entry, which may be only a day.
fn telegram_date(value: &Value) -> String {
    let date = js::trimmed_str(value).and_then(crate::text::parse_date_str);
    let day = date.and_then(|date| Some((crate::text::day_alone(date)?, date)));
    day.map_or_else(
        || telegram_time(value),
        |(at, date)| {
            let date = date.format("%Y-%m-%d");
            format!(r#"<tg-time unix="{at}" format="D">{date}</tg-time>"#)
        },
    )
}

/// A piece of text as the target shows it literally.
fn plain(text: &str, telegram: bool) -> String {
    match telegram {
        true => escape_html(text),
        false => crate::text::escape_markdown(text),
    }
}

/// The `offer` of a discount (`free_games.rs`), not of a free game.
pub fn on_sale(status: &str) -> bool {
    status.starts_with("Sale") || status.ends_with("deal") || status == "On sale now"
}

/// When a post is written, for the start and the end of what it offers.
fn now_ms() -> i64 {
    // (The offers in the tests end some day: there it is 2001.)
    match cfg!(test) {
        true => 1_000_000_000_000,
        false => chrono::Utc::now().timestamp_millis(),
    }
}

/// Whether an offer ended before its post, which waited for the end of quiet
/// hours or for a stopped worker.
fn is_over(entry: &Value) -> bool {
    crate::text::tidy() && crate::bargain::is_over(entry, now_ms())
}

/// The "Free until …" line of a free game (`offer`, see `free_games.rs`):
/// Discord timestamps (every reader's own time zone, plus "in 5 days") or
/// Telegram's `<tg-time>`, and the normal price struck through.
fn offer_line(entry: &Value, telegram: bool) -> Option<String> {
    offer_said(entry, telegram, false)
}

/// `brief`, for a line of a digest: what it is, until when and for how much,
/// without the sign, "in 5 days" and the normal price.
fn offer_said(entry: &Value, telegram: bool, brief: bool) -> Option<String> {
    offer_in(
        entry,
        if telegram { To::Telegram } else { To::Discord },
        brief,
    )
}

/// The line in plain words, "🎁 Free now · until 2026-12-26 17:00 · instead of
/// 63 zł", for what has no times that follow the reader: Slack, Mattermost, a
/// `Body` of one's own, `xfeeder preview`.
pub fn offer_words(entry: &Value) -> Option<String> {
    offer_in(entry, To::Words, false)
}

#[derive(Clone, Copy, PartialEq)]
enum To {
    Discord,
    Telegram,
    Words,
}

fn offer_in(entry: &Value, to: To, brief: bool) -> Option<String> {
    let plain = |text: &str| match to {
        To::Words => text.to_string(),
        _ => plain(text, to == To::Telegram),
    };
    let offer = get(entry, "offer");
    let short = |key: &str| js::trimmed_str(get(offer, key)).map(|text| js::prefix16(text, 60));
    let status = short("status")?;
    let over = is_over(entry);
    let later = crate::text::tidy() && crate::bargain::is_later(entry, now_ms());
    let status = match status {
        "When" | "Upcoming" => status,
        _ if over => crate::bargain::ENDED,
        "On sale now" if later => "Sale",
        _ => status,
    };
    // (An event of which only the day is known.)
    let day_only = get(offer, "day") == &json!(true);
    // `far`: with "in 5 days".
    let written = |raw: &str, day_only: bool, far: bool| {
        let time = crate::text::parse_date_str(raw)?;
        let at = time.timestamp();
        let day = raw.get(..10).unwrap_or(raw);
        let form = if day_only { "D" } else { "f" };
        Some(match to {
            To::Discord if brief || !far => format!("<t:{at}:{form}>"),
            To::Discord => format!("<t:{at}:{form}> (<t:{at}:R>)"),
            To::Telegram if day_only => {
                format!(r#"<tg-time unix="{at}" format="D">{day}</tg-time>"#)
            }
            To::Telegram => telegram_time(&json!(raw)),
            To::Words if day_only => day.to_string(),
            To::Words => crate::text::by_the_clock(time, &chrono::Local),
        })
    };
    let time = |key: &str| written(js::trimmed_str(get(offer, key))?, day_only, true);
    // Of a beginning and an end only the next one says how far it is: with
    // both, the line went over the edge of a post, in the middle of a bracket.
    let begins_later = crate::bargain::is_later(entry, now_ms());
    let both = || {
        let raw = |key: &str| js::trimmed_str(get(offer, key));
        let time =
            |key: &str, next: bool| written(raw(key)?, day_only, next || !crate::text::tidy());
        // "February 12, 2027 20:30 – 22:30": an end on the same day is an hour.
        let hour = || {
            let day = |key: &str| {
                let at = crate::text::parse_date_str(raw(key)?)?;
                Some(at.with_timezone(&chrono::Local).date_naive())
            };
            let same = crate::text::tidy() && !day_only && day("starts")? == day("until")?;
            let end = crate::text::parse_date_str(raw("until")?).filter(|_| same)?;
            let at = end.timestamp();
            let shown = end.with_timezone(&chrono::Local).format("%H:%M");
            Some(match to {
                To::Discord if brief || begins_later => format!("<t:{at}:t>"),
                To::Discord => format!("<t:{at}:t> (<t:{at}:R>)"),
                To::Telegram => {
                    let shown = end.format("%H:%M UTC");
                    format!(r#"<tg-time unix="{at}" format="t">{shown}</tg-time>"#)
                }
                To::Words => shown.to_string(),
            })
        };
        let until = hour().or_else(|| time("until", !begins_later));
        Some((time("starts", begins_later)?, until?))
    };
    // The day of a game to come (`steam_new.rs`), with the hour when Steam
    // knows it: midnight in Seattle stands for the day alone.
    let day = || {
        let raw = js::trimmed_str(get(offer, "starts"))?;
        let at = crate::text::parse_date_str(raw)?.timestamp();
        written(
            raw,
            day_only || matches!(at % 86_400, 25_200 | 28_800),
            true,
        )
    };
    let words = || short("when").map(plain);
    let (icon, when) = match status {
        "Upcoming" => (
            "⏳",
            time("starts").map(|t| format!("{} {t}", pick("from", "od"))),
        ),
        "Coming soon" | "Release date" | "New release date" => ("📅", words().or_else(day)),
        "Out now" | "Early Access" | "Out of Early Access" => ("🚀", None),
        // (What was in force has a beginning too.)
        crate::bargain::ENDED => (
            "⌛",
            match both() {
                Some((starts, until)) => Some(format!("{starts} – {until}")),
                None => time("until"),
            },
        ),
        "Maintenance" | "In force" | "Not working" => (
            if status == "Maintenance" {
                "🔧"
            } else {
                "⚠️"
            },
            match both() {
                Some((starts, until)) => Some(format!(
                    "{} {starts} {} {until}",
                    pick("from", "od"),
                    pick("until", "do")
                )),
                None => time("starts").map(|t| format!("{} {t}", pick("from", "od"))),
            },
        ),
        // (`Settings.JsonLists`)
        "When" => (
            "🗓️",
            match (words(), both()) {
                // (An hour of the place, of which nobody said the zone.)
                (Some(words), _) => Some(words),
                (_, Some((starts, until))) => Some(format!("{starts} – {until}")),
                _ => time("starts")
                    .or_else(|| time("until").map(|t| format!("{} {t}", pick("until", "do")))),
            },
        ),
        _ => {
            let icon = match status {
                _ if on_sale(status) => "🏷️",
                "Free now" if get(offer, "ending") == true => "⏰",
                "Free now" | "Free weekend" => "🎁",
                _ => "📣",
            };
            let (starts, until) = match both().filter(|_| later) {
                Some((starts, until)) => (Some(starts), Some(until)),
                None => (time("starts").filter(|_| later), time("until")),
            };
            let starts = starts.map(|t| format!("{} {t}", pick("from", "od")));
            let until = until.map(|t| format!("{} {t}", pick("until", "do")));
            let when: Vec<String> = [starts, until].into_iter().flatten().collect();
            (icon, (!when.is_empty()).then(|| when.join(" ")))
        }
    };
    let costs = short("now").map(|costs| plain(&crate::words::status(costs)));
    let price = short("price").map(|price| match to {
        To::Discord => format!("~~{}~~", plain(price)),
        To::Telegram => format!("<s>{}</s>", plain(price)),
        To::Words => format!("{} {price}", pick("instead of", "zamiast")),
    });
    if brief {
        // (The day of an event says enough, and so does "Factorio −20%".)
        let sale = status.strip_prefix("Sale ");
        let known = sale.is_some_and(|percent| digest_title(entry).contains(percent))
            || when.is_some() && matches!(status, "When" | "Upcoming");
        let said = (!known).then(|| plain(&crate::words::status(status)));
        let parts: Vec<String> = [said, when, costs].into_iter().flatten().collect();
        return Some(parts.join(" · ")).filter(|said| !said.is_empty());
    }
    let status = match get(offer, "ending") == true && !over {
        true => pick("Last hours", "Ostatnie godziny").into(),
        false => crate::words::status(status),
    };
    let status = match to {
        To::Discord => format!("**{}**", plain(&status)),
        To::Telegram => format!("<b>{}</b>", plain(&status)),
        To::Words => status.into_owned(),
    };
    let price = match (costs, price) {
        (Some(costs), Some(price)) => Some(format!("{costs} {price}")),
        (costs, price) => costs.or(price),
    };
    let deck = short("deck").map(crate::words::status);
    let deck = deck.map(|deck| plain(&format!("Steam Deck: {deck}")));
    let parts: Vec<String> = [Some(format!("{icon} {status}")), when, price, deck]
        .into_iter()
        .flatten()
        .collect();
    Some(parts.join(" · "))
}

/// The text of the channel's `Template.Telegram`, when there is one and it
/// gives a text that fits one message.
fn telegram_template(entry: &Value) -> Option<String> {
    let template = crate::template::of(entry, "Telegram")?;
    let categories = get(entry, "categories")
        .as_array()
        .map(|list| {
            list.iter()
                .filter_map(js::trimmed_str)
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default();
    let site = http_url(get(entry, "link"))
        .and_then(|l| url::Url::parse(&l).ok())
        .and_then(|u| {
            u.host_str()
                .map(|h| h.trim_start_matches("www.").to_string())
        })
        .unwrap_or_default();
    let text = crate::template::fill(
        template,
        &[
            (
                "title",
                escape_limited(
                    js::or(&[get(entry, "title"), &json!(pick("New entry", "Nowy wpis"))]),
                    480,
                ),
            ),
            (
                "text",
                escape_limited_lines(&json!(with_summary(entry)), TELEGRAM_SNIPPET_MAX),
            ),
            (
                "link",
                http_url(get(entry, "link"))
                    .map(|l| escape_html(&l))
                    .unwrap_or_default(),
            ),
            (
                "author",
                escape_limited(&json!(author_name(get(entry, "author"))), 300),
            ),
            ("site", escape_html(&site)),
            ("subject", escape_limited(get(entry, "subject"), 100)),
            ("date", telegram_date(get(entry, "isoDate"))),
            ("categories", escape_html(&categories)),
            ("offer", offer_line(entry, true).unwrap_or_default()),
        ],
        true,
    );
    (!text.is_empty() && len16(&text) <= TELEGRAM_TEXT_MAX).then_some(text)
}

/// Who wrote it, what it is about and when.
fn telegram_meta(author: String, entry: &Value) -> String {
    let about = escape_limited(&json!(crate::subject::about(entry)), 100);
    let date = telegram_date(get(entry, "isoDate"));
    let parts = [author, about, date].into_iter();
    parts
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

pub fn telegram_text(entry: &Value) -> Result<String, String> {
    const MAX: usize = TELEGRAM_TEXT_MAX;
    if let Some(text) = telegram_template(entry) {
        return Ok(text);
    }
    let title = escape_limited(
        js::or(&[get(entry, "title"), &json!(pick("New entry", "Nowy wpis"))]),
        480,
    );
    let snippet = telegram_snippet(entry);
    let title_is_said = says_title(get(entry, "title"), &snippet);
    let snippet = escape_limited_lines(&json!(snippet), TELEGRAM_SNIPPET_MAX);
    let author = escape_limited(&json!(author_name(get(entry, "author"))), 300);
    let meta = telegram_meta(author, entry);
    let mut attachments: Vec<String> = get(entry, "attachments")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(http_url)
        .take(2)
        .collect();
    if let Some(enclosure) = http_url(get(entry, "enclosure"))
        && !crate::text::is_avatar(get(entry, "enclosure"))
        && !attachments.contains(&enclosure)
        && attachments.len() < 2
    {
        attachments.push(enclosure);
    }
    let offer = offer_line(entry, true).unwrap_or_default();
    let title = match title_is_said {
        true => String::new(),
        false => format!("<b>{title}</b>"),
    };
    let mut parts: Vec<String> = [title, offer, meta, snippet]
        .into_iter()
        .filter(|p| !p.is_empty())
        .collect();
    let append = |part: String, parts: &mut Vec<String>| {
        let mut next = parts.clone();
        next.push(part.clone());
        if len16(&next.join("\n\n")) <= MAX {
            parts.push(part);
        }
    };
    if let Some(links) = telegram_links(entry) {
        append(links, &mut parts);
    }
    for (index, url) in attachments.iter().enumerate() {
        append(
            format!(
                "<a href=\"{}\">{} {}</a>",
                escape_html(url),
                pick("Attachment", "Załącznik"),
                index + 1
            ),
            &mut parts,
        );
    }
    let text = parts.join("\n\n");
    if len16(&text) > MAX {
        Err("Telegram message exceeds the 4096-character limit.".into())
    } else {
        Ok(text)
    }
}

/// Telegram could not read the message's HTML ("can't parse entities: …").
fn telegram_html_rejected(status: u16, description: &str) -> bool {
    status == 400
        && description
            .to_ascii_lowercase()
            .contains("can't parse entities")
}

/// Telegram rejects these photo URLs with a 400 that a text message avoids.
fn telegram_photo_rejected(status: u16, description: &str) -> bool {
    status == 400
        && !telegram_target_gone(status, description)
        && !telegram_html_rejected(status, description)
}

/// Whether this template was not reported as refused yet (one line per
/// template and run, not one per post).
fn first_refusal(template: &str) -> bool {
    static REPORTED: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<String>>> =
        std::sync::LazyLock::new(Default::default);
    REPORTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(template.to_string())
}

/// Address of the Bot API (a local server in tests).
fn telegram_api(config: &Telegram) -> String {
    #[cfg(test)]
    if let Ok(api) = telegram_tests::API.try_with(Clone::clone) {
        return api;
    }
    config.api_url.clone()
}

/// The pause between the messages of one long post.
const TELEGRAM_GAP: Duration = Duration::from_millis(if cfg!(test) { 10 } else { 1_100 });

/// The longest wait of a Telegram 429 taken inside one send. A group takes
/// about 20 messages a minute, so its answer is seldom longer; a flood limit
/// of minutes is left to a later check, with everything else for the chat.
const TELEGRAM_WAIT_MAX: u64 = 60;

/// One Bot API call. A 429 is waited out as Telegram asks (at most
/// [`TELEGRAM_WAIT_MAX`] seconds each, [`MAX_429_RETRIES`] times): nothing was
/// posted, so trying again cannot post twice.
async fn telegram_call(
    config: &Telegram,
    method: &str,
    payload: &Value,
    cancel: &CancellationToken,
) -> Result<(), (SendError, u16, String)> {
    let mut attempt = 0;
    loop {
        let (error, wait) = match telegram_request(config, method, payload, cancel).await {
            Ok(()) => return Ok(()),
            Err(refused) => refused,
        };
        if let Some(wait) = wait.filter(|wait| *wait > TELEGRAM_WAIT_MAX) {
            return Err((later("Telegram", wait), error.1, error.2));
        }
        let Some(wait) = wait.filter(|_| attempt < MAX_429_RETRIES) else {
            return Err(error);
        };
        attempt += 1;
        crate::warn!(
            "Telegram",
            "Rate limited (429), attempt {attempt}/{MAX_429_RETRIES}, waiting {wait} s"
        );
        tokio::select! {
            () = tokio::time::sleep(Duration::from_secs(wait)) => {}
            () = cancel.cancelled() => return Err((SendError::Cancelled, 0, String::new())),
        }
    }
}

/// One request; an error comes with Telegram's status and description, and
/// a 429 also with the seconds to wait.
async fn telegram_request(
    config: &Telegram,
    method: &str,
    payload: &Value,
    cancel: &CancellationToken,
) -> Result<(), ((SendError, u16, String), Option<u64>)> {
    let url = format!("{}/bot{}/{method}", telegram_api(config), config.bot_token);
    let response = match http::post_json(&url, payload, Some(config.timeout_ms), cancel).await {
        Ok(response) | Err(HttpError::Status(response)) => response,
        Err(HttpError::Cancelled) => return Err(((SendError::Cancelled, 0, String::new()), None)),
        Err(HttpError::Unanswered(why)) => {
            return Err(((SendError::Unconfirmed(why), 0, String::new()), None));
        }
        Err(error) => {
            let message = format!("Telegram API request failed ({}).", error.code());
            return Err(((SendError::Failed(message), 0, String::new()), None));
        }
    };
    let body: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
    let success = (200..300).contains(&response.status);
    if success && get(&body, "ok") != &Value::Bool(false) {
        return Ok(());
    }
    let description = get(&body, "description").as_str().unwrap_or("").to_string();
    let message = if !description.is_empty() {
        format!("Telegram API error: {description}")
    } else if success {
        "Telegram API error: request was rejected".into()
    } else {
        format!("Telegram API request failed with HTTP {}.", response.status)
    };
    let error = if telegram_target_gone(response.status, &description) {
        SendError::Unreachable(message)
    } else {
        SendError::Failed(message)
    };
    let wait = (response.status == 429).then(|| {
        get(get(&body, "parameters"), "retry_after")
            .as_u64()
            .or_else(|| http::retry_after_ms(&response.headers).map(|ms| ms.div_ceil(1000)))
            .unwrap_or(1)
    });
    Err(((error, response.status, description), wait))
}

/// Use the larger image chosen by `parsers::finish` only if it exists
/// (YouTube has no `maxresdefault` for some videos); otherwise go back to the
/// image the feed gave. One small ranged request. Returns the entry to send
/// and the HTTP status of the check (`None` when nothing was checked).
pub async fn working_image(entry: &Value, cancel: &CancellationToken) -> (Value, Option<u16>) {
    let (Some(fallback), Some(image)) = (
        get(entry, "imageFallback").as_str(),
        get(entry, "enclosure").as_str(),
    ) else {
        return (entry.clone(), None);
    };
    // GitHub serves every avatar size: the larger one never needs a check
    // (over half of all checks were these).
    if image.starts_with("https://avatars.githubusercontent.com/") {
        return (entry.clone(), None);
    }
    let (ok, status) = image_exists(image, cancel).await;
    if ok {
        return (entry.clone(), status);
    }
    let mut entry = entry.clone();
    // A guessed fallback (Steam app art) is checked too; when it is missing
    // as well, the post goes out without an image instead of a broken one.
    if get(&entry, "imageFallbackCheck") == &json!(true) && !image_exists(fallback, cancel).await.0
    {
        entry["enclosure"] = Value::Null;
        return (entry, status);
    }
    entry["enclosure"] = json!(fallback);
    (entry, status)
}

/// Answers of recent image checks: the same image (a Steam game's header for
/// every post of that game, one image for several channels) is asked once.
type ImageCheck = (bool, Option<u16>, std::time::Instant);
static IMAGE_CHECKS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<String, ImageCheck>>,
> = std::sync::LazyLock::new(Default::default);
const IMAGE_CHECK_TTL: std::time::Duration = std::time::Duration::from_secs(6 * 3600);

async fn image_exists(image: &str, cancel: &CancellationToken) -> (bool, Option<u16>) {
    if let Some(&(ok, status, at)) = IMAGE_CHECKS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(image)
        && at.elapsed() < IMAGE_CHECK_TTL
    {
        return (ok, status);
    }
    let (ok, status) = check_image(image, cancel).await;
    // A network failure (status 0) is not remembered: try again next time.
    if status.is_some_and(|s| s != 0) {
        let mut checks = IMAGE_CHECKS.lock().unwrap_or_else(|e| e.into_inner());
        if checks.len() > 5_000 {
            checks.retain(|_, (_, _, at)| at.elapsed() < IMAGE_CHECK_TTL);
        }
        checks.insert(image.to_string(), (ok, status, std::time::Instant::now()));
    }
    (ok, status)
}

async fn check_image(image: &str, cancel: &CancellationToken) -> (bool, Option<u16>) {
    // Image URLs come from feed content: public addresses only.
    let response = http::public(http::get(http::Get {
        url: image,
        // Not packed: the beginning of a packed image cannot be unpacked.
        headers: vec![
            ("Range".into(), "bytes=0-1023".into()),
            ("Accept-Encoding".into(), "identity".into()),
        ],
        cancel,
        timeout_ms: Some(8_000),
        first: Some(1_024),
    }))
    .await;
    let status = match &response {
        Ok(r) => Some(r.status),
        Err(e) => e.status().or(Some(0)),
    };
    // A 200 HTML page (a login wall, a soft 404) is not an image.
    let html = response.as_ref().is_ok_and(|r| {
        r.header("content-type")
            .is_some_and(|t| t.trim_start().to_ascii_lowercase().starts_with("text/html"))
    });
    let ok = status.is_some_and(|s| (200..300).contains(&s)) && !html;
    crate::diag::expert(
        "delivery.image.check",
        json!({ "image": image, "ok": ok, "status": status }),
    );
    (ok, status)
}

/// Photo to attach: the entry image (`enclosure`), when it is an http(s) URL.
/// Profile pictures are not worth a photo message.
fn telegram_photo(entry: &Value) -> Option<String> {
    let image = get(entry, "enclosure");
    if crate::text::is_avatar(image) {
        return None;
    }
    http_url(image)
}

/// Pictures for an album (`MediaGroups`), in the order of the Discord
/// gallery: the entry image, a Discord message's embed picture, the other
/// pictures of the post (`images`) and a message's image attachments (by
/// file name: the others are files). No repeats, at most ten.
fn telegram_album(entry: &Value) -> Vec<String> {
    let picture_file = |url: &String| {
        let path = url.split(['?', '#']).next().unwrap_or("");
        let path = path.to_ascii_lowercase();
        [".png", ".jpg", ".jpeg", ".webp"]
            .iter()
            .any(|e| path.ends_with(e))
    };
    let list = |key: &str| {
        get(entry, key)
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(http_url)
    };
    let mut album: Vec<String> = Vec::new();
    for url in telegram_photo(entry)
        .into_iter()
        .chain(http_url(get(entry, "embedThumbnail")))
        .chain(list("images"))
        .chain(list("attachments").filter(picture_file))
    {
        if album.len() == MAX_MEDIA {
            break;
        }
        if !album.contains(&url) {
            album.push(url);
        }
    }
    album
}

/// `sendMediaGroup` payload: the text is the caption of the first picture.
fn telegram_album_payload(base: &Value, album: &[String], caption: &str) -> Value {
    let media: Vec<Value> = album
        .iter()
        .enumerate()
        .map(|(index, url)| match index {
            0 => json!({ "type": "photo", "media": url, "caption": caption, "parse_mode": "HTML" }),
            _ => json!({ "type": "photo", "media": url }),
        })
        .collect();
    let mut payload = base.clone();
    if let Some(fields) = payload.as_object_mut() {
        // A message setting; an album sets it per picture.
        fields.remove("parse_mode");
    }
    payload["media"] = json!(media);
    payload
}

pub async fn send_telegram(
    config: &Telegram,
    entry: &Value,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    if !config.enabled {
        return Err(SendError::Failed("Telegram target is disabled.".into()));
    }
    let mut result = telegram_post(config, entry, cancel).await;
    // A template with HTML that Telegram cannot read would fail for every
    // entry and on every try: the usual layout goes out instead.
    if let Err((_, status, description)) = &result
        && telegram_html_rejected(*status, description)
        && let Some(template) = crate::template::of(entry, "Telegram")
    {
        if first_refusal(template) {
            crate::warn!(
                "Telegram",
                "Template.Telegram gives HTML that Telegram refuses ({}); using the usual layout",
                crate::diag::sanitize_text(description)
            );
        }
        result = telegram_post(config, &crate::template::without(entry), cancel).await;
    }
    result.map_err(|(error, _, _)| error)
}

/// Post one entry; an error comes with Telegram's status and description.
async fn telegram_post(
    config: &Telegram,
    entry: &Value,
    cancel: &CancellationToken,
) -> Result<(), (SendError, u16, String)> {
    let text = telegram_text(entry).map_err(|e| (SendError::Failed(e), 0, String::new()))?;
    let mut base = json!({ "chat_id": config.chat_id, "parse_mode": "HTML" });
    if let Some(thread) = config.message_thread_id {
        base["message_thread_id"] = json!(thread);
    }
    if config.silent {
        base["disable_notification"] = json!(true);
    }
    // `LongPosts`: the whole text, in as many messages as it takes (a
    // `Template.Telegram` that gives a text is the channel's own layout and
    // goes first). The entry counts as sent with the first message; a later
    // one that fails is reported, not retried (retrying would post the first
    // one again).
    // (A preview of the page would show what is to be blurred.)
    let hides = crate::adult::hides(entry);
    if config.long_posts
        && telegram_template(entry).is_none()
        && let Some(chunks) = telegram_long(entry)
    {
        let total = chunks.len();
        for (index, chunk) in chunks.into_iter().enumerate() {
            if index > 0 {
                // About one message a second per chat.
                tokio::select! {
                    () = tokio::time::sleep(TELEGRAM_GAP) => {}
                    () = cancel.cancelled() => return Ok(()),
                }
            }
            let mut payload = base.clone();
            payload["text"] = json!(chunk);
            if config.disable_preview || hides || index > 0 {
                payload["link_preview_options"] = json!({ "is_disabled": true });
            } else if let Some(link) = http_url(get(entry, "link")) {
                // The article, not the first link in its text.
                payload["link_preview_options"] = json!({ "url": link });
            }
            match telegram_call(config, "sendMessage", &payload, cancel).await {
                Ok(()) => {}
                Err(error) if index == 0 => return Err(error),
                Err((_, _, description)) => {
                    crate::warn!(
                        "Telegram",
                        "Part {}/{total} of a long post was not sent ({})",
                        index + 1,
                        crate::diag::sanitize_text(&description)
                    );
                    break;
                }
            }
        }
        return Ok(());
    }
    // `MediaGroups`: several pictures as one album. When Telegram refuses
    // a picture, the one-photo message below is tried.
    if config.send_photo && config.media_groups && len16(&text) <= TELEGRAM_CAPTION_MAX {
        let album = telegram_album(entry);
        if album.len() > 1 {
            let mut payload = telegram_album_payload(&base, &album, &text);
            if hides {
                let pictures = payload["media"].as_array_mut().into_iter().flatten();
                pictures.for_each(|picture| picture["has_spoiler"] = json!(true));
            }
            match telegram_call(config, "sendMediaGroup", &payload, cancel).await {
                Ok(()) => return Ok(()),
                Err((_, status, description)) if telegram_photo_rejected(status, &description) => {
                    crate::warn!(
                        "Telegram",
                        "Album rejected ({}); sending one photo",
                        crate::diag::sanitize_text(&description)
                    );
                }
                Err(error) => return Err(error),
            }
        }
    }
    // A photo carries the text as its caption (max 1024 characters).
    if config.send_photo
        && len16(&text) <= TELEGRAM_CAPTION_MAX
        && let Some(photo) = telegram_photo(entry)
    {
        let mut payload = base.clone();
        payload["photo"] = json!(photo);
        payload["caption"] = json!(text);
        if hides {
            payload["has_spoiler"] = json!(true);
        }
        match telegram_call(config, "sendPhoto", &payload, cancel).await {
            Ok(()) => return Ok(()),
            Err((_, status, description)) if telegram_photo_rejected(status, &description) => {
                crate::warn!(
                    "Telegram",
                    "Photo rejected ({}); sending text only",
                    crate::diag::sanitize_text(&description)
                );
            }
            Err(error) => return Err(error),
        }
    }
    let mut payload = base;
    payload["text"] = json!(text);
    if config.disable_preview || hides {
        payload["link_preview_options"] = json!({ "is_disabled": true });
    }
    telegram_call(config, "sendMessage", &payload, cancel).await
}

// ------------------------------------------------------------------ Digest --

/// Who an entry is from, for a digest line: what it is about, its author,
/// else its site.
fn digest_who(entry: &Value) -> String {
    if let Some(subject) = crate::subject::about(entry) {
        return js::prefix16(&subject, 60).to_string();
    }
    let author = author_name(get(entry, "author"));
    if !author.is_empty() {
        return js::prefix16(&author, 60).to_string();
    }
    let site = crate::things::site(&[entry]).unwrap_or_default();
    js::prefix16(&site, 60).to_string()
}

/// Where an entry is from, for a list of many sites: what it is about, whose
/// it is on a site of everybody's, else the site. (The name of an author says
/// little there: "Michael Larabel" is Phoronix.)
fn digest_from(entry: &Value) -> String {
    const EVERYBODYS: [&str; 9] = [
        "youtube.com",
        "x.com",
        "twitter.com",
        "bsky.app",
        "t.me",
        "reddit.com",
        "medium.com",
        "tiktok.com",
        "facebook.com",
    ];
    if crate::subject::about(entry).is_some() {
        return digest_who(entry);
    }
    let link = http_url(get(entry, "link")).unwrap_or_default();
    match crate::things::site(&[entry]) {
        // (`/@name`: Mastodon.)
        Some(site) if !EVERYBODYS.contains(&site.as_str()) && !link.contains("/@") => {
            js::prefix16(&site, 60).to_string()
        }
        _ => digest_who(entry),
    }
}

/// The plain one-line title of a digest line, at most 150 characters.
fn digest_title(entry: &Value) -> String {
    let title = js::to_string(js::or(&[
        get(entry, "title"),
        &json!(pick("New entry", "Nowy wpis")),
    ]));
    let title = crate::text::clean_invisible(&crate::text::strip_html(&title));
    let title = js::collapse_ws(&title).trim().replace('\n', " ");
    if len16(&title) > 150 {
        format!("{}…", js::trim_end(prefix16(&title, 149)))
    } else {
        title
    }
}

/// The link of a digest line. A very long one (tracking data) is left out:
/// it would take the room of other entries, and cut in half it would break
/// the message.
fn digest_link(entry: &Value) -> Option<String> {
    http_url(get(entry, "link")).filter(|link| len16(link) <= 1000)
}

/// What a digest is about.
#[derive(Clone, Copy, PartialEq)]
pub enum Heading {
    /// What came in during the quiet hours (`QuietHours.Digest`).
    Quiet,
    /// Many entries of one feed at once (`DigestFrom`).
    Many,
    /// All since the last set time (`DigestAt`).
    Day,
}

impl Heading {
    /// What a line says behind the title.
    fn from(self) -> fn(&Value) -> String {
        match self {
            Heading::Quiet | Heading::Day => digest_from,
            Heading::Many => digest_who,
        }
    }

    /// The words of the first line, and who all entries are from when the
    /// lines need not say it: a feed's are mostly of one site or game.
    fn words(self, entries: &[&Value]) -> (String, Option<String>) {
        let posts = crate::things::counted(entries);
        if self == Heading::Quiet {
            let quiet = pick("Quiet hours", "Godziny ciszy");
            return (format!("{quiet}: {posts}"), None);
        }
        if self == Heading::Day {
            return (posts, None);
        }
        let who = entries.first().map(|entry| digest_who(entry));
        let who = who
            .filter(|who| !who.is_empty() && entries.iter().all(|entry| digest_who(entry) == *who));
        // (Each game has its own studio: the shop they are all in.)
        let place = who.clone().or_else(|| crate::things::site(entries));
        let about = place.map(|place| format!(" · {place}"));
        (format!("{posts}{}", about.unwrap_or_default()), who)
    }

    fn sign(self) -> &'static str {
        match self {
            Heading::Quiet => "🌙",
            Heading::Many | Heading::Day => "🗂️",
        }
    }
}

/// Behind the title of a warning: where and when it is in force. An office
/// warns each district on its own, 48 times "Moderate icing warning": those
/// that differ in nothing else are one line with all the places.
fn digest_places(entries: &[&Value], telegram: bool) -> Option<String> {
    const ALL: usize = 900;
    let mut places: Vec<String> = Vec::new();
    for entry in entries {
        let place = crate::alarms::place(entry)?;
        if !places.contains(&place) {
            places.push(place);
        }
    }
    let mut said = String::new();
    for (index, place) in places.iter().enumerate() {
        let place = crate::text::cut_text(place, if places.len() > 1 { 60 } else { 200 });
        let place = format!("{}{place}", if index == 0 { "" } else { ", " });
        if len16(&said) + len16(&place) > ALL {
            said += &format!(" (+{})", places.len() - index);
            break;
        }
        said += &place;
    }
    let mut said = plain(&said, telegram);
    let offer = get(entries[0], "offer");
    let at = |key: &str| crate::text::parse_date_str(js::trimmed_str(get(offer, key))?);
    let time = |at: chrono::DateTime<chrono::Utc>, day: bool| match (telegram, day) {
        (false, true) => format!("<t:{}:f>", at.timestamp()),
        (false, false) => format!("<t:{}:t>", at.timestamp()),
        (true, true) => telegram_time(&json!(crate::text::iso(at))),
        (true, false) => format!(
            r#"<tg-time unix="{}" format="t">{}</tg-time>"#,
            at.timestamp(),
            at.format("%H:%M UTC")
        ),
    };
    if let Some(starts) = at("starts") {
        said += &format!(" · {}", time(starts, true));
        if let Some(until) = at("until") {
            let day = until - starts >= chrono::Duration::days(1);
            said += &format!(" – {}", time(until, day));
        }
    }
    Some(said)
}

/// Whether two entries say the same of two places.
fn is_elsewhere(one: &Value, other: &Value) -> bool {
    let same = |key: &str| get(one, key) == get(other, key);
    same("title") && same("author") && same("offer") && crate::alarms::place(one).is_some()
}

/// Digest lines as Discord markdown: the title linked to the entry, then
/// who it is from (`who`, as markdown).
fn digest_line_discord(entry: &Value, who: &str) -> String {
    // A bracket in the link text would end the link early.
    let title = digest_title(entry).replace('[', "(").replace(']', ")");
    let title = crate::text::escape_markdown(&title);
    let item = match digest_link(entry) {
        Some(link) => format!("[{title}]({})", crate::text::markdown_url(&link)),
        None => title,
    };
    if who.is_empty() {
        format!("• {item}")
    } else {
        format!("• {item} · {who}")
    }
}

/// Digest lines as Telegram HTML (`who`, too).
fn digest_line_telegram(entry: &Value, who: &str) -> String {
    let title = escape_html(&digest_title(entry));
    // (Each `&` takes five characters here.)
    let link = digest_link(entry).map(|link| escape_html(&link));
    let item = match link.filter(|link| len16(link) <= 2000) {
        Some(link) => format!("<a href=\"{link}\">{title}</a>"),
        None => title,
    };
    if who.is_empty() {
        format!("• {item}")
    } else {
        format!("• {item} · {who}")
    }
}

/// A line of a digest and the positions of the entries it stands for.
type DigestLine = (String, Vec<usize>);

/// The messages of a digest: a heading, then as many lines as fit in `max`
/// (UTF-16 units, or what `size` says); the rest in more messages. Each
/// message comes with the positions of the entries it lists.
fn digest_messages(
    lines: &[DigestLine],
    max: usize,
    size: impl Fn(&str) -> usize,
    heading: impl Fn(usize, usize) -> String,
) -> Vec<(String, Vec<usize>)> {
    // The longest heading this digest can have, so a split never overflows.
    let room = max.saturating_sub(len16(&heading(99, 99)) + 2);
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut used = room;
    for (index, (line, _)) in lines.iter().enumerate() {
        let length = size(line).min(room) + 1;
        if used + length > room {
            groups.push(Vec::new());
            used = 0;
        }
        groups.last_mut().expect("a group").push(index);
        used += length;
    }
    let total = groups.len();
    groups
        .into_iter()
        .enumerate()
        .map(|(part, members)| {
            let lines: Vec<&DigestLine> = members.iter().map(|&i| &lines[i]).collect();
            let body: Vec<&str> = lines.iter().map(|(line, _)| prefix16(line, room)).collect();
            (
                format!("{}\n\n{}", heading(part + 1, total), body.join("\n")),
                lines
                    .iter()
                    .flat_map(|(_, entries)| entries.clone())
                    .collect(),
            )
        })
        .collect()
}

/// The name above the entries of one feed in a digest: where they are all
/// from. A feed of links to many sites (Hacker News) is named after the one
/// where they are discussed, else its own.
fn digest_group(entries: &[&Value], feed: &str) -> String {
    let from = entries.first().map(|entry| digest_from(entry));
    let from = from.unwrap_or_default();
    if !from.is_empty() && entries.iter().all(|entry| digest_from(entry) == from) {
        return from;
    }
    let host = |address: &str| crate::things::site(&[&json!({ "link": address })]);
    let talk = |entry: &Value| {
        let text = js::to_string_or_empty(get(entry, "contentText"));
        host(crate::discussion::button(&text)?.page)
    };
    crate::things::site(entries)
        .or_else(|| {
            let talk = |entry: &&Value| talk(entry);
            let mut sites = entries.iter().map(talk);
            let first = sites.next()??;
            sites
                .all(|site| site.as_ref() == Some(&first))
                .then_some(first)
        })
        .or_else(|| host(feed))
        .unwrap_or(from)
}

/// How many entries of a feed follow each other in a digest, and its address.
pub type Group = (usize, String);

/// The lines of a digest. `groups`: the feeds that have several, from the
/// first entry on; each such group stands under its name, which its lines
/// need not say. `from`: what the others say behind the title.
fn digest_lines(
    entries: &[&Value],
    groups: &[Group],
    from: impl Fn(&Value) -> String,
    telegram: bool,
) -> Vec<DigestLine> {
    let line = |places: &[usize], from: String| {
        let all: Vec<&Value> = places.iter().map(|&place| entries[place]).collect();
        let who = digest_places(&all, telegram).unwrap_or_else(|| {
            let from = Some(plain(&from, telegram)).filter(|from| !from.is_empty());
            let offer = offer_said(all[0], telegram, true);
            let said: Vec<String> = [from, offer].into_iter().flatten().collect();
            said.join(" · ")
        });
        match telegram {
            true => digest_line_telegram(all[0], &who),
            false => digest_line_discord(all[0], &who),
        }
    };
    let together = |places: std::ops::Range<usize>| {
        let mut lines: Vec<Vec<usize>> = Vec::new();
        for place in places {
            let same = lines
                .iter_mut()
                .find(|line| is_elsewhere(entries[line[0]], entries[place]));
            match same {
                Some(line) => line.push(place),
                None => lines.push(vec![place]),
            }
        }
        lines
    };
    let mut lines: Vec<DigestLine> = Vec::new();
    let mut at = 0;
    for (count, feed) in groups {
        let end = (at + count).min(entries.len());
        let name = plain(&digest_group(&entries[at..end], feed), telegram);
        let name = match telegram {
            true => format!("<b>{name}</b>"),
            false => format!("**{name}**"),
        };
        for (index, places) in together(at..end).into_iter().enumerate() {
            let line = line(&places, String::new());
            let line = match index {
                0 if lines.is_empty() => format!("{name}\n{line}"),
                0 => format!("\n{name}\n{line}"),
                _ => line,
            };
            lines.push((line, places));
        }
        at = end;
    }
    for (index, places) in together(at..entries.len()).into_iter().enumerate() {
        let line = line(&places, from(entries[places[0]]));
        let line = match index == 0 && !groups.is_empty() {
            true => format!("\n{line}"),
            false => line,
        };
        lines.push((line, places));
    }
    lines
}

/// A digest of `entries` as Discord messages (`groups`: [`digest_lines`]).
pub fn digest_discord(
    entries: &[&Value],
    heading: Heading,
    groups: &[Group],
) -> Vec<(String, Vec<usize>)> {
    let (words, who) = heading.words(entries);
    let from = |entry: &Value| match who {
        Some(_) => String::new(),
        None => heading.from()(entry),
    };
    let lines = digest_lines(entries, groups, from, false);
    let words = crate::text::escape_markdown(&words);
    let size = |line: &str| len16(line).max(line.len() * (TOTAL_TEXT - 200) / (TOTAL_BYTES - 200));
    digest_messages(&lines, TOTAL_TEXT - 200, size, |part, parts| {
        let heading = format!("{} **{words}**", heading.sign());
        if parts > 1 {
            format!("{heading} ({part}/{parts})")
        } else {
            heading
        }
    })
}

/// A digest of `entries` as Telegram messages (`groups`: [`digest_lines`]).
pub fn digest_telegram(
    entries: &[&Value],
    heading: Heading,
    groups: &[Group],
) -> Vec<(String, Vec<usize>)> {
    let (words, who) = heading.words(entries);
    let from = |entry: &Value| match who {
        Some(_) => String::new(),
        None => heading.from()(entry),
    };
    let lines = digest_lines(entries, groups, from, true);
    let words = escape_html(&words);
    digest_messages(&lines, TELEGRAM_TEXT_MAX, len16, |part, parts| {
        let heading = format!("{} <b>{words}</b>", heading.sign());
        if parts > 1 {
            format!("{heading} ({part}/{parts})")
        } else {
            heading
        }
    })
}

/// Post one digest message through a Discord webhook.
pub async fn send_webhook_digest(
    webhook: &str,
    thread: Option<&str>,
    text: &str,
    manner: &Manner,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    let url = webhook_url(webhook, thread, None)?;
    let payload = json!({ "flags": COMPONENTS_V2,
        "components": [{ "type": 17, "components": [text_display(text)] }] });
    let name = text.lines().next().unwrap_or("").replace('*', "");
    let payload = manner.dress(payload, &name);
    webhook_call(&url, &payload, false, "digest", cancel).await?;
    Ok(())
}

/// Post one digest message to Telegram (no link preview: the first link
/// would pick one entry).
pub async fn send_telegram_digest(
    config: &Telegram,
    text: &str,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    if !config.enabled {
        return Err(SendError::Failed("Telegram target is disabled.".into()));
    }
    let mut payload = json!({ "chat_id": config.chat_id, "parse_mode": "HTML", "text": text,
        "link_preview_options": { "is_disabled": true } });
    if let Some(thread) = config.message_thread_id {
        payload["message_thread_id"] = json!(thread);
    }
    if config.silent {
        payload["disable_notification"] = json!(true);
    }
    telegram_call(config, "sendMessage", &payload, cancel)
        .await
        .map_err(|(error, status, _)| match error {
            SendError::Failed(why) if matches!(status, 400 | 413) => SendError::Refused(why),
            error => error,
        })
}

// ----------------------------------------------------------- Discord source --

fn channel_ids(config: &Value) -> Vec<String> {
    let mut ids: Vec<String> = match get(config, "ChannelIDs") {
        Value::Array(list) => list
            .iter()
            .filter_map(js::trimmed_str)
            .map(str::to_string)
            .collect(),
        Value::String(id) if !id.trim().is_empty() => vec![id.trim().to_string()],
        _ => Vec::new(),
    };
    if ids.is_empty()
        && let Some(id) = js::trimmed_str(get(config, "ChannelID"))
    {
        ids.push(id.to_string());
    }
    ids
}

/// Read recent messages; per-channel failures are reported, not fatal.
pub async fn read_discord(
    config: &Value,
    cancel: &CancellationToken,
) -> Result<(Vec<Value>, Option<String>), SendError> {
    if !truthy(get(config, "Token")) {
        crate::error!("Discord source", "Missing Discord configuration or token");
        return Ok((Vec::new(), None));
    }
    let ids = channel_ids(config);
    if ids.is_empty() {
        crate::error!(
            "Discord source",
            "Missing ChannelIDs; add \"ChannelIDs\" (GuildID is not channel ID)."
        );
        return Ok((Vec::new(), None));
    }
    let guild = js::to_string(js::or(&[get(config, "GuildID"), &json!("unknown")]));
    let limit = js::to_string(js::or(&[get(config, "Limit"), &json!(50)]));
    let timeout = js::to_number(js::or(&[get(config, "Timeout"), &json!(15000)])) as u64;
    let mut messages = Vec::new();
    let mut failure = None;
    for id in ids {
        let url = format!("https://discord.com/api/v9/channels/{id}/messages?limit={limit}");
        let mut headers = vec![
            (
                "authorization".to_string(),
                js::to_string(get(config, "Token")),
            ),
            ("accept".into(), "*/*".into()),
            ("accept-language".into(), "en".into()),
            (
                "referer".into(),
                format!("https://discord.com/channels/{guild}/{id}"),
            ),
            ("x-discord-locale".into(), "en-US".into()),
            ("x-discord-timezone".into(), "Europe/Warsaw".into()),
        ];
        for (key, header) in [
            ("cookie", "cookie"),
            ("x-super-properties", "x-super-properties"),
        ] {
            if truthy(get(config, key)) {
                headers.push((header.into(), js::to_string(get(config, key))));
            }
        }
        match http::get(http::Get {
            url: &url,
            headers,
            cancel,
            timeout_ms: Some(timeout),
            first: None,
        })
        .await
        {
            Ok(response) => {
                let data: Value = serde_json::from_str(&response.body).unwrap_or(Value::Null);
                for msg in data.as_array().into_iter().flatten() {
                    messages.push(discord_entry(msg, config));
                }
            }
            Err(HttpError::Cancelled) => return Err(SendError::Cancelled),
            Err(error) => {
                crate::error!("Discord source", "Channel fetch failed for {id}: {error}");
                failure = Some(error.to_string());
            }
        }
    }
    crate::info!(
        "Discord source",
        "Source fetch complete ({} messages)",
        messages.len()
    );
    Ok((messages, failure))
}

fn discord_entry(msg: &Value, config: &Value) -> Value {
    let attachments: Vec<Value> = get(msg, "attachments")
        .as_array()
        .into_iter()
        .flatten()
        .map(|a| get(a, "url").clone())
        .filter(truthy)
        .collect();
    let embed_thumb = get(msg, "embeds")
        .as_array()
        .and_then(|embeds| {
            embeds
                .iter()
                .find(|e| truthy(get(e, "thumbnail")) || truthy(get(e, "image")))
        })
        .map(|e| {
            js::or_else(
                &[
                    js::path(e, &["thumbnail", "url"]),
                    js::path(e, &["image", "url"]),
                ],
                Value::Null,
            )
        })
        .unwrap_or(Value::Null);
    let mut image = Value::Null;
    if !attachments.is_empty() {
        image = get(msg, "attachments")
            .as_array()
            .and_then(|list| {
                list.iter().find(|a| {
                    get(a, "content_type")
                        .as_str()
                        .is_some_and(|t| t.starts_with("image/"))
                })
            })
            .map_or(Value::Null, |a| get(a, "url").clone());
    }
    if !truthy(&image) && truthy(&embed_thumb) {
        image = embed_thumb.clone();
    }
    let author = js::path(msg, &["author"]);
    let name = js::or(&[get(author, "global_name"), get(author, "username")]).clone();
    let referenced = get(msg, "referenced_message");
    let content = get(msg, "content");
    let title = if truthy(content) {
        let text = js::to_string(content);
        if len16(&text) > 80 {
            format!("{}...", prefix16(&text, 80))
        } else {
            text
        }
    } else {
        format!("Message from {}", js::to_string(&name))
    };
    let id = get(msg, "id");
    let guild = js::or(&[get(msg, "guild_id"), get(config, "GuildID")]);
    let mut entry = json!({
        "guid": id,
        "title": title,
        "link": format!("https://discord.com/channels/{}/{}/{}", js::to_string(guild), js::to_string(get(msg, "channel_id")), js::to_string(id)),
        "contentSnippet": js::or(&[content, &json!("(no content)")]),
        "isoDate": js::or_else(&[get(msg, "timestamp")], json!(crate::text::now_iso())),
        "author": js::or(&[&name, &json!("Unknown")]),
        "enclosure": image,
        "embedThumbnail": embed_thumb,
        "attachments": attachments,
        "categories": ["discord"],
        "discordData": {
            "messageId": id, "channelId": get(msg, "channel_id"), "guildId": get(msg, "guild_id"), "authorId": get(author, "id"),
            "attachments": get(msg, "attachments").as_array().map_or(0, Vec::len),
            "embeds": get(msg, "embeds").as_array().map_or(0, Vec::len),
            "mentions": get(msg, "mentions").as_array().map_or(0, Vec::len),
            "reactions": get(msg, "reactions").as_array().map_or(0, Vec::len),
        },
    });
    if truthy(referenced) {
        entry["referenced"] = json!({
            "author": js::or(&[js::path(referenced, &["author", "global_name"]), js::path(referenced, &["author", "username"])]),
            "content": get(referenced, "content"),
        });
    }
    entry
}

#[cfg(test)]
mod tests {

    #[test]
    fn telegram_dates_are_local_to_the_reader() {
        let text = telegram_text(
            &json!({ "title": "T", "link": "https://a/1", "author": "Ann & Bob",
            "isoDate": "2026-11-19T00:57:00.000Z", "contentSnippet": "x" }),
        )
        .unwrap();
        assert!(
            text.contains(r#"Ann &amp; Bob · <tg-time unix="1795049820" format="Dt">2026-11-19 00:57 UTC</tg-time>"#),
            "{text}"
        );
        assert_eq!(telegram_date(&json!("soon <b>")), "soon &lt;b&gt;");
        assert_eq!(telegram_date(&Value::Null), "");
        // A feed that knows only the day, and an offer that ends at midnight.
        let midnight = json!("2026-11-19T00:00:00.000Z");
        assert_eq!(
            telegram_date(&midnight),
            r#"<tg-time unix="1795082400" format="D">2026-11-19</tg-time>"#
        );
        assert_eq!(
            telegram_time(&midnight),
            r#"<tg-time unix="1795046400" format="Dt">2026-11-19 00:00 UTC</tg-time>"#
        );
        let offer = json!({ "title": "T", "link": "https://a.example/1", "isoDate": midnight,
            "offer": { "status": "Free now", "until": midnight } });
        let line = who_and_when(&offer).unwrap();
        assert_eq!(line, "🌐 a.example • 🕒 <t:1795082400:D>");
        let line = offer_line(&offer, false).unwrap();
        assert!(
            line.contains("<t:1795046400:f> (<t:1795046400:R>)"),
            "{line}"
        );
    }

    #[test]
    fn permanent_target_errors() {
        assert!(discord_target_gone(
            400,
            r#"{"message": "Unknown Channel", "code": 10003}"#
        ));
        assert!(discord_target_gone(
            404,
            r#"{"message": "Unknown Webhook", "code": 10015}"#
        ));
        assert!(!discord_target_gone(
            400,
            r#"{"message": "Invalid Form Body", "code": 50035}"#
        ));
        assert!(!discord_target_gone(500, ""));
        assert!(telegram_target_gone(400, "Bad Request: chat not found"));
        assert!(telegram_target_gone(
            403,
            "Forbidden: bot was blocked by the user"
        ));
        assert!(!telegram_target_gone(
            400,
            "Bad Request: can't parse entities"
        ));
    }

    #[test]
    fn telegram_photo_fallback_rules() {
        assert!(telegram_photo_rejected(
            400,
            "Bad Request: wrong file identifier/HTTP URL specified"
        ));
        assert!(telegram_photo_rejected(
            400,
            "Bad Request: failed to get HTTP URL content"
        ));
        assert!(!telegram_photo_rejected(400, "Bad Request: chat not found"));
        assert!(!telegram_photo_rejected(429, "Too Many Requests"));
        assert_eq!(
            telegram_photo(&json!({ "enclosure": "https://i/1.jpg" })).as_deref(),
            Some("https://i/1.jpg")
        );
        assert!(telegram_photo(&json!({ "enclosure": "javascript:x" })).is_none());
    }

    use super::*;

    #[test]
    fn mentions_only_from_ping_and_never_on_edits() {
        let entry =
            json!({ "title": "Ping <@&111111111111111111> @everyone", "link": "https://a/1" });
        let (payload, _) = webhook_payload(&entry);
        let plain = with_mention(payload.clone(), None, true);
        assert_eq!(plain["allowed_mentions"], json!({ "parse": [] }));
        assert_eq!(plain["components"].as_array().unwrap().len(), 1);
        let mention = crate::ping::Mention {
            line: "<@&222222222222222222>".into(),
            allowed: json!({ "roles": ["222222222222222222"] }),
        };
        let sent = with_mention(payload.clone(), Some(&mention), true);
        assert_eq!(
            sent["components"][0],
            json!({ "type": 10, "content": "<@&222222222222222222>" })
        );
        assert_eq!(sent["components"][1]["type"], json!(17));
        assert_eq!(sent["allowed_mentions"], mention.allowed);
        let edited = with_mention(payload, Some(&mention), false);
        assert_eq!(edited["components"][0]["type"], json!(10));
        assert_eq!(edited["allowed_mentions"], json!({ "parse": [] }));
    }

    #[test]
    fn feed_payload_shape() {
        let entry = json!({ "title": "Hello", "link": "https://a.example/1", "contentSnippet": "x".repeat(900), "enclosure": "javascript:x", "author": "me", "isoDate": "2024-01-02T03:04:05.000Z" });
        let (payload, _) = webhook_payload(&entry);
        let components = payload["components"][0]["components"].as_array().unwrap();
        assert_eq!(payload["flags"], json!(32768));
        assert_eq!(components[0]["content"], json!("📰 **Hello**"));
        assert!(components[1]["content"].as_str().unwrap().ends_with("..."));
        assert!(
            components.iter().all(|c| c["type"] != json!(12)),
            "non-http media is dropped"
        );
        assert_eq!(
            components.last().unwrap()["components"][0]["url"],
            json!("https://a.example/1")
        );
    }

    #[test]
    fn post_text_setting() {
        assert_eq!(post_text_length(&json!({})), 1500);
        assert_eq!(
            post_text_length(&json!({ "Settings": { "PostText": { "Length": 2000 } } })),
            2000
        );
        assert_eq!(
            post_text_length(&json!({ "Settings": { "PostText": { "Length": 50 } } })),
            300
        );
        assert_eq!(
            post_text_length(&json!({ "Settings": { "PostText": false } })),
            0
        );
        assert_eq!(
            post_text_length(&json!({ "Settings": { "PostText": { "Enabled": false } } })),
            0
        );
    }

    #[test]
    fn post_uses_the_longer_text() {
        let long = (1..=120)
            .map(|i| format!("· Fixed thing number {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let entry = json!({ "title": "Patch", "link": "https://a/1", "contentSnippet": "short", "contentText": long });
        let (payload, _) = webhook_payload(&entry);
        let body = payload["components"][0]["components"][1]["content"]
            .as_str()
            .unwrap()
            .to_string();
        assert!(body.starts_with("· Fixed thing number 1\n"), "{body}");
        assert!(body.ends_with("\n…"), "cut at a line end: {body}");
        assert!(body.chars().count() <= 1500);
        // Without contentText the previous text is used.
        let old = json!({ "title": "Patch", "link": "https://a/1", "contentSnippet": "short" });
        let (payload, _) = webhook_payload(&old);
        assert_eq!(
            payload["components"][0]["components"][1]["content"],
            "short"
        );
    }

    #[test]
    fn entry_without_link_has_no_button() {
        let entry = json!({ "title": "Minecraft 26.4 Pre-Release 1", "link": null, "contentSnippet": "text",
            "enclosure": "https://launchercontent.mojang.com/v2/images/a.jpg", "author": "Minecraft" });
        let (payload, label) = webhook_payload(&entry);
        let text = payload.to_string();
        assert_eq!(label, "Minecraft 26.4 Pre-Release 1");
        assert!(!text.contains("\"style\":5"), "no link button: {text}");
        assert!(text.contains("launchercontent.mojang.com/v2/images/a.jpg"));
    }

    /// A heading that the text says as well is not there twice.
    #[test]
    fn headings_that_are_the_start_of_the_text() {
        let texts = |title: &str, text: &str| {
            let entry = json!({ "title": title, "link": "https://a.example/1", "contentText": text,
                "contentSnippet": crate::text::without_addresses(text) });
            let (payload, _) = webhook_payload(&entry);
            let shown = payload["components"][0]["components"].as_array().unwrap();
            let shown = shown.iter().filter_map(|c| c["content"].as_str());
            let shown: Vec<String> = shown
                .take_while(|text| !text.starts_with("🌐"))
                .map(str::to_string)
                .collect();
            (shown, telegram_text(&entry).unwrap())
        };
        // Kottke's posts without a title.
        let whole = "As an em-dash (and parenthetical and ellipsis) person, [this tracks](https://b.example/x).";
        let (discord, telegram) = texts("As an em-dash (and parenthetical and...", whole);
        assert_eq!(discord, [format!("📰 {whole}")]);
        assert!(telegram.contains("As an em-dash (and parenthetical and ellipsis)"));
        assert!(!telegram.contains("<b>"), "{telegram}");
        // One mark is enough.
        let (discord, _) = texts("📰 Lossless Scaling 4.0", "The popular app.");
        assert_eq!(discord, ["**📰 Lossless Scaling 4.0**", "The popular app."]);
        // Hashtags of a Mastodon post.
        let (discord, _) = texts(
            "We finally released #Mastodon 5.0!",
            "We finally released [#Mastodon](https://b.example/tags/Mastodon) 5.0!\nIt is easier to learn.",
        );
        assert_eq!(
            discord,
            [
                "📰 **We finally released [#Mastodon](https://b.example/tags/Mastodon) 5.0!**",
                "It is easier to learn."
            ]
        );
        // A first sentence with a link in it.
        let (discord, _) = texts(
            "Mesa 20.0.8 is released",
            "[Mesa 20.0.8](https://b.example/20.0.8.html) is released. This is a bug fix release.",
        );
        assert_eq!(
            discord,
            [
                "📰 **[Mesa 20.0.8](https://b.example/20.0.8.html) is released**",
                "This is a bug fix release."
            ]
        );
        // A quote or a list needs a line of its own, and most titles say more.
        for (title, text) in [
            (
                "As an em-dash (and…",
                "> As an em-dash (and parenthetical) person",
            ),
            ("As an em-dash person", "As an em-dash person I like them."),
            (
                "Composer 2.5",
                "[Composer 2.5](https://b.example/2-5) is now available.",
            ),
        ] {
            let (discord, telegram) = texts(title, text);
            assert_eq!(discord, [format!("📰 **{title}**"), text.to_string()]);
            assert!(
                telegram.starts_with(&format!("<b>{title}</b>")),
                "{telegram}"
            );
        }
    }

    /// `Settings.Language`: "pl".
    #[test]
    fn posts_in_polish() {
        let entry = |status: &str, more: Value| {
            let mut offer = json!({ "status": status, "until": "2027-01-04T18:00:00.000Z", "price": "249,00 zł" });
            let more = more.as_object().unwrap().clone();
            offer.as_object_mut().unwrap().extend(more);
            json!({ "title": "ELDEN RING", "link": "https://a.example/1", "contentText": "Rise.",
                    "audio": { "url": "https://a.example/1.mp3", "seconds": 632 }, "offer": offer })
        };
        let line = |entry: &Value| {
            let line = offer_line(entry, false).unwrap();
            line.replace("<t:1799085600:f> (<t:1799085600:R>)", "T")
        };
        let sale = entry("Sale −35%", json!({}));
        let soon =
            json!({ "until": null, "when": "marzec 2027", "now": "Free", "deck": "Verified" });
        let soon = entry("Coming soon", soon);
        let (english, polish) = (line(&sale), crate::words::in_polish(|| line(&sale)));
        assert_eq!(english, "🏷️ **Sale −35%** · until T · ~~249,00 zł~~");
        assert_eq!(polish, "🏷️ **Promocja −35%** · do T · ~~249,00 zł~~");
        crate::words::in_polish(|| {
            assert_eq!(
                line(&soon),
                "📅 **Zapowiedź** · marzec 2027 · Za darmo ~~249,00 zł~~ · Steam Deck: zweryfikowana"
            );
            let free = entry("Free now", json!({}));
            let post = webhook_payload(&free).0.to_string();
            assert!(post.contains(r#""label":"Odbierz""#), "{post}");
            let post = webhook_payload(&sale).0.to_string();
            assert!(post.contains(r#""label":"Otwórz""#), "{post}");
            assert!(post.contains(r#""label":"Posłuchaj (11 min)""#), "{post}");
            let telegram = telegram_text(&sale).unwrap();
            assert!(telegram.contains(">Otwórz artykuł</a>"), "{telegram}");
            let mut pictured = sale.clone();
            pictured["enclosure"] = json!("https://a.example/1.jpg");
            let telegram = telegram_text(&pictured).unwrap();
            assert!(telegram.contains(">Załącznik 1</a>"), "{telegram}");
            let telegram = telegram_text(&sale).unwrap();
            assert!(
                telegram.contains("<b>Promocja −35%</b> · do "),
                "{telegram}"
            );
            let many = [&sale, &soon, &free, &sale, &sale];
            let digest = &digest_discord(&many, Heading::Many, &[])[0].0;
            assert!(
                digest.starts_with("🗂️ **5 nowych odcinków · a.example"),
                "{digest}"
            );
            let quiet = &digest_discord(&many[..2], Heading::Quiet, &[])[0].0;
            assert!(
                quiet.starts_with("🌙 **Godziny ciszy: 2 nowe odcinki"),
                "{quiet}"
            );
        });
    }

    /// The episode of a podcast has its sound file next to its page.
    #[test]
    fn an_episode_can_be_listened_to() {
        let entry = |link: Value| {
            json!({ "title": "Episode 1", "link": link, "contentSnippet": "About it.",
                "audio": { "url": "https://cdn.example/1.mp3?a=1&b=2", "seconds": 632 } })
        };
        let buttons = |entry: &Value| -> Vec<(String, String)> {
            let (payload, _) = webhook_payload(entry);
            let parts = payload["components"][0]["components"].as_array().unwrap();
            let rows = parts.iter().filter(|part| part["type"] == 1);
            let buttons = rows.flat_map(|row| row["components"].as_array().unwrap());
            let text = |value: &Value| value.as_str().unwrap().to_string();
            buttons
                .map(|button| (text(&button["label"]), text(&button["url"])))
                .collect()
        };
        let page = entry(json!("https://pod.example/1"));
        let file = "https://cdn.example/1.mp3?a=1&b=2";
        assert_eq!(
            buttons(&page),
            [
                ("Open".to_string(), "https://pod.example/1".to_string()),
                ("Listen (11 min)".to_string(), file.to_string())
            ]
        );
        assert!(telegram_text(&page).unwrap().ends_with(
            "<a href=\"https://pod.example/1\">Open article</a> · <a href=\"https://cdn.example/1.mp3?a=1&amp;b=2\">Listen (11 min)</a>"
        ));
        let bare = entry(Value::Null);
        assert_eq!(
            buttons(&bare),
            [("Listen (11 min)".to_string(), file.to_string())]
        );
    }

    /// A layout goes by where an entry comes from, not by a word in it.
    #[test]
    fn an_article_about_discord_or_youtube_is_an_article() {
        // hacks.mozilla.org, 23.12.2026: `discord` is one of its categories.
        let article = json!({ "title": "Llamafile’s progress", "link": "https://hacks.mozilla.org/2024/04/llamafiles-progress/",
            "author": "Stephen Hood", "categories": ["Firefox", "discord"], "contentSnippet": "It has been a while.",
            "isoDate": "2024-04-25T15:34:47.000Z" });
        let shown = webhook_payload(&article).0.to_string();
        assert!(shown.contains("📰 **Llamafile’s progress**"), "{shown}");
        assert!(!shown.contains("New message"), "{shown}");

        let message = discord_entry(
            &json!({ "id": "3", "channel_id": "2", "content": "Hello", "author": { "username": "ann" }, "timestamp": "2026-12-23T10:00:00+00:00" }),
            &json!({ "GuildID": "1" }),
        );
        let shown = webhook_payload(&message).0.to_string();
        assert!(shown.contains("💬 New message from **ann**"), "{shown}");

        let about = json!({ "title": "What happened to youtube.com", "link": "https://a.example/youtube.com-was-down", "contentSnippet": "It was down." });
        let shown = webhook_payload(&about).0.to_string();
        assert!(shown.contains("It was down."), "{shown}");
        for link in [
            "https://youtu.be/abcdefghijk",
            "https://m.youtube.com/watch?v=abcdefghijk",
        ] {
            let shown = webhook_payload(&json!({ "title": "V", "link": link }))
                .0
                .to_string();
            assert!(shown.contains("📺 **V**"), "{shown}");
        }
    }

    #[test]
    fn youtube_payload() {
        let (payload, _) = webhook_payload(
            &json!({ "title": "Vid", "link": "https://www.youtube.com/watch?v=Z7BLIwA17jM" }),
        );
        let media = &payload["components"][0]["components"][2];
        assert_eq!(
            media["items"][0]["media"]["url"],
            json!("https://i.ytimg.com/vi/Z7BLIwA17jM/hqdefault.jpg")
        );
        // Whose video it is, when, and its title as it is written.
        let video = json!({ "title": "I *tried* DLSS\non a __Radeon__", "author": "Digital *Foundry*",
            "link": "https://www.youtube.com/watch?v=Z7BLIwA17jM", "isoDate": "2026-12-25T16:00:00.000Z" });
        let (payload, _) = webhook_payload(&video);
        let texts: Vec<&str> = payload["components"][0]["components"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|part| part["content"].as_str())
            .collect();
        assert_eq!(
            texts,
            [
                r"📺 **I \*tried\* DLSS on a \_\_Radeon\_\_**",
                "https://www.youtube.com/watch?v=Z7BLIwA17jM",
                r"👤 Digital \*Foundry\* • 🕒 <t:1798214400:f>",
            ]
        );
        // One from Hacker News, with its discussion.
        let talk = "https://news.ycombinator.com/item?id=51051835";
        let mut video = video;
        video["contentText"] = json!(format!("[Comments]({talk})"));
        let (payload, _) = webhook_payload(&video);
        let buttons = payload["components"][0]["components"].as_array().unwrap();
        let buttons = &buttons.last().unwrap()["components"];
        assert_eq!(
            (&buttons[1]["label"], &buttons[1]["url"]),
            (&json!("Comments"), &json!(talk))
        );
    }

    /// `YouTubePlayer`: a link in a classic message, which Discord makes the
    /// player for.
    #[test]
    fn a_video_with_its_player() {
        let video = |link: &str| json!({ "title": "Why *not*?", "author": "Ann", "link": link, "isoDate": "2026-12-25T16:00:00.000Z" });
        let channel = json!({ "YouTubePlayer": true });
        let attached = |entry: &Value| crate::template::attach(&channel, entry).unwrap();
        let link = "https://www.youtube.com/watch?v=Z7BLIwA17jM";
        let entry = attached(&video(link));
        let (payload, label) = webhook_payload(&entry);
        let text = format!("📺 **Why \\*not\\*?**\n👤 Ann • 🕒 <t:1798214400:f>\n{link}");
        assert_eq!(payload, json!({ "content": text }));
        assert_eq!(label, "YouTube: Why *not*?");
        // As it goes out: a mention above it, without a sound.
        let ping = crate::ping::Ping::parse(&json!({ "Roles": ["123456789012345678"] }))
            .0
            .unwrap();
        let manner = Manner {
            mention: ping.mention(&entry, "https://a.example/feed"),
            silent: true,
            ..Default::default()
        };
        let sent = manner.dress(payload, "Why");
        assert_eq!(
            sent["content"],
            format!("<@&123456789012345678>\n{text}"),
            "{sent}"
        );
        assert_eq!(sent["flags"], SUPPRESS_NOTIFICATIONS);
        assert_eq!(
            sent["allowed_mentions"]["roles"],
            json!(["123456789012345678"])
        );
        // The other ways to write a video, and what is none.
        for (link, id) in [
            ("https://youtu.be/Z7BLIwA17jM?t=5", "Z7BLIwA17jM"),
            ("https://www.youtube.com/shorts/9h1xWURR090", "9h1xWURR090"),
            (
                "https://www.youtube.com/live/9h1xWURR090?a=b",
                "9h1xWURR090",
            ),
            (
                "https://m.youtube.com/watch?app=desktop&v=9h1xWURR090",
                "9h1xWURR090",
            ),
            ("https://www.youtube.com/post/UgkxI__lEBFbxkKwMO0s5z9G", ""),
            ("https://www.youtube.com/@channel-name12", ""),
            ("https://www.youtube.com/playlist?list=PLabcdefghijk", ""),
        ] {
            assert_eq!(youtube_video(link).unwrap_or(""), id, "{link}");
            let player = webhook_payload(&attached(&video(link))).0["content"].is_string();
            assert_eq!(player, !id.is_empty(), "{link}");
        }
        // Only videos, and only where the channel wants it.
        let (article, _) = webhook_payload(&attached(&video("https://a.example/1")));
        assert_eq!(article["flags"], COMPONENTS_V2);
        assert_eq!(webhook_payload(&video(link)).0["flags"], COMPONENTS_V2);
        assert_eq!(
            crate::template::attach(&json!({ "YouTubePlayer": false }), &video(link)),
            None
        );
    }

    #[test]
    fn the_other_pictures_join_the_gallery() {
        let (payload, _) =
            webhook_payload(&json!({ "title": "Photos", "link": "https://bsky.app/p/1",
            "enclosure": "https://cdn.bsky.app/f/1",
            "images": ["https://cdn.bsky.app/f/2", "https://cdn.bsky.app/f/3"] }));
        let text = payload.to_string();
        let gallery = payload["components"][0]["components"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["type"] == 12)
            .unwrap_or_else(|| panic!("{text}"));
        let urls: Vec<&str> = gallery["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["media"]["url"].as_str().unwrap())
            .collect();
        assert_eq!(
            urls,
            [
                "https://cdn.bsky.app/f/1",
                "https://cdn.bsky.app/f/2",
                "https://cdn.bsky.app/f/3"
            ]
        );
    }

    #[test]
    fn album_pictures_and_payload() {
        let entry = json!({ "enclosure": "https://cdn.bsky.app/f/1",
            "images": ["https://cdn.bsky.app/f/2", "https://cdn.bsky.app/f/1", "javascript:x"] });
        assert_eq!(
            telegram_album(&entry),
            ["https://cdn.bsky.app/f/1", "https://cdn.bsky.app/f/2"]
        );
        // A Discord message: its image attachments, not its other files.
        let message = json!({ "enclosure": "https://cdn.discordapp.com/attachments/1/2/a.PNG?ex=1",
            "attachments": ["https://cdn.discordapp.com/attachments/1/2/a.PNG?ex=1",
                            "https://cdn.discordapp.com/attachments/1/3/notes.zip",
                            "https://cdn.discordapp.com/attachments/1/4/b.webp"] });
        assert_eq!(telegram_album(&message).len(), 2);
        // A profile picture is no photo; ten at most.
        let avatar = json!({ "enclosure": "https://avatars.githubusercontent.com/u/1?s=460",
            "images": (0..12).map(|i| format!("https://i.example/{i}.jpg")).collect::<Vec<_>>() });
        let album = telegram_album(&avatar);
        assert_eq!(album.len(), MAX_MEDIA);
        assert_eq!(album[0], "https://i.example/0.jpg");
        let base = json!({ "chat_id": "@c", "parse_mode": "HTML", "message_thread_id": 7 });
        let payload = telegram_album_payload(&base, &album[..2], "<b>T</b>");
        assert_eq!(
            payload,
            json!({ "chat_id": "@c", "message_thread_id": 7, "media": [
                { "type": "photo", "media": "https://i.example/0.jpg", "caption": "<b>T</b>", "parse_mode": "HTML" },
                { "type": "photo", "media": "https://i.example/1.jpg" }] })
        );
    }

    #[test]
    fn a_channel_template_writes_the_post_text() {
        let raw = json!({ "Template": {
            "Discord": "🎮 **{title}**\n{text}\n👤 {author}\n🔗 {link} · {site} · {categories}",
            "Telegram": "<b>{title}</b>\n{text}\n<a href=\"{link}\">More</a> · {author}" } });
        let entry = json!({ "title": "Patch *1.2*", "link": "https://www.game.example/p?a=1&b=2",
            "contentSnippet": "Fixes <crashes> & more.", "enclosure": "https://game.example/i.png",
            "isoDate": "2026-12-18T10:00:00.000Z", "categories": ["Patch notes", "PC"] });
        let entry = crate::template::attach(&raw, &entry).unwrap();
        let (payload, _) = webhook_payload(&entry);
        let parts = payload["components"][0]["components"].as_array().unwrap();
        assert_eq!(
            parts[0]["content"],
            "🎮 **Patch \\*1.2\\***\nFixes <crashes> & more.\n🔗 https://www.game.example/p?a=1&b=2 · game.example · Patch notes, PC"
        );
        // The image and the button stay; no author line of the usual layout.
        assert_eq!(parts[1]["type"], 12);
        assert_eq!(parts.last().unwrap()["type"], 1);
        assert_eq!(parts.len(), 3, "{payload}");
        assert_eq!(
            telegram_text(&entry).unwrap(),
            "<b>Patch *1.2*</b>\nFixes &lt;crashes&gt; &amp; more.\n<a href=\"https://www.game.example/p?a=1&amp;b=2\">More</a> ·"
        );
        // A template that gives nothing, or too much for Telegram: the usual layout.
        let empty = crate::template::attach(
            &json!({ "Template": { "Discord": "{author}", "Telegram": format!("{}{{title}}", "x".repeat(5000)) } }),
            &entry,
        )
        .unwrap();
        let (usual, _) = webhook_payload(&empty);
        assert!(
            usual["components"][0]["components"][0]["content"]
                .as_str()
                .unwrap()
                .starts_with("📰 **Patch")
        );
        assert!(
            telegram_text(&empty)
                .unwrap()
                .starts_with("<b>Patch *1.2*</b>")
        );
    }

    #[test]
    fn digests_list_entries_and_split_when_long() {
        let entries = [
            json!({ "title": "Patch *1.2* [beta]", "link": "https://example.com/a", "author": "Dev Team" }),
            json!({ "title": "<b>News</b> & more", "link": "https://www.site.example/n?a=1&b=2" }),
            json!({ "title": "No link" }),
        ];
        let refs: Vec<&Value> = entries.iter().collect();
        let discord = digest_discord(&refs, Heading::Quiet, &[]);
        assert_eq!(discord.len(), 1);
        assert_eq!(discord[0].1, [0, 1, 2]);
        assert_eq!(
            discord[0].0,
            "🌙 **Quiet hours: 3 new posts**\n\n• [Patch \\*1.2\\* (beta)](https://example.com/a) · example.com\n• [News & more](https://www.site.example/n?a=1&b=2) · site.example\n• No link"
        );
        let telegram = digest_telegram(&refs, Heading::Quiet, &[]);
        assert_eq!(
            telegram[0].0,
            "🌙 <b>Quiet hours: 3 new posts</b>\n\n• <a href=\"https://example.com/a\">Patch *1.2* [beta]</a> · example.com\n• <a href=\"https://www.site.example/n?a=1&amp;b=2\">News &amp; more</a> · site.example\n• No link"
        );
        // Of one feed: what they are all from is said once.
        let game = |title: &str| json!({ "title": title, "link": "https://store.example/1", "subject": "Half-Life *3*" });
        let games = [game("One"), game("Two")];
        let refs_of_games: Vec<&Value> = games.iter().collect();
        assert_eq!(
            digest_discord(&refs_of_games, Heading::Many, &[])[0].0,
            "🗂️ **2 new posts · Half-Life \\*3\\***\n\n• [One](https://store.example/1)\n• [Two](https://store.example/1)"
        );
        assert_eq!(
            digest_telegram(&refs, Heading::Many, &[])[0].0,
            "🗂️ <b>3 new posts</b>\n\n• <a href=\"https://example.com/a\">Patch *1.2* [beta]</a> · Dev Team\n• <a href=\"https://www.site.example/n?a=1&amp;b=2\">News &amp; more</a> · site.example\n• No link"
        );
        // Many entries: several messages, each within the limit, every entry once.
        let many: Vec<Value> = (0..120)
            .map(|i| json!({ "title": format!("Entry {i} {}", "x".repeat(60)), "link": format!("https://example.com/{i}") }))
            .collect();
        let refs: Vec<&Value> = many.iter().collect();
        for (messages, max) in [
            (digest_discord(&refs, Heading::Quiet, &[]), TOTAL_TEXT - 200),
            (
                digest_telegram(&refs, Heading::Quiet, &[]),
                TELEGRAM_TEXT_MAX,
            ),
        ] {
            assert!(messages.len() > 1);
            assert!(messages.iter().all(|(text, _)| len16(text) <= max));
            assert!(messages[0].0.contains("(1/"));
            let listed: Vec<usize> = messages.iter().flat_map(|(_, m)| m.clone()).collect();
            assert_eq!(listed, (0..120).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_digest_says_what_is_offered() {
        let entry = |title: &str, offer: Value| {
            json!({ "title": title, "offer": offer,
            "link": "https://shop.example/1" })
        };
        let until = "2026-12-28T14:00:00.000Z";
        let lines = |entries: &[Value], telegram: bool| {
            let refs: Vec<&Value> = entries.iter().collect();
            let digest = match telegram {
                true => digest_telegram(&refs, Heading::Day, &[]),
                false => digest_discord(&refs, Heading::Day, &[]),
            };
            let lines = digest[0].0.lines().skip(2);
            lines
                .map(|line| line.split_once(" · ").unwrap().1.to_string())
                .collect::<Vec<_>>()
        };
        let offers = [
            entry(
                "Memoria",
                json!({ "status": "Free now", "until": until, "price": "$19.99" }),
            ),
            entry(
                "Mystery Game",
                json!({ "status": "Upcoming", "starts": until }),
            ),
            // What the title says is not said again.
            entry(
                "Factorio −20%: 28 €",
                json!({ "status": "Sale −20%", "until": until }),
            ),
            entry(
                "Portal −90%: 1 €",
                json!({ "status": "Sale −90%", "until": null }),
            ),
            entry(
                "Verbatim SSD",
                json!({ "status": "Sale −9%", "until": null, "now": "120,89€", "price": "132,99€" }),
            ),
            entry(
                "Concert",
                json!({ "status": "When", "starts": until, "until": null, "day": true }),
            ),
            entry(
                "Coaches",
                json!({ "status": "Out now", "now": "14 €", "deck": "Verified" }),
            ),
        ];
        assert_eq!(
            lines(&offers, false),
            [
                "shop.example · Free now · until <t:1798466400:f>",
                "shop.example · from <t:1798466400:f>",
                "shop.example · until <t:1798466400:f>",
                "shop.example",
                "shop.example · Sale −9% · 120,89€",
                "shop.example · <t:1798466400:D>",
                "shop.example · Out now · 14 €",
            ]
        );
        assert_eq!(
            lines(&offers[..1], true),
            [
                "shop.example · Free now · until <tg-time unix=\"1798466400\" format=\"Dt\">2026-12-28 14:00 UTC</tg-time>"
            ]
        );
    }

    #[test]
    fn discord_text_becomes_telegram_html() {
        let markdown = "**Patch 1.2**\nFixed a \\*crash\\* in [the menu](https://example.com/m?a=1&b=2) & `x<y`.\n\n> Quoted **line**\n> second\n\n```\nfn main() { 1 < 2 }\n```\nhttps://example.com/raw_link";
        let blocks = rich_to_telegram(markdown);
        assert_eq!(
            blocks,
            [
                "<b>Patch 1.2</b>\nFixed a *crash* in <a href=\"https://example.com/m?a=1&amp;b=2\">the menu</a> &amp; <code>x&lt;y</code>.",
                "<blockquote>Quoted <b>line</b>\nsecond</blockquote>",
                "<pre>fn main() { 1 &lt; 2 }</pre>",
                "https://example.com/raw_link",
            ]
        );
    }

    #[test]
    fn long_posts_are_cut_between_blocks() {
        let blocks: Vec<String> = (0..5).map(|i| format!("{i}{}", "a".repeat(30))).collect();
        let chunks = telegram_chunks(
            "<b>T</b>",
            &blocks,
            "<a href=\"https://x\">Open article</a>",
            80,
        );
        assert!(chunks.iter().all(|c| len16(c) <= 80), "{chunks:?}");
        assert!(chunks[0].starts_with("<b>T</b>\n\n0aaa"));
        assert!(chunks.last().unwrap().ends_with("Open article</a>"));
        let joined = chunks.join("\n\n");
        for i in 0..5 {
            assert_eq!(joined.matches(&format!("{i}aaa")).count(), 1);
        }
        // A block longer than a message goes as plain text, cut at lines.
        let big = vec![format!("<b>{}</b>\n{}", "b".repeat(50), "c".repeat(50))];
        let chunks = telegram_chunks("H", &big, "", 60);
        assert_eq!(chunks, [format!("H\n\n{}", "b".repeat(50)), "c".repeat(50)]);
        // Only a text longer than the usual message shows makes a long post.
        let body = format!("Body **bold** {}", "word ".repeat(30));
        let entry = json!({ "title": "T", "link": "https://example.com/1",
                            "contentSnippet": "Body bold", "contentText": body });
        let messages = telegram_long(&entry).unwrap();
        assert_eq!(messages.len(), 1);
        assert!(messages[0].contains("Body <b>bold</b>"));
        assert!(messages[0].ends_with("<a href=\"https://example.com/1\">Open article</a>"));
        assert!(telegram_long(&json!({ "title": "T", "contentSnippet": "x" })).is_none());
        // The snippet already holds the text: one usual message (with its photo).
        let same =
            json!({ "title": "T", "contentSnippet": body.replace("**", ""), "contentText": body });
        assert!(telegram_long(&same).is_none());
        assert!(telegram_long(&json!({ "title": "T", "contentText": "Body **bold**" })).is_none());
    }

    #[test]
    fn a_digest_of_many_sites_says_where_each_entry_is_from() {
        let entry =
            |link: &str, author: &str| json!({ "title": "T", "link": link, "author": author });
        for (entry, from) in [
            (
                entry("https://www.phoronix.com/news/1", "Michael Larabel"),
                "phoronix.com",
            ),
            (entry("https://youtu.be/x", ""), "youtu.be"),
            (entry("https://www.youtube.com/watch?v=x", "NASA"), "NASA"),
            (
                entry("https://mastodon.social/@Arch/1", "Arch Linux"),
                "Arch Linux",
            ),
            (entry("https://x.com/a/status/1", ""), "x.com"),
            (entry("", "Somebody"), "Somebody"),
        ] {
            assert_eq!(digest_from(&entry), from, "{entry}");
        }
        let mut game = entry("https://store.steampowered.com/news/app/1", "Valve");
        game["subject"] = json!("Steam Deck");
        assert_eq!(digest_from(&game), "Steam Deck");

        // The name above several of one feed.
        let hacker = |link: &str, id: u32| {
            json!({ "title": "T", "link": link, "author": "pg",
                "contentText": format!("Text\n[Comments (3)](https://news.ycombinator.com/item?id={id})") })
        };
        let links = [
            hacker("https://a.example/1", 1),
            hacker("https://b.example/2", 2),
        ];
        let plain = [
            entry("https://a.example/1", "A"),
            entry("https://b.example/2", "B"),
        ];
        let same = [
            entry("https://a.example/1", "A"),
            entry("https://a.example/2", "B"),
        ];
        for (entries, name) in [
            (&links, "news.ycombinator.com"),
            (&plain, "planet.example"),
            (&same, "a.example"),
        ] {
            let entries: Vec<&Value> = entries.iter().collect();
            assert_eq!(
                digest_group(&entries, "https://planet.example/atom.xml"),
                name
            );
        }
        let entries: Vec<&Value> = plain.iter().chain(&same).collect();
        let groups = [(2, "https://planet.example/atom.xml".to_string())];
        let text = "**planet.example**\n• [T](https://a.example/1)\n• [T](https://b.example/2)\n\n\
                    • [T](https://a.example/1) · a.example\n• [T](https://a.example/2) · a.example";
        let digest = digest_discord(&entries, Heading::Day, &groups);
        assert_eq!(digest[0].0, format!("🗂️ **4 new posts**\n\n{text}"));
    }

    #[test]
    fn warnings_of_many_districts_are_one_line() {
        let warning = |place: &str, until: &str| {
            json!({ "title": "🟡 Moderate icing warning", "author": "SHMU", "link": format!("https://meteoalarm.org/#{}", place.len()),
                "contentText": format!("We expect icing.\n\n**What to do:**\nBe careful.\n**Where:** {place}"),
                "offer": { "status": "In force", "starts": "2026-12-27T05:00:00.000Z", "until": until } })
        };
        let day = "2026-12-27T21:00:00.000Z";
        let mut all = vec![
            warning("Bytča", day),
            warning("Senica \\*", "2026-12-29T05:00:00.000Z"),
            warning("Čadca", day),
            warning("Bytča", day),
        ];
        all.push(
            json!({ "title": "News", "link": "https://meteoalarm.org/news", "author": "SHMU" }),
        );
        let refs: Vec<&Value> = all.iter().collect();
        let digest = digest_discord(&refs, Heading::Many, &[]);
        assert_eq!(digest.len(), 1);
        assert_eq!(digest[0].1, [0, 2, 3, 1, 4]);
        assert_eq!(
            digest[0].0,
            "🗂️ **5 new posts · SHMU**\n\n\
             • [🟡 Moderate icing warning](https://meteoalarm.org/#6) · Bytča, Čadca · <t:1798347600:f> – <t:1798405200:t>\n\
             • [🟡 Moderate icing warning](https://meteoalarm.org/#9) · Senica \\* · <t:1798347600:f> – <t:1798520400:f>\n\
             • [News](https://meteoalarm.org/news)"
        );
        let telegram = &digest_telegram(&refs[..1], Heading::Day, &[])[0].0;
        assert!(
            telegram.ends_with(
                "</a> · Bytča · <tg-time unix=\"1798347600\" format=\"Dt\">2026-12-27 05:00 UTC</tg-time> – \
                 <tg-time unix=\"1798405200\" format=\"t\">21:00 UTC</tg-time>"
            ),
            "{telegram}"
        );
        // Many places: as many as fit in a line, and how many more there are.
        let many: Vec<Value> = (0..120)
            .map(|n| warning(&format!("District {n}"), day))
            .collect();
        let refs: Vec<&Value> = many.iter().collect();
        let digest = digest_discord(&refs, Heading::Many, &[]);
        assert_eq!(digest[0].1.len(), 120, "each counts as sent");
        assert!(
            digest[0].0.contains("District 1, District 2,"),
            "{}",
            digest[0].0
        );
        let left = 120 - digest[0].0.matches("District").count();
        assert!(
            left > 0 && digest[0].0.contains(&format!(" (+{left}) · <t:")),
            "{left}"
        );
    }

    #[test]
    fn digest_links_survive_brackets_and_very_long_ones_are_left_out() {
        let wiki =
            json!({ "title": "Foo", "link": "https://en.wikipedia.org/wiki/Foo_(bar)?a=1&b=2" });
        assert_eq!(
            digest_line_discord(&wiki, &digest_who(&wiki)),
            "• [Foo](https://en.wikipedia.org/wiki/Foo_%28bar%29?a=1&b=2) · en.wikipedia.org"
        );
        assert_eq!(
            digest_line_telegram(&wiki, &digest_who(&wiki)),
            "• <a href=\"https://en.wikipedia.org/wiki/Foo_(bar)?a=1&amp;b=2\">Foo</a> · en.wikipedia.org"
        );
        let long =
            json!({ "title": "T", "link": format!("https://a.example/{}", "x".repeat(5000)) });
        assert_eq!(
            digest_line_discord(&long, &digest_who(&long)),
            "• T · a.example"
        );
        assert_eq!(
            digest_line_telegram(&long, &digest_who(&long)),
            "• T · a.example"
        );
        let many = format!("https://a.example/?{}", "&".repeat(900));
        let many = json!({ "title": "T", "link": many });
        assert_eq!(
            digest_line_telegram(&many, &digest_who(&many)),
            "• T · a.example"
        );
        let host = json!({ "title": "T", "link": format!("https://{}/", "a&".repeat(2000)) });
        assert_eq!(
            digest_line_telegram(&host, &escape_html(&digest_who(&host))),
            format!("• T · {}", "a&amp;".repeat(30))
        );
        // `[{title}]({link})` in a template keeps its link too.
        let mut entry = wiki.clone();
        entry[crate::template::FIELD] = json!({ "Discord": "[{title}]({link})" });
        let (payload, _) = webhook_payload(&entry);
        assert!(
            payload
                .to_string()
                .contains("[Foo](https://en.wikipedia.org/wiki/Foo_%28bar%29?a=1&b=2)"),
            "{payload}"
        );
    }

    #[test]
    fn a_line_too_long_for_a_message_is_cut_between_characters_and_in_order() {
        // 80 units: "&amp;" counts 5, so a cut at a fixed place fell inside it.
        let line = "x&".repeat(60);
        let block = format!("first\n{}\nlast", escape_html(&line));
        let chunks = telegram_chunks("H", &[block], "", 80);
        assert!(chunks.iter().all(|c| len16(c) <= 80), "{chunks:?}");
        let shown: String = chunks.iter().map(|c| shown_text(c)).collect();
        assert_eq!(shown.replace('\n', ""), format!("Hfirst{line}last"));
        for chunk in &chunks {
            let cut = chunk.replace("&amp;", "");
            assert!(!cut.contains('&') && !cut.contains(';'), "{chunk}");
        }
    }

    #[test]
    fn post_text_markdown_becomes_telegram_html() {
        for (markdown, html) in [
            (
                "**[Patch 1.2](https://a.example/p)**",
                "<b><a href=\"https://a.example/p\">Patch 1.2</a></b>",
            ),
            (
                "[**Patch** 1.2](https://a.example/p)",
                "<a href=\"https://a.example/p\"><b>Patch</b> 1.2</a>",
            ),
            ("~~10 €~~ **5 €**", "<s>10 €</s> <b>5 €</b>"),
            (
                "The killer is ||Bob & **Ann**||.",
                "The killer is <tg-spoiler>Bob &amp; <b>Ann</b></tg-spoiler>.",
            ),
            (
                r"**2 \* 3 = 6** \*x\* C\*\*\*p",
                "<b>2 * 3 = 6</b> *x* C***p",
            ),
            ("`a ** b` and `c`", "<code>a ** b</code> and <code>c</code>"),
            // Nothing to close, nothing inside: the characters themselves.
            ("a ** b || c ~~ `d", "a ** b || c ~~ `d"),
            ("**** [x](ftp://a) [y]", "**** [x](ftp://a) [y]"),
            (r"C:\dir \< 1", r"C:\dir &lt; 1"),
            ("żółć **ość** 😀", "żółć <b>ość</b> 😀"),
        ] {
            assert_eq!(rich_inline(markdown), html, "{markdown}");
        }
    }

    #[test]
    fn shown_text_leaves_out_tags_and_turns_entities_back() {
        assert_eq!(
            shown_text("<b>a&amp;b</b> <a href=\"https://x?a=1&amp;b=2\">l</a>"),
            "a&b l"
        );
        assert_eq!(
            shown_text("<pre>x &lt; 2 &gt; &quot;</pre>😀"),
            "x < 2 > \"😀"
        );
        // A one-line Bluesky post: the title is the text, the snippet empty.
        let post = json!({ "title": "Night and day illustrations I did",
                           "contentText": "Night and day illustrations I did for [@bsky.app](https://bsky.app/profile/x) earlier this year!" });
        assert!(telegram_long(&post).is_none());
    }

    #[test]
    fn telegram_escaping() {
        let text = telegram_text(
            &json!({ "title": "<b>&", "link": "https://a/?x=1&y=2", "contentSnippet": "body" }),
        )
        .unwrap();
        assert!(text.starts_with("<b>&lt;b&gt;&amp;</b>"));
        assert!(text.contains("href=\"https://a/?x=1&amp;y=2\""));
    }

    #[test]
    fn avatar_is_a_thumbnail_next_to_the_text() {
        let entry = json!({ "title": "fix", "link": "https://g/c/1", "contentSnippet": "body",
                            "enclosure": "https://avatars.githubusercontent.com/u/1?s=460" });
        let (payload, _) = webhook_payload(&entry);
        let parts = payload["components"][0]["components"].as_array().unwrap();
        assert_eq!(parts[0]["type"], 9);
        assert_eq!(parts[0]["components"].as_array().unwrap().len(), 2);
        assert_eq!(parts[0]["accessory"]["type"], 11);
        assert!(
            parts.iter().all(|p| p["type"] != 12),
            "no big gallery image"
        );
        assert!(telegram_photo(&entry).is_none());
    }

    #[test]
    fn steam_pics_entries_are_compact_like_steamdb_posts() {
        let entry = json!({ "title": "Counter-Strike 2: new branch 1.42.0.0",
            "link": "https://steamdb.info/app/730/depots/?branch=1.42.0.0",
            "steamPics": { "name": "Counter-Strike 2", "appid": 730, "change": 41339549,
                "changeLink": "https://steamdb.info/app/730/history/?changeid=41339549",
                "kind": "Branch added", "branch": "1.42.0.0", "buildid": "26798866",
                "buildLink": "https://steamdb.info/patchnotes/26798866/",
                "description": "Game version 1.42.0.0 (20-Nov-2026)",
                "thumbnail": "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/730/library_600x900.jpg",
                "icon": "https://shared.fastly.steamstatic.com/community_assets/images/apps/730/i.jpg" } });
        let (payload, label) = webhook_payload(&entry);
        // A classic embed: its thumbnail keeps the portrait shape.
        assert!(payload.get("flags").is_none() && payload.get("components").is_none());
        let embed = &payload["embeds"][0];
        assert_eq!(embed["title"], "Counter-Strike 2");
        assert_eq!(embed["author"]["name"], "Branch added");
        assert_eq!(
            embed["author"]["icon_url"],
            "https://shared.fastly.steamstatic.com/community_assets/images/apps/730/i.jpg"
        );
        assert_eq!(
            embed["url"],
            "https://steamdb.info/app/730/history/?changeid=41339549"
        );
        assert_eq!(embed["color"], 0x57F287);
        assert!(
            embed["thumbnail"]["url"]
                .as_str()
                .unwrap()
                .ends_with("library_600x900.jpg")
        );
        assert_eq!(
            embed["description"],
            "Changelist 41339549\n\
             Changed: **Depots (Added 1.42.0.0, [build 26798866](https://steamdb.info/patchnotes/26798866/))**"
        );
        assert_eq!(label, "Counter-Strike 2: new branch 1.42.0.0");
        // Removed branch: red, no build link.
        let mut removed = entry.clone();
        removed["steamPics"]["kind"] = json!("Branch removed");
        let (payload, _) = webhook_payload(&removed);
        assert_eq!(payload["embeds"][0]["color"], 0xED4245);
        assert!(
            payload
                .to_string()
                .contains("Changed: **Depots (Removed 1.42.0.0)**")
        );
        // A bare changelist: yellow, no "Changed" line.
        let mut bare = entry.clone();
        // What else changed, line by line (`SteamPics.Details`).
        let mut told = entry.clone();
        told["steamPics"]["details"] =
            json!([["Systems", "Windows → Windows, macOS"], ["Name", "A*B*"]]);
        let (payload, _) = webhook_payload(&told);
        let text = payload["embeds"][0]["description"].as_str().unwrap();
        assert!(
            text.ends_with(
                "/26798866/))**\nSystems: **Windows → Windows, macOS**\nName: **A\\*B\\***"
            ),
            "{text}"
        );
        told["steamPics"]["kind"] = json!("Changelist");
        told["steamPics"]["keys"] = json!("oslist, name");
        let (payload, _) = webhook_payload(&told);
        assert_eq!(
            payload["embeds"][0]["description"],
            "Changelist 41339549\nSystems: **Windows → Windows, macOS**\nName: **A\\*B\\***"
        );
        bare["steamPics"]["kind"] = json!("Changelist");
        let (payload_bare, _) = webhook_payload(&bare);
        assert_eq!(payload_bare["embeds"][0]["color"], 0xFEE75C);
        assert_eq!(
            payload_bare["embeds"][0]["description"],
            "Changelist 41339549"
        );
        // A ping line goes into `content` above the embed.
        let mention = crate::ping::Mention {
            line: "<@&1>".into(),
            allowed: json!({ "roles": ["1"] }),
        };
        let pinged = with_mention(payload, Some(&mention), true);
        assert_eq!(pinged["content"], "<@&1>");
        // Merged with an announcement: the normal Components V2 layout.
        let mut merged = entry;
        merged["merged"] = json!({ "title": "x", "link": "https://steamdb.info/patchnotes/1/" });
        let (payload, _) = webhook_payload(&merged);
        assert_eq!(payload["flags"], COMPONENTS_V2);
    }

    #[test]
    fn meta_line_names_the_site_when_there_is_no_author() {
        let entry = json!({ "title": "CS2 update", "link": "https://steamdb.info/patchnotes/1/", "isoDate": "2026-11-19T12:58:18.000Z",
                            "enclosure": "https://steamdb.info/patchnotes/1.png" });
        let (payload, _) = webhook_payload(&entry);
        let text = payload.to_string();
        assert!(
            text.contains("🌐 steamdb.info • 🕒 <t:1795093098:f>"),
            "{text}"
        );
        assert!(!text.contains("Anonymous"));
    }

    #[test]
    fn a_post_says_which_game_or_repository_it_is_about() {
        let entry = |author: &str, subject: Option<&str>| {
            json!({ "title": "Update 2.11.0", "author": author, "subject": subject,
                "link": "https://store.steampowered.com/news/app/1808500/view/1",
                "isoDate": "2026-11-19T12:58:18.000Z" })
        };
        let game = entry("", Some("ARC *Raiders*"));
        let discord = |entry: &Value| webhook_payload(entry).0.to_string();
        let text = discord(&game);
        assert!(
            text.contains(r"👾 ARC \\*Raiders\\* • 🕒 <t:1795093098:f>"),
            "{text}"
        );
        assert!(!text.contains("🌐"));
        assert!(discord(&entry("", None)).contains("🌐 store.steampowered.com • 🕒"));
        assert!(
            telegram_text(&game)
                .unwrap()
                .contains("ARC *Raiders* · <tg-time")
        );
        assert_eq!(digest_who(&game), "ARC *Raiders*");
        let mut commit = entry("Ann", Some("yhymid/XFeeder"));
        commit["link"] = json!("https://github.com/yhymid/XFeeder/commit/1");
        assert!(discord(&commit).contains("👤 Ann • 📦 yhymid/XFeeder • 🕒"));
        assert!(
            telegram_text(&commit)
                .unwrap()
                .contains("Ann · yhymid/XFeeder · ")
        );
        // The branch, when the feed is of one.
        commit["branch"] = json!("Beta");
        assert!(discord(&commit).contains("👤 Ann • 📦 yhymid/XFeeder · Beta • 🕒"));
        assert!(
            telegram_text(&commit)
                .unwrap()
                .contains("Ann · yhymid/XFeeder · Beta · ")
        );
        let (list, _) = &digest_discord(&[&commit, &commit], Heading::Many, &[])[0];
        assert!(
            list.starts_with("🗂️ **2 new commits · yhymid/XFeeder · Beta**\n\n• [Update 2.11.0]"),
            "{list}"
        );
    }

    /// Maintenance (`service_status.rs`) and warnings (`alarms.rs`).
    /// An evening from eight to ten says its day once.
    #[test]
    fn an_end_on_the_same_day_is_an_hour() {
        let event = |starts: &str, until: &str, day: bool| {
            json!({ "title": "Legia - Lech", "offer": { "status": "When", "starts": starts,
                    "until": until, "day": day } })
        };
        let evening = event(
            "2027-02-12T11:00:00.000Z",
            "2027-02-12T13:30:00.000Z",
            false,
        );
        assert_eq!(
            offer_line(&evening, false).unwrap(),
            "🗓️ **When** · <t:1802430000:f> (<t:1802430000:R>) – <t:1802439000:t>"
        );
        assert!(
            offer_line(&evening, true)
                .unwrap()
                .ends_with(r#" – <tg-time unix="1802439000" format="t">13:30 UTC</tg-time>"#)
        );
        let end = crate::text::parse_date_str("2027-02-12T13:30:00.000Z").unwrap();
        let end = end.with_timezone(&chrono::Local).format(" – %H:%M");
        let said = offer_in(&evening, To::Words, false).unwrap();
        assert!(said.ends_with(&end.to_string()), "{said}");
        // While it goes on, its end is what comes next.
        let begun = event(
            "2001-09-09T01:00:00.000Z",
            "2001-09-09T02:30:00.000Z",
            false,
        );
        let line = offer_line(&begun, false).unwrap();
        assert!(
            line.ends_with(" – <t:1000002600:t> (<t:1000002600:R>)"),
            "{line}"
        );
        // Another day, and days without hours.
        let two = event(
            "2027-02-12T11:00:00.000Z",
            "2027-02-14T11:00:00.000Z",
            false,
        );
        assert!(
            offer_line(&two, false)
                .unwrap()
                .ends_with(" – <t:1802602800:f>")
        );
        let days = event("2027-02-12T12:00:00.000Z", "2027-02-14T12:00:00.000Z", true);
        assert!(
            offer_line(&days, false)
                .unwrap()
                .ends_with(" – <t:1802606400:D>")
        );
    }

    #[test]
    fn from_when_until_when() {
        let entry = |status: &str, until: Value| {
            json!({ "title": "🟡 Gęsta mgła – 1. stopień", "link": "https://a.example/1",
                    "offer": { "status": status, "starts": "2026-12-25T21:00:00.000Z", "until": until } })
        };
        // (Now is 2001: it begins later, and that is what the line counts to.)
        let (starts, until) = ("<t:1798232400:f> (<t:1798232400:R>)", "<t:1798272000:f>");
        let end = json!("2026-12-26T08:00:00.000Z");
        let warning = entry("In force", end.clone());
        assert_eq!(
            offer_line(&warning, false).unwrap(),
            format!("⚠️ **In force** · from {starts} until {until}")
        );
        let mut begun = warning.clone();
        begun["offer"]["starts"] = json!("2001-09-08T00:00:00.000Z");
        assert_eq!(
            offer_line(&begun, false).unwrap(),
            "⚠️ **In force** · from <t:999907200:f> until <t:1798272000:f> (<t:1798272000:R>)"
        );
        crate::words::in_polish(|| {
            assert_eq!(
                offer_line(&warning, false).unwrap(),
                format!("⚠️ **Obowiązuje** · od {starts} do {until}")
            );
            assert_eq!(
                offer_line(&entry("Maintenance", end), false).unwrap(),
                format!("🔧 **Prace serwisowe** · od {starts} do {until}")
            );
            // Until further notice.
            assert_eq!(
                offer_line(&entry("In force", Value::Null), false).unwrap(),
                format!("⚠️ **Obowiązuje** · od {starts}")
            );
        });
        // Its light is its sign.
        assert_eq!(
            news("**🟡 Gęsta mgła – 1. stopień**".into(), &Value::Null),
            "**🟡 Gęsta mgła – 1. stopień**"
        );
    }

    /// The steps of a game in Steam's store (`steam_new`).
    #[test]
    fn coming_and_released_games() {
        let line = |offer: Value, telegram: bool| {
            offer_line(&json!({ "title": "X", "offer": offer }), telegram).unwrap()
        };
        let soon = |starts: &str, when: Value| json!({ "status": "Coming soon", "starts": starts, "when": when });
        assert_eq!(
            line(soon("", json!("Q1 2027")), false),
            "📅 **Coming soon** · Q1 2027"
        );
        assert_eq!(line(soon("", Value::Null), false), "📅 **Coming soon**");
        // Midnight in Seattle: only the day is known.
        assert_eq!(
            line(soon("2027-01-15T08:00:00.000Z", Value::Null), false),
            "📅 **Coming soon** · <t:1800000000:D> (<t:1800000000:R>)"
        );
        assert_eq!(
            line(soon("2027-01-15T08:00:00.000Z", Value::Null), true),
            r#"📅 <b>Coming soon</b> · <tg-time unix="1800000000" format="D">2027-01-15</tg-time>"#
        );
        let mut dated = soon("2027-02-12T18:00:00.000Z", Value::Null);
        dated["status"] = json!("New release date");
        dated["now"] = json!("259,00 zł");
        assert_eq!(
            line(dated, false),
            "📅 **New release date** · <t:1802455200:f> (<t:1802455200:R>) · 259,00 zł"
        );
        let out = json!({ "status": "Out now", "starts": "2026-12-16T14:59:00.000Z",
                          "now": "49,47 zł (−29%)", "price": "69,69 zł", "deck": "Verified" });
        assert_eq!(
            line(out.clone(), false),
            "🚀 **Out now** · 49,47 zł (−29%) ~~69,69 zł~~ · Steam Deck: Verified"
        );
        assert_eq!(
            line(out, true),
            "🚀 <b>Out now</b> · 49,47 zł (−29%) <s>69,69 zł</s> · Steam Deck: Verified"
        );
    }

    #[test]
    fn free_game_offer_line() {
        let entry = json!({ "title": "Bread and Fred", "link": "https://store.epicgames.com/en-US/p/bread",
            "contentSnippet": "Fun.", "contentText": "Fun.",
            "offer": { "status": "Free now", "until": "2026-12-03T16:00:00.000Z", "price": "PLN 63.00" } });
        let (payload, _) = webhook_payload(&entry);
        let text = payload.to_string();
        assert!(
            text.contains(
                "🎁 **Free now** · until <t:1796313600:f> (<t:1796313600:R>) · ~~PLN 63.00~~"
            ),
            "{text}"
        );
        assert!(text.contains(r#""label":"Claim""#), "{text}");
        let tg = telegram_text(&entry).unwrap();
        assert!(
            tg.contains(r#"🎁 <b>Free now</b> · until <tg-time unix="1796313600" format="Dt">2026-12-03 16:00 UTC</tg-time> · <s>PLN 63.00</s>"#),
            "{tg}"
        );
        let upcoming = json!({ "title": "X", "link": "https://a.example/x",
            "offer": { "status": "Upcoming", "starts": "2026-12-03T16:00:00.000Z", "until": "2026-12-10T16:00:00.000Z" } });
        let text = webhook_payload(&upcoming).0.to_string();
        assert!(
            text.contains("⏳ **Upcoming** · from <t:1796313600:f>"),
            "{text}"
        );
        // It was over before the post could go out.
        let late = json!({ "title": "X", "link": "https://a.example/x", "offer":
            { "status": "Free now", "until": "2001-09-01T16:00:00.000Z", "price": "PLN 63.00" } });
        let post = webhook_payload(&late).0.to_string();
        let said = "⌛ **Ended** · <t:999360000:f> (<t:999360000:R>) · ~~PLN 63.00~~";
        assert!(
            post.contains(said) && post.contains(r#""label":"Open""#),
            "{post}"
        );
        assert_eq!(
            offer_said(&late, false, true).unwrap(),
            "Ended · <t:999360000:f>"
        );
        // Not claimable before it starts.
        assert!(
            !text.contains(r#""label":"Claim""#) && text.contains(r#""label":"Open""#),
            "{text}"
        );
        // A free weekend: played for free until it ends, never claimed.
        let weekend = json!({ "title": "X", "link": "https://store.steampowered.com/app/1/X/",
            "offer": { "status": "Free weekend", "starts": "2001-09-03T16:00:00.000Z", "until": "2026-12-07T18:00:00.000Z" } });
        let text = webhook_payload(&weekend).0.to_string();
        assert!(
            text.contains("🎁 **Free weekend** · until <t:1796666400:f> (<t:1796666400:R>)"),
            "{text}"
        );
        assert!(
            !text.contains(r#""label":"Claim""#) && text.contains(r#""label":"Open""#),
            "{text}"
        );
        // Deals are shared days before they begin. (The page of one, 26 December 2026.)
        let mut deal = json!({ "title": "X", "link": "https://a.example/x", "offer":
            { "status": "On sale now", "starts": "2027-01-11T07:00:00.000Z",
              "until": "2027-01-16T19:00:00.000Z", "now": "1,29€" } });
        let post = webhook_payload(&deal).0.to_string();
        let said = "🏷️ **Sale** · from <t:1799650800:f> (<t:1799650800:R>) \
                    until <t:1800126000:f> · 1,29€";
        assert!(post.contains(said), "{post}");
        assert_eq!(
            offer_said(&deal, false, true).unwrap(),
            "Sale · from <t:1799650800:f> until <t:1800126000:f> · 1,29€"
        );
        // In plain words, by the clock of the machine.
        let clock = |at: i64| {
            let at = chrono::DateTime::from_timestamp(at, 0).unwrap();
            crate::text::by_the_clock(at, &chrono::Local)
        };
        let (starts, until) = (clock(1_799_650_800), clock(1_800_126_000));
        assert_eq!(
            offer_words(&deal).unwrap(),
            format!("🏷️ Sale · from {starts} until {until} · 1,29€")
        );
        let day = json!({ "offer": { "status": "When", "starts": "2027-01-15T12:00:00.000Z", "day": true } });
        assert_eq!(offer_words(&day).unwrap(), "🗓️ When · 2027-01-15");
        deal["offer"]["starts"] = json!("2001-09-08T07:00:00.000Z");
        let post = webhook_payload(&deal).0.to_string();
        let said = "🏷️ **On sale now** · until <t:1800126000:f> (<t:1800126000:R>) · 1,29€";
        assert!(post.contains(said), "{post}");
        // A discount: still to be paid for.
        let sale = json!({ "title": "X −35%: 161,85 zł", "link": "https://store.steampowered.com/app/1/X/",
            "offer": { "status": "Sale −35%", "until": "2026-12-07T18:00:00.000Z", "price": "249,00 zł" } });
        let text = webhook_payload(&sale).0.to_string();
        assert!(
            text.contains(
                "🏷️ **Sale −35%** · until <t:1796666400:f> (<t:1796666400:R>) · ~~249,00 zł~~"
            ),
            "{text}"
        );
        assert!(
            !text.contains(r#""label":"Claim""#) && text.contains(r#""label":"Open""#),
            "{text}"
        );
        let plain = json!({ "title": "X", "link": "https://a.example/x" });
        let text = webhook_payload(&plain).0.to_string();
        assert!(
            !text.contains("🎁") && text.contains(r#""label":"Open""#),
            "{text}"
        );
    }
}

#[cfg(test)]
mod pacing_tests {
    use super::*;

    #[test]
    fn how_long_a_429_asks_to_wait() {
        let answer = |headers: &[(&str, &str)], body: &str| http::Response {
            status: 429,
            body: body.into(),
            ..answer(headers)
        };
        let wait = |headers: &[(&str, &str)], body: &str| discord_wait(&answer(headers, body), 0);
        // The webhook's own limit, in seconds, whatever the body counts in.
        let limit = [("x-ratelimit-reset-after", "0.93"), ("retry-after", "1")];
        assert_eq!(wait(&limit, r#"{"retry_after":930}"#), (930, false));
        let minute = [("x-ratelimit-reset-after", "41.5")];
        assert_eq!(wait(&minute, "{}"), (41_500, false));
        // Without it nobody knows whether these are seconds.
        assert_eq!(wait(&[], r#"{"retry_after":0.3}"#), (500, false));
        assert_eq!(wait(&[], r#"{"retry_after":2100}"#), (15_000, false));
        // A full channel, longer than one post waits.
        let shared = [
            ("x-ratelimit-scope", "shared"),
            ("x-ratelimit-reset-after", "2"),
            ("retry-after", "600"),
        ];
        assert_eq!(wait(&shared, r#"{"retry_after":599.5}"#), (599_500, false));
        assert_eq!(wait(&shared, r#"{"retry_after":600000}"#), (600_000, false));
        // Discord's firewall: everything from this address, for an hour.
        let firewall = [("retry-after", "3600"), ("server", "cloudflare")];
        assert_eq!(wait(&firewall, "error code: 1015"), (3_600_000, true));
        assert_eq!(wait(&[], ""), (500, false));
        assert_eq!(discord_wait(&answer(&[], ""), 2), (2_000, false));
    }

    #[test]
    fn a_full_channel_takes_a_post_every_two_seconds() {
        let start = tokio::time::Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let mut pace = Pace::new(start);
        // Nobody has said anything: posts go as they come.
        for _ in 0..100 {
            assert_eq!(pace.turn(start, false), start);
        }
        // Refused, the next place is free in 300 ms: one post takes it, the
        // others that wait get a place each, two seconds apart.
        assert!(pace.full(start, Duration::from_millis(300)));
        assert_eq!(pace.turn(start, false), after(300));
        assert_eq!(pace.turn(start, false), after(2_300));
        // An edit is no new post, and a second refusal is no news.
        assert_eq!(pace.turn(start, true), start);
        assert!(!pace.full(after(100), Duration::from_millis(200)));
        assert_eq!(pace.turn(after(100), false), after(4_300));
        // 20 s later there is room for some at once, a minute after the last
        // post for 30 again, and then one every two seconds without a refusal.
        let later = after(24_300);
        let at_once = (0..100)
            .take_while(|_| pace.turn(later, false) == later)
            .count();
        assert_eq!(at_once, 10);
        let whole = after(200_000);
        let turns: Vec<_> = (0..33).map(|_| pace.turn(whole, false)).collect();
        assert!(turns[..30].iter().all(|at| *at == whole));
        assert_eq!(turns[30] - whole, CHANNEL_EVERY);
        assert_eq!(turns[32] - whole, CHANNEL_EVERY * 3);
        // The webhook's own limit counts as well.
        pace.next = after(400_000);
        assert_eq!(pace.turn(after(399_000), false), after(400_000));
    }

    #[test]
    fn what_a_full_channel_answers() {
        let says = |headers: &[(&str, &str)], body: &str| {
            channel_full(&http::Response {
                status: 429,
                body: body.into(),
                ..answer(headers)
            })
        };
        let ms = |ms: u64| Some(Duration::from_millis(ms));
        let shared = [
            ("x-ratelimit-scope", "shared"),
            ("x-ratelimit-remaining", "3"),
            ("x-ratelimit-reset-after", "1"),
            ("retry-after", "2"),
        ];
        assert_eq!(says(&shared, r#"{"retry_after":1.082}"#), ms(1_082));
        // Milliseconds in the body, or no body at all: the header has seconds.
        assert_eq!(says(&shared, r#"{"retry_after":1082}"#), ms(2_000));
        assert_eq!(says(&shared, ""), ms(2_000));
        assert_eq!(says(&shared[..1], ""), ms(1_000));
        // The webhook's own limit, and a wait nobody takes for one post.
        assert_eq!(says(&[("x-ratelimit-scope", "user")], ""), None);
        assert_eq!(
            says(
                &[("x-ratelimit-scope", "shared"), ("retry-after", "900")],
                ""
            ),
            None
        );
    }

    /// More refusals than a limit of the webhook's own is given.
    #[tokio::test]
    async fn a_post_a_full_channel_refuses_is_not_given_up() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let refused = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let count = refused.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let _ = socket.read(&mut vec![0u8; 65_536]).await;
                let (status, body) = if count.load(std::sync::atomic::Ordering::Relaxed) < 6 {
                    count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    ("429 Too Many Requests", r#"{"retry_after":0.01}"#)
                } else {
                    ("200 OK", r#"{"id":"1"}"#)
                };
                let reply = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nx-ratelimit-scope: shared\r\nx-ratelimit-remaining: 4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let url = url::Url::parse(&format!("http://{addr}/api/webhooks/77/full")).unwrap();
        with_pace(url.path(), |pace, _| pace.every = Duration::from_millis(5));
        let answer = webhook_call(
            &url,
            &json!({ "content": "x" }),
            false,
            "t",
            &CancellationToken::new(),
        )
        .await;
        assert!(answer.is_ok_and(|r| r.status == 200));
        assert_eq!(refused.load(std::sync::atomic::Ordering::Relaxed), 6);
    }

    #[tokio::test]
    async fn discord_is_left_alone_for_as_long_as_it_asks() {
        let url = |url: &str| url::Url::parse(url).unwrap();
        let one = url("https://left.example/api/webhooks/1/a");
        let two = url("https://left.example/api/webhooks/2/b");
        let other = url("https://other.example/api/webhooks/3/c");
        let free = |url: &url::Url| may_call(url).is_ok();
        assert!(free(&one) && free(&two));
        leave_alone(one.path(), 90_000);
        assert!(!free(&one) && free(&two));
        let Err(SendError::Later(why)) = may_call(&one) else {
            panic!("not now");
        };
        assert_eq!(why, "Discord takes nothing for another 2 min");
        leave_alone("left.example", 40);
        assert!(!free(&two) && free(&other));
        tokio::time::sleep(Duration::from_millis(60)).await;
        assert!(free(&two) && !free(&one));
    }

    fn answer(headers: &[(&str, &str)]) -> http::Response {
        http::Response {
            status: 200,
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).to_string(), json!(v)))
                .collect(),
            body: String::new(),
            redirect: None,
        }
    }

    #[test]
    fn posts_on_their_way_have_their_places() {
        let start = tokio::time::Instant::now();
        let after = |ms: u64| start + Duration::from_millis(ms);
        let says = |left: &str, reset: &str| {
            answer(&[
                ("x-ratelimit-limit", "5"),
                ("x-ratelimit-remaining", left),
                ("x-ratelimit-reset-after", reset),
            ])
        };
        let mut window = Pace::new(start).window;
        let answered = |window: &mut Window, ms: u64, left: &str, reset: &str| {
            window.on_the_way -= 1;
            window.told(after(ms), &says(left, reset));
        };
        // Six channels post at once: the sixth waits, before any answer.
        for _ in 0..5 {
            assert_eq!(window.take(start), Ok(()));
        }
        assert_eq!(window.take(start), Err(after(2_000)));
        // Four are left, says the first answer, and all four are on their way.
        answered(&mut window, 250, "4", "1.8");
        assert_eq!(window.take(after(250)), Err(after(2_050)));
        for (ms, left) in [(260, "3"), (270, "2"), (280, "0")] {
            answered(&mut window, ms, left, "1.77");
        }
        assert_eq!(window.take(after(300)), Err(after(2_050)));
        // The next window: one post is still on its way.
        let free = (0..9).take_while(|_| window.take(after(2_100)).is_ok());
        assert_eq!(free.count(), 4);
        // Its answer is of the new window, and so is its reset.
        answered(&mut window, 2_200, "4", "1.95");
        assert_eq!(window.take(after(2_200)), Err(after(4_150)));
        // Another limit than Discord's.
        let mut window = Pace::new(start).window;
        assert!(window.take(start).is_ok());
        answered(&mut window, 100, "1", "30");
        assert!(window.take(after(5_000)).is_ok());
        assert_eq!(window.take(after(5_000)), Err(after(30_100)));
        // A server that says nothing of a limit.
        window.on_the_way = 0;
        window.told(after(6_000), &answer(&[]));
        assert!((0..50).all(|_| window.take(after(6_000)).is_ok()));
    }

    #[test]
    fn the_gap_follows_the_rate_limit_headers() {
        let left = answer(&[
            ("x-ratelimit-remaining", "4"),
            ("x-ratelimit-reset-after", "2"),
        ]);
        assert_eq!(pace_after(&left), Duration::ZERO);
        let empty = answer(&[
            ("x-ratelimit-remaining", "0"),
            ("x-ratelimit-reset-after", "1.25"),
        ]);
        assert_eq!(pace_after(&empty), Duration::from_millis(1250));
        // No headers: the old fixed gap; a silly reset is capped at a minute.
        assert_eq!(pace_after(&answer(&[])), FIXED_GAP);
        let long = answer(&[
            ("x-ratelimit-remaining", "0"),
            ("x-ratelimit-reset-after", "900"),
        ]);
        assert_eq!(pace_after(&long), Duration::from_secs(60));
    }

    /// A local webhook that answers each call with the given headers.
    async fn webhook(answers: Vec<(&'static str, &'static str)>) -> url::Url {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move {
            for (remaining, reset) in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0u8; 65_536];
                let _ = socket.read(&mut request).await;
                let body = r#"{"id":"1"}"#;
                let reply = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nX-RateLimit-Remaining: {remaining}\r\nX-RateLimit-Reset-After: {reset}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        url::Url::parse(&format!("http://{addr}/api/webhooks/1/token")).unwrap()
    }

    /// A local server that reads each request, then writes `reply` (nothing
    /// when empty) and closes. Counts the requests.
    async fn abrupt(
        reply: &'static str,
    ) -> (url::Url, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let seen = count.clone();
        tokio::spawn(async move {
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = vec![0u8; 65_536];
                let _ = socket.read(&mut request).await;
                seen.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        let url = format!("http://{addr}/api/webhooks/{}/token", addr.port());
        (url::Url::parse(&url).unwrap(), count)
    }

    #[tokio::test]
    async fn a_post_without_an_answer_is_told_from_one_that_never_left() {
        let cancel = CancellationToken::new();
        let payload = json!({ "content": "x" });
        let call = |url: url::Url, edit: bool| {
            let (payload, cancel) = (&payload, &cancel);
            async move { webhook_call(&url, payload, edit, "t", cancel).await }
        };
        let calls = |count: &std::sync::atomic::AtomicUsize| {
            count.load(std::sync::atomic::Ordering::Relaxed)
        };
        // The connection ends, or the gateway stops waiting: maybe posted.
        for reply in [
            "",
            "HTTP/1.1 504 Gateway Timeout\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        ] {
            let (url, count) = abrupt(reply).await;
            let result = call(url.clone(), false).await;
            assert!(
                matches!(result, Err(SendError::Unconfirmed(_))),
                "{result:?}"
            );
            assert_eq!(calls(&count), 1);
            // An edit is asked once more; it may still have been made.
            let result = call(url, true).await;
            let unsure = matches!(result, Err(SendError::Unconfirmed(_)));
            assert!(unsure, "{result:?}");
            assert_eq!(calls(&count), 3);
        }
        // Accepted, but the answer broke off: posted.
        let (url, _) =
            abrupt("HTTP/1.1 200 OK\r\nContent-Length: 500\r\nConnection: close\r\n\r\n{\"id\":")
                .await;
        assert_eq!(call(url, false).await.unwrap().body, "");
        // Refused by the server, or never connected: not posted.
        let (url, _) =
            abrupt("HTTP/1.1 500 Oops\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").await;
        assert!(matches!(call(url, false).await, Err(SendError::Failed(_))));
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let closed = url::Url::parse(&format!("http://127.0.0.1:{port}/x")).unwrap();
        assert!(matches!(
            call(closed, false).await,
            Err(SendError::Failed(_))
        ));
    }

    /// A local webhook that gives these answers (status, body) in turn and
    /// keeps the payloads it was sent.
    async fn answering(
        replies: Vec<(u16, &'static str)>,
    ) -> (String, std::sync::Arc<std::sync::Mutex<Vec<Value>>>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let kept = seen.clone();
        tokio::spawn(async move {
            for (status, body) in replies {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let payload = loop {
                    let mut part = [0u8; 16_384];
                    let n = socket.read(&mut part).await.unwrap();
                    request.extend_from_slice(&part[..n]);
                    if let Some(at) = request.windows(4).position(|w| w == b"\r\n\r\n")
                        && let Ok(payload) = serde_json::from_slice::<Value>(&request[at + 4..])
                    {
                        break payload;
                    }
                };
                kept.lock().unwrap().push(payload);
                let _ = socket
                    .write_all(
                        format!(
                            "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nx-ratelimit-remaining: 4\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                            body.len()
                        )
                        .as_bytes(),
                    )
                    .await;
            }
        });
        (
            format!("http://{addr}/api/webhooks/{}/token", addr.port()),
            seen,
        )
    }

    #[tokio::test]
    async fn a_refused_post_goes_out_as_its_text() {
        let cancel = CancellationToken::new();
        let entry = json!({
            "title": "Release 1.2", "link": "https://a.example/1", "contentText": "First line.\nSecond line.",
            "enclosure": "https://a.example/p.png", "isoDate": "2026-12-22T10:00:00.000Z",
        });
        let (url, seen) = answering(vec![
            (400, r#"{"components":["0"]}"#),
            (200, r#"{"id":"7","channel_id":"8"}"#),
        ])
        .await;
        let sent = send_webhook(&url, None, &entry, &Manner::default(), &cancel)
            .await
            .unwrap();
        assert_eq!(sent.unwrap().id, "7");
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0]["components"][0]["components"][2]["type"], 12);
        let plain = seen[1]["components"][0]["components"].as_array().unwrap();
        assert!(plain.iter().all(|c| c["type"] == 10), "{plain:?}");
        assert_eq!(plain[0]["content"], "📰 **Release 1.2**");
        assert_eq!(plain[1]["content"], "First line.\nSecond line.");
        assert_eq!(
            plain.last().unwrap()["content"],
            "[Open](https://a.example/1)"
        );
        assert_eq!(seen[1]["flags"], seen[0]["flags"]);
        assert_eq!(seen[1]["allowed_mentions"], json!({ "parse": [] }));
        // Refused again: not posted, and not asked a third time.
        let (url, seen) = answering(vec![(413, "{}"), (400, "{}"), (200, "{}")]).await;
        let result = send_webhook(&url, None, &entry, &Manner::default(), &cancel).await;
        assert!(matches!(result, Err(SendError::Refused(_))), "{result:?}");
        assert_eq!(seen.lock().unwrap().len(), 2);
        // A dead thread is not a refused message.
        let (url, seen) = answering(vec![(400, r#"{"code":50083}"#), (200, "{}")]).await;
        let result = send_webhook(&url, None, &entry, &Manner::default(), &cancel).await;
        assert!(
            matches!(result, Err(SendError::Unreachable(_))),
            "{result:?}"
        );
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    /// A message stays of the kind it was sent as.
    #[tokio::test]
    async fn a_video_is_edited_in_the_layout_it_was_sent_in() {
        let cancel = CancellationToken::new();
        let link = "https://www.youtube.com/watch?v=Z7BLIwA17jM";
        let video = json!({ "title": "A", "link": link });
        let player = crate::template::attach(&json!({ "YouTubePlayer": true }), &video).unwrap();
        let why = r#"{"code":50035}"#;
        let ok = r#"{"id":"7","channel_id":"8"}"#;
        for (entry, kinds) in [
            (&player, ["content", "components"]),
            (&video, ["components", "content"]),
        ] {
            let (url, seen) = answering(vec![(400, why), (200, ok)]).await;
            edit_webhook(&url, None, "7", entry, None, &cancel)
                .await
                .unwrap();
            let seen = std::mem::take(&mut *seen.lock().unwrap());
            for (payload, kind) in seen.iter().zip(kinds) {
                let fields: Vec<&String> = payload.as_object().unwrap().keys().collect();
                assert_eq!(fields, [kind, "allowed_mentions"]);
            }
            assert_eq!(seen.len(), 2);
        }
        // An article has one layout.
        let (url, seen) = answering(vec![(400, why), (200, ok)]).await;
        let article = json!({ "title": "A", "link": "https://a.example/1" });
        let result = edit_webhook(&url, None, "7", &article, None, &cancel).await;
        assert!(matches!(result, Err(SendError::Refused(_))), "{result:?}");
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_post_refused_for_its_sender_keeps_all_but_that() {
        let cancel = CancellationToken::new();
        let entry = json!({ "title": "A", "link": "https://a.example/1", "contentText": "Text." });
        let channel = json!({ "Username": "A name nobody may have", "Silent": true });
        let manner = Manner {
            silent: true,
            sender: crate::sender::of(&channel, std::iter::once(&entry)),
            ..Default::default()
        };
        let why = r#"{"username":["Username cannot contain \"nobody\""]}"#;
        let (url, seen) = answering(vec![
            (400, why),
            (200, r#"{"id":"7"}"#),
            (200, r#"{"id":"8"}"#),
        ])
        .await;
        for _ in 0..2 {
            let sent = send_webhook(&url, None, &entry, &manner, &cancel).await;
            assert!(sent.unwrap().is_some());
        }
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        // Refused once, sent again as it was but for the name; the second
        // post does not try the name any more.
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0]["username"], "A name nobody may have");
        for later in &seen[1..] {
            assert!(later.get("username").is_none());
            assert_eq!(later["components"], seen[0]["components"]);
            assert_eq!(later["flags"], seen[0]["flags"]);
        }
    }

    /// A message as Discord returned it on 22.12.2026, by loading state and
    /// width of each picture.
    fn stored(pictures: &[(u64, u64)]) -> Value {
        let media = |i: usize, (state, width): (u64, u64)| json!({ "media": { "url": format!("https://a.example/{i}.png"), "loading_state": state, "width": width } });
        json!({ "id": "7", "components": [{ "type": 17, "components": [
            { "type": 10, "content": "x" },
            { "type": 12, "items": pictures.iter().enumerate().map(|(i, p)| media(i, *p)).collect::<Vec<_>>() },
        ] }] })
    }

    #[test]
    fn pictures_discord_could_not_load_are_found_and_taken_out() {
        assert_eq!(broken_pictures(&stored(&[(2, 640), (2, 1)])), Some(vec![]));
        // Not loaded, and "loaded" with a size of nothing.
        assert_eq!(
            broken_pictures(&stored(&[(3, 0), (2, 640), (2, 0)])),
            Some(vec![0, 2])
        );
        assert_eq!(broken_pictures(&stored(&[(3, 0), (1, 0)])), None);
        assert_eq!(broken_pictures(&json!({ "id": "7" })), None);
        let sent = json!([
            { "type": 10, "content": "<@&1>" },
            { "type": 17, "components": [
                { "type": 9, "components": [{ "type": 10, "content": "A" }, { "type": 10, "content": "B" }],
                  "accessory": { "type": 11, "media": { "url": "https://a.example/0" } } },
                { "type": 12, "items": [{ "media": { "url": "https://a.example/1" } }, { "media": { "url": "https://a.example/2" } }] },
                { "type": 1, "components": [{ "type": 2, "url": "https://a.example" }] },
            ] },
        ]);
        let sent = sent.as_array().unwrap();
        assert_eq!(
            pictures(sent)
                .iter()
                .map(|m| m["url"].as_str().unwrap())
                .collect::<Vec<_>>(),
            [
                "https://a.example/0",
                "https://a.example/1",
                "https://a.example/2"
            ]
        );
        let without = |broken: &[usize]| {
            let mut at = 0;
            json!(without_pictures(sent, &mut || {
                at += 1;
                broken.contains(&(at - 1))
            }))
        };
        assert_eq!(without(&[]), json!(sent));
        let left = without(&[0, 2]);
        let inner = &left[1]["components"];
        assert_eq!(inner[0], json!({ "type": 10, "content": "A" }));
        assert_eq!(inner[1], json!({ "type": 10, "content": "B" }));
        assert_eq!(inner[2]["items"].as_array().unwrap().len(), 1);
        assert_eq!(inner[2]["items"][0]["media"]["url"], "https://a.example/1");
        let left = without(&[1, 2]);
        assert_eq!(
            left[1]["components"].as_array().unwrap().len(),
            2,
            "no empty gallery"
        );
    }

    #[tokio::test]
    async fn a_video_plays_or_is_its_still_again() {
        let cancel = CancellationToken::new();
        let (video, still) = ("https://a.example/1.mp4", "https://a.example/1.jpg");
        let entry = json!({ "title": "T", "link": "https://a.example/1", "contentText": "Text.",
            "enclosure": still, "video": format!("{video}#t=0.1"), "images": ["https://a.example/2.jpg"] });
        let answer =
            |states: &[(u64, u64)]| &*Box::leak(stored(states).to_string().into_boxed_str());
        let shown = |message: &Value| -> Vec<String> {
            let gallery = message["components"][0]["components"].as_array().unwrap();
            let gallery = gallery.iter().find(|c| c["type"] == 12);
            let items = gallery
                .and_then(|c| c["items"].as_array())
                .into_iter()
                .flatten();
            items
                .map(|i| i["media"]["url"].as_str().unwrap().to_string())
                .collect()
        };
        let run = async |answers: Vec<(u16, &'static str)>| {
            let (url, seen) = answering(answers).await;
            send_webhook(&url, None, &entry, &Manner::default(), &cancel)
                .await
                .unwrap();
            settle_pictures().await;
            let seen = std::mem::take(&mut *seen.lock().unwrap());
            seen.iter().map(shown).collect::<Vec<_>>()
        };
        let other = "https://a.example/2.jpg";
        let good = (2, 640);
        // It plays.
        assert_eq!(
            run(vec![(200, answer(&[good, good]))]).await,
            [[video, other]]
        );
        // Its site does not let Discord have it.
        assert_eq!(
            run(vec![
                (200, answer(&[(3, 0), good])),
                (200, answer(&[good, good]))
            ])
            .await,
            [[video, other], [still, other]]
        );
        // Nor the still.
        assert_eq!(
            run(vec![
                (200, answer(&[(3, 0), good])),
                (200, answer(&[(3, 0), good])),
                (200, answer(&[good])),
            ])
            .await,
            [vec![video, other], vec![still, other], vec![other]]
        );
        // The other picture as well: one edit for both.
        assert_eq!(
            run(vec![
                (200, answer(&[(3, 0), (3, 0)])),
                (200, answer(&[good]))
            ])
            .await,
            [vec![video, other], vec![still]]
        );
        crate::video::set(&json!({ "Settings": { "PostVideos": false } }));
        let off = run(vec![(200, answer(&[good, good]))]).await;
        crate::video::set(&Value::Null);
        assert_eq!(off, [[still, other]]);
    }

    #[tokio::test]
    async fn a_broken_picture_leaves_the_post() {
        let cancel = CancellationToken::new();
        let entry = json!({ "title": "T", "link": "https://a.example/1", "contentText": "Text.", "enclosure": "https://a.example/0.png" });
        let answer = |state: u64, width: u64| {
            let text = stored(&[(state, width)]).to_string();
            &*Box::leak(text.into_boxed_str())
        };
        // Known at once: one edit, no look.
        let (url, seen) = answering(vec![(200, answer(3, 0)), (200, "{}")]).await;
        send_webhook(&url, None, &entry, &Manner::default(), &cancel)
            .await
            .unwrap();
        settle_pictures().await;
        let seen = std::mem::take(&mut *seen.lock().unwrap());
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[0]["components"][0]["components"][2]["type"], 12);
        let after = seen[1]["components"][0]["components"].as_array().unwrap();
        assert!(after.iter().all(|c| c["type"] != 12), "{after:?}");
        assert_eq!(
            after.len(),
            seen[0]["components"][0]["components"]
                .as_array()
                .unwrap()
                .len()
                - 1
        );
        assert_eq!(seen[1]["allowed_mentions"], json!({ "parse": [] }));
        // Shown, or nothing known about it: left alone.
        for body in [answer(2, 640), r#"{"id":"7"}"#] {
            let (url, seen) = answering(vec![(200, body), (200, "{}")]).await;
            send_webhook(&url, None, &entry, &Manner::default(), &cancel)
                .await
                .unwrap();
            settle_pictures().await;
            assert_eq!(seen.lock().unwrap().len(), 1);
        }
        // Switched off.
        set_drop_broken(&json!({ "Settings": { "DropBrokenImages": false } }));
        let (url, seen) = answering(vec![(200, answer(3, 0)), (200, "{}")]).await;
        send_webhook(&url, None, &entry, &Manner::default(), &cancel)
            .await
            .unwrap();
        settle_pictures().await;
        set_drop_broken(&Value::Null);
        assert_eq!(seen.lock().unwrap().len(), 1);
    }

    #[test]
    fn authors_are_shown_as_names() {
        for (raw, shown) in [
            ("jeff@jeffgeerling.com (Jeff Geerling)", "Jeff Geerling"),
            ("prasowe@ithardware.pl Marcin Jeżewski", "Marcin Jeżewski"),
            ("Jane Doe <jane@site.example>", "Jane Doe"),
            ("Jane Doe (jane@site.example)", "Jane Doe"),
            (
                "\n                    Kyle Orland\n                ",
                "Kyle Orland",
            ),
            ("Piotr Bazydlo (@chudyPB)", "Piotr Bazydlo (@chudyPB)"),
            ("Ann, Bob", "Ann, Bob"),
            (
                "Adam Harvey &#38; Walter Pearce",
                "Adam Harvey & Walter Pearce",
            ),
            ("jane.doe@site.example", "jane.doe"),
            ("redakcja@site.example", ""),
            // uv, ruff and torch at PyPI.
            ("hey@site.example", ""),
            ("packages@site.example", ""),
            // Bevy's site, WordPress as it was installed.
            ("Unknown", ""),
            ("administrator administrator", ""),
            ("Admiral Unknown", "Admiral Unknown"),
            ("@user@mastodon.example", "@user@mastodon.example"),
            // Several `<dc:creator>`, and those of a paper in Nature.
            ("Patrick Day,Allie Funk", "Patrick Day, Allie Funk"),
            ("A B,C D,E F,G H", "A B, C D, E F, G H"),
            ("A B,C D,E F,G H,I J", "A B, C D, E F +2"),
            ("Room 1,000", "Room 1,000"),
            ("a@b", "a@b"),
            ("", ""),
        ] {
            assert_eq!(author_name(&json!(raw)), shown, "{raw:?}");
        }
        assert_eq!(author_name(&Value::Null), "");
        // An office has no name: the site stands there.
        let entry = |author: &str| json!({ "title": "T", "link": "https://www.site.example/1", "author": author });
        let meta = |author: &str| preview_payload(&entry(author)).to_string();
        assert!(meta("rss@site.example").contains("🌐 site.example"));
        assert!(meta("x@site.example (Jane)").contains("👤 Jane\""));
        assert!(
            telegram_text(&entry("x@site.example (Jane)"))
                .unwrap()
                .contains("Jane")
        );
    }

    #[test]
    fn a_title_that_was_escaped_twice() {
        let shown = |title: &str| post_title(&json!(title));
        assert_eq!(
            shown("September in Servo: &lt;progress>, and more!"),
            shown("September in Servo: <progress>, and more!")
        );
        assert_eq!(shown("Q&A; or: B&W"), "Q&A; or: B&W");
    }

    #[test]
    fn a_plain_text_does_not_end_with_its_title() {
        let entry = |snippet: &str| json!({ "title": "Czy AI coś przed nami ukrywa?", "contentSnippet": snippet });
        let polish = "Nie powiem nic odkrywczego…\nArtykuł Czy AI coś przed nami ukrywa? pochodzi z serwisu Sekurak.";
        assert_eq!(with_summary(&entry(polish)), "Nie powiem nic odkrywczego…");
        // Cut in the middle of the title.
        let cut = "Nie powiem nic odkrywczego.\nArtykuł Czy AI coś przed nami…";
        assert_eq!(with_summary(&entry(cut)), "Nie powiem nic odkrywczego.");
        let again = "Nie powiem nic odkrywczego.\nCzy AI coś przed nami ukrywa?";
        assert_eq!(with_summary(&entry(again)), "Nie powiem nic odkrywczego.");
        for kept in [
            "Czy AI coś przed nami ukrywa?",
            "Pierwszy wiersz.\nDrugi wiersz, który mówi coś więcej.",
            "Pierwszy wiersz.\nArtykuł…",
            "Pierwszy wiersz.\nPytanie brzmi: czy AI…",
            "Pierwszy wiersz.\n• Raport: Czy AI coś przed nami ukrywa?",
        ] {
            assert_eq!(with_summary(&entry(kept)), kept);
        }
        // A short title is a name.
        let bevy = json!({ "title": "Bevy 0.5", "contentSnippet": "Out now.\nWhy Bevy 0.5 is quite a bit bigger…" });
        assert!(with_summary(&bevy).contains("bigger"));
        // So is one a sentence leads to.
        let fest = json!({ "title": "Steam Auto-Battler RPG Fest", "contentSnippet": "Hello!\nJoin us now through November 23rd for Steam Auto-Battler RPG Fest!" });
        assert!(with_summary(&fest).contains("Join us"));
    }

    #[test]
    fn a_text_that_said_nothing_is_left_out() {
        // Hacker News' own feed on a question: the text led to the post.
        let ask = json!({ "title": "Ask HN: Best book?", "contentSnippet": "Comments", "contentText": "" });
        assert_eq!(with_summary(&ask), "");
        assert_eq!(post_body(&ask), "");
        // A source without the longer text shows what it has.
        let short = json!({ "title": "T", "contentSnippet": "Comments" });
        assert_eq!(post_body(&short), "Comments");
        let page = "https://news.ycombinator.com/item?id=51013474";
        let said = format!("Comments URL: {page}\nPoints: 205\n# Comments: 125");
        let link = json!({ "title": "T", "link": "https://a.example/1",
            "contentSnippet": format!("Article URL: https://a.example/1\n{said}") });
        assert_eq!(with_summary(&link), format!("▲ 205 · 💬 125 {page}"));
        let question =
            json!({ "title": "T", "link": page, "contentSnippet": format!("How?\n\n{said}") });
        assert_eq!(with_summary(&question), "▲ 205 · 💬 125\nHow?");
    }

    #[test]
    fn addresses_discord_refuses_are_not_sent() {
        let takes = |url: &str, max| discord_url(&json!(url), max);
        // As the API answered on 22.12.2026.
        for good in [
            "https://localhost/a.png",
            "http://93.184.216.34/a.png",
            "https://[2606:2800:220:1::1]/a.png",
            "https://example.com:8443/a.png",
            "https://example.com./a.png",
            "https://żółw.pl/zażółć [1]|a.png".replace(' ', "").as_str(),
            "https://example.xn--p1ai/a",
            "https://a--b.example.com/a?b=\"c\"#d",
            "https://a.bc/",
            "HTTPS://EXAMPLE.COM/a.png",
        ] {
            assert_eq!(takes(good, 512).as_deref(), Some(good));
        }
        // Slipped in a feed; a browser opens them.
        for slip in [
            "https:/example.com/a.png",
            "https:example.com/a.png",
            "https:///example.com/a.png",
            "https:\\\\example.com/a.png",
            "\0https://example.com/a.png",
        ] {
            assert_eq!(
                takes(slip, 512).as_deref(),
                Some("https://example.com/a.png"),
                "{slip}"
            );
        }
        for bad in [
            "http://intranet/a.png",
            "https://my_host.example.com/a.png",
            "https://name-.tumblr.com/a.png",
            "https://-name.example.com/a.png",
            "https://a..b.com/a.png",
            "https://a.b/c.png",
            "https://example.com:0/a.png",
            "ftp://example.com/a.png",
            "/a.png",
        ] {
            assert_eq!(takes(bad, 512), None, "{bad}");
        }
        assert_eq!(
            takes("https:/example.com/a,https://example.com/b", 512).as_deref(),
            Some("https://example.com/a,https://example.com/b")
        );
        assert_eq!(
            takes(" https://example.com/a b.png\n", 512).as_deref(),
            Some("https://example.com/a%20b.png")
        );
        let long = |n: usize| format!("https://example.com/{}", "y".repeat(n - 20));
        assert!(takes(&long(512), MAX_BUTTON_URL).is_some());
        assert!(takes(&long(513), MAX_BUTTON_URL).is_none());
        for (from, to) in [
            (
                "https://a.example/1.png?x=1#center",
                "https://a.example/1.png?x=1",
            ),
            ("https://a.example/1.mp4#t=0.001", "https://a.example/1.mp4"),
            ("https://a.example/1.png#", "https://a.example/1.png"),
            ("https://a.example/%23.png", "https://a.example/%23.png"),
        ] {
            assert_eq!(media_url(&json!(from)).as_deref(), Some(to));
        }
        assert!(takes(&long(2048), MAX_MEDIA_URL).is_some());
        assert!(takes(&long(2049), MAX_MEDIA_URL).is_none());
    }

    /// Hacker News' own feed, also with the article of `FullText`.
    #[test]
    fn the_link_to_the_comments_is_a_button() {
        let page = "https://news.ycombinator.com/item?id=51055600";
        let entry = |text: &str, short: &str| {
            json!({ "title": "Bash is the only tool", "link": "https://a.example/bash",
                "contentText": text.replace("LINE", &format!("[Comments]({page})")),
                "contentSnippet": short })
        };
        let shown = |entry: &Value| {
            let (payload, _) = webhook_payload(entry);
            let all = payload["components"][0]["components"].as_array().unwrap();
            let texts = all.iter().filter_map(|c| c["content"].as_str());
            let texts: Vec<String> = texts.map(str::to_string).collect();
            let row = all.iter().find(|c| c["type"] == 1).unwrap();
            let buttons = row["components"].as_array().unwrap().iter();
            let buttons = buttons.map(|b| (b["label"].clone(), b["url"].clone()));
            (texts, buttons.collect::<Vec<_>>())
        };
        let both = vec![
            (json!("Open"), json!("https://a.example/bash")),
            (json!("Comments"), json!(page)),
        ];
        let (texts, buttons) = shown(&entry("LINE", "Comments"));
        assert_eq!(texts[0], "📰 **Bash is the only tool**");
        assert!(!texts.concat().contains("Comments"), "{texts:?}");
        assert_eq!(buttons, both);
        let whole = entry(
            "LINE\nMost agents have four tools.",
            "Comments\nMost agents have four tools.",
        );
        let (texts, buttons) = shown(&whole);
        assert_eq!(texts[1], "Most agents have four tools.");
        assert_eq!(buttons, both);
        assert_eq!(
            telegram_text(&whole).unwrap(),
            format!(
                "<b>Bash is the only tool</b>\n\nMost agents have four tools.\n\n<a href=\"https://a.example/bash\">Open article</a> · <a href=\"{page}\">Comments</a>"
            )
        );
        // A question there: its page is what the post leads to.
        let mut question = entry("LINE", "Comments");
        question["link"] = json!(page);
        let (texts, buttons) = shown(&question);
        assert!(!texts.concat().contains("Comments"), "{texts:?}");
        assert_eq!(buttons, [(json!("Open"), json!(page))]);
        assert_eq!(
            telegram_text(&question).unwrap(),
            format!("<b>Bash is the only tool</b>\n\n<a href=\"{page}\">Open article</a>")
        );
    }

    #[test]
    fn a_link_too_long_for_a_button_is_in_the_text() {
        let link = format!("https://news.example/rss/{}", "C".repeat(900));
        let entry = json!({ "title": "News", "link": link, "contentText": "Text. ".repeat(900), "enclosure": "https://my_cdn.example.com/a.png" });
        let (payload, _) = webhook_payload(&entry);
        let c = payload["components"][0]["components"].as_array().unwrap();
        assert!(
            c.iter().all(|c| c["type"] == 10),
            "no button, no picture: {c:?}"
        );
        assert_eq!(
            c.last().unwrap()["content"],
            json!(format!("[Open]({link})"))
        );
        // Beyond what the text has room for, there is no link.
        let entry = json!({ "title": "News", "link": format!("{link}{}", "C".repeat(3000)) });
        let (payload, _) = webhook_payload(&entry);
        assert!(!payload.to_string().contains("Open"));
    }

    #[test]
    fn a_message_fits_into_discords_ten_kilobytes() {
        let bytes = |payload: &Value| message_bytes(payload["components"].as_array().unwrap());
        // The largest texts the API took (22.12.2026) are 10,240 bytes here,
        // give or take what the margin covers.
        let text = |n: usize| json!({ "components": [{ "type": 17, "components": [{ "type": 10, "content": "更".repeat(n) }] }] });
        assert!((10_140..10_240).contains(&bytes(&text(3380))));
        let entry = |text: &str, pictures: usize, address: usize| {
            let picture = |i: usize| format!("https://cdn.example/{i}/{}", "p".repeat(address));
            json!({
                "title": "新しい記事 ".repeat(8), "link": "https://a.example/1", "contentText": text,
                "enclosure": picture(0), "images": (1..pictures).map(picture).collect::<Vec<_>>(),
            })
        };
        let japanese = "これは日本語の長い文章です。\n".repeat(400);
        for (pictures, address) in [(1, 60), (10, 200), (10, 900), (10, 1900)] {
            let (mut payload, _) = webhook_payload(&entry(&japanese, pictures, address));
            let c = payload["components"][0]["components"]
                .as_array_mut()
                .unwrap();
            c[1]["content"] = json!("更".repeat(3500));
            fit(c);
            assert!(
                message_bytes(c) + 100 <= TOTAL_BYTES,
                "{pictures} {address}"
            );
            assert!(c[1]["content"].as_str().unwrap().ends_with('…'));
            assert_eq!(c[2]["type"], 12);
            assert_eq!(c.last().unwrap()["type"], 1, "the button stays");
        }
        // Pictures alone can be too much: some go, the text stays.
        let (payload, _) = webhook_payload(&entry("Short.", 10, 1900));
        let c = payload["components"][0]["components"].as_array().unwrap();
        assert_eq!(c[1]["content"], "Short.");
        assert_eq!(c[2]["items"].as_array().unwrap().len(), 2);
        // An ordinary post is not touched.
        let (payload, _) = webhook_payload(&entry(&"Plain text. ".repeat(100), 4, 100));
        let c = payload["components"][0]["components"].as_array().unwrap();
        let before = c.clone();
        let mut after = c.clone();
        fit(&mut after);
        assert_eq!(before, after);
        assert_eq!(cut_bytes("żółw żółw", 100), "żółw żółw");
        assert_eq!(
            cut_bytes(&"更 ".repeat(100), 40),
            "更 更 更 更 更 更 更 更…"
        );
    }

    #[tokio::test]
    async fn an_empty_bucket_delays_the_next_call_and_a_full_one_does_not() {
        let cancel = CancellationToken::new();
        let payload = json!({ "content": "x" });
        let url = webhook(vec![("4", "2"), ("0", "0.4"), ("3", "2")]).await;
        let started = std::time::Instant::now();
        webhook_call(&url, &payload, false, "a", &cancel)
            .await
            .unwrap();
        webhook_call(&url, &payload, false, "b", &cancel)
            .await
            .unwrap();
        // Requests were left after the first call: no wait before the second.
        assert!(
            started.elapsed() < Duration::from_millis(300),
            "{:?}",
            started.elapsed()
        );
        let second = std::time::Instant::now();
        webhook_call(&url, &payload, false, "c", &cancel)
            .await
            .unwrap();
        // The second answer emptied the bucket for 0.4 s.
        assert!(
            second.elapsed() >= Duration::from_millis(390),
            "{:?}",
            second.elapsed()
        );
    }
}

#[cfg(test)]
mod webhook_url_tests {
    use super::webhook_url;

    #[test]
    fn send_and_edit_urls() {
        let hook = "https://discord.com/api/webhooks/1/tok?wait=false&x=1";
        let send = webhook_url(hook, Some("55"), None).unwrap();
        assert_eq!(
            send.as_str(),
            "https://discord.com/api/webhooks/1/tok?x=1&with_components=true&wait=true&thread_id=55"
        );
        let edit = webhook_url(hook, None, Some("99")).unwrap();
        assert_eq!(
            edit.as_str(),
            "https://discord.com/api/webhooks/1/tok/messages/99?x=1&with_components=true"
        );
        assert!(webhook_url(hook, None, Some("../x")).is_err());
    }

    #[test]
    fn merged_steam_post_has_build_line_and_two_buttons() {
        let announcement = serde_json::json!({
            "title": "Counter-Strike 2 Update",
            "link": "https://store.steampowered.com/news/app/730/view/1",
            "contentSnippet": "[ MAPS ]",
            "enclosure": "https://steamdb.info/patchnotes/2.png",
        });
        let merged = crate::steam_merge::combine(
            &announcement,
            &serde_json::json!({
                "title": "Counter-Strike 2 update for 20 November 2026",
                "link": "https://steamdb.info/patchnotes/2/?utm_source=rss",
            }),
        );
        let (payload, _) = super::webhook_payload(&merged);
        let text = payload.to_string();
        assert!(text.contains("🛠️ Counter-Strike 2 update for 20 November 2026"));
        let rows: Vec<&serde_json::Value> = payload["components"][0]["components"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["type"] == 1)
            .collect();
        assert_eq!(rows.len(), 1);
        let buttons = rows[0]["components"].as_array().unwrap();
        assert_eq!(buttons.len(), 2);
        assert_eq!(buttons[1]["url"], "https://steamdb.info/patchnotes/2/");
    }
}

/// Telegram sends against a local Bot API.
#[cfg(test)]
mod telegram_tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    tokio::task_local! {
        pub(super) static API: String;
    }

    type Calls = Arc<Mutex<Vec<(String, Value)>>>;

    /// A Bot API that gives `answers` in order, then `ok`, and keeps what it
    /// was asked: the method and the payload.
    async fn bot_api(answers: Vec<(u16, Value)>) -> (String, Calls) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let calls = Calls::default();
        let seen = calls.clone();
        tokio::spawn(async move {
            let mut answers = answers.into_iter();
            loop {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let (head, length) = loop {
                    let mut chunk = [0u8; 8192];
                    let n = socket.read(&mut chunk).await.unwrap();
                    assert!(n > 0, "request ended early");
                    request.extend_from_slice(&chunk[..n]);
                    let Some(end) = request.windows(4).position(|w| w == b"\r\n\r\n") else {
                        continue;
                    };
                    let head = String::from_utf8_lossy(&request[..end]).to_ascii_lowercase();
                    let length: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .map_or(0, |v| v.trim().parse().unwrap());
                    if request.len() >= end + 4 + length {
                        break (end, length);
                    }
                };
                let method = String::from_utf8_lossy(&request[..head])
                    .split_whitespace()
                    .nth(1)
                    .and_then(|path| path.rsplit('/').next())
                    .unwrap_or("")
                    .to_string();
                let payload =
                    serde_json::from_slice(&request[head + 4..head + 4 + length]).unwrap();
                seen.lock().unwrap().push((method, payload));
                let (status, body) = answers
                    .next()
                    .unwrap_or((200, json!({ "ok": true, "result": {} })));
                let body = body.to_string();
                let reply = format!(
                    "HTTP/1.1 {status} Answer\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(reply.as_bytes()).await;
            }
        });
        (format!("http://{addr}"), calls)
    }

    fn telegram(options: Value) -> Telegram {
        let mut raw = json!({ "Enabled": true, "BotToken": "1:abc", "ChatID": "-1001" });
        for (key, value) in options.as_object().unwrap() {
            raw[key] = value.clone();
        }
        crate::config::collect_channels(&json!({ "channels": [{ "RSS": ["https://a.example/f"],
            "Telegram": raw }] }))[0]
            .telegram
            .clone()
            .expect("a Telegram target")
    }

    async fn send(config: &Telegram, entry: &Value, api: &str) -> Result<(), SendError> {
        let cancel = CancellationToken::new();
        API.scope(api.to_string(), send_telegram(config, entry, &cancel))
            .await
    }

    #[tokio::test]
    async fn a_silent_post_makes_no_sound() {
        let entry = json!({ "title": "T", "link": "https://a.example/1", "contentText": "Text.",
            "enclosure": "https://a.example/1.png", "images": ["https://a.example/2.png"] });
        for (options, method) in [
            (json!({ "SendPhoto": false }), "sendMessage"),
            (json!({ "SendPhoto": true }), "sendPhoto"),
            (
                json!({ "SendPhoto": true, "MediaGroups": true }),
                "sendMediaGroup",
            ),
            (
                json!({ "SendPhoto": false, "LongPosts": true }),
                "sendMessage",
            ),
        ] {
            let mut config = telegram(options);
            for silent in [false, true] {
                config.silent = silent;
                let (api, calls) = bot_api(Vec::new()).await;
                send(&config, &entry, &api).await.unwrap();
                let calls = calls.lock().unwrap();
                assert_eq!(calls[0].0, method);
                assert_eq!(
                    calls[0].1.get("disable_notification").is_some(),
                    silent,
                    "{method}"
                );
            }
        }
        let mut config = telegram(json!({}));
        config.silent = true;
        let (api, calls) = bot_api(Vec::new()).await;
        let cancel = CancellationToken::new();
        API.scope(api, send_telegram_digest(&config, "x", &cancel))
            .await
            .unwrap();
        assert_eq!(calls.lock().unwrap()[0].1["disable_notification"], true);
        // Discord: one more flag, for the classic embed of a Steam change too.
        let post = quietly(preview_payload(&entry), true);
        assert_eq!(post["flags"], json!(COMPONENTS_V2 | SUPPRESS_NOTIFICATIONS));
        assert_eq!(quietly(json!({ "embeds": [] }), true)["flags"], 4096);
        assert_eq!(
            quietly(json!({ "embeds": [] }), false),
            json!({ "embeds": [] })
        );
    }

    #[test]
    fn an_episode_plays_in_its_post() {
        let sound = "https://dts.podtrac.com/redirect.mp3/media3.risky.biz/RBNEWS648.mp3";
        let mut entry = json!({ "title": "Episode 5 [live]", "link": "https://risky.biz/RB(5)/",
            "contentText": "With [Ann](https://a.example/ann) of https://b.example/x_(y), and <https://c.example/>.",
            "author": "Pat", "isoDate": "2026-12-22T10:00:00.000Z",
            "enclosure": "https://a.example/0.png", "audio": { "url": sound, "seconds": 632 } });
        let wanted = json!({ "AudioPlayer": true });
        let attached = |raw: &Value, entry: &Value| {
            let templated = crate::template::attach(raw, entry);
            preview_payload(&templated.unwrap_or(entry.clone()))
        };
        let post = attached(&wanted, &entry);
        assert_eq!(
            post["content"].as_str().unwrap(),
            format!(
                "🎧 **[Episode 5 (live)](<https://risky.biz/RB%285%29/>)**\n\
                 With [Ann](<https://a.example/ann>) of <https://b.example/x_(y)>, and <https://c.example/>.\n\
                 👤 Pat • 🕒 <t:1797933600:f>\n\
                 [Listen (11 min)]({sound})"
            )
        );
        assert!(post["components"].is_null() && post["embeds"].is_null());
        // A long text, full of links: room for a mention is left.
        entry["contentText"] = json!("[word](https://a.example/12345) and ".repeat(90));
        let long = attached(&wanted, &entry)["content"].to_string();
        assert!((1500..1850).contains(&len16(&long)), "{}", len16(&long));
        assert!(long.contains("…\\n👤 Pat") && long.ends_with(".mp3)\""));
        // As before: without the option, with a template, without a sound.
        assert!(attached(&json!({}), &entry)["components"].is_array());
        let template = json!({ "AudioPlayer": true, "Template": { "Discord": "{title}" } });
        assert!(attached(&template, &entry)["components"].is_array());
        // An edit of a post of the other kind, from what was kept of it.
        let kept = crate::sent::slim(&entry);
        assert_eq!(kept["audio"], entry["audio"]);
        let other = other_layout(&kept).unwrap();
        assert!(preview_payload(&other)["content"].is_string());
        let back = other_layout(&other).unwrap();
        assert!(preview_payload(&back)["components"].is_array());
        entry["audio"] = Value::Null;
        assert!(attached(&wanted, &entry)["components"].is_array());
        assert!(other_layout(&entry).is_none());
    }

    #[test]
    fn a_long_text_unfolds() {
        let paragraph = "Some words of a long article. ".repeat(12);
        let text = [paragraph.trim(); 12].join("\n\n");
        let entry = json!({ "title": "T", "link": "https://a.example/1", "contentText": text,
            "author": "A", "enclosure": "https://a.example/1.png" });
        let post = |raw: Value| {
            let entry = crate::template::attach(&raw, &entry).unwrap_or(entry.clone());
            preview_payload(&entry)
        };
        let parts = |post: &Value| {
            post["components"][0]["components"]
                .as_array()
                .unwrap()
                .clone()
        };
        let types = |post: &Value| -> Vec<u64> {
            let parts = parts(post);
            parts.iter().map(|c| c["type"].as_u64().unwrap()).collect()
        };
        // As before: 1,500 characters, all in view.
        assert_eq!(types(&post(json!({}))), [10, 10, 12, 10, 1]);
        let folded = post(json!({ "FoldText": true }));
        assert_eq!(types(&folded), [10, 10, 24, 12, 10, 1]);
        let parts_of_it = parts(&folded);
        let content = |c: &Value| c["content"].as_str().unwrap().to_string();
        let start = content(&parts_of_it[1]);
        let item = &parts_of_it[2]["items"][0];
        let rest = content(&item["components"][0]);
        assert_eq!(item["label"], "Read more");
        assert!(
            len16(&start) <= 600 && len16(&start) > 300,
            "{}",
            len16(&start)
        );
        assert!(len16(&start) + len16(&rest) > 3000);
        assert!(start.ends_with("article.") && rest.ends_with("…"));
        let whole = message_bytes(folded["components"].as_array().unwrap());
        assert!(whole > len16(&rest) && whole < TOTAL_BYTES, "{whole}");
        // Another length; a text that is not long; a channel's own template.
        let longer = post(json!({ "FoldText": 1200 }));
        assert!(len16(&content(&parts(&longer)[1])) > 900);
        let template = json!({ "FoldText": true, "Template": { "Discord": "{title}\n{text}" } });
        assert!(!types(&post(template)).contains(&24));
        // Discord refuses the post: the whole text, as far as it goes.
        let plain = text_only(&folded).unwrap().to_string();
        assert!(plain.contains(&start) && plain.matches("Some words").count() > 50);
        // Three bytes a character: the rest is cut, the message fits.
        let wide = vec!["字".repeat(300); 12].join("\n\n");
        let wide = json!({ "title": "T", "contentText": wide });
        let wide = crate::template::attach(&json!({ "FoldText": true }), &wide).unwrap();
        let wide = preview_payload(&wide);
        assert!(message_bytes(wide["components"].as_array().unwrap()) < TOTAL_BYTES);
        assert!(types(&wide).contains(&24));
        // What is kept of the post has all of its text, for a later edit.
        let kept = crate::template::attach(&json!({ "FoldText": true }), &entry).unwrap();
        let length =
            |entry: &Value| len16(crate::sent::slim(entry)["contentText"].as_str().unwrap());
        assert!(length(&kept) > 3000 && length(&entry) <= 1500);
    }

    #[tokio::test]
    async fn pictures_that_are_not_for_everybody() {
        let mut entry = json!({ "title": "T", "link": "https://a.example/1", "contentText": "Text.",
            "enclosure": "https://a.example/1.png", "images": ["https://a.example/2.png"] });
        let gallery = |entry: &Value| {
            let payload = preview_payload(entry);
            let parts = payload["components"][0]["components"].as_array().cloned();
            let gallery = parts.unwrap().into_iter().find(|c| c["type"] == 12);
            gallery.unwrap()["items"].clone()
        };
        let plain = gallery(&entry);
        assert!(
            plain
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i.get("spoiler").is_none())
        );
        entry["adult"] = json!(true);
        let blurred = gallery(&entry);
        assert_eq!(blurred.as_array().unwrap().len(), 2);
        assert!(
            blurred
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["spoiler"] == true)
        );
        // Telegram has the same, and no preview of the page shows it.
        for (options, spoilers) in [
            (json!({ "SendPhoto": true }), 1),
            (json!({ "SendPhoto": true, "MediaGroups": true }), 2),
            (json!({ "SendPhoto": false }), 0),
            (json!({ "SendPhoto": false, "LongPosts": true }), 0),
        ] {
            let (api, calls) = bot_api(Vec::new()).await;
            send(&telegram(options.clone()), &entry, &api)
                .await
                .unwrap();
            let sent = calls.lock().unwrap()[0].1.to_string();
            let count = sent.matches("\"has_spoiler\":true").count();
            assert_eq!(count, spoilers, "{options}: {sent}");
            assert_eq!(
                sent.contains("\"is_disabled\":true"),
                spoilers == 0,
                "{sent}"
            );
        }
        // Slack and Mattermost: the post without the picture; the JSON says it.
        for chat in [crate::hooks::Chat::Slack, crate::hooks::Chat::Mattermost] {
            let hook = crate::hooks::ChatHook {
                chat,
                webhook: "https://chat.example/hooks/x".into(),
                username: None,
                icon_url: None,
            };
            let payload = crate::hooks::chat_payload(&hook, &entry, "https://a.example/feed");
            assert!(!payload.to_string().contains("1.png"), "{payload}");
        }
        let whole = crate::hooks::json_payload(&entry, "https://a.example/feed", "A");
        assert_eq!(whole["adult"], true);
        assert_eq!(whole["image"], "https://a.example/1.png");
    }

    fn refused(what: &str) -> (u16, Value) {
        (
            400,
            json!({ "ok": false, "error_code": 400, "description": format!("Bad Request: {what}") }),
        )
    }

    #[tokio::test]
    async fn html_telegram_refuses_goes_out_in_the_usual_layout() {
        let entry = json!({ "title": "T", "link": "https://example.com/1", "contentSnippet": "Body",
            "xfeederTemplate": { "Telegram": "<b>{title} is out" } });
        let parse = "can't parse entities: Can't find end tag corresponding to start tag \"b\"";
        let (api, calls) = bot_api(vec![refused(parse), (200, json!({ "ok": true }))]).await;
        send(&telegram(json!({})), &entry, &api).await.unwrap();
        let calls = calls.lock().unwrap().clone();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].1["text"], "<b>T is out");
        let usual = telegram_text(&crate::template::without(&entry)).unwrap();
        assert_eq!(calls[1].1["text"], json!(usual));
        assert!(usual.starts_with("<b>T</b>"), "{usual}");
        // Another refusal is a failure as before, and the usual layout has
        // no other layout to go back to.
        let (api, calls) = bot_api(vec![refused("message is too long")]).await;
        assert!(send(&telegram(json!({})), &entry, &api).await.is_err());
        assert_eq!(calls.lock().unwrap().len(), 1);
        let plain = crate::template::without(&entry);
        let (api, calls) = bot_api(vec![refused(parse)]).await;
        assert!(send(&telegram(json!({})), &plain, &api).await.is_err());
        assert_eq!(calls.lock().unwrap().len(), 1);
    }
    #[tokio::test]
    async fn a_rate_limit_is_waited_out_also_in_the_middle_of_a_long_post() {
        let slow = |seconds: u64| {
            (
                429,
                json!({ "ok": false, "error_code": 429, "parameters": { "retry_after": seconds },
                    "description": format!("Too Many Requests: retry after {seconds}") }),
            )
        };
        let ok = || (200, json!({ "ok": true, "result": {} }));
        let text = (0..3)
            .map(|i| format!("{i}{}", "word ".repeat(600)))
            .collect::<Vec<_>>()
            .join("\n\n");
        let entry = json!({ "title": "T", "link": "https://example.com/1",
            "contentSnippet": "short", "contentText": text });
        let long = telegram(json!({ "LongPosts": true }));
        let (api, calls) = bot_api(vec![slow(0), ok(), slow(1), ok(), ok()]).await;
        let started = std::time::Instant::now();
        send(&long, &entry, &api).await.unwrap();
        assert!(started.elapsed() >= Duration::from_secs(1));
        let texts: Vec<String> = calls
            .lock()
            .unwrap()
            .iter()
            .map(|(_, p)| p["text"].as_str().unwrap()[..12].to_string())
            .collect();
        // The first and the second message once more after their 429.
        assert_eq!(texts.len(), 5, "{texts:?}");
        assert_eq!(texts[0], texts[1]);
        assert_eq!(texts[2], texts[3]);
        assert!(texts[3].starts_with("1word") && texts[4].starts_with("2word"));
        // A flood limit of minutes is not waited out inside the send.
        let (api, calls) = bot_api(vec![slow(600)]).await;
        assert!(send(&long, &entry, &api).await.is_err());
        assert_eq!(calls.lock().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn a_template_goes_before_long_posts() {
        let mut entry = json!({ "title": "T", "link": "https://example.com/1",
            "contentSnippet": "short", "contentText": "word ".repeat(1000) });
        let long = telegram(json!({ "LongPosts": true }));
        let (api, calls) = bot_api(Vec::new()).await;
        entry[crate::template::FIELD] = json!({ "Telegram": "<b>{title}</b> {link}" });
        send(&long, &entry, &api).await.unwrap();
        assert_eq!(
            calls.lock().unwrap()[0].1["text"],
            "<b>T</b> https://example.com/1"
        );
        // A template that gives nothing leaves the long layout.
        entry[crate::template::FIELD] = json!({ "Telegram": "{author}" });
        send(&long, &entry, &api).await.unwrap();
        assert!(calls.lock().unwrap().len() >= 3);
    }
}
