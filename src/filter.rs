//! Per-channel entry filters (`Filters` in a channel or `ChannelDefaults`).
//!
//! ```json
//! "Filters": {
//!   "Include": ["patch notes", "/\\bv\\d+\\.\\d+/"],
//!   "Exclude": ["sponsored"],
//!   "Fields": ["title", "contentSnippet", "categories"],
//!   "CaseSensitive": false,
//!   "MaxAgeHours": 72,
//!   "MaxPrice": 50,
//!   "MinDiscount": 60,
//!   "SkipExpired": true,
//!   "Feeds": { "pepper.pl": { "MaxPrice": 100 } }
//! }
//! ```
//!
//! A pattern is a plain substring, or a regular expression when written as
//! `/…/`, matched against each field value separately (`^`/`$` anchor to
//! one title, text or category). An object has a pattern for each field that
//! it names, `{ "title": "steam deck", "author": "/^Valve$/" }`, and fits when
//! all of them do. An entry passes when it matches at least one `Include` pattern (or
//! `Include` is empty), matches no `Exclude` pattern and, with `MaxAgeHours`,
//! is not older than that. Entries without a date are never dropped by age,
//! and those that name no price or no discount not by these (`bargain.rs`).
//! `Feeds` has further filters for the feeds with a text in their address.

use regex::{Regex, RegexBuilder};
use serde_json::Value;

use crate::js;

const DEFAULT_FIELDS: [&str; 3] = ["title", "contentSnippet", "categories"];
const KNOWN_FIELDS: [&str; 7] = [
    "title",
    "contentSnippet",
    "content",
    "categories",
    "author",
    "link",
    "guid",
];

#[derive(Clone, Debug)]
enum Pattern {
    Text(String),
    Regex(Regex),
}

impl Pattern {
    fn read(text: &str, case_sensitive: bool) -> Result<Self, String> {
        let regex_body = text
            .strip_prefix('/')
            .and_then(|rest| rest.strip_suffix('/'))
            .filter(|body| !body.is_empty());
        Ok(match regex_body {
            Some(body) => Self::Regex(
                RegexBuilder::new(body)
                    .case_insensitive(!case_sensitive)
                    .size_limit(1 << 20)
                    .build()
                    .map_err(|error| format!("invalid regex {text}: {error}"))?,
            ),
            None if case_sensitive => Self::Text(text.to_string()),
            None => Self::Text(text.to_lowercase()),
        })
    }

    /// The place where a text has it: the end of what stands before, itself,
    /// the beginning of what comes after, all of one line.
    fn around(&self, text: &str, case_sensitive: bool) -> Option<[String; 3]> {
        const BEFORE: usize = 70;
        const AFTER: usize = 100;
        let own;
        let regex = match self {
            Self::Regex(regex) => regex,
            Self::Text(text) => {
                own = RegexBuilder::new(&regex::escape(text))
                    .case_insensitive(!case_sensitive)
                    .build()
                    .ok()?;
                &own
            }
        };
        let found = regex.find(text).filter(|found| !found.is_empty())?;
        // The whole word: "vulnerab" stands for "vulnerabilities".
        let letter = |c: char| c.is_alphanumeric();
        let start = text[..found.start()].trim_end_matches(letter).len();
        let rest = text[found.end()..].trim_start_matches(letter).len();
        let end = text.len() - rest;
        let before = text[..start].rsplit('\n').next()?;
        let after = text[end..].split('\n').next()?;
        // Whole words, and a sign where the line goes on.
        let mut from = before.len();
        for (at, _) in before.rmatch_indices(char::is_whitespace) {
            if before[at..].chars().count() > BEFORE {
                break;
            }
            from = at;
        }
        let whole = before.chars().count() <= BEFORE;
        let before = match whole {
            true => before.trim_start().to_string(),
            false => format!("…{}", before[from..].trim_start()),
        };
        let mut to = 0;
        for (at, _) in after.match_indices(char::is_whitespace) {
            if after[..at].chars().count() > AFTER {
                break;
            }
            to = at;
        }
        let whole = after.chars().count() <= AFTER;
        let after = match whole {
            true => after.trim_end().to_string(),
            false => format!(
                "{}…",
                after[..to].trim_end_matches([' ', ',', '.', ';', ':'])
            ),
        };
        Some([before, text[start..end].to_string(), after])
    }

    fn is_in(&self, values: &[String]) -> bool {
        values.iter().any(|value| match self {
            Self::Text(text) => value.contains(text.as_str()),
            Self::Regex(regex) => regex.is_match(value),
        })
    }
}

impl std::fmt::Display for Pattern {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => write!(out, "\"{text}\""),
            Self::Regex(regex) => write!(out, "/{regex}/"),
        }
    }
}

/// An item of `Include` or `Exclude`.
#[derive(Clone, Debug)]
enum Rule {
    /// In any of `Fields`.
    Any(Pattern),
    /// For each field one of its patterns.
    All(Vec<(&'static str, Vec<Pattern>)>),
}

impl Rule {
    fn read(item: &Value, case_sensitive: bool) -> Result<Self, String> {
        let Some(fields) = item.as_object() else {
            let text = item.as_str().ok_or("an item is a text or an object")?;
            return Pattern::read(text, case_sensitive).map(Self::Any);
        };
        let of_field = |(name, texts): (&String, &Value)| {
            let field = KNOWN_FIELDS.iter().find(|known| *known == name);
            let field = field.ok_or_else(|| unknown_field(name))?;
            let patterns = strings(texts);
            let patterns = patterns.iter().map(|t| Pattern::read(t, case_sensitive));
            let patterns = patterns.collect::<Result<Vec<_>, _>>()?;
            match patterns.is_empty() {
                true => Err(format!("no pattern for \"{name}\"")),
                false => Ok((*field, patterns)),
            }
        };
        let fields = fields.iter().map(of_field).collect::<Result<Vec<_>, _>>()?;
        match fields.is_empty() {
            true => Err("an object names at least one field".into()),
            false => Ok(Self::All(fields)),
        }
    }
}

impl std::fmt::Display for Rule {
    fn fmt(&self, out: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let fields = match self {
            Self::Any(pattern) => return pattern.fmt(out),
            Self::All(fields) => fields.iter().map(|(field, patterns)| {
                let patterns: Vec<String> = patterns.iter().map(Pattern::to_string).collect();
                format!("{field}: {}", patterns.join(" / "))
            }),
        };
        write!(out, "{{ {} }}", fields.collect::<Vec<_>>().join(", "))
    }
}

fn unknown_field(name: &str) -> String {
    format!(
        "unknown field \"{name}\" (known: {})",
        KNOWN_FIELDS.join(", ")
    )
}

#[derive(Clone, Debug, Default)]
pub struct Filter {
    include: Vec<Rule>,
    exclude: Vec<Rule>,
    fields: Vec<String>,
    case_sensitive: bool,
    max_age_hours: Option<f64>,
    max_price: Option<f64>,
    min_discount: Option<f64>,
    skip_expired: bool,
    /// `ShowMatch`: a post shows where its text has what `Include` asked for.
    show_match: bool,
    /// Further ones for the feeds whose address contains the text.
    feeds: Vec<(String, Self)>,
}

fn strings(value: &Value) -> Vec<String> {
    match value {
        Value::String(text) => vec![text.clone()],
        Value::Array(items) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect(),
        _ => Vec::new(),
    }
    .into_iter()
    .filter(|s| !s.trim().is_empty())
    .collect()
}

impl Filter {
    /// Parse a `Filters` object. Returns `None` when nothing is configured;
    /// problems (bad regex, unknown field, bad age) are returned as messages
    /// and the offending part is ignored.
    pub fn parse(raw: &Value) -> (Option<Self>, Vec<String>) {
        let mut problems = Vec::new();
        if raw.is_null() {
            return (None, problems);
        }
        if !raw.is_object() {
            problems.push("Filters must be an object".into());
            return (None, problems);
        }
        let case_sensitive = js::get(raw, "CaseSensitive") == &Value::Bool(true);
        // A rule with a mistake is left out whole: one of its fields less, and
        // an `Exclude` would take more than it was meant to.
        let mut rules = |kind: &str| -> Vec<Rule> {
            let raw = js::get(raw, kind);
            let blank = |item: &Value| item.as_str().is_some_and(|text| text.trim().is_empty());
            let mut rules = Vec::new();
            let items = match raw {
                Value::Null => &[],
                Value::Array(items) => items.as_slice(),
                one => std::slice::from_ref(one),
            };
            for item in items.iter().filter(|item| !blank(item)) {
                match Rule::read(item, case_sensitive) {
                    Ok(rule) => rules.push(rule),
                    Err(problem) => problems.push(format!("Filters.{kind}: {problem}")),
                }
            }
            rules
        };
        let include = rules("Include");
        let exclude = rules("Exclude");
        let mut fields = strings(js::get(raw, "Fields"));
        for field in &fields {
            if !KNOWN_FIELDS.contains(&field.as_str()) {
                problems.push(format!("Filters.Fields: {}", unknown_field(field)));
            }
        }
        fields.retain(|f| KNOWN_FIELDS.contains(&f.as_str()));
        if fields.is_empty() {
            fields = DEFAULT_FIELDS.map(String::from).to_vec();
        }
        let mut positive = |key: &str, most: f64, what: &str| match js::get(raw, key) {
            Value::Null => None,
            other => {
                let number = other.as_f64().filter(|n| *n > 0.0 && *n <= most);
                if number.is_none() {
                    problems.push(format!("Filters.{key} must be {what}"));
                }
                number
            }
        };
        let max_age_hours = positive("MaxAgeHours", f64::MAX, "a positive number");
        let max_price = positive("MaxPrice", f64::MAX, "a positive number");
        let min_discount = positive("MinDiscount", 100.0, "a number of percent, 1 to 100");
        let numbers = [max_age_hours, max_price, min_discount];
        let skip_expired = js::get(raw, "SkipExpired") == &Value::Bool(true);
        let mut feeds = Vec::new();
        for (text, more) in js::get(raw, "Feeds").as_object().into_iter().flatten() {
            let mut more = more.clone();
            if let Some(more) = more.as_object_mut() {
                // (Not more of them inside.)
                more.shift_remove("Feeds");
                for shared in ["Fields", "CaseSensitive"] {
                    let own = js::get(raw, shared);
                    if !own.is_null() {
                        more.entry(shared).or_insert_with(|| own.clone());
                    }
                }
            }
            let (more, wrong) = Self::parse(&more);
            let place = format!("Filters.Feeds.{text}");
            problems.extend(wrong.iter().map(|p| p.replacen("Filters", &place, 1)));
            feeds.extend(more.map(|more| (text.clone(), more)));
        }
        let nothing = include.is_empty() && exclude.is_empty() && numbers == [None; 3];
        if nothing && !skip_expired && feeds.is_empty() {
            return (None, problems);
        }
        (
            Some(Self {
                include,
                exclude,
                fields,
                case_sensitive,
                max_age_hours,
                max_price,
                min_discount,
                skip_expired,
                show_match: js::get(raw, "ShowMatch") == &Value::Bool(true),
                feeds,
            }),
            problems,
        )
    }

    /// Every value of the searched fields on its own (each category separately),
    /// so `^` and `$` in a pattern anchor to one value: `/^Build$/` matches
    /// the category `Build` but not `Branch build`.
    fn haystack<'a>(&self, entry: &Value, fields: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut out = Vec::new();
        for field in fields {
            let value = js::get(entry, field);
            let parts: Vec<String> = match value {
                Value::Array(items) => items.iter().map(js::to_string_or_empty).collect(),
                Value::Null => Vec::new(),
                other => vec![js::to_string_or_empty(other)],
            };
            for part in parts {
                out.push(if self.case_sensitive {
                    part
                } else {
                    part.to_lowercase()
                });
            }
        }
        out
    }

    /// The filter itself and what `Feeds` adds for this feed.
    fn of_feed(&self, source: &str) -> impl Iterator<Item = &Self> {
        let more = self.feeds.iter();
        let more = more.filter(move |(text, _)| source.contains(text.as_str()));
        std::iter::once(self).chain(more.map(|(_, filter)| filter))
    }

    /// The texts of `Feeds`, each in the address of one of them.
    pub fn for_feeds(&self) -> impl Iterator<Item = &str> {
        self.feeds.iter().map(|(text, _)| text.as_str())
    }

    /// What holds an entry back, if anything does. `now_ms` is passed in so
    /// tests are deterministic.
    fn holds_back(&self, entry: &Value, now_ms: i64) -> Option<Reason<'_>> {
        // (What waits for a digest is as old as it was when it came in.)
        let looked_at = crate::held::looked_at(entry, now_ms);
        if let Some(hours) = self.max_age_hours
            && let Some(date) = js::get(entry, "isoDate").as_str()
            && let Ok(date) = chrono::DateTime::parse_from_rfc3339(date)
            && (looked_at - date.timestamp_millis()) as f64 > hours * 3_600_000.0
        {
            return Some(Reason::Old(hours));
        }
        if let Some(reason) = self.costs_too_much(entry) {
            return Some(reason);
        }
        if self.skip_expired && crate::bargain::is_over(entry, now_ms) {
            return Some(Reason::Over);
        }
        if self.include.is_empty() && self.exclude.is_empty() {
            return None;
        }
        let haystack = self.haystack(entry, self.fields.iter().map(String::as_str));
        let fits = |rule: &&Rule| match rule {
            Rule::Any(pattern) => pattern.is_in(&haystack),
            Rule::All(fields) => fields.iter().all(|(field, patterns)| {
                let values = self.haystack(entry, std::iter::once(*field));
                patterns.iter().any(|pattern| pattern.is_in(&values))
            }),
        };
        if !self.include.is_empty() && !self.include.iter().any(|rule| fits(&rule)) {
            return Some(Reason::NotIncluded);
        }
        self.exclude.iter().find(fits).map(Reason::Excluded)
    }

    fn costs_too_much(&self, entry: &Value) -> Option<Reason<'_>> {
        if self.max_price.is_none() && self.min_discount.is_none() {
            return None;
        }
        let said = crate::bargain::of(entry);
        let dear = self.max_price.zip(said.price);
        let little = self.min_discount.zip(said.off);
        if let Some((most, price)) = dear.filter(|(most, price)| price > most) {
            return Some(Reason::Dear(price, most));
        }
        let (least, off) = little.filter(|(least, off)| off < least)?;
        Some(Reason::Little(off, least))
    }

    /// The words around what `Include` found in an entry, with that in the
    /// middle. `None` when the title has it, and says so by itself.
    pub fn found(&self, entry: &Value, source: &str) -> Option<[String; 3]> {
        let mut around = None;
        for filter in self.of_feed(source) {
            for rule in &filter.include {
                match filter.found_by(rule, entry) {
                    Found::InTitle => return None,
                    Found::At(place) if around.is_none() => around = Some(place),
                    Found::At(_) | Found::Not => {}
                }
            }
        }
        // (The title was not among the fields that were looked at.)
        let title = js::to_string_or_empty(js::get(entry, "title")).to_lowercase();
        around.filter(|[_, found, _]| !title.contains(&found.to_lowercase()))
    }

    fn found_by(&self, rule: &Rule, entry: &Value) -> Found {
        let (whole, parts): (bool, Vec<(&str, &[Pattern])>) = match rule {
            Rule::Any(pattern) => {
                let fields = self.fields.iter().map(String::as_str);
                let pattern = std::slice::from_ref(pattern);
                (false, fields.map(|field| (field, pattern)).collect())
            }
            // (The title says one part, the text the other.)
            Rule::All(fields) => (
                true,
                fields.iter().map(|(f, p)| (*f, p.as_slice())).collect(),
            ),
        };
        let mut place = Found::Not;
        for (field, patterns) in parts {
            let values = self.haystack(entry, std::iter::once(field));
            if !patterns.iter().any(|pattern| pattern.is_in(&values)) {
                if whole {
                    return Found::Not;
                }
                continue;
            }
            if field == "title" && !whole {
                return Found::InTitle;
            }
            if matches!(place, Found::Not) && ["contentSnippet", "categories"].contains(&field) {
                let texts = match js::get(entry, field) {
                    Value::Array(items) => items.iter().map(js::to_string_or_empty).collect(),
                    text => vec![js::to_string_or_empty(text)],
                };
                let mut found = texts.iter().flat_map(|text| {
                    let mut patterns = patterns.iter();
                    patterns.find_map(|pattern| pattern.around(text, self.case_sensitive))
                });
                place = found.next().map_or(Found::Not, Found::At);
            }
        }
        place
    }

    /// `ShowMatch`: the entry with a first line of its text that has what was
    /// asked for, in bold, and what stands around it.
    pub fn with_match(&self, entry: &Value, source: &str) -> Option<Value> {
        if !self.of_feed(source).any(|filter| filter.show_match) {
            return None;
        }
        let [before, found, after] = self.found(entry, source)?;
        let mut entry = entry.clone();
        let plain = format!("🔎 {before}{found}{after}");
        let marked = [&before, &found, &after].map(|text| crate::text::escape_markdown(text));
        let marked = format!("🔎 {}**{}**{}", marked[0], marked[1], marked[2]);
        for (field, line) in [("contentText", marked), ("contentSnippet", plain)] {
            if let Some(text) = js::get(&entry, field).as_str() {
                entry[field] = Value::String(format!("{line}\n{text}").trim_end().into());
            }
        }
        Some(entry)
    }

    /// Whether the page of a deal, read with `FullText`, says what the feed
    /// did not: that it costs too much, is too little off, or over.
    pub fn turns_down(&self, entry: &Value, source: &str, now_ms: i64) -> bool {
        self.of_feed(source).any(|filter| {
            filter.costs_too_much(entry).is_some()
                || filter.skip_expired && crate::bargain::is_over(entry, now_ms)
        })
    }

    pub fn accepts(&self, entry: &Value, source: &str, now_ms: i64) -> bool {
        self.of_feed(source)
            .all(|filter| filter.holds_back(entry, now_ms).is_none())
    }

    /// Why an entry is not posted, and by what (`xfeeder preview --channel`,
    /// the dashboard).
    pub fn why_not(
        &self,
        entry: &Value,
        source: &str,
        now_ms: i64,
    ) -> Option<(&'static str, String)> {
        let mut filters = self.of_feed(source);
        Some(
            match filters.find_map(|filter| filter.holds_back(entry, now_ms))? {
                Reason::Old(hours) => ("older than", format!("{hours} h")),
                Reason::Dear(price, most) => ("costs more than", format!("{most} ({price})")),
                Reason::Little(off, least) => ("less off than", format!("{least}% ({off}%)")),
                Reason::Over => ("is over", String::new()),
                Reason::NotIncluded => ("no Include fits", String::new()),
                Reason::Excluded(rule) => ("left out by Exclude", rule.to_string()),
            },
        )
    }
}

/// Where a rule of `Include` found something.
enum Found {
    Not,
    InTitle,
    At([String; 3]),
}

/// What holds an entry back.
enum Reason<'a> {
    Old(f64),
    /// What it costs, and the most it may.
    Dear(f64, f64),
    /// The discount, and the least it may be.
    Little(f64, f64),
    Over,
    NotIncluded,
    Excluded(&'a Rule),
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: i64 = 1_800_000_000_000;

    fn iso(hours_ago: i64) -> String {
        chrono::DateTime::from_timestamp_millis(NOW - hours_ago * 3_600_000)
            .unwrap()
            .to_rfc3339()
    }

    #[test]
    fn empty_config_is_none() {
        assert!(Filter::parse(&Value::Null).0.is_none());
        assert!(Filter::parse(&json!({ "Include": [] })).0.is_none());
    }

    #[test]
    fn include_exclude_substring_case_insensitive() {
        let (filter, problems) = Filter::parse(&json!({
            "Include": ["Patch Notes", "update"], "Exclude": "sponsored"
        }));
        assert!(problems.is_empty());
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "title": "New PATCH notes" }), "", NOW));
        assert!(filter.accepts(&json!({ "title": "x", "categories": ["Update"] }), "", NOW));
        assert!(!filter.accepts(&json!({ "title": "Update (Sponsored)" }), "", NOW));
        assert!(!filter.accepts(&json!({ "title": "Other news" }), "", NOW));
        // `link` is not searched by default.
        assert!(!filter.accepts(
            &json!({ "title": "x", "link": "https://a/update" }),
            "",
            NOW
        ));
    }

    #[test]
    fn why_an_entry_is_left_out() {
        let raw = json!({ "Include": ["patch"], "Exclude": ["Sponsored", "/\\bbeta\\b/"], "MaxAgeHours": 48 });
        let filter = Filter::parse(&raw).0.unwrap();
        for (title, hours, why) in [
            ("Patch 1.2", 1, None),
            ("Patch 1.2", 50, Some(("older than", "48 h"))),
            ("News", 1, Some(("no Include fits", ""))),
            (
                "Patch (sponsored)",
                1,
                Some(("left out by Exclude", "\"sponsored\"")),
            ),
            (
                "Patch 2 Beta",
                1,
                Some(("left out by Exclude", "/\\bbeta\\b/")),
            ),
        ] {
            let entry = json!({ "title": title, "isoDate": iso(hours) });
            let said = filter.why_not(&entry, "", NOW);
            assert_eq!(said.as_ref().map(|(why, by)| (*why, by.as_str())), why);
            assert_eq!(filter.accepts(&entry, "", NOW), why.is_none());
        }
    }

    #[test]
    fn regex_and_case_sensitive() {
        let (filter, _) = Filter::parse(&json!({
            "Include": ["/\\bv\\d+\\.\\d+/"], "CaseSensitive": true, "Exclude": ["BETA"]
        }));
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "title": "Release v2.10 beta" }), "", NOW));
        assert!(!filter.accepts(&json!({ "title": "Release v2.10 BETA" }), "", NOW));
        assert!(!filter.accepts(&json!({ "title": "Release 2" }), "", NOW));
    }

    #[test]
    fn bad_parts_are_reported_and_ignored() {
        let (filter, problems) = Filter::parse(&json!({
            "Include": ["/(/"], "Exclude": ["x"], "Fields": ["nope"], "MaxAgeHours": -1
        }));
        assert_eq!(problems.len(), 3, "{problems:?}");
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "title": "a" }), "", NOW));
        assert!(!filter.accepts(&json!({ "title": "x" }), "", NOW));
    }

    #[test]
    fn a_pattern_for_each_field() {
        let raw = json!({
            "Include": [{ "title": ["steam deck", "rog ally"], "categories": "/^hardware$/" }, "firmware"],
            "Exclude": [{ "author": "press", "contentSnippet": "/sponsored|affiliate/" }],
        });
        let (filter, problems) = Filter::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = filter.unwrap();
        for (entry, why) in [
            (
                json!({ "title": "New Steam Deck", "categories": ["Hardware"] }),
                None,
            ),
            (
                json!({ "title": "ROG Ally X", "categories": ["News", "Hardware"] }),
                None,
            ),
            // One of the fields is not enough.
            (
                json!({ "title": "Steam Deck sale", "categories": ["Deals"] }),
                Some("no Include fits "),
            ),
            (
                json!({ "title": "Ryzen", "categories": ["Hardware"] }),
                Some("no Include fits "),
            ),
            (
                json!({ "title": "Firmware 2", "author": "Press", "contentSnippet": "Fixes." }),
                None,
            ),
            (
                json!({ "title": "Firmware 2", "author": "Press", "contentSnippet": "Sponsored." }),
                Some(
                    "left out by Exclude { author: \"press\", contentSnippet: /sponsored|affiliate/ }",
                ),
            ),
        ] {
            let said = filter.why_not(&entry, "", NOW);
            let said = said.map(|(why, by)| format!("{why} {by}"));
            assert_eq!(said.as_deref(), why, "{entry}");
        }
        for (rule, problem) in [
            (json!({ "titel": "x" }), "unknown field \"titel\""),
            (
                json!({ "title": "x", "author": "/(/" }),
                "invalid regex /(/",
            ),
            (json!({ "title": [] }), "no pattern for \"title\""),
            (json!({}), "an object names at least one field"),
            (json!(5), "an item is a text or an object"),
        ] {
            let (filter, problems) = Filter::parse(&json!({ "Exclude": [rule] }));
            assert!(filter.is_none() && problems.len() == 1);
            assert!(
                problems[0].starts_with(&format!("Filters.Exclude: {problem}")),
                "{problems:?}"
            );
        }
    }

    #[test]
    fn where_the_word_stands() {
        let cable =
            "Zestaw dwóch kabli.\nKompatybilny z laptopami, STEAM DECK, ROG Ally i telefonem.";
        let long = format!("{}Steam Deck {}", "słowo ".repeat(30), "dalej, ".repeat(30));
        let include =
            json!(["steam deck", { "title": "linux", "contentSnippet": "/backdoor|vulnerab/" }]);
        let filter = Filter::parse(&json!({ "Include": include, "ShowMatch": true })).0;
        let filter = filter.unwrap();
        let shown = |entry: Value| {
            let entry = filter.with_match(&entry, "").unwrap_or(entry);
            js::to_string_or_empty(&entry["contentText"])
                .lines()
                .next()
                .unwrap()
                .to_string()
        };
        for (title, text, line) in [
            (
                "INIU USB-C",
                cable,
                "🔎 Kompatybilny z laptopami, **STEAM DECK**, ROG Ally i telefonem.",
            ),
            // The title says it.
            ("Steam Deck 2", cable, "Zestaw dwóch kabli."),
            ("Kernel", "A **new** one.", "A **new** one."),
            // One part in the title, the other in the text.
            (
                "Linux 7.4",
                "Two vulnerabilities and *more*.",
                "🔎 Two **vulnerabilities** and \\*more\\*.",
            ),
        ] {
            assert_eq!(
                shown(json!({ "title": title, "contentSnippet": text, "contentText": text })),
                line
            );
        }
        let [before, found, after] = filter
            .found(&json!({ "contentSnippet": long }), "")
            .unwrap();
        assert_eq!(found, "Steam Deck");
        assert!(
            before.starts_with("…słowo ") && before.ends_with("słowo "),
            "{before}"
        );
        assert!(
            after.starts_with(" dalej,") && after.ends_with("dalej…"),
            "{after}"
        );
        assert!(before.chars().count() <= 72 && after.chars().count() <= 102);
        let tagged =
            json!({ "title": "News", "contentSnippet": "A", "categories": ["PC", "Steam Deck"] });
        assert_eq!(filter.found(&tagged, "").unwrap().concat(), "Steam Deck");
        // Without the switch nothing is added.
        let filter = Filter::parse(&json!({ "Include": ["steam deck"] }))
            .0
            .unwrap();
        assert!(
            filter
                .with_match(&json!({ "title": "A", "contentSnippet": cable }), "")
                .is_none()
        );
    }

    #[test]
    fn further_filters_for_a_feed() {
        let raw = json!({
            "Exclude": ["sponsored"], "Fields": ["title"],
            "Feeds": { "pepper.pl": { "MaxPrice": 50, "Include": ["steam"] }, "a.example": {} },
        });
        let (filter, problems) = Filter::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = filter.unwrap();
        // (An empty one adds nothing.)
        assert_eq!(filter.for_feeds().collect::<Vec<_>>(), ["pepper.pl"]);
        let why = |title: &str, feed: &str| {
            let entry = json!({ "title": title, "contentSnippet": "Steam" });
            let why = filter.why_not(&entry, feed, NOW).map(|(why, _)| why);
            assert_eq!(filter.accepts(&entry, feed, NOW), why.is_none());
            why
        };
        let (deals, news) = ("https://www.pepper.pl/rss/nowe", "https://a.example/feed");
        assert_eq!(why("Steam: 20 zł", deals), None);
        assert_eq!(why("Steam: 70 zł", deals), Some("costs more than"));
        // `Fields` as in the filter around it.
        assert_eq!(why("Mysz: 20 zł", deals), Some("no Include fits"));
        assert_eq!(why("Mysz: 70 zł", news), None);
        for feed in [deals, news] {
            assert_eq!(why("Sponsored: Steam", feed), Some("left out by Exclude"));
        }
        let wrong = json!({ "Feeds": { "b.example": { "MinDiscount": 0 } } });
        let (filter, problems) = Filter::parse(&wrong);
        assert!(filter.is_none(), "nothing else is set");
        assert_eq!(
            problems,
            ["Filters.Feeds.b.example.MinDiscount must be a number of percent, 1 to 100"]
        );
    }

    #[test]
    fn prices_and_discounts() {
        let raw = json!({ "MaxPrice": 50, "MinDiscount": 60, "Exclude": ["key"] });
        let (filter, problems) = Filter::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = filter.unwrap();
        let why = |title: &str, offer: Value| {
            let why = filter.why_not(&json!({ "title": title, "offer": offer }), "", NOW);
            why.map(|(why, by)| format!("{why} {by}"))
        };
        let sale = |percent: u32| json!({ "status": format!("Sale −{percent}%") });
        assert_eq!(why("Portal 2 −90%: 4,59 zł", sale(90)), None);
        assert_eq!(
            why("ELDEN RING −65%: 87,15 zł", sale(65)).as_deref(),
            Some("costs more than 50 (87.15)")
        );
        assert_eq!(
            why("Stardew Valley −40%: 32,39 zł", sale(40)).as_deref(),
            Some("less off than 60% (40%)")
        );
        assert_eq!(why("Memoria", json!({ "status": "Free now" })), None);
        // Nothing is said of a price, or of a discount.
        assert_eq!(why("Patch 1.2", Value::Null), None);
        assert_eq!(why("Thyria: 2,79 zł", Value::Null), None);
        assert!(why("Thyria key: 2,79 zł", Value::Null).is_some());
        let (filter, _) = Filter::parse(&json!({ "SkipExpired": true }));
        let filter = filter.unwrap();
        let ended = json!({ "title": "X", "offer": { "status": "Ended" } });
        assert_eq!(
            filter.why_not(&ended, "", NOW),
            Some(("is over", String::new()))
        );
        assert!(
            filter.turns_down(&ended, "", NOW) && filter.accepts(&json!({ "title": "X" }), "", NOW)
        );
        assert!(Filter::parse(&json!({ "SkipExpired": false })).0.is_none());
        for (raw, problem) in [
            (
                json!({ "MaxPrice": "50" }),
                "MaxPrice must be a positive number",
            ),
            (
                json!({ "MinDiscount": 120 }),
                "MinDiscount must be a number of percent, 1 to 100",
            ),
        ] {
            let (filter, problems) = Filter::parse(&raw);
            assert!(filter.is_none() && problems == [format!("Filters.{problem}")]);
        }
    }

    #[test]
    fn max_age() {
        let (filter, _) = Filter::parse(&json!({ "MaxAgeHours": 24 }));
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "isoDate": iso(2) }), "", NOW));
        assert!(!filter.accepts(&json!({ "isoDate": iso(48) }), "", NOW));
        assert!(filter.accepts(&json!({ "title": "undated" }), "", NOW));
    }
}
