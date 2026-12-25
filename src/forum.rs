//! Webhooks of forum and media channels: a post there opens a thread, which
//! needs a name. Discord refuses a post without one (code 220001), so such a
//! webhook could only write into a thread that was there (`Thread`). Now the
//! post goes out again with the entry's title as the name, and the next ones
//! of that webhook at once (`Settings.ForumPosts`, on unless `false`).
//! `ForumTags` of a channel are the ids of the tags its threads get.
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};

use crate::js;

/// Discord's limits.
const NAME: usize = 100;
const TAGS: usize = 5;

static ON: AtomicBool = AtomicBool::new(true);
/// Webhooks (the paths of their addresses) that asked for a name.
static FORUMS: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

pub fn set_enabled(root: &Value) {
    let on = js::get(js::get(root, "Settings"), "ForumPosts") != &Value::Bool(false);
    ON.store(on, Ordering::Relaxed);
}

/// The channel's `ForumTags`: ids as text or numbers, one or a list.
pub fn tags(channel: &Value) -> Vec<String> {
    let id = |value: &Value| {
        let id = js::to_string_or_empty(value).trim().to_string();
        (!id.is_empty() && id.chars().all(|c| c.is_ascii_digit())).then_some(id)
    };
    match js::get(channel, "ForumTags") {
        Value::Array(ids) => ids.iter().filter_map(id).take(TAGS).collect(),
        Value::String(ids) => ids
            .split([',', ' '])
            .filter_map(|one| id(&json!(one)))
            .take(TAGS)
            .collect(),
        one => id(one).into_iter().collect(),
    }
}

/// `payload` with what a new thread needs. [`outgoing`] takes it out again
/// where no thread is opened.
pub fn named(mut payload: Value, name: &str, tags: &[String]) -> Value {
    let name = js::collapse_ws(&crate::text::clean_invisible(name));
    let name = match name.trim() {
        "" => crate::words::pick("New entry", "Nowy wpis"),
        name => name,
    };
    let mut short: String = name.chars().take(NAME).collect();
    if short.len() < name.len() {
        short = name.chars().take(NAME - 1).collect();
        let cut = short.rfind(' ').filter(|at| *at > NAME / 2);
        short.truncate(cut.unwrap_or(short.len()));
        short.push('…');
    }
    payload["thread_name"] = json!(short);
    if !tags.is_empty() {
        payload["applied_tags"] = json!(tags);
    }
    payload
}

/// The payload as it goes to the webhook at `url`.
pub fn outgoing<'a>(payload: &'a Value, url: &url::Url) -> Cow<'a, Value> {
    let opens = payload["thread_name"].is_string();
    if !opens || into_forum(url) {
        return Cow::Borrowed(payload);
    }
    let mut payload = payload.clone();
    if let Some(fields) = payload.as_object_mut() {
        fields.remove("thread_name");
        fields.remove("applied_tags");
    }
    Cow::Owned(payload)
}

fn into_forum(url: &url::Url) -> bool {
    ON.load(Ordering::Relaxed)
        && !url.query_pairs().any(|(key, _)| key == "thread_id")
        && FORUMS.lock().expect("lock").contains(url.path())
}

/// Whether a refused post should be sent again, with or without the name:
/// the webhook writes into a forum after all, or no longer.
pub fn other_kind(url: &url::Url, payload: &Value, status: u16, body: &str) -> bool {
    if status != 400 || !payload["thread_name"].is_string() || !ON.load(Ordering::Relaxed) {
        return false;
    }
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut forums = FORUMS.lock().expect("lock");
    match body["code"].as_u64() {
        Some(220_001) => forums.insert(url.path().to_string()),
        Some(220_003) => forums.remove(url.path()),
        _ => false,
    }
}

/// The thread of a message, to edit it: a post that opened one has its id.
pub fn thread_of<'a>(message: &str, channel: &'a str) -> Option<&'a str> {
    (!message.is_empty() && message == channel).then_some(channel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_tags() {
        let name = |name: &str| {
            let payload = named(json!({}), name, &[]);
            payload["thread_name"].as_str().unwrap().to_string()
        };
        assert_eq!(name("  Update\n 1.2  "), "Update 1.2");
        assert_eq!(name(" "), "New entry");
        assert_eq!(name(&"ż".repeat(100)), "ż".repeat(100));
        assert_eq!(name(&"ż".repeat(101)), format!("{}…", "ż".repeat(99)));
        let long = name(&"word ".repeat(40));
        assert!(
            long.ends_with("word…") && long.chars().count() <= NAME,
            "{long}"
        );
        let tags = |tags: Value| super::tags(&json!({ "ForumTags": tags })).join(" ");
        assert_eq!(tags(json!(["12", 34, "x", ""])), "12 34");
        assert_eq!(tags(json!("12, 34")), "12 34");
        assert_eq!(
            tags(json!(1_234_567_890_123_456_789_u64)),
            "1234567890123456789"
        );
        assert_eq!(tags(json!([1, 2, 3, 4, 5, 6])), "1 2 3 4 5");
        assert_eq!(tags(Value::Null), "");
        let payload = named(json!({}), "A", &["12".to_string()]);
        assert_eq!(payload["applied_tags"], json!(["12"]));
    }

    #[test]
    fn only_a_webhook_that_asked_gets_a_name() {
        // (Another test turns the switch off for a while.)
        let _stores = crate::GLOBAL_STORES
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let url = |query: &str| {
            let url = format!("https://discord.com/api/webhooks/1/forum-test{query}");
            url::Url::parse(&url).unwrap()
        };
        let payload = named(json!({ "flags": 1 }), "A", &["12".to_string()]);
        assert_eq!(*outgoing(&payload, &url("")), json!({ "flags": 1 }));
        let forum = r#"{"message": "Webhooks posted to forum channels must have a thread_name or thread_id", "code": 220001}"#;
        assert!(
            !other_kind(&url(""), &json!({}), 400, forum),
            "no name to give"
        );
        assert!(!other_kind(&url(""), &payload, 400, r#"{"code": 50035}"#));
        assert!(other_kind(&url(""), &payload, 400, forum));
        assert_eq!(*outgoing(&payload, &url("?wait=true")), payload);
        // Asked for once: not again and again.
        assert!(!other_kind(&url(""), &payload, 400, forum));
        assert_eq!(
            *outgoing(&payload, &url("?thread_id=5")),
            json!({ "flags": 1 })
        );
        // The webhook was moved into another channel.
        let text =
            r#"{"message": "Webhooks can only create threads in forum channels", "code": 220003}"#;
        assert!(other_kind(&url(""), &payload, 400, text));
        assert_eq!(*outgoing(&payload, &url("")), json!({ "flags": 1 }));
        assert_eq!(thread_of("5", "5"), Some("5"));
        assert_eq!(thread_of("5", "6"), None);
        assert_eq!(thread_of("", ""), None);
    }
}
