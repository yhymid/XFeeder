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
//! `{link}`, `{author}`, `{site}` (the link's host), `{subject}` (the game or
//! repository it is about, `subject.rs`), `{date}` (shown in each reader's
//! time zone), `{categories}` and `{offer}` (the line of a free game offer). The values are escaped for the destination (Discord
//! markdown, Telegram HTML), so a title cannot change the layout. A line
//! whose placeholders are all empty is left out ("👤 {author}" for an entry
//! without an author). Other text, and an unknown `{word}`, stays as
//! written.
//!
//! The template replaces the text of an ordinary feed post; its image,
//! buttons and Steam/SteamDB line stay. YouTube videos, Discord messages
//! and Steam PICS changes keep their own layouts. A template that gives an
//! empty text, a Telegram text over 4096 characters, or HTML that Telegram
//! refuses, falls back to the usual layout.
use serde_json::{Value, json};

use crate::js::{self, get};

/// The entry field that carries the channel's template to the layouts.
pub const FIELD: &str = "xfeederTemplate";

/// The entry field that says its channel wants YouTube's player in the post
/// (`YouTubePlayer`).
pub const PLAYER: &str = "xfeederPlayer";

/// The entry field that says its channel wants a player for sound files
/// (`AudioPlayer`).
pub const SOUND: &str = "xfeederSound";

/// The entry with how its channel wants posts to look (`Template`,
/// `YouTubePlayer`, `AudioPlayer`, `FoldText`), or `None` when the channel
/// says nothing about it.
pub fn attach(channel_raw: &Value, entry: &Value) -> Option<Value> {
    let template = get(channel_raw, "Template");
    let discord = js::trimmed_str(get(template, "Discord"));
    let telegram = js::trimmed_str(get(template, "Telegram"));
    let templated = discord.is_some() || telegram.is_some();
    let player = get(channel_raw, "YouTubePlayer") == &json!(true);
    let sound = get(channel_raw, "AudioPlayer") == &json!(true);
    let fold = crate::fold::wanted(channel_raw);
    if !templated && !player && !sound && fold.is_none() {
        return None;
    }
    let mut entry = entry.clone();
    if templated {
        entry[FIELD] = json!({ "Discord": discord, "Telegram": telegram });
    }
    if player {
        entry[PLAYER] = json!(true);
    }
    if sound && js::truthy(get(&entry, "audio")) {
        entry[SOUND] = json!(true);
    }
    if let Some(shown) = fold {
        entry[crate::fold::FIELD] = json!(shown);
    }
    Some(entry)
}

/// `entry` with the template that `from`, an entry of the same channel,
/// carries, and how much of its text stays in view.
pub fn carried(from: &Value, mut entry: Value) -> Value {
    for field in [FIELD, crate::fold::FIELD] {
        if let Some(said) = from.get(field) {
            entry[field] = said.clone();
        }
    }
    entry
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
    if !(template.is_object() && text("Discord") && text("Telegram")) {
        return Some("Template needs \"Discord\" and/or \"Telegram\" as text; ignored.".into());
    }
    let problem = html_problem(js::trimmed_str(get(template, "Telegram"))?)?;
    Some(format!(
        "Template.Telegram: {problem}. Telegram refuses such a text, so posts use the usual layout."
    ))
}

/// The entry without its template: the usual layout.
pub fn without(entry: &Value) -> Value {
    let mut entry = entry.clone();
    if let Some(map) = entry.as_object_mut() {
        map.shift_remove(FIELD);
    }
    entry
}

/// The tags Telegram reads in `parse_mode: HTML`.
const TELEGRAM_TAGS: [&str; 17] = [
    "b",
    "strong",
    "i",
    "em",
    "u",
    "ins",
    "s",
    "strike",
    "del",
    "span",
    "tg-spoiler",
    "tg-emoji",
    "tg-time",
    "a",
    "code",
    "pre",
    "blockquote",
];

/// The tags of `text` in order: where each one starts and ends, its name in
/// lower case, and whether it is a closing tag. A `<` that starts no tag
/// comes with an empty name.
fn tags(text: &str) -> Vec<(std::ops::Range<usize>, String, bool)> {
    let mut found = Vec::new();
    let mut at = 0;
    while let Some(start) = text[at..].find('<').map(|i| at + i) {
        let rest = &text[start + 1..];
        let closing = rest.starts_with('/');
        let rest = rest.strip_prefix('/').unwrap_or(rest);
        let name: String = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
            .collect();
        let end = text[start..].find('>').map(|i| start + i + 1);
        match end {
            Some(end) if !name.is_empty() => {
                found.push((start..end, name.to_ascii_lowercase(), closing));
                at = end;
            }
            _ => {
                found.push((start..start + 1, String::new(), false));
                at = start + 1;
            }
        }
    }
    found
}

/// Why Telegram would refuse `template` as HTML, if it would.
fn html_problem(template: &str) -> Option<String> {
    let mut open: Vec<String> = Vec::new();
    for (range, name, closing) in tags(template) {
        let tag = &template[range];
        if name.is_empty() {
            return Some("a \"<\" that is not a tag must be written \"&lt;\"".into());
        }
        if !TELEGRAM_TAGS.contains(&name.as_str()) {
            return Some(format!("Telegram has no {tag} tag"));
        }
        if !closing {
            open.push(name);
        } else if open.pop().as_deref() != Some(name.as_str()) {
            return Some(format!(
                "{tag} closes a tag that is not the last one opened"
            ));
        }
    }
    open.pop().map(|name| format!("<{name}> is not closed"))
}

/// The tags of a left-out line that the other lines need: closing tags of
/// elements opened above it, and opening tags closed below it.
fn loose_tags(line: &str) -> (String, String) {
    let (mut closers, mut open) = (String::new(), Vec::new());
    for (range, name, closing) in tags(line) {
        if name.is_empty() {
            continue;
        }
        if !closing {
            open.push((name, range));
        } else if open.last().is_some_and(|(last, _)| *last == name) {
            open.pop();
        } else {
            closers.push_str(&line[range]);
        }
    }
    let openers = open.into_iter().map(|(_, range)| &line[range]).collect();
    (closers, openers)
}

/// Fill `template` with `values` (already escaped for the destination). A
/// line whose placeholders are all empty is left out; with `html`, a tag it
/// closes or opens for the other lines stays. A `{word}` that `values` does
/// not have is no placeholder.
pub fn fill(template: &str, values: &[(&str, String)], html: bool) -> String {
    let value = |name: &str| {
        let value = values.iter().find(|(key, _)| *key == name);
        value.map(|(_, value)| value.as_str())
    };
    let mut lines: Vec<String> = Vec::new();
    // Tags opened on a left-out line, for the next line that stays.
    let mut opened = String::new();
    for line in template.split('\n') {
        let mut out = std::mem::take(&mut opened);
        out.reserve(line.len() + 64);
        let (mut found, mut filled) = (0, 0);
        let mut rest = line;
        while let Some(start) = rest.find('{') {
            out.push_str(&rest[..start]);
            let after = &rest[start + 1..];
            match after.find('}') {
                Some(end) if value(&after[..end]).is_some() => {
                    let text = value(&after[..end]).unwrap_or("");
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
        } else if html {
            let (closers, openers) = loose_tags(&out);
            if let Some(last) = lines.last_mut() {
                last.push_str(&closers);
            }
            opened = openers;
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
            fill(template, &values, false),
            "📰 **Patch 1.2**\nFixes.\n{nope} https://example.com/1\n{"
        );
        // A value is never read again as a placeholder.
        let tricky = [
            ("title", "{text}".to_string()),
            ("text", "body".to_string()),
        ];
        assert_eq!(fill("{title} {text}", &tricky, false), "{text} body");
    }

    #[test]
    fn a_left_out_line_keeps_the_tags_other_lines_need() {
        let values = |author: &str, offer: &str| {
            [
                ("title", "T".to_string()),
                ("text", "Body".to_string()),
                ("author", author.to_string()),
                ("offer", offer.to_string()),
            ]
        };
        let template = "<b>{title}</b>\n<blockquote>{offer}\n{text}\n<i>{author}</i></blockquote>";
        assert_eq!(
            fill(template, &values("Ann", "Free"), true),
            "<b>T</b>\n<blockquote>Free\nBody\n<i>Ann</i></blockquote>"
        );
        assert_eq!(
            fill(template, &values("", ""), true),
            "<b>T</b>\n<blockquote>Body</blockquote>"
        );
        // Every combination stays HTML that Telegram reads.
        for (author, offer) in [("", ""), ("a", ""), ("", "o"), ("a", "o")] {
            let text = fill(template, &values(author, offer), true);
            assert_eq!(html_problem(&text), None, "{text}");
        }
        // Two left-out lines in a row, one inside the other.
        assert_eq!(
            fill(
                "<u>{author}\n<s>{offer}\n{text}</s></u>",
                &values("", ""),
                true
            ),
            "<u><s>Body</s></u>"
        );
        // Discord text is no HTML: "<@1>" stays out with its line.
        assert_eq!(
            fill("{text}\n<@1> {author}", &values("", ""), false),
            "Body"
        );
    }

    #[test]
    fn telegram_html_problems_are_reported() {
        for good in [
            "<b>{title}</b>\n{text}\n<a href=\"{link}\">Read</a>",
            "<blockquote expandable>{text}</blockquote>",
            "<pre><code class=\"language-rust\">{text}</code></pre> & more > less",
            "<tg-spoiler>{text}</tg-spoiler><tg-emoji emoji-id=\"1\">👍</tg-emoji>",
            "no tags",
        ] {
            assert_eq!(html_problem(good), None, "{good}");
        }
        for (bad, why) in [
            ("<b>{title}", "<b> is not closed"),
            ("<b><i>{title}</b></i>", "</b> closes a tag"),
            ("{title}</b>", "</b> closes a tag"),
            ("<h1>{title}</h1>", "no <h1> tag"),
            ("{title}<br>{text}", "no <br> tag"),
            ("<3 {title}", "must be written"),
            ("{title} <", "must be written"),
        ] {
            let problem = html_problem(bad).unwrap_or_default();
            assert!(problem.contains(why), "{bad}: {problem}");
        }
        let channel = json!({ "Template": { "Telegram": "<b>{title}" } });
        assert!(problem(&channel).unwrap().contains("not closed"));
        let discord = json!({ "Template": { "Discord": "<b>{title}" } });
        assert_eq!(problem(&discord), None);
    }

    #[test]
    fn a_merged_steam_post_keeps_the_channels_template() {
        let channel = json!({ "Template": { "Discord": "{title} is out" } });
        let news = json!({ "title": "Update 2", "link": "https://store.steampowered.com/news/app/1/view/2" });
        let build = json!({ "title": "Game update for 22 December", "link": "https://steamdb.info/patchnotes/2/" });
        let arrived = attach(&channel, &build).unwrap();
        let merged = carried(&arrived, crate::steam_merge::combine(&news, &arrived));
        let text = crate::deliver::preview_payload(&merged).to_string();
        assert!(text.contains("Update 2 is out"), "{text}");
        assert!(text.contains("Game update for 22 December"), "{text}");
        // A channel without one stays as it is.
        let plain = crate::steam_merge::combine(&news, &build);
        assert_eq!(carried(&build, plain.clone()), plain);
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
