//! Slips in `config.json` that load without an error and then do nothing, and
//! errors in words that say what to do. For the log, `--check-config` and the
//! dashboard; nothing here changes what the config means.

use std::collections::HashSet;

use serde::de::{DeserializeSeed, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

use crate::config::{self, Channel, Env};
use crate::js;

// ------------------------------------------------------------------ text --

/// The text of a file that people edit: Windows' Notepad may begin it with a
/// byte order mark, which JSON and `.env` do not know.
pub fn without_mark(text: &str) -> &str {
    text.strip_prefix('\u{feff}').unwrap_or(text)
}

pub fn read_text(path: &std::path::Path) -> std::io::Result<String> {
    let mut text = std::fs::read_to_string(path).map_err(|error| {
        if error.kind() == std::io::ErrorKind::InvalidData {
            std::io::Error::other("it is not UTF-8 text, save it as UTF-8")
        } else {
            error
        }
    })?;
    if text.starts_with('\u{feff}') {
        text.drain(..'\u{feff}'.len_utf8());
    }
    Ok(text)
}

/// A JSON error, for the usual slips with what to do. (serde_json gives the
/// place and what it expected there.)
pub fn json_problem(text: &str, error: &serde_json::Error) -> String {
    // Where reading stopped (`column` counts bytes).
    let line = text.split('\n').nth(error.line().max(1) - 1).unwrap_or("");
    let mut at = error.column().saturating_sub(1).min(line.len());
    while !line.is_char_boundary(at) {
        at -= 1;
    }
    let next = line[at..].chars().next();
    let message = error.to_string();
    let hint = if text.trim().is_empty() {
        "the file is empty"
    } else if message.starts_with("EOF while parsing a string")
        || message.starts_with("control character")
    {
        "a text does not end: a \" is missing"
    } else if message.starts_with("EOF") {
        "the file ends too early: a } or ] is missing"
    } else if message.starts_with("trailing comma") {
        "delete the comma before the } or ]"
    } else if message.starts_with("trailing characters") {
        "something stands after the last }, or there is one } too many before it"
    } else if message.starts_with("invalid escape") {
        "write a backslash twice (\\\\)"
    } else if next.is_some_and(|c| "„“”‟’‘‚«»".contains(c)) {
        "write plain quotes (\"), not typographic ones"
    } else if next == Some('\'') {
        "write double quotes (\")"
    } else if matches!(next, Some('/' | '#')) {
        "JSON has no comments, delete it"
    } else if message.starts_with("expected `,`") {
        "a comma is missing before this, often at the end of the line above"
    } else if message.starts_with("expected `:`") {
        "a colon is missing after the name"
    } else if message.starts_with("key must be a string") {
        "write the name in double quotes (\")"
    } else {
        ""
    };
    // The line itself is not shown: it may be the one with the token.
    if hint.is_empty() {
        message
    } else {
        format!("{message}: {hint}")
    }
}

/// Names that stand twice in one object: only the last one counts, so a
/// channel copied under the same name takes the first one's place.
pub fn repeated(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut input = serde_json::Deserializer::from_str(text);
    let _ = Names {
        path: "",
        found: &mut found,
    }
    .deserialize(&mut input);
    found
}

struct Names<'a> {
    path: &'a str,
    found: &'a mut Vec<String>,
}

impl<'de> DeserializeSeed<'de> for Names<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        input.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Names<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a JSON value")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<(), A::Error> {
        let mut names = HashSet::new();
        while let Some(name) = map.next_key::<String>()? {
            let path = if self.path.is_empty() {
                name.clone()
            } else {
                format!("{}.{name}", self.path)
            };
            map.next_value_seed(Names {
                path: &path,
                found: self.found,
            })?;
            if !names.insert(name) {
                let text = format!("{path} is there twice; only the last one counts.");
                if !self.found.contains(&text) {
                    self.found.push(text);
                }
            }
        }
        Ok(())
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut list: A) -> Result<(), A::Error> {
        let mut at = 0;
        loop {
            let path = format!("{}[{at}]", self.path);
            let names = Names {
                path: &path,
                found: self.found,
            };
            if list.next_element_seed(names)?.is_none() {
                return Ok(());
            }
            at += 1;
        }
    }
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
}

// ----------------------------------------------------------------- names --

/// What a channel (and `ChannelDefaults`) can have, as the configuration
/// docs list it (a test compares the two).
const CHANNEL: &[&str] = &[
    "Enabled",
    "RSS",
    "Feeds",
    "URLs",
    "Sources",
    "Webhook",
    "Thread",
    "ForumTags",
    "Username",
    "AvatarUrl",
    "Slack",
    "Mattermost",
    "JsonWebhook",
    "Telegram",
    "Discord",
    "TimeChecker",
    "RequestSend",
    "FirstRunSend",
    "DigestAt",
    "DigestFrom",
    "Filters",
    "Replace",
    "Ping",
    "QuietHours",
    "Template",
    "Silent",
    "OgImage",
    "FullText",
    "FoldText",
    "YouTubePlayer",
    "AudioPlayer",
    "ImageProxy",
    "ImageProxyHosts",
    "AdaptivePolling",
    "Label",
    "ID",
    "Key",
    "CacheKey",
];

const SETTINGS: &[&str] = &[
    "Logs",
    "DebugExpert",
    "Diagnostics",
    "MaxConcurrentChannels",
    "MaxConcurrentFeeds",
    "FirstRunSend",
    "Language",
    "SteamLanguage",
    "UpdateBranch",
    "AdaptivePolling",
    "PostText",
    "ImageProxy",
    "ImageProxyHosts",
    "RssHub",
    "RequestHeaders",
    "HonestUserAgent",
    "FindFeeds",
    "HtmlFallback",
    "HtmlLists",
    "JsonLists",
    "PageLists",
    "DropBrokenImages",
    "PostVideos",
    "HideAdultPictures",
    "TidyPosts",
    "ParagraphGaps",
    "PostSubject",
    "ForumPosts",
    "DiscordPacing",
    "SendJournal",
    "RetryUnconfirmed",
    "RepostGuard",
    "MovedEntries",
    "OncePerChannel",
    "GiveawayStarts",
    "OnTime",
    "GiveawayEnds",
    "SkipOldEntries",
    "SkipUnchangedBody",
    "SkipUnchangedTelemetry",
    "QuickRecovery",
    "RoundTimes",
    "OvertakeSlow",
    "ShareFeeds",
    "DisableAfterFailures",
    "SkipCrashingFeeds",
    "SteamMerge",
    "SteamPics",
    "CompactHistory",
    "PackedLoad",
    "CompactFeeds",
    "FeedsSaveMinutes",
];

const TELEGRAM: &[&str] = &[
    "Enabled",
    "ApiUrl",
    "BotToken",
    "ChatID",
    "MessageThreadID",
    "SendPhoto",
    "MediaGroups",
    "LongPosts",
    "DisableWebPagePreview",
    "TimeoutMs",
];

const FILTERS: &[&str] = &[
    "Include",
    "Exclude",
    "Fields",
    "CaseSensitive",
    "MaxAgeHours",
    "MaxPrice",
    "MinDiscount",
    "SkipExpired",
    "ShowMatch",
    "Feeds",
];

const PING: &[&str] = &[
    "Users",
    "Roles",
    "Everyone",
    "Here",
    "Include",
    "Exclude",
    "Feeds",
    "MinDiscount",
    "MaxPrice",
    "Fields",
    "CaseSensitive",
    "Text",
];

const QUIET: &[&str] = &["From", "To", "UtcOffset", "Digest", "Collect", "Silent"];

const JSON_HOOK: &[&str] = &["Webhook", "Body", "Headers"];

const PROXY: &[&str] = &["Enabled", "Url", "Content"];

const SOLVER: &[&str] = &[
    "Enabled",
    "Url",
    "Auto",
    "Feeds",
    "OnStatus",
    "MaxTimeoutMs",
];

/// How many letters are added, left out, changed or swapped.
fn slips(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut rows = vec![vec![0; b.len() + 1]; a.len() + 1];
    for i in 0..=a.len() {
        for j in 0..=b.len() {
            rows[i][j] = if i == 0 || j == 0 {
                i + j
            } else {
                let changed = rows[i - 1][j - 1] + usize::from(a[i - 1] != b[j - 1]);
                let swapped = i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1];
                let swapped = if swapped {
                    rows[i - 2][j - 2] + 1
                } else {
                    changed
                };
                changed
                    .min(swapped)
                    .min(rows[i - 1][j] + 1)
                    .min(rows[i][j - 1] + 1)
            };
        }
    }
    rows[a.len()][b.len()]
}

/// The name that was meant by `written`, if it is only a slip away: another
/// case, or one letter in short names and two in longer ones.
fn meant(written: &str, names: &[&'static str]) -> Option<&'static str> {
    let same = names.iter().find(|name| name.eq_ignore_ascii_case(written));
    same.copied().or_else(|| {
        let most = match written.chars().count() {
            0..=2 => return None,
            3..=6 => 1,
            _ => 2,
        };
        let distance = |name: &str| slips(&written.to_lowercase(), &name.to_lowercase());
        let names = names.iter().filter(|name| name.len() > 2);
        let (least, name) = names.map(|name| (distance(name), *name)).min()?;
        (least <= most).then_some(name)
    })
}

/// Names in `object` that nothing reads, when it is clear what was meant, and
/// `true` or `false` in quotes. Any other name may be somebody's note.
fn names(object: &Value, path: &str, known: &[&'static str], out: &mut Vec<String>) {
    for (name, value) in object.as_object().into_iter().flatten() {
        if !known.contains(&name.as_str()) {
            if let Some(meant) = meant(name, known) {
                // Both there: the slip is what is left of an edit.
                if js::get(object, meant).is_null() {
                    out.push(format!(
                        "{path}.{name} is read nowhere: did you mean {meant}?"
                    ));
                }
            } else {
                let place = if CHANNEL.contains(&name.as_str()) {
                    "a channel or ChannelDefaults"
                } else if SETTINGS.contains(&name.as_str()) {
                    "Settings"
                } else {
                    continue;
                };
                out.push(format!(
                    "{path}.{name} is read nowhere: it belongs in {place}."
                ));
            }
            continue;
        }
        if let Some(word) = value.as_str().map(str::trim)
            && (word.eq_ignore_ascii_case("false") || word.eq_ignore_ascii_case("true"))
        {
            out.push(format!(
                "{path}.{name}: write {} without quotes.",
                word.to_lowercase()
            ));
        }
    }
}

// ------------------------------------------------------------- the check --

/// `${NAME}` that stands for nothing.
fn variables(value: &Value, path: &str, env: &Env, out: &mut Vec<String>) {
    match value {
        Value::String(text) => {
            let text = text.trim();
            if let Some(name) = config::env_reference(text) {
                if !env.contains_key(name) {
                    out.push(format!(
                        "{path}: ${{{name}}} is not set in .env or the environment."
                    ));
                }
            } else if let Some(name) = text
                .strip_prefix('$')
                .filter(|name| env.contains_key(*name))
            {
                out.push(format!(
                    "{path}: ${name} is read as text: write ${{{name}}}."
                ));
            } else {
                let mut names = HashSet::new();
                config::collect_env_refs(value, &mut names);
                let mut names: Vec<_> = names.iter().collect();
                names.sort();
                if let Some(name) = names.first() {
                    out.push(format!(
                        "{path}: ${{{name}}} is not replaced inside a longer text: put the whole value into .env."
                    ));
                }
            }
        }
        Value::Array(items) => {
            for (at, item) in items.iter().enumerate() {
                variables(item, &format!("{path}[{at}]"), env, out);
            }
        }
        Value::Object(map) => {
            for (name, item) in map {
                let path = if path.is_empty() {
                    name.clone()
                } else {
                    format!("{path}.{name}")
                };
                variables(item, &path, env, out);
            }
        }
        _ => {}
    }
}

fn is_address(text: &str) -> bool {
    url::Url::parse(text).is_ok_and(|url| {
        matches!(url.scheme(), "http" | "https") && url.host_str().is_some_and(|h| !h.is_empty())
    })
}

/// `https://discord.com/api/webhooks/<id>/<token>`, also of the test versions
/// and with a version (`/api/v10/…`).
fn is_discord_webhook(text: &str) -> bool {
    let Ok(url) = url::Url::parse(text) else {
        return false;
    };
    let parts: Vec<&str> = url.path().trim_matches('/').split('/').collect();
    let parts = match parts.as_slice() {
        ["api", version, rest @ ..] if version.starts_with('v') => rest,
        ["api", rest @ ..] => rest,
        _ => return false,
    };
    matches!(parts, ["webhooks", id, token]
        if id.bytes().all(|b| b.is_ascii_digit()) && !id.is_empty() && !token.is_empty())
}

fn addresses(root: &Value, channel: &Channel, out: &mut Vec<String>) {
    let label = channel.label();
    let raw = |name| js::get(&channel.raw, name);
    let webhook = channel.webhook.as_str();
    let discord = url::Url::parse(webhook).ok().and_then(|url| {
        let host = url.host_str()?.to_lowercase();
        let of = |name: &str| host == name || host.ends_with(&format!(".{name}"));
        Some(of("discord.com") || of("discordapp.com"))
    });
    if !webhook.is_empty() && !is_address(webhook) {
        out.push(format!(
            "{label}: Webhook is not an address (discord.com/api/webhooks/…)."
        ));
    } else if discord == Some(true) && !is_discord_webhook(webhook) {
        out.push(format!(
            "{label}: Webhook is not the whole address of a Discord webhook (discord.com/api/webhooks/number/token)."
        ));
    }
    for name in ["Slack", "Mattermost", "JsonWebhook"] {
        let value = match raw(name) {
            object @ Value::Object(_) => js::get(object, "Webhook"),
            value => value,
        };
        if let Some(text) = value.as_str().map(str::trim)
            && !text.is_empty()
            && !is_address(text)
        {
            out.push(format!("{label}: {name} is not an address (https…)."));
        }
    }
    // (What is wrong with the feeds of another channel is said there.)
    let feeds = channel.feeds.iter();
    for feed in feeds.filter(|feed| !channel.borrowed.contains_key(*feed)) {
        let own = feed.starts_with("steampics://")
            || crate::rsshub::is_url(feed)
            || crate::trouble::is_url(feed)
            || crate::calendar::over_https(feed).is_some();
        if own || is_address(feed) {
            // Unless its pages are read as lists (`HtmlLists`).
            if let Some(said) = crate::pages::no_feed(feed)
                && crate::html_list::options(root, feed).is_none()
            {
                out.push(format!("{label}: {said}."));
            }
            if let Some(said) = crate::alarms::problem(feed) {
                out.push(format!("{label}: {said}."));
            }
            if let Some(said) = crate::calendar::problem(feed) {
                out.push(format!("{label}: {said}."));
            }
            continue;
        }
        let with_scheme = format!("https://{feed}");
        let host = feed.split('/').next().unwrap_or("");
        out.push(if host.contains('.') && is_address(&with_scheme) {
            format!("{label}: \"{feed}\" is not an address: write \"{with_scheme}\".")
        } else {
            format!("{label}: \"{feed}\" is not an address of a feed.")
        });
    }
}

/// `Telegram.ApiUrl` that is no address.
fn api_url(telegram: &Value, path: &str, out: &mut Vec<String>) {
    let address = js::get(telegram, "ApiUrl");
    let variable = address.as_str().and_then(config::env_reference).is_some();
    if !address.is_null() && !variable && crate::rsshub::server(address).is_none() {
        out.push(format!(
            "{path}.ApiUrl is no http(s) address: https://api.telegram.org is used."
        ));
    }
}

/// Everything here for a config that loads. `shape` as it is written (its
/// variables not replaced), `channels` with them.
pub fn problems(shape: &Value, channels: &[Channel], env: &Env) -> Vec<String> {
    let mut out = Vec::new();
    variables(shape, "", env, &mut out);
    for channel in channels {
        addresses(shape, channel, &mut out);
    }
    for (name, value) in shape.as_object().into_iter().flatten() {
        if value.is_object() {
            continue;
        }
        let place = if CHANNEL.contains(&name.as_str()) && name != "Telegram" {
            "a channel or ChannelDefaults"
        } else if SETTINGS.contains(&name.as_str()) {
            "Settings"
        } else {
            continue;
        };
        out.push(format!("{name} is read nowhere: it belongs in {place}."));
    }
    names(js::get(shape, "Settings"), "Settings", SETTINGS, &mut out);
    let language = js::get(js::get(shape, "Settings"), "Language");
    if !language.is_null() && !["en", "pl"].map(Value::from).contains(language) {
        out.push("Settings.Language: posts are in \"en\" (English) or \"pl\" (Polish).".into());
    }
    let ends = js::get(js::get(shape, "Settings"), "GiveawayEnds");
    let hours = ends
        .as_f64()
        .filter(|hours| *hours > 0.0 && *hours <= 168.0);
    if hours.is_none() && !ends.is_null() && ends != false {
        out.push(
            "Settings.GiveawayEnds: how many hours before its end a free game is posted once more, e.g. 3 (at most 168)."
                .into(),
        );
    }
    let language = js::get(js::get(shape, "Settings"), "SteamLanguage");
    let known = language.as_str().and_then(crate::words::steam_number);
    if !language.is_null() && known.is_none() {
        let names = crate::words::STEAM.join(", ");
        out.push(format!("Settings.SteamLanguage: Steam knows {names}."));
    }
    let branch = js::get(js::get(shape, "Settings"), "UpdateBranch");
    let known = branch.as_str().and_then(crate::update::Branch::named);
    if !branch.is_null() && known.is_none() {
        out.push(
            "Settings.UpdateBranch: updates come from \"Main\" (releases) or \"Beta\".".into(),
        );
    }
    names(js::get(shape, "Telegram"), "Telegram", TELEGRAM, &mut out);
    api_url(js::get(shape, "Telegram"), "Telegram", &mut out);
    names(js::get(shape, "Proxy"), "Proxy", PROXY, &mut out);
    names(js::get(shape, "Solver"), "Solver", SOLVER, &mut out);
    let mut channel = |raw: &Value, path: &str| {
        names(raw, path, CHANNEL, &mut out);
        api_url(
            js::get(raw, "Telegram"),
            &format!("{path}.Telegram"),
            &mut out,
        );
        let filters = js::get(js::get(raw, "Filters"), "Feeds").as_object();
        for (feed, filters) in filters.into_iter().flatten() {
            let path = format!("{path}.Filters.Feeds.{feed}");
            names(filters, &path, FILTERS, &mut out);
        }
        let pings = js::get(raw, "Ping").as_array().into_iter().flatten();
        for (at, ping) in pings.enumerate() {
            names(ping, &format!("{path}.Ping[{at}]"), PING, &mut out);
        }
        for (name, known) in [
            ("Telegram", TELEGRAM),
            ("Filters", FILTERS),
            ("Ping", PING),
            ("QuietHours", QUIET),
            ("JsonWebhook", JSON_HOOK),
        ] {
            names(
                js::get(raw, name),
                &format!("{path}.{name}"),
                known,
                &mut out,
            );
        }
    };
    for name in ["ChannelDefaults", "DefaultChannel"] {
        channel(js::get(shape, name), name);
    }
    // A group whose channels nobody recognises (`"rss"`, `"webhook"`) too.
    let groups = shape.as_object().into_iter().flatten();
    for (group, value) in groups.filter(|(name, value)| {
        config::is_channel_group(name, value) || name.to_lowercase().starts_with("channels")
    }) {
        for (at, item) in value.as_array().into_iter().flatten().enumerate() {
            channel(item, &format!("{group}[{at}]"));
        }
        for (name, item) in value.as_object().into_iter().flatten() {
            channel(item, &format!("{group}.{name}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn problem(text: &str) -> String {
        let error = serde_json::from_str::<Value>(text).unwrap_err();
        json_problem(text, &error)
    }

    #[test]
    fn a_broken_file_says_what_to_do() {
        for (text, place, hint) in [
            ("", "line 1 column 0", "the file is empty"),
            ("{ \"a\": [1, 2,] }", "line 1 column 14", "delete the comma"),
            (
                "{\n  // moje kanały\n  \"a\": 1 }",
                "line 2 column 3",
                "no comments",
            ),
            ("{ \"a\": 1 # one\n}", "line 1 column 10", "no comments"),
            ("{ 'a': 1 }", "line 1 column 3", "double quotes"),
            ("{ „a”: 1 }", "line 1 column 3", "plain quotes"),
            ("{ \"a\": “b” }", "line 1 column 8", "plain quotes"),
            ("{ a: 1 }", "line 1 column 3", "in double quotes"),
            (
                "{ \"a\": 1\n  \"b\": 2 }",
                "line 2 column 3",
                "the end of the line above",
            ),
            ("{ \"a\" 1 }", "line 1 column 7", "a colon"),
            ("{ \"a\": [1", "line 1 column 9", "ends too early"),
            ("{ \"a\": 1 } }", "line 1 column 12", "one } too many"),
            ("{ \"a\": \"b }", "line 1 column 11", "a \" is missing"),
            (
                "{ \"a\": \"b\n, \"c\": 1 }",
                "line 2 column 0",
                "a \" is missing",
            ),
            (
                "{ \"a\": \"C:\\Program\" }",
                "line 1 column 12",
                "a backslash twice",
            ),
        ] {
            let said = problem(text);
            assert!(
                said.contains(place) && said.contains(hint),
                "{text}: {said}"
            );
        }
        // The line that is wrong may be the one with the token.
        let hook = "https://discord.com/api/webhooks/123456789012345678/abcdefghijklmnopqrstuvwxyz";
        for end in [",", " x", "\\x"] {
            let said = problem(&format!("{{ \"Webhook\": \"{hook}\"{end} }}"));
            assert!(
                !said.contains("webhooks") && !said.contains("xyz"),
                "{said}"
            );
        }
    }

    #[test]
    fn hours_before_the_end_of_a_giveaway() {
        let said = |hours: Value| {
            let shape = json!({ "Settings": { "GiveawayEnds": hours } });
            problems(&shape, &[], &Env::new())
        };
        for fine in [json!(3), json!(0.5), json!(168), json!(false), json!(null)] {
            assert_eq!(said(fine.clone()), [""; 0], "{fine}");
        }
        for wrong in [json!("3"), json!(0), json!(-1), json!(200), json!(true)] {
            assert_eq!(said(wrong.clone()).len(), 1, "{wrong}");
        }
    }

    #[test]
    fn a_branch_for_updates() {
        for (branch, wrong) in [
            (json!("Main"), 0),
            (json!("beta"), 0),
            (Value::Null, 0),
            (json!("nightly"), 1),
            (json!(true), 1),
        ] {
            let shape = json!({ "Settings": { "UpdateBranch": branch } });
            assert_eq!(problems(&shape, &[], &Env::new()).len(), wrong, "{branch}");
        }
    }

    #[test]
    fn a_mark_at_the_beginning_is_no_text() {
        let dir = std::env::temp_dir().join(format!("xfeeder-mark-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.json");
        let read = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            read_text(&path).map_err(|error| error.to_string())
        };
        assert_eq!(read(b"\xef\xbb\xbf{}"), Ok("{}".into()));
        assert_eq!(read(b"{}"), Ok("{}".into()));
        assert!(read(b"{ \"\xbfa\" }").unwrap_err().contains("UTF-8"));
        assert!(read_text(&dir.join("none")).is_err());
        std::fs::remove_dir_all(&dir).ok();
        let env = config::parse_dotenv(
            "\u{feff}A=1\nexport B=2\r\nexport  C = \"3\"\n# D=4\nexport=5\nexported F=6",
        );
        let mut found: Vec<_> = env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        found.sort();
        assert_eq!(found, ["A=1", "B=2", "C=3", "export=5"]);
    }

    #[test]
    fn a_name_that_stands_twice() {
        let text = r#"{ "channels": { "a": { "RSS": [], "RSS": [] }, "b": {}, "a": {} },
            "list": [{ "x": 1 }, { "x": { "y": 1, "y": 2, "y": 3 }, "x": 2 }] }"#;
        assert_eq!(
            repeated(text),
            [
                "channels.a.RSS is there twice; only the last one counts.",
                "channels.a is there twice; only the last one counts.",
                "list[1].x.y is there twice; only the last one counts.",
                "list[1].x is there twice; only the last one counts.",
            ]
        );
        assert!(repeated(r#"{ "a": { "x": 1 }, "b": { "x": 1 } }"#).is_empty());
        assert!(repeated("{").is_empty() && repeated("").is_empty());
    }

    fn found(config: &Value, env: &[(&str, &str)]) -> Vec<String> {
        let env: Env = (env.iter())
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let channels = config::collect_channels(&config::resolve_env(config, &env));
        problems(config, &channels, &env)
    }

    #[test]
    fn an_api_address_that_is_none() {
        let channel = |api: Value| json!({ "RSS": ["https://example.com/"], "Telegram": { "ChatID": "@a", "BotToken": "1:a", "ApiUrl": api } });
        let config = json!({ "Telegram": { "ApiUrl": "bot.example" }, "ChannelDefaults": { "Telegram": { "ApiUrl": "${API}" } },
            "channels": { "a": channel(json!("http://127.0.0.1:8081/")), "b": channel(json!("ftp://bot.example")) } });
        assert_eq!(
            found(&config, &[("API", "https://bot.example")]),
            [
                "Telegram.ApiUrl is no http(s) address: https://api.telegram.org is used.",
                "channels.b.Telegram.ApiUrl is no http(s) address: https://api.telegram.org is used.",
            ]
        );
        let channels = config::collect_channels(&config);
        let api = |at: usize| channels[at].telegram.as_ref().unwrap().api_url.clone();
        assert_eq!(api(0), "http://127.0.0.1:8081");
        assert_eq!(api(1), "https://api.telegram.org");
    }

    #[test]
    fn sites_that_have_no_feeds() {
        let config = |settings: Value| {
            json!({
                "Settings": settings,
                "channels": { "a": {
                    "RSS": ["https://x.com/nasa", "https://www.tiktok.com/@nasa", "https://example.com/"],
                    "Webhook": "https://discord.com/api/webhooks/1/x",
                } },
            })
        };
        assert_eq!(
            found(&config(json!({})), &[]),
            [
                "a: x.com has no feeds; with an RSSHub of your own: rsshub://twitter/user/nasa (Settings.RssHub).",
                "a: tiktok.com has no feeds.",
            ]
        );
        // Read as a list of links after all.
        let lists = json!({ "HtmlLists": { "https://www.tiktok.com/": { "Item": "a" } } });
        assert_eq!(found(&config(lists), &[]).len(), 1);
    }

    #[test]
    fn slips_that_would_do_nothing() {
        let hook = "https://discord.com/api/webhooks/1/x";
        let config = json!({
            "TimeChecker": 5,
            "FindFeeds": false,
            "note": "mine",
            "Settings": { "Logs": "true", "DropBrokenImage": false, "TimeChecker": 3, "logs": 1,
                          "PostText": 500, "SomethingElse": 1, "_Logs": 1 },
            "Telegram": { "BotToken": "${BOT}", "ChatId": 1, "Enabled": "false" },
            "ChannelDefaults": { "RequestSent": 3, "PostText": 5 },
            "channels": {
                "a": { "RSS": ["example.com/feed", "https://b.example/rss", "rsshub://x/y", "steampics://730", "just words"],
                       "webhook": hook, "Webhook": "$HOOK", "Filters": { "exclude": ["x"] } },
                "b": { "RSS": ["https://a.example"], "Webhook": "${HOOK}", "Slack": { "Webhook": "slack" },
                       "Comment": "x", "QuietHours": { "From": "23:00", "to": "7:00" } },
            },
            "channels2": [
                { "RSS": ["https://a.example"], "Webhok": hook, "Webhook": "discord.com/api/webhooks/1/x" },
                { "RSS": ["https://a.example"], "Webhook": "https://discord.com/channels/1/2", "ping": {} },
                { "RSS": ["https://a.example"], "Webhook": "https://ptb.discord.com/api/v10/webhooks/1/x?wait=true" },
                { "RSS": ["https://a.example"], "Webhook": "https://relay.example/x", "Webhok": 1, "JsonWebhook": "${NONE}" },
                { "RSS": ["https://a.example"], "Webhook": "https://discord.com/api/webhooks/1/${TOKEN}" },
            ],
        });
        let list = found(&config, &[("HOOK", hook), ("TOKEN", "t")]);
        assert_eq!(
            list,
            [
                "Telegram.BotToken: ${BOT} is not set in .env or the environment.",
                "channels.a.Webhook: $HOOK is read as text: write ${HOOK}.",
                "channels2[3].JsonWebhook: ${NONE} is not set in .env or the environment.",
                "channels2[4].Webhook: ${TOKEN} is not replaced inside a longer text: put the whole value into .env.",
                "a: Webhook is not an address (discord.com/api/webhooks/…).",
                "a: \"example.com/feed\" is not an address: write \"https://example.com/feed\".",
                "a: \"just words\" is not an address of a feed.",
                "b: Slack is not an address (https…).",
                "channels2#3: Webhook is not an address (discord.com/api/webhooks/…).",
                "channels2#4: Webhook is not the whole address of a Discord webhook (discord.com/api/webhooks/number/token).",
                "TimeChecker is read nowhere: it belongs in a channel or ChannelDefaults.",
                "FindFeeds is read nowhere: it belongs in Settings.",
                "Settings.Logs: write true without quotes.",
                "Settings.DropBrokenImage is read nowhere: did you mean DropBrokenImages?",
                "Settings.TimeChecker is read nowhere: it belongs in a channel or ChannelDefaults.",
                "Telegram.ChatId is read nowhere: did you mean ChatID?",
                "Telegram.Enabled: write false without quotes.",
                "ChannelDefaults.RequestSent is read nowhere: did you mean RequestSend?",
                "ChannelDefaults.PostText is read nowhere: it belongs in Settings.",
                "channels.a.Filters.exclude is read nowhere: did you mean Exclude?",
                "channels.b.QuietHours.to is read nowhere: did you mean To?",
                "channels2[1].ping is read nowhere: did you mean Ping?",
            ],
            "{list:#?}"
        );
    }

    #[test]
    fn a_county_that_does_not_exist() {
        let feeds = json!([
            "https://danepubliczne.imgw.pl/api/data/warningsmeteo#tczewski",
            "https://danepubliczne.imgw.pl/api/data/warningsmeteo#tczew,gdynia"
        ]);
        let hook = "https://discord.com/api/webhooks/1/x";
        let config = json!({ "channels": { "a": { "RSS": feeds, "Webhook": hook } } });
        assert_eq!(
            found(&config, &[]),
            [
                "a: \"tczew\" is no county or voivodeship of Poland, so https://danepubliczne.imgw.pl/api/data/warningsmeteo#tczew,gdynia is read as without it."
            ]
        );
    }

    #[test]
    fn names_in_the_wrong_case() {
        let config =
            json!({ "channels": { "a": { "rss": ["https://a.example"], "webhook": "x" } } });
        assert_eq!(
            found(&config, &[]),
            [
                "channels.a.rss is read nowhere: did you mean RSS?",
                "channels.a.webhook is read nowhere: did you mean Webhook?",
            ]
        );
    }

    #[test]
    fn the_example_has_only_its_placeholders() {
        let config: Value = serde_json::from_str(include_str!("../config.json.example")).unwrap();
        let env = config::parse_dotenv(include_str!("../.env.example"));
        let with = |webhook: &'static str| {
            let value = |name: &str| {
                if name.contains("WEBHOOK") {
                    webhook
                } else {
                    ""
                }
            };
            let env: Vec<_> = env.keys().map(|k| (k.as_str(), value(k))).collect();
            found(&config, &env)
        };
        assert_eq!(with("https://discord.com/api/webhooks/1/x"), [""; 0]);
        let list = with("https://discord.com/api/webhooks/ID/TOKEN");
        assert!(!list.is_empty());
        for text in list {
            assert!(text.contains("not the whole address"), "{text}");
        }
    }

    /// Every setting the docs list is known here, and the other way round.
    #[test]
    fn the_names_are_those_of_the_docs() {
        for docs in [
            include_str!("../docs/configuration.md"),
            include_str!("../docs/configuration.pl.md"),
        ] {
            let listed = |section: &str| -> Vec<&str> {
                let mut inside = false;
                let mut names = Vec::new();
                for line in docs.lines() {
                    if line.starts_with('#') {
                        inside = line.trim_start_matches('#').trim().starts_with(section);
                    } else if inside && line.starts_with("| `") {
                        let first = line.trim_start_matches("| ").split(" | ").next().unwrap();
                        names.extend(first.split('`').skip(1).step_by(2));
                    }
                }
                names
            };
            for (section, known, elsewhere) in [
                ("2.2 ", CHANNEL, &["ImageProxyHosts"][..]),
                ("4. ", SETTINGS, &[][..]),
                ("5. ", TELEGRAM, &[][..]),
                ("2.3 ", FILTERS, &[][..]),
                ("2.4 ", PING, &["Fields", "CaseSensitive"][..]),
                ("7. ", PROXY, &[][..]),
                ("10. ", SOLVER, &[][..]),
            ] {
                let names = listed(section);
                assert!(!names.is_empty(), "{section}");
                for name in &names {
                    assert!(known.contains(name), "{section}{name} is not known here");
                }
                for name in known {
                    assert!(
                        names.contains(name) || elsewhere.contains(name),
                        "{section}{name} is not in the docs"
                    );
                }
            }
        }
    }

    #[test]
    fn slips_are_counted() {
        for (a, b, expected) in [
            ("webhook", "webhook", 0),
            ("webhok", "webhook", 1),
            ("wehbook", "webhook", 1),
            ("timecheker", "timechecker", 1),
            ("", "abc", 3),
            ("kot", "pies", 4),
        ] {
            assert_eq!(slips(a, b), expected, "{a} {b}");
        }
        assert_eq!(meant("Tread", CHANNEL), Some("Thread"));
        assert_eq!(meant("URL", CHANNEL), Some("URLs"));
        assert_eq!(meant("Log", SETTINGS), Some("Logs"));
        assert_eq!(meant("id", CHANNEL), Some("ID"));
        assert_eq!(meant("ID2", CHANNEL), None);
        assert_eq!(meant("Name", CHANNEL), None);
        assert_eq!(meant("Notes", CHANNEL), None);
        assert_eq!(meant("Color", CHANNEL), None);
    }
}
