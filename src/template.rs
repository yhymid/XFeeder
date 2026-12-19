//! Message templates (channel `Template`, also in `ChannelDefaults`): the
//! text of a feed post in the channel's own words.
//!
//! ```json
//! "Template": {
//!   "Discord": "📰 **{title}**\n{text}\n👤 {author} · {date}",
//!   "Telegram": "<b>{title}</b>\n\n{text}\n\n<a href=\"{link}\">Read more</a>"
//! }
//! ```
//!
//! Placeholders: `{title}`, `{text}` (the post text the layout would show),
//! `{link}`, `{author}`, `{site}` (the link's host), `{date}` (shown in each
//! reader's time zone), `{categories}` and `{offer}` (the line of a free
//! game offer). The values are escaped for the destination (Discord
//! markdown, Telegram HTML), so a title cannot change the layout. A line
//! whose placeholders are all empty is left out ("👤 {author}" for an entry
//! without an author). Other text, and an unknown `{word}`, stays as
//! written.
//!
//! The template replaces the text of an ordinary feed post; its image,
//! buttons and Steam/SteamDB line stay. YouTube videos, Discord messages
//! and Steam PICS changes keep their own layouts. A template that gives an
//! empty text, or a Telegram text over 4096 characters, falls back to the
//! usual layout.
use serde_json::{Value, json};

use crate::js::{self, get};

/// The entry field that carries the channel's template to the layouts.
pub const FIELD: &str = "xfeederTemplate";

/// The entry with the channel's template attached, or `None` when the
/// channel has none.
pub fn attach(channel_raw: &Value, entry: &Value) -> Option<Value> {
    let template = get(channel_raw, "Template");
    let discord = js::trimmed_str(get(template, "Discord"));
    let telegram = js::trimmed_str(get(template, "Telegram"));
    if discord.is_none() && telegram.is_none() {
        return None;
    }
    let mut entry = entry.clone();
    entry[FIELD] = json!({ "Discord": discord, "Telegram": telegram });
    Some(entry)
}

/// The template an entry carries for one destination (`Discord`,
/// `Telegram`).
pub fn of<'a>(entry: &'a Value, destination: &str) -> Option<&'a str> {
    js::trimmed_str(get(get(entry, FIELD), destination))
}

/// A config problem to report: `Template` set but not usable.
pub fn problem(channel_raw: &Value) -> Option<String> {
    let template = get(channel_raw, "Template");
    if template.is_null() {
        return None;
    }
    let text = |key: &str| matches!(get(template, key), Value::Null | Value::String(_));
    if template.is_object() && text("Discord") && text("Telegram") {
        return None;
    }
    Some("Template needs \"Discord\" and/or \"Telegram\" as text; ignored.".into())
}

const NAMES: [&str; 8] = [
    "title",
    "text",
    "link",
    "author",
    "site",
    "date",
    "categories",
    "offer",
];

/// Fill `template` with `values` (already escaped for the destination). A
/// line whose placeholders are all empty is left out.
pub fn fill(template: &str, values: &[(&str, String)]) -> String {
    let value = |name: &str| {
        values
            .iter()
            .find(|(key, _)| *key == name)
            .map_or("", |(_, value)| value.as_str())
    };
    let mut lines: Vec<String> = Vec::new();
    for line in template.split('\n') {
        let mut out = String::with_capacity(line.len() + 64);
        let (mut found, mut filled) = (0, 0);
        let mut rest = line;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('}') {
                Some(end) if NAMES.contains(&&after[..end]) => {
                    let text = value(&after[..end]);
                    found += 1;
                    if !text.is_empty() {
                        filled += 1;
                    }
                    out.push_str(text);
                    rest = &after[end + 1..];
                }
                _ => {
                    out.push('{');
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        if found == 0 || filled > 0 {
            lines.push(out);
        }
    }
    lines.join("\n").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholders_are_filled_and_empty_lines_left_out() {
        let values = [
            ("title", "Patch 1.2".to_string()),
            ("text", "Fixes.".to_string()),
            ("author", String::new()),
            ("link", "https://example.com/1".to_string()),
        ];
        let template = "📰 **{title}**\n{text}\n👤 {author}\n{nope} {link}\n{\n";
        assert_eq!(
            fill(template, &values),
            "📰 **Patch 1.2**\nFixes.\n{nope} https://example.com/1\n{"
        );
        // A value is never read again as a placeholder.
        let tricky = [
            ("title", "{text}".to_string()),
            ("text", "body".to_string()),
        ];
        assert_eq!(fill("{title} {text}", &tricky), "{text} body");
    }

    #[test]
    fn attached_only_when_set() {
        let entry = json!({ "title": "T" });
        assert!(attach(&json!({}), &entry).is_none());
        assert!(attach(&json!({ "Template": { "Discord": "  " } }), &entry).is_none());
        let with = attach(
            &json!({ "Template": { "Telegram": "<b>{title}</b>" } }),
            &entry,
        )
        .unwrap();
        assert_eq!(of(&with, "Telegram"), Some("<b>{title}</b>"));
        assert_eq!(of(&with, "Discord"), None);
        assert_eq!(with["title"], "T");
        assert!(problem(&json!({ "Template": { "Discord": "x" } })).is_none());
        assert!(problem(&json!({ "Template": "x" })).is_some());
        assert!(problem(&json!({ "Template": { "Discord": 1 } })).is_some());
    }
}
