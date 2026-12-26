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
//!   "SkipExpired": true
//! }
//! ```
//!
//! A pattern is a plain substring, or a regular expression when written as
//! `/…/`, matched against each field value separately (`^`/`$` anchor to
//! one title, text or category). An entry passes when it matches at least one `Include` pattern (or
//! `Include` is empty), matches no `Exclude` pattern and, with `MaxAgeHours`,
//! is not older than that. Entries without a date are never dropped by age,
//! and those that name no price or no discount not by these (`bargain.rs`).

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

#[derive(Clone, Debug, Default)]
pub struct Filter {
    include: Vec<Pattern>,
    exclude: Vec<Pattern>,
    fields: Vec<String>,
    case_sensitive: bool,
    max_age_hours: Option<f64>,
    max_price: Option<f64>,
    min_discount: Option<f64>,
    skip_expired: bool,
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
        let mut compile = |list: Vec<String>, kind: &str| -> Vec<Pattern> {
            list.into_iter()
                .filter_map(|text| {
                    let regex_body = text
                        .strip_prefix('/')
                        .and_then(|rest| rest.strip_suffix('/'))
                        .filter(|body| !body.is_empty());
                    match regex_body {
                        Some(body) => match RegexBuilder::new(body)
                            .case_insensitive(!case_sensitive)
                            .size_limit(1 << 20)
                            .build()
                        {
                            Ok(regex) => Some(Pattern::Regex(regex)),
                            Err(error) => {
                                problems
                                    .push(format!("Filters.{kind}: invalid regex {text}: {error}"));
                                None
                            }
                        },
                        None if case_sensitive => Some(Pattern::Text(text)),
                        None => Some(Pattern::Text(text.to_lowercase())),
                    }
                })
                .collect()
        };
        let include = compile(strings(js::get(raw, "Include")), "Include");
        let exclude = compile(strings(js::get(raw, "Exclude")), "Exclude");
        let mut fields = strings(js::get(raw, "Fields"));
        for field in &fields {
            if !KNOWN_FIELDS.contains(&field.as_str()) {
                problems.push(format!(
                    "Filters.Fields: unknown field \"{field}\" (known: {})",
                    KNOWN_FIELDS.join(", ")
                ));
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
        if include.is_empty() && exclude.is_empty() && numbers == [None; 3] && !skip_expired {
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
            }),
            problems,
        )
    }

    /// Every value of the searched fields on its own (each category separately),
    /// so `^` and `$` in a pattern anchor to one value: `/^Build$/` matches
    /// the category `Build` but not `Branch build`.
    fn haystack(&self, entry: &Value) -> Vec<String> {
        let mut out = Vec::new();
        for field in &self.fields {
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

    fn matches(pattern: &Pattern, haystack: &[String]) -> bool {
        haystack.iter().any(|value| match pattern {
            Pattern::Text(text) => value.contains(text.as_str()),
            Pattern::Regex(regex) => regex.is_match(value),
        })
    }

    /// What holds an entry back, if anything does. `now_ms` is passed in so
    /// tests are deterministic.
    fn holds_back(&self, entry: &Value, now_ms: i64) -> Option<Reason<'_>> {
        if let Some(hours) = self.max_age_hours
            && let Some(date) = js::get(entry, "isoDate").as_str()
            && let Ok(date) = chrono::DateTime::parse_from_rfc3339(date)
            && (now_ms - date.timestamp_millis()) as f64 > hours * 3_600_000.0
        {
            return Some(Reason::Old(hours));
        }
        if let Some(reason) = self.costs_too_much(entry) {
            return Some(reason);
        }
        if self.is_over(entry, now_ms) {
            return Some(Reason::Over);
        }
        if self.include.is_empty() && self.exclude.is_empty() {
            return None;
        }
        let haystack = self.haystack(entry);
        if !self.include.is_empty() && !self.include.iter().any(|p| Self::matches(p, &haystack)) {
            return Some(Reason::NotIncluded);
        }
        let excluded = self.exclude.iter().find(|p| Self::matches(p, &haystack));
        excluded.map(Reason::Excluded)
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

    /// `SkipExpired`: by the clock, not by the time an entry came in.
    pub fn is_over(&self, entry: &Value, now_ms: i64) -> bool {
        self.skip_expired && crate::bargain::is_over(entry, now_ms)
    }

    /// Whether the page of a deal, read with `FullText`, says what the feed
    /// did not: that it costs too much, is too little off, or over.
    pub fn turns_down(&self, entry: &Value, now_ms: i64) -> bool {
        self.costs_too_much(entry).is_some() || self.is_over(entry, now_ms)
    }

    pub fn accepts(&self, entry: &Value, now_ms: i64) -> bool {
        self.holds_back(entry, now_ms).is_none()
    }

    /// Why an entry is not posted, and by what (`xfeeder preview --channel`,
    /// the dashboard).
    pub fn why_not(&self, entry: &Value, now_ms: i64) -> Option<(&'static str, String)> {
        Some(match self.holds_back(entry, now_ms)? {
            Reason::Old(hours) => ("older than", format!("{hours} h")),
            Reason::Dear(price, most) => ("costs more than", format!("{most} ({price})")),
            Reason::Little(off, least) => ("less off than", format!("{least}% ({off}%)")),
            Reason::Over => ("is over", String::new()),
            Reason::NotIncluded => ("no Include fits", String::new()),
            Reason::Excluded(Pattern::Text(text)) => ("left out by Exclude", format!("\"{text}\"")),
            Reason::Excluded(Pattern::Regex(regex)) => {
                ("left out by Exclude", format!("/{regex}/"))
            }
        })
    }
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
    Excluded(&'a Pattern),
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
        assert!(filter.accepts(&json!({ "title": "New PATCH notes" }), NOW));
        assert!(filter.accepts(&json!({ "title": "x", "categories": ["Update"] }), NOW));
        assert!(!filter.accepts(&json!({ "title": "Update (Sponsored)" }), NOW));
        assert!(!filter.accepts(&json!({ "title": "Other news" }), NOW));
        // `link` is not searched by default.
        assert!(!filter.accepts(&json!({ "title": "x", "link": "https://a/update" }), NOW));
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
            let said = filter.why_not(&entry, NOW);
            assert_eq!(said.as_ref().map(|(why, by)| (*why, by.as_str())), why);
            assert_eq!(filter.accepts(&entry, NOW), why.is_none());
        }
    }

    #[test]
    fn regex_and_case_sensitive() {
        let (filter, _) = Filter::parse(&json!({
            "Include": ["/\\bv\\d+\\.\\d+/"], "CaseSensitive": true, "Exclude": ["BETA"]
        }));
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "title": "Release v2.10 beta" }), NOW));
        assert!(!filter.accepts(&json!({ "title": "Release v2.10 BETA" }), NOW));
        assert!(!filter.accepts(&json!({ "title": "Release 2" }), NOW));
    }

    #[test]
    fn bad_parts_are_reported_and_ignored() {
        let (filter, problems) = Filter::parse(&json!({
            "Include": ["/(/"], "Exclude": ["x"], "Fields": ["nope"], "MaxAgeHours": -1
        }));
        assert_eq!(problems.len(), 3, "{problems:?}");
        let filter = filter.unwrap();
        assert!(filter.accepts(&json!({ "title": "a" }), NOW));
        assert!(!filter.accepts(&json!({ "title": "x" }), NOW));
    }

    #[test]
    fn prices_and_discounts() {
        let raw = json!({ "MaxPrice": 50, "MinDiscount": 60, "Exclude": ["key"] });
        let (filter, problems) = Filter::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let filter = filter.unwrap();
        let why = |title: &str, offer: Value| {
            let why = filter.why_not(&json!({ "title": title, "offer": offer }), NOW);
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
            filter.why_not(&ended, NOW),
            Some(("is over", String::new()))
        );
        assert!(filter.turns_down(&ended, NOW) && filter.accepts(&json!({ "title": "X" }), NOW));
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
        assert!(filter.accepts(&json!({ "isoDate": iso(2) }), NOW));
        assert!(!filter.accepts(&json!({ "isoDate": iso(48) }), NOW));
        assert!(filter.accepts(&json!({ "title": "undated" }), NOW));
    }
}
