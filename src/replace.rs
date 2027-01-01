//! A channel's own corrections of its posts (channel `Replace`, also in
//! `ChannelDefaults`): what a site writes into every entry goes, or gets
//! other words.
//!
//! ```json
//! "Replace": [
//!   "czytaj całość w gsmManiaK.pl",
//!   { "Find": "/^Thumb Score: .*$/", "In": "text" },
//!   { "Find": "/^(.+) \\| Example News$/", "With": "$1", "In": "title" }
//! ]
//! ```
//!
//! A text alone is taken out. `Find` is a text, letter by letter, or a regular
//! expression written as `/…/`, whose `^` and `$` are the ends of a line; `With`
//! is what comes in its place (`$1`: the first group). The rules are for what
//! a post shows, and mentions (`Ping`) go by that, too. Filters, the history
//! and other feeds' entries are compared with what the site wrote, so a new
//! rule posts nothing again.
use std::borrow::Cow;
use std::sync::LazyLock;

use regex::{NoExpand, Regex, RegexBuilder};
use serde_json::{Value, json};

use crate::js::{self, get};

#[derive(Clone, Debug)]
struct Rule {
    find: Regex,
    /// `Find` was a text and no expression: a `$1` in `With` is a text, too.
    literal: bool,
    with: String,
    title: bool,
    text: bool,
}

/// The rules of a channel, in the order they are applied.
#[derive(Clone, Debug)]
pub struct Rules(Vec<Rule>);

/// Stands where something was taken out, until the line is tidied.
const GONE: char = '\0';

impl Rule {
    fn parse(raw: &Value) -> Result<Self, String> {
        let find = match raw {
            Value::String(text) => Some(text.as_str()),
            _ => get(raw, "Find").as_str(),
        };
        let find = find.filter(|find| !find.trim().is_empty());
        let Some(find) = find else {
            return Err("a rule is a text to take out or an object with \"Find\"".into());
        };
        let place = get(raw, "In");
        let (title, text) = match place.as_str() {
            None if place.is_null() => (true, true),
            Some("title") => (true, false),
            Some("text") => (false, true),
            _ => return Err(format!("\"In\" of {find} is \"title\" or \"text\"")),
        };
        let with = get(raw, "With");
        if !(with.is_null() || with.is_string()) {
            return Err(format!("\"With\" of {find} must be a text"));
        }
        let body = find.strip_prefix('/').and_then(|f| f.strip_suffix('/'));
        let body = body.filter(|body| !body.is_empty());
        let pattern = body.map_or_else(|| as_in_a_post(find), str::to_string);
        let regex = RegexBuilder::new(&pattern)
            .multi_line(true)
            .size_limit(1 << 20)
            .build()
            .map_err(|error| format!("invalid regex {find}: {error}"))?;
        Ok(Self {
            find: regex,
            literal: body.is_none(),
            with: with.as_str().unwrap_or_default().to_string(),
            title,
            text,
        })
    }

    fn apply<'a>(&self, text: &'a str) -> Cow<'a, str> {
        if self.with.is_empty() {
            let gone = GONE.to_string();
            self.find.replace_all(text, NoExpand(&gone))
        } else if self.literal {
            self.find.replace_all(text, NoExpand(&self.with))
        } else {
            self.find.replace_all(text, self.with.as_str())
        }
    }
}

/// An expression for a text as it may stand in a post: some signs have a
/// backslash before them there (`\[amazon.com\]`), and some do not.
fn as_in_a_post(text: &str) -> String {
    let mut pattern = String::new();
    for sign in text.chars() {
        if "\\*_~|`[]<".contains(sign) {
            pattern += r"\\?";
        }
        pattern += &regex::escape(sign.encode_utf8(&mut [0; 4]));
    }
    pattern
}

/// The text without the marks of what was taken out, and without lines that
/// had nothing else. A link of which the words are gone goes with them: its
/// brackets and its address were left to read.
fn tidy(text: &str) -> String {
    static WORDLESS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[[\s*_~]*\x00[\s*_~\x00]*\]\([^()\s]*\)").expect("static regex")
    });
    let gone = GONE.to_string();
    let mut lines = Vec::new();
    for line in text.split('\n') {
        if !line.contains(GONE) {
            lines.push(Cow::Borrowed(line));
            continue;
        }
        let line = WORDLESS.replace_all(line, NoExpand(&gone));
        // "has it [amazon.com]." is "has it.", and not "has it ."
        let mut parts = line.split(GONE);
        let mut rest = parts.next().unwrap_or_default().to_string();
        for part in parts {
            if !rest.is_empty() && !rest.ends_with(' ') {
                let opens = rest.ends_with(['[', '(']);
                rest += if opens { part.trim_start() } else { part };
                continue;
            }
            rest.truncate(rest.trim_end().len());
            let closes = part.starts_with(['.', ',', ';', ':', '!', '?', ')']);
            let part = part.trim_start();
            if !(rest.is_empty() || part.is_empty() || closes) {
                rest.push(' ');
            }
            rest += part;
        }
        let rest = rest.replace("****", "");
        if rest.chars().any(char::is_alphanumeric) {
            lines.push(Cow::Owned(rest.trim_end().to_string()));
        }
    }
    let mut text = lines.join("\n");
    while text.contains("\n\n\n") {
        text = text.replace("\n\n\n", "\n\n");
    }
    text.trim_matches('\n').to_string()
}

impl Rules {
    /// Reads `Replace`: a list of rules, or one. What cannot be used is
    /// reported and left out.
    pub fn parse(raw: &Value) -> (Option<Self>, Vec<String>) {
        let list = match raw {
            Value::Null => return (None, Vec::new()),
            Value::Array(list) => list.as_slice(),
            one => std::slice::from_ref(one),
        };
        let (mut rules, mut problems) = (Vec::new(), Vec::new());
        for raw in list {
            match Rule::parse(raw) {
                Ok(rule) => rules.push(rule),
                Err(problem) => problems.push(format!("Replace: {problem}")),
            }
        }
        ((!rules.is_empty()).then_some(Self(rules)), problems)
    }

    /// `found`: what the rules were for, if somebody wants to know.
    fn all(
        &self,
        text: &str,
        wanted: fn(&Rule) -> bool,
        mut found: Option<&mut Vec<String>>,
    ) -> Option<String> {
        let mut now = Cow::Borrowed(text);
        for rule in self.0.iter().filter(|rule| wanted(rule)) {
            if let Some(found) = found.as_deref_mut() {
                found.extend(rule.find.find_iter(&now).map(|m| m.as_str().to_string()));
            }
            if let Cow::Owned(changed) = rule.apply(&now) {
                now = Cow::Owned(changed);
            }
        }
        match now {
            Cow::Owned(changed) => Some(tidy(&changed)).filter(|now| now != text),
            Cow::Borrowed(_) => None,
        }
    }

    /// The words in the title and texts of an entry that the rules are for,
    /// each once.
    pub fn found(&self, entry: &Value) -> Vec<String> {
        let mut found = Vec::new();
        let text = |name: &str| js::to_string_or_empty(get(entry, name));
        self.all(&text("title"), |rule| rule.title, Some(&mut found));
        self.all(&text("contentText"), |rule| rule.text, Some(&mut found));
        self.all(&text("contentSnippet"), |rule| rule.text, Some(&mut found));
        let mut seen = std::collections::HashSet::new();
        found.retain(|text| seen.insert(text.clone()));
        found
    }

    /// The entry as its post shows it, `None` when no rule applies. A title of
    /// which nothing would be left stays.
    pub fn applied(&self, entry: &Value) -> Option<Value> {
        let field = |name: &str, wanted: fn(&Rule) -> bool| {
            let text = get(entry, name).as_str()?;
            Some((name.to_string(), self.all(text, wanted, None)?))
        };
        let changed: Vec<(String, String)> = [
            field("title", |rule| rule.title).filter(|(_, title)| !title.trim().is_empty()),
            field("contentText", |rule| rule.text),
            field("contentSnippet", |rule| rule.text),
        ]
        .into_iter()
        .flatten()
        .collect();
        if changed.is_empty() {
            return None;
        }
        let mut entry = entry.clone();
        for (name, text) in changed {
            entry[name] = json!(text);
        }
        Some(entry)
    }
}

/// The rules of a channel's settings.
pub fn of(channel_raw: &Value) -> Option<Rules> {
    Rules::parse(js::get(channel_raw, "Replace")).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(raw: Value) -> Rules {
        let (rules, problems) = Rules::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        rules.unwrap()
    }

    #[test]
    fn what_a_site_writes_into_every_entry() {
        let rules = rules(json!([
            "czytaj całość w gsmManiaK.pl",
            { "Find": "/^Thumb Score: .*$/", "In": "text" },
            "[amazon.com]",
            { "Find": "Read more", "With": "Czytaj dalej" },
            { "Find": "/^(.+) \\| Example News$/", "With": "$1", "In": "title" },
        ]));
        let entry = |title: &str, text: &str| json!({ "title": title, "contentText": text });
        let shown = |entry: &Value| {
            let now = rules.applied(entry).unwrap_or_else(|| entry.clone());
            (
                now["title"].as_str().unwrap().to_string(),
                now["contentText"].as_str().unwrap().to_string(),
            )
        };
        let pair = |title: &str, text: &str| (title.to_string(), text.to_string());
        assert_eq!(
            shown(&entry(
                "Moto G88",
                "One.\nczytaj całość w gsmManiaK.pl\nTwo."
            )),
            pair("Moto G88", "One.\nTwo.")
        );
        assert_eq!(
            shown(&entry(
                "Soap $6.50",
                "Thumb Score: +16\n\n[Amazon](https://slickdeals.net/c?1) \\[amazon.com\\] has it [amazon.com]."
            )),
            pair("Soap $6.50", "[Amazon](https://slickdeals.net/c?1) has it.")
        );
        assert_eq!(
            shown(&entry("Rain | Example News", "It rains. Read more")),
            pair("Rain", "It rains. Czytaj dalej")
        );
        // The rule is for titles only; a text without anything of it.
        let same = entry("Rain", "Rain | Example News\n\n\n\nNew");
        assert!(rules.applied(&same).is_none());
    }

    #[test]
    fn what_is_left_is_tidy() {
        let all = rules(json!({ "Find": "/Advertisement/" }));
        let text = |text: &str| {
            all.applied(&json!({ "contentText": text })).unwrap()["contentText"].clone()
        };
        assert_eq!(text("A\n\nAdvertisement\n\nB"), "A\n\nB");
        assert_eq!(text("Advertisement\nA"), "A");
        assert_eq!(text("• Advertisement\n• B"), "• B");
        assert_eq!(text("A Advertisement B"), "A B");
        assert_eq!(text("A\n ◦ B Advertisement (C)"), "A\n ◦ B (C)");
        assert_eq!(text("Advertisement"), "");
        // The words of a link (gsmmaniak.pl), all of them or some.
        let link = "A\n[**Advertisement**](https://a.example/1)\nB";
        assert_eq!(text(link), "A\nB");
        let link = "See [Advertisement](https://a.example/1), [B](https://a.example/2).";
        assert_eq!(text(link), "See, [B](https://a.example/2).");
        let link = "[Advertisement of A](https://a.example/1)";
        assert_eq!(text(link), "[of A](https://a.example/1)");
        let entry = json!({ "title": "Advertisement: A", "contentText": "B" });
        assert_eq!(all.found(&entry), ["Advertisement"]);
        // Not a post without a title.
        assert!(all.applied(&json!({ "title": "Advertisement" })).is_none());
        // Telegram's short text has its own field.
        let entry = json!({ "title": "T", "contentSnippet": "A. Advertisement" });
        assert_eq!(all.applied(&entry).unwrap()["contentSnippet"], "A.");
    }

    #[test]
    fn rules_that_cannot_be_used() {
        let (rules, problems) = Rules::parse(&json!([
            "ok", "", 5, { "With": "x" }, { "Find": "/(/" }, { "Find": "a", "In": "author" },
            { "Find": "a", "With": 1 },
        ]));
        assert_eq!(rules.unwrap().0.len(), 1);
        assert_eq!(problems.len(), 6, "{problems:?}");
        assert!(problems[3].contains("invalid regex"), "{}", problems[3]);
        assert!(Rules::parse(&Value::Null).0.is_none());
        assert!(of(&json!({ "Replace": "Advertisement" })).is_some());
        assert!(of(&json!({})).is_none());
    }
}
