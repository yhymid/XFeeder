//! Slack and Mattermost incoming webhooks and a plain JSON webhook as
//! channel destinations, next to Discord and Telegram (MultiNotify's idea).
//!
//! `Slack` and `Mattermost` post one legacy attachment (title linked to the
//! entry, its snippet, image, author, source and time); Mattermost reads
//! Slack's attachment format. Neither has Discord's `allowed_mentions`, so
//! feed text is made quiet before it is sent:
//!
//! - Mattermost notifies for `@name`, `@channel`, `@here` and `@all` in an
//!   attachment's `pretext`, `text` and field values, and turns Slack's
//!   `<!channel>`/`<!all>` and `<@U…>` into those first;
//! - Slack reads `<!channel>`, `<!here>` and `<@U…>`, and wants `&`, `<`
//!   and `>` sent as entities.
//!
//! [`quiet`] puts a zero-width space after an `@` that starts a word and
//! after a `<` that opens one of those sequences: the text looks the same
//! and notifies nobody. Slack text is also entity-escaped; Mattermost text
//! is not, because its link titles are shown as written.
//!
//! Slack app webhooks ignore `username` and `icon_url`; Mattermost uses them
//! when its "override" settings are on. Answers that mean the webhook is
//! gone (403/404/410, Slack's `no_service`, `channel_not_found`,
//! `channel_is_archived`, `action_prohibited`, Mattermost's invalid or
//! disabled hook) make the destination unreachable for the rest of the run.
//!
//! `JsonWebhook` POSTs the entry as JSON (`title`, `link`, `date`, `author`,
//! `subject`, `summary`, `image`, `categories`, `feed`, `channel`) for
//! anything else (n8n, Home Assistant, a script); any 2xx is a delivery. With
//! a `Body` it sends that JSON, with the entry's values in it: what ntfy,
//! Gotify, Google Chat, Teams and others take ([`filled`]).
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::deliver::SendError;
use crate::http::{self, HttpError};
use crate::js::{self, get};

/// Waits of a 429 taken inside one send (`Retry-After`, at most
/// [`WAIT_MAX`] seconds each; a longer one is left to a later check).
const MAX_RETRIES: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Chat {
    Slack,
    Mattermost,
}

impl Chat {
    pub fn key(self) -> &'static str {
        match self {
            Self::Slack => "Slack",
            Self::Mattermost => "Mattermost",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ChatHook {
    pub chat: Chat,
    pub webhook: String,
    pub username: Option<String>,
    pub icon_url: Option<String>,
}

fn http_url(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    let url = url::Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https").then(|| text.to_string())
}

/// A hook from the config: a URL, or `${NAME}` before `.env` is applied (the
/// dashboard reads the config as written; the worker has the value).
fn hook_url(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    if crate::config::env_reference(text).is_some() {
        return Some(text.to_string());
    }
    http_url(value)
}

/// Where a hook posts, for the dashboard: the host only, never the secret
/// path (`${NAME}` shows as the variable).
pub fn display(hook: &str) -> String {
    if let Some(name) = crate::config::env_reference(hook) {
        return format!("${{{name}}}");
    }
    url::Url::parse(hook)
        .ok()
        .and_then(|u| u.host_str().map(str::to_string))
        .unwrap_or_else(|| "?".into())
}

impl ChatHook {
    /// `"Slack"`/`"Mattermost"`: a webhook URL, or
    /// `{ "Webhook", "Username", "IconUrl" }`.
    pub fn from_channel(raw: &Value, chat: Chat) -> Option<Self> {
        let value = get(raw, chat.key());
        let webhook = hook_url(value).or_else(|| hook_url(get(value, "Webhook")))?;
        Some(Self {
            chat,
            webhook,
            username: js::trimmed_str(get(value, "Username")).map(str::to_string),
            icon_url: http_url(get(value, "IconUrl")),
        })
    }
}

/// `"JsonWebhook"`: an address, or `{ "Webhook", "Body", "Headers" }`.
#[derive(Clone, Debug, PartialEq)]
pub struct JsonHook {
    pub webhook: String,
    /// What to send instead of [`json_payload`].
    body: Option<Value>,
    headers: Vec<(String, String)>,
}

pub fn json_webhook(raw: &Value) -> Option<JsonHook> {
    let value = get(raw, "JsonWebhook");
    let headers = get(value, "Headers").as_object().into_iter().flatten();
    Some(JsonHook {
        webhook: hook_url(value).or_else(|| hook_url(get(value, "Webhook")))?,
        body: Some(get(value, "Body"))
            .filter(|body| !body.is_null())
            .cloned(),
        headers: headers
            .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_string())))
            .collect(),
    })
}

/// A config problem to report: headers that cannot be sent.
pub fn json_problem(raw: &Value) -> Option<String> {
    let headers = json_webhook(raw)?.headers;
    let wrong = headers.iter().find(|(name, value)| {
        let name = reqwest::header::HeaderName::from_bytes(name.as_bytes());
        name.is_err() || reqwest::header::HeaderValue::from_str(value).is_err()
    });
    wrong.map(|(name, _)| format!("JsonWebhook.Headers: {name} is no header that can be sent."))
}

/// Text that looks the same and notifies nobody (see the module notes).
pub fn quiet(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    let mut prev: Option<char> = None;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        out.push(c);
        let next = chars.peek().copied();
        let mention = matches!(c, '@' | '\u{FF20}')
            && !prev.is_some_and(char::is_alphanumeric)
            && next.is_some_and(|n| n.is_alphanumeric() || matches!(n, '_' | '.' | '-'));
        let sequence = c == '<' && matches!(next, Some('!' | '@' | '#'));
        if mention || sequence {
            out.push('\u{200B}');
        }
        prev = Some(c);
    }
    out
}

/// Slack's escaping for text it shows (`&`, `<`, `>`).
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn unix(entry: &Value) -> Option<i64> {
    js::trimmed_str(get(entry, "isoDate"))
        .and_then(|d| chrono::DateTime::parse_from_rfc3339(d).ok())
        .map(|d| d.timestamp())
}

/// The Slack or Mattermost message for an entry.
pub fn chat_payload(hook: &ChatHook, entry: &Value, source: &str) -> Value {
    let shown = |text: &str, max: usize| {
        let text = quiet(js::prefix16(text, max));
        match hook.chat {
            Chat::Slack => escape(&text),
            Chat::Mattermost => text,
        }
    };
    let title = js::trimmed_str(get(entry, "title")).unwrap_or("(untitled)");
    let mut attachment = json!({
        "fallback": shown(title, 300),
        "color": "#5865F2",
        "title": shown(title, 256),
        "footer": shown(&crate::diag::sanitize_url(source), 300),
    });
    if let Some(link) = http_url(get(entry, "link")) {
        attachment["title_link"] = json!(link);
    }
    let text = match crate::text::tidy() {
        true => crate::deliver::with_summary(entry),
        false => js::to_string_or_empty(get(entry, "contentSnippet")),
    };
    let offer = match crate::text::tidy() {
        true => crate::deliver::offer_words(entry).unwrap_or_default(),
        false => String::new(),
    };
    let lines = [shown(text.trim(), 1_000), shown(&offer, 300)];
    let lines: Vec<String> = lines.into_iter().filter(|line| !line.is_empty()).collect();
    if !lines.is_empty() {
        attachment["text"] = json!(lines.join("\n"));
    }
    let author = crate::deliver::author_name(get(entry, "author"));
    let subject = crate::subject::about(entry).unwrap_or_default();
    let from = [author, subject].map(|name| shown(&name, 100));
    let from: Vec<String> = from.into_iter().filter(|name| !name.is_empty()).collect();
    if !from.is_empty() {
        attachment["author_name"] = json!(from.join(" · "));
    }
    if let Some(image) = http_url(get(entry, "enclosure"))
        && !crate::adult::hides(entry)
    {
        attachment["image_url"] = json!(image);
    }
    if let Some(ts) = unix(entry) {
        attachment["ts"] = json!(ts);
    }
    let mut payload = json!({ "attachments": [attachment] });
    if let Some(username) = &hook.username {
        payload["username"] = json!(username);
    }
    if let Some(icon) = &hook.icon_url {
        payload["icon_url"] = json!(icon);
    }
    payload
}

/// The plain JSON of an entry for `JsonWebhook`, with what it offers (a free
/// game, a discount, the day of an event) when there is something.
pub fn json_payload(entry: &Value, source: &str, channel: &str) -> Value {
    let mut whole = json!({
        "title": js::trimmed_str(get(entry, "title")),
        "link": http_url(get(entry, "link")),
        "date": js::trimmed_str(get(entry, "isoDate")),
        "author": js::trimmed_str(get(entry, "author")),
        "subject": js::trimmed_str(get(entry, "subject")),
        "summary": js::trimmed_str(get(entry, "contentSnippet")),
        "image": http_url(get(entry, "enclosure")),
        "categories": get(entry, "categories").as_array().cloned().unwrap_or_default(),
        "feed": source,
        "channel": channel,
    });
    if let Some(offer) = entry.get("offer").filter(|offer| offer.is_object()) {
        whole["offer"] = offer.clone();
    }
    if js::truthy(get(entry, "adult")) {
        whole["adult"] = json!(true);
    }
    whole
}

/// `Body` with the values of an entry (`whole`: its [`json_payload`]) and its
/// short text. A text without a value for any of its names is left out, with
/// its key; `{categories}` alone is a list. What a feed says notifies nobody
/// here either (`@all` in Rocket.Chat, `<users/all>` in Google Chat).
fn filled(body: &Value, whole: &Value, short: &str) -> Option<Value> {
    fn fill(body: &Value, values: &[(&str, String)], categories: &Value) -> Option<Value> {
        match body {
            Value::String(text) if text.trim() == "{categories}" => {
                let any = categories.as_array().is_some_and(|list| !list.is_empty());
                any.then(|| categories.clone())
            }
            Value::String(text) => {
                let filled = crate::template::fill(text, values, false);
                (!filled.is_empty() || text.is_empty()).then_some(Value::String(filled))
            }
            Value::Array(list) => {
                let list = list
                    .iter()
                    .filter_map(|value| fill(value, values, categories));
                Some(Value::Array(list.collect()))
            }
            Value::Object(fields) => {
                let fields = fields.iter().filter_map(|(name, value)| {
                    Some((name.clone(), fill(value, values, categories)?))
                });
                Some(Value::Object(fields.collect()))
            }
            other => Some(other.clone()),
        }
    }
    let categories = get(whole, "categories");
    let names = categories.as_array().into_iter().flatten();
    let names: Vec<&str> = names.filter_map(Value::as_str).collect();
    let text = |name: &str| js::to_string_or_empty(get(whole, name));
    let said = |text: &str| quiet(text).replace("<users/", "<\u{200B}users/");
    let values = [
        ("title", said(&text("title"))),
        ("text", said(short.trim())),
        (
            "offer",
            said(&crate::deliver::offer_words(whole).unwrap_or_default()),
        ),
        ("link", text("link")),
        ("site", crate::sender::site(whole)),
        ("author", said(&text("author"))),
        ("subject", said(&text("subject"))),
        ("date", text("date")),
        ("image", text("image")),
        ("feed", text("feed")),
        ("channel", text("channel")),
        ("categories", said(&names.join(", "))),
    ];
    fill(body, &values, categories)
}

/// Answers that mean this webhook will not take anything now.
fn gone(status: u16, body: &str) -> bool {
    matches!(status, 403 | 404 | 410)
        || [
            "no_service",
            "channel_not_found",
            "channel_is_archived",
            "action_prohibited",
            "no_active_hooks",
            "incoming_webhook.invalid",
            "incoming_webhook.disabled",
        ]
        .iter()
        .any(|code| body.contains(code))
}

/// `Retry-After` in seconds.
fn retry_after(response: &http::Response) -> u64 {
    response
        .header("retry-after")
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(1)
}

/// The longest wait of a 429 taken inside one send (seconds).
const WAIT_MAX: u64 = 30;

async fn post(
    url: &str,
    payload: &Value,
    headers: &[(String, String)],
    what: &str,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    for attempt in 0..=MAX_RETRIES {
        match http::post_json_with(url, payload, headers, cancel).await {
            Ok(response) if (200..300).contains(&response.status) => return Ok(()),
            Ok(response) => {
                return Err(SendError::Failed(format!(
                    "{what} answered HTTP {}",
                    response.status
                )));
            }
            Err(HttpError::Status(response)) if response.status == 429 && attempt < MAX_RETRIES => {
                let wait = retry_after(&response);
                if wait > WAIT_MAX {
                    return Err(crate::deliver::later(what, wait));
                }
                crate::warn!("Delivery", "{what} rate limited (429), waiting {wait} s");
                tokio::select! {
                    () = tokio::time::sleep(std::time::Duration::from_secs(wait)) => {}
                    () = cancel.cancelled() => return Err(SendError::Cancelled),
                }
            }
            Err(HttpError::Status(response)) => {
                let body = crate::diag::sanitize_text(js::prefix16(&response.body, 200));
                let message = format!("{what} answered HTTP {}: {body}", response.status);
                return Err(if gone(response.status, &body) {
                    SendError::Unreachable(message)
                } else {
                    SendError::Failed(message)
                });
            }
            Err(HttpError::Unanswered(why)) => return Err(SendError::Unconfirmed(why)),
            Err(_) if cancel.is_cancelled() => return Err(SendError::Cancelled),
            Err(error) => {
                return Err(SendError::Failed(format!(
                    "{what} request failed ({})",
                    error.code()
                )));
            }
        }
    }
    Err(SendError::Failed(format!("{what} rate limited (429)")))
}

pub async fn send_chat(
    hook: &ChatHook,
    entry: &Value,
    source: &str,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    let what = match hook.chat {
        Chat::Slack => "Slack webhook",
        Chat::Mattermost => "Mattermost webhook",
    };
    post(
        &hook.webhook,
        &chat_payload(hook, entry, source),
        &[],
        what,
        cancel,
    )
    .await
}

pub async fn send_json(
    hook: &JsonHook,
    entry: &Value,
    source: &str,
    channel: &str,
    cancel: &CancellationToken,
) -> Result<(), SendError> {
    let mut payload = json_payload(entry, source, channel);
    if let Some(body) = &hook.body {
        let short = crate::deliver::telegram_snippet(entry);
        payload = filled(body, &payload, &short).unwrap_or(Value::Null);
    }
    let (url, headers) = (&hook.webhook, &hook.headers);
    post(url, &payload, headers, "JSON webhook", cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry() -> Value {
        json!({ "title": "Patch 1.2 <beta> & more", "link": "https://example.com/p/1.2",
            "contentSnippet": "Fixes <script> & crashes, ping @all and <!channel>",
            "author": "Dev Team", "enclosure": "https://example.com/i.png",
            "isoDate": "2026-12-18T10:00:00.000Z", "categories": ["Patch notes"] })
    }

    fn hook(chat: Chat) -> ChatHook {
        ChatHook {
            chat,
            webhook: "https://hooks.slack.com/services/T/B/x".into(),
            username: Some("XFeeder".into()),
            icon_url: None,
        }
    }

    #[test]
    fn channels_name_their_hooks() {
        let slack = ChatHook::from_channel(
            &json!({ "Slack": "https://hooks.slack.com/services/T/B/x" }),
            Chat::Slack,
        )
        .unwrap();
        assert_eq!(slack.webhook, "https://hooks.slack.com/services/T/B/x");
        assert_eq!(slack.username, None);
        let mm = ChatHook::from_channel(
            &json!({ "Mattermost": { "Webhook": "https://mm.example.com/hooks/abc",
                "Username": "XFeeder", "IconUrl": "https://example.com/icon.png" } }),
            Chat::Mattermost,
        )
        .unwrap();
        assert_eq!(mm.chat, Chat::Mattermost);
        assert_eq!(mm.username.as_deref(), Some("XFeeder"));
        assert!(ChatHook::from_channel(&json!({ "Slack": "not a url" }), Chat::Slack).is_none());
        assert!(
            ChatHook::from_channel(&json!({ "Slack": "https://x.io/h" }), Chat::Mattermost)
                .is_none()
        );
        let plain = json!({ "JsonWebhook": "https://n8n.example.com/webhook/x" });
        let plain = json_webhook(&plain).unwrap();
        assert_eq!(plain.webhook, "https://n8n.example.com/webhook/x");
        assert!(plain.body.is_none() && plain.headers.is_empty());
        assert!(json_webhook(&json!({ "JsonWebhook": "ftp://x" })).is_none());
        let env =
            ChatHook::from_channel(&json!({ "Slack": "${SLACK_WEBHOOK}" }), Chat::Slack).unwrap();
        assert_eq!(display(&env.webhook), "${SLACK_WEBHOOK}");
        assert_eq!(
            display("https://hooks.slack.com/services/T0/B0/secret"),
            "hooks.slack.com"
        );
    }

    #[test]
    fn quiet_text_notifies_nobody() {
        assert_eq!(quiet("hi @all"), "hi @\u{200B}all");
        assert_eq!(quiet("@here!"), "@\u{200B}here!");
        assert_eq!(quiet("(@channel)"), "(@\u{200B}channel)");
        assert_eq!(quiet("\u{FF20}all"), "\u{FF20}\u{200B}all");
        assert_eq!(quiet("<!channel>"), "<\u{200B}!channel>");
        assert_eq!(quiet("<@U123>"), "<\u{200B}@\u{200B}U123>");
        // Addresses and lone signs stay as they are.
        assert_eq!(quiet("dev@example.com"), "dev@example.com");
        assert_eq!(quiet("a @ b, 1<2"), "a @ b, 1<2");
    }

    #[test]
    fn slack_gets_one_escaped_quiet_attachment() {
        let payload = chat_payload(&hook(Chat::Slack), &entry(), "https://example.com/feed.xml");
        let a = &payload["attachments"][0];
        assert_eq!(a["title"], "Patch 1.2 &lt;beta&gt; &amp; more");
        assert_eq!(a["fallback"], a["title"]);
        assert_eq!(a["title_link"], "https://example.com/p/1.2");
        assert_eq!(
            a["text"],
            "Fixes &lt;script&gt; &amp; crashes, ping @\u{200B}all and &lt;\u{200B}!channel&gt;"
        );
        assert_eq!(a["author_name"], "Dev Team");
        assert_eq!(a["image_url"], "https://example.com/i.png");
        assert_eq!(a["ts"], 1797588000);
        assert_eq!(payload["username"], "XFeeder");
        assert!(payload.get("icon_url").is_none());
        assert!(payload.get("text").is_none());
    }

    /// The short text as on Telegram: without a last line that only names the
    /// post, and what hnrss.org says on one line.
    #[test]
    fn the_short_text_is_tidy() {
        let text = |snippet: &str| {
            let entry = json!({ "title": "Blood – Programming Language",
                "link": "https://example.com/1", "contentSnippet": snippet });
            let payload = chat_payload(&hook(Chat::Mattermost), &entry, "https://hnrss.org/newest");
            payload["attachments"][0]["text"].clone()
        };
        let page = "https://news.ycombinator.com/item?id=51013015";
        assert_eq!(
            text(&format!(
                "Article URL: https://example.com/1\nComments URL: {page}\nPoints: 254\n# Comments: 122"
            )),
            format!("▲ 254 · 💬 122 {page}")
        );
        assert_eq!(
            text("A language.\nThe post Blood – Programming Language appeared first on A."),
            "A language."
        );
        assert_eq!(text("  "), Value::Null);
        // A deal: its price and end, which Discord has in a line of their own.
        let deal = json!({ "title": "Tape", "contentSnippet": "At <!here> Aldi.",
            "offer": { "status": "Sale −26%", "now": "6,66€", "price": "8,99€" } });
        for (chat, at) in [
            (Chat::Mattermost, "<\u{200B}!here>"),
            (Chat::Slack, "&lt;\u{200B}!here&gt;"),
        ] {
            let payload = chat_payload(&hook(chat), &deal, "https://www.mydealz.de/rss");
            assert_eq!(
                payload["attachments"][0]["text"],
                format!("At {at} Aldi.\n🏷️ Sale −26% · 6,66€ instead of 8,99€")
            );
        }
    }

    #[test]
    fn mattermost_gets_the_text_as_written_but_quiet() {
        let payload = chat_payload(
            &hook(Chat::Mattermost),
            &entry(),
            "https://example.com/feed.xml",
        );
        let a = &payload["attachments"][0];
        assert_eq!(a["title"], "Patch 1.2 <beta> & more");
        assert_eq!(
            a["text"],
            "Fixes <script> & crashes, ping @\u{200B}all and <\u{200B}!channel>"
        );
    }

    #[test]
    fn json_hooks_get_the_entry_as_it_is() {
        let payload = json_payload(&entry(), "https://example.com/feed.xml", "Games");
        assert_eq!(payload["title"], "Patch 1.2 <beta> & more");
        assert_eq!(payload["date"], "2026-12-18T10:00:00.000Z");
        assert_eq!(payload["categories"], json!(["Patch notes"]));
        assert_eq!(payload["feed"], "https://example.com/feed.xml");
        assert_eq!(payload["channel"], "Games");
    }

    #[test]
    fn a_body_of_ones_own() {
        let whole = json_payload(&entry(), "https://example.com/feed.xml", "Games");
        let text = "Fixes <script> & crashes, ping @all and <!channel>";
        let ntfy = json!({ "topic": "games", "title": "{title}", "message": "{text}\n{author}",
            "click": "{link}", "attach": "{image}", "tags": "{categories}", "priority": 3 });
        assert_eq!(
            filled(&ntfy, &whole, text).unwrap(),
            json!({ "topic": "games", "title": "Patch 1.2 <beta> & more",
                "message": "Fixes <script> & crashes, ping @\u{200B}all and <\u{200B}!channel>\nDev Team",
                "click": "https://example.com/p/1.2", "attach": "https://example.com/i.png",
                "tags": ["Patch notes"], "priority": 3 })
        );
        let chat = json!({ "text": "{text}" });
        let loud = filled(&chat, &whole, "To <users/all>: a@b.example").unwrap();
        assert_eq!(loud["text"], "To <\u{200B}users/all>: a@b.example");
        // What an entry does not have is left out, with its key.
        let bare = json!({ "title": "One", "link": "https://example.com/1" });
        let bare = json_payload(&bare, "https://example.com/feed.xml", "Games");
        assert_eq!(
            filled(&ntfy, &bare, "").unwrap(),
            json!({ "topic": "games", "title": "One", "click": "https://example.com/1", "priority": 3 })
        );
        // What it offers, in words, and until when.
        let free = json!({ "title": "One", "offer": { "status": "Free now",
            "until": "2026-12-26T16:00:00.000Z", "price": "63 zł" } });
        let free = json_payload(&free, "https://example.com/feed.xml", "Games");
        let until = "2026-12-26T16:00:00Z".parse().unwrap();
        let until = crate::text::by_the_clock(until, &chrono::Local);
        let body = json!({ "message": "{offer}\n{text}" });
        assert_eq!(
            filled(&body, &free, "").unwrap(),
            json!({ "message": format!("🎁 Free now · until {until} · instead of 63 zł") })
        );
        assert_eq!(filled(&body, &whole, "A.").unwrap()["message"], "A.");
        assert_eq!(free["offer"]["price"], "63 zł");
        assert!(whole.get("offer").is_none());
        // Within lists and other texts; a `{word}` that is none stays.
        let card = json!({ "blocks": [{ "text": "**{title}** ({site}, {channel})" }, "{image}", "{nope}", ""],
            "one": "{categories}: {title}" });
        assert_eq!(
            filled(&card, &whole, text).unwrap(),
            json!({ "blocks": [{ "text": "**Patch 1.2 <beta> & more** (example.com, Games)" },
                "https://example.com/i.png", "{nope}", ""],
                "one": "Patch notes: Patch 1.2 <beta> & more" })
        );
        let raw = |headers: Value| json!({ "JsonWebhook": { "Webhook": "https://a.example/", "Headers": headers } });
        assert_eq!(
            json_problem(&raw(json!({ "Authorization": "Bearer x" }))),
            None
        );
        assert!(
            json_problem(&raw(json!({ "a b": "x" })))
                .unwrap()
                .contains("a b")
        );
    }

    #[tokio::test]
    async fn a_body_goes_out_with_its_headers() {
        let (url, mut rx) = server(vec![
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        ])
        .await;
        let hook = json_webhook(&json!({ "JsonWebhook": { "Webhook": url,
            "Body": { "topic": "games", "title": "{title}" }, "Headers": { "Authorization": "Bearer x" } } }));
        let cancel = CancellationToken::new();
        send_json(
            &hook.unwrap(),
            &entry(),
            "https://a.example/feed",
            "Games",
            &cancel,
        )
        .await
        .unwrap();
        let sent = rx.recv().await.unwrap();
        let (head, body) = sent.split_once("\r\n\r\n").unwrap();
        assert!(
            head.to_ascii_lowercase()
                .contains("authorization: bearer x"),
            "{head}"
        );
        assert_eq!(
            body,
            r#"{"topic":"games","title":"Patch 1.2 <beta> & more"}"#
        );
    }

    /// A local hook answering each call in turn; requests come back on `rx`.
    async fn server(
        answers: Vec<&'static str>,
    ) -> (String, tokio::sync::mpsc::UnboundedReceiver<String>) {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
        tokio::spawn(async move {
            for answer in answers {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut request = Vec::new();
                let mut buf = vec![0u8; 65_536];
                // Read the head and the whole body (Content-Length).
                loop {
                    let n = socket.read(&mut buf).await.unwrap_or(0);
                    request.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some((head, body)) = text.split_once("\r\n\r\n") {
                        let len = head
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                            })
                            .unwrap_or(0);
                        if body.len() >= len || n == 0 {
                            let _ = tx.send(text);
                            break;
                        }
                    } else if n == 0 {
                        break;
                    }
                }
                let _ = socket.write_all(answer.as_bytes()).await;
            }
        });
        (format!("http://{addr}/services/T0/B0/secret"), rx)
    }

    #[tokio::test]
    async fn a_rate_limited_hook_is_tried_again_after_retry_after() {
        let (url, mut rx) = server(vec![
            "HTTP/1.1 429 Too Many Requests\r\nRetry-After: 0\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
        ])
        .await;
        let hook = ChatHook {
            webhook: url,
            ..hook(Chat::Slack)
        };
        let cancel = CancellationToken::new();
        send_chat(&hook, &entry(), "https://example.com/feed.xml", &cancel)
            .await
            .unwrap();
        let first = rx.recv().await.unwrap();
        let second = rx.recv().await.unwrap();
        assert!(first.starts_with("POST /services/T0/B0/secret"));
        assert!(
            second
                .to_ascii_lowercase()
                .contains("content-type: application/json")
        );
        let body: Value = serde_json::from_str(second.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            body["attachments"][0]["title_link"],
            "https://example.com/p/1.2"
        );
    }

    #[tokio::test]
    async fn a_removed_hook_stops_this_run_and_a_bad_answer_does_not() {
        let (url, _rx) = server(vec![
            "HTTP/1.1 404 Not Found\r\nContent-Length: 10\r\nConnection: close\r\n\r\nno_service",
            "HTTP/1.1 400 Bad Request\r\nContent-Length: 15\r\nConnection: close\r\n\r\ninvalid_payload",
        ])
        .await;
        let hook = json_webhook(&json!({ "JsonWebhook": url })).unwrap();
        let cancel = CancellationToken::new();
        let gone = send_json(
            &hook,
            &entry(),
            "https://example.com/feed.xml",
            "Games",
            &cancel,
        )
        .await;
        assert!(matches!(gone, Err(SendError::Unreachable(m)) if m.contains("no_service")));
        let bad = send_json(
            &hook,
            &entry(),
            "https://example.com/feed.xml",
            "Games",
            &cancel,
        )
        .await;
        assert!(matches!(bad, Err(SendError::Failed(m)) if m.contains("HTTP 400")));
    }

    #[test]
    fn a_gone_webhook_is_unreachable() {
        assert!(gone(404, "no_service"));
        assert!(gone(410, "channel_is_archived"));
        assert!(gone(400, "channel_is_archived"));
        assert!(gone(
            400,
            r#"{"id":"web.incoming_webhook.invalid.app_error"}"#
        ));
        assert!(!gone(400, "invalid_payload"));
        assert!(!gone(500, "rollup_error"));
    }
}
