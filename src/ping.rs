//! Channel `Ping`: mention roles, users, @everyone or @here above a Discord post.
//!
//! ```json
//! "Ping": "123456789012345678"                       // one role, every post
//! "Ping": {
//!   "Roles": ["123456789012345678"],
//!   "Users": ["234567890123456789"],
//!   "Everyone": false,
//!   "Feeds": ["/releases"],          // only entries of feeds whose URL contains this
//!   "Include": ["release", "/v\\d+/"],// only entries matching (like Filters.Include)
//!   "Text": "🔔 New release"          // shown before the mentions
//! }
//! "Ping": [                                        // several, each on its own
//!   { "Roles": ["123456789012345678"], "Include": ["epic"] },
//!   { "Roles": ["234567890123456789"], "MinDiscount": 90 }
//! ]
//! ```
//!
//! Only the mentions configured here can notify: every webhook post carries
//! `allowed_mentions`, so `@everyone`, `<@&role>` or `<@user>` written in a
//! feed entry never ping anyone. Edits of earlier posts never ping.

use serde_json::{Value, json};

use crate::filter::Filter;
use crate::js;

/// What a channel mentions, and when. An entry can fit several rules.
#[derive(Clone, Debug, Default)]
pub struct Ping(Vec<Rule>);

#[derive(Clone, Debug, Default)]
struct Rule {
    roles: Vec<String>,
    users: Vec<String>,
    everyone: bool,
    here: bool,
    feeds: Vec<String>,
    filter: Option<Filter>,
    /// At least so many percent off.
    min_discount: Option<f64>,
    /// At most this price, in the currency of the entry.
    max_price: Option<f64>,
    text: String,
}

/// The mention line of one post and the `allowed_mentions` that lets it
/// (and nothing else) notify.
#[derive(Clone, Debug, PartialEq)]
pub struct Mention {
    pub line: String,
    pub allowed: Value,
}

/// `allowed_mentions` that notifies nobody.
pub fn silent() -> Value {
    json!({ "parse": [] })
}

fn snowflakes(value: &Value, field: &str, problems: &mut Vec<String>) -> Vec<String> {
    let items: Vec<&Value> = match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    };
    let mut out = Vec::new();
    for item in items {
        let text = match item {
            Value::String(s) => s.trim().to_string(),
            Value::Number(n) => n.to_string(),
            _ => String::new(),
        };
        let id = text
            .trim_start_matches("<@&")
            .trim_start_matches("<@")
            .trim_end_matches('>');
        if (15..=21).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_digit()) {
            if !out.iter().any(|o| o == id) {
                out.push(id.to_string());
            }
        } else {
            problems.push(format!("Ping.{field}: \"{text}\" is not a Discord ID"));
        }
    }
    out
}

/// The short form: role IDs, or any mention as Discord writes it:
/// `<@&role>`, `<@user>`, `@everyone`, `@here`.
fn every_post(items: &[&Value], problems: &mut Vec<String>) -> Rule {
    let mut rule = Rule::default();
    let mut roles = Vec::new();
    for item in items {
        let text = js::to_string_or_empty(item);
        let text = text.trim();
        match text.trim_start_matches('<').trim_end_matches('>') {
            "@everyone" => rule.everyone = true,
            "@here" => rule.here = true,
            t if t.starts_with('@') && !t.starts_with("@&") => {
                rule.users.extend(snowflakes(
                    &json!(t.trim_start_matches("@!").trim_start_matches('@')),
                    "Users",
                    problems,
                ));
            }
            _ => roles.push((*item).clone()),
        }
    }
    rule.roles = snowflakes(&Value::Array(roles), "Roles", problems);
    rule
}

impl Rule {
    /// The full form: an object.
    fn parse(raw: &Value, problems: &mut Vec<String>) -> Self {
        let feeds = match js::get(raw, "Feeds") {
            Value::String(s) => vec![s.clone()],
            Value::Array(items) => items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect(),
            _ => Vec::new(),
        };
        let mut filter = serde_json::Map::new();
        for name in ["Include", "Exclude", "Fields", "CaseSensitive"] {
            filter.insert(name.into(), js::get(raw, name).clone());
        }
        let (filter, wrong) = Filter::parse(&Value::Object(filter));
        let broken = filter.is_none() && !wrong.is_empty();
        let wrong = wrong.iter().map(|p| p.replacen("Filters.", "Ping.", 1));
        problems.extend(wrong);
        let mut positive = |name: &str, most: f64, what: &str| match js::get(raw, name) {
            Value::Null => None,
            value => {
                let number = value.as_f64().filter(|n| *n > 0.0 && *n <= most);
                if number.is_none() {
                    problems.push(format!("Ping.{name} must be {what}"));
                }
                number
            }
        };
        let min_discount = positive("MinDiscount", 100.0, "a number of percent, 1 to 100");
        let max_price = positive("MaxPrice", f64::MAX, "a positive number");
        let given = |name: &str| !js::get(raw, name).is_null();
        if broken
            || given("MinDiscount") && min_discount.is_none()
            || given("MaxPrice") && max_price.is_none()
        {
            // Without what it waits for it would ping for every post.
            return Self::default();
        }
        Self {
            roles: snowflakes(js::get(raw, "Roles"), "Roles", problems),
            users: snowflakes(js::get(raw, "Users"), "Users", problems),
            everyone: js::get(raw, "Everyone") == &Value::Bool(true),
            here: js::get(raw, "Here") == &Value::Bool(true),
            feeds: feeds.into_iter().filter(|s| !s.trim().is_empty()).collect(),
            filter,
            min_discount,
            max_price,
            text: js::get(raw, "Text")
                .as_str()
                .map(|t| js::prefix16(t.trim(), 200).to_string())
                .unwrap_or_default(),
        }
    }

    fn names_somebody(&self) -> bool {
        !self.roles.is_empty() || !self.users.is_empty() || self.everyone || self.here
    }

    fn fits(&self, entry: &Value, source: &str) -> bool {
        if !self.feeds.is_empty() && !self.feeds.iter().any(|f| source.contains(f.as_str())) {
            return false;
        }
        if self.min_discount.is_some() || self.max_price.is_some() {
            // What says no price is no reason to wake anybody (unlike in
            // `Filters`, where it passes).
            let said = crate::bargain::of(entry);
            let enough = |least: f64| said.off.is_some_and(|off| off >= least);
            let cheap = |most: f64| said.price.is_some_and(|price| price <= most);
            if !self.min_discount.is_none_or(enough) || !self.max_price.is_none_or(cheap) {
                return false;
            }
        }
        let now = chrono::Utc::now().timestamp_millis();
        let filter = self.filter.as_ref();
        filter.is_none_or(|filter| filter.accepts(entry, source, now))
    }
}

impl Ping {
    /// Parse a channel's `Ping`. `None` when it is absent or names nobody;
    /// problems are returned as messages.
    pub fn parse(raw: &Value) -> (Option<Self>, Vec<String>) {
        let mut problems = Vec::new();
        let rules = match raw {
            Value::Null | Value::Bool(false) => return (None, problems),
            Value::String(_) | Value::Number(_) => vec![every_post(&[raw], &mut problems)],
            Value::Object(_) => vec![Rule::parse(raw, &mut problems)],
            Value::Array(items) => {
                let (rules, short): (Vec<_>, Vec<_>) = items.iter().partition(|i| i.is_object());
                let mut all = Vec::new();
                if !short.is_empty() || rules.is_empty() {
                    all.push(every_post(&short, &mut problems));
                }
                all.extend(rules.iter().map(|rule| Rule::parse(rule, &mut problems)));
                all
            }
            _ => {
                problems.push("Ping must be a role ID, a list of role IDs or an object".into());
                return (None, problems);
            }
        };
        if problems.is_empty() && !rules.iter().all(Rule::names_somebody) {
            problems.push("Ping names no Roles, Users, Everyone or Here".into());
        }
        let rules: Vec<Rule> = rules.into_iter().filter(Rule::names_somebody).collect();
        ((!rules.is_empty()).then_some(Self(rules)), problems)
    }

    /// The mention for an entry of feed `source`, if this entry should ping.
    pub fn mention(&self, entry: &Value, source: &str) -> Option<Mention> {
        self.mention_for(&[(entry, source)], &mut Vec::new())
    }

    /// One for all entries of a message. A digest of several messages mentions
    /// by each rule once: `had` are the numbers of the rules that it did.
    pub fn mention_for(&self, entries: &[(&Value, &str)], had: &mut Vec<usize>) -> Option<Mention> {
        let (mut parts, mut everyone) = (Vec::new(), false);
        let (mut roles, mut users) = (Vec::new(), Vec::new());
        let mut say = |part: String| {
            if !part.is_empty() && !parts.contains(&part) {
                parts.push(part);
            }
        };
        for (number, rule) in self.0.iter().enumerate() {
            let fits = |(entry, source): &(&Value, &str)| rule.fits(entry, source);
            if had.contains(&number) || !entries.iter().any(fits) {
                continue;
            }
            had.push(number);
            say(rule.text.clone());
            if rule.everyone {
                say("@everyone".into());
            }
            if rule.here {
                say("@here".into());
            }
            // Discord's "everyone" type covers both @everyone and @here.
            everyone |= rule.everyone || rule.here;
            for (own, all, sign) in [
                (&rule.roles, &mut roles, "@&"),
                (&rule.users, &mut users, "@"),
            ] {
                for id in own {
                    say(format!("<{sign}{id}>"));
                    if !all.contains(id) {
                        all.push(id.clone());
                    }
                }
            }
        }
        if parts.is_empty() {
            return None;
        }
        let mut allowed = serde_json::Map::new();
        if everyone {
            allowed.insert("parse".into(), json!(["everyone"]));
        }
        for (name, ids) in [("roles", roles), ("users", users)] {
            if !ids.is_empty() {
                allowed.insert(name.into(), json!(ids));
            }
        }
        Some(Mention {
            line: parts.join(" "),
            allowed: Value::Object(allowed),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLE: &str = "123456789012345678";
    const USER: &str = "234567890123456789";

    #[test]
    fn shorthand_role_pings_every_post() {
        let (ping, problems) = Ping::parse(&json!(ROLE));
        assert!(problems.is_empty());
        let m = ping
            .unwrap()
            .mention(&json!({"title": "x"}), "https://a/feed")
            .unwrap();
        assert_eq!(m.line, format!("<@&{ROLE}>"));
        assert_eq!(m.allowed, json!({ "roles": [ROLE] }));
    }

    #[test]
    fn conditions_limit_which_entries_ping() {
        let raw = json!({
            "Roles": [format!("<@&{ROLE}>")], "Users": [USER], "Everyone": true,
            "Feeds": ["/releases"], "Include": ["/^v?\\d+\\.\\d+/"], "Text": "🔔 New release"
        });
        let (ping, problems) = Ping::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let ping = ping.unwrap();
        let release = json!({ "title": "3.0 - Rust Update" });
        let m = ping
            .mention(&release, "https://github.com/o/r/releases.atom")
            .unwrap();
        assert_eq!(
            m.line,
            format!("🔔 New release @everyone <@&{ROLE}> <@{USER}>")
        );
        assert_eq!(
            m.allowed,
            json!({ "parse": ["everyone"], "roles": [ROLE], "users": [USER] })
        );
        assert!(
            ping.mention(&release, "https://github.com/o/r/commits/main.atom")
                .is_none()
        );
        assert!(
            ping.mention(
                &json!({"title": "Fix typo"}),
                "https://github.com/o/r/releases.atom"
            )
            .is_none()
        );
    }

    #[test]
    fn steam_pics_kinds_can_be_picked() {
        // Only a new public build of CS2: not changelists, not other branches.
        let raw = json!({
            "Roles": [ROLE], "Feeds": ["steampics://730"],
            "Include": ["/^Build$/"], "Fields": ["categories"], "CaseSensitive": true
        });
        let (ping, problems) = Ping::parse(&raw);
        assert!(problems.is_empty(), "{problems:?}");
        let ping = ping.unwrap();
        let entry = |kind: &str, branch: &str| json!({ "title": "Counter-Strike 2", "categories": [kind, format!("branch:{branch}"), "SteamPICS"] });
        assert!(
            ping.mention(&entry("Build", "public"), "steampics://730")
                .is_some()
        );
        assert!(
            ping.mention(&entry("Branch build", "1.42.0.0"), "steampics://730")
                .is_none()
        );
        assert!(
            ping.mention(
                &json!({ "title": "x", "categories": ["Changelist", "SteamPICS"] }),
                "steampics://730"
            )
            .is_none()
        );
        assert!(
            ping.mention(&entry("Build", "public"), "steampics://570")
                .is_none()
        );
    }

    #[test]
    fn every_mention_form_works() {
        let (ping, problems) = Ping::parse(&json!([
            format!("<@&{ROLE}>"),
            format!("<@{USER}>"),
            "@everyone",
            "@here"
        ]));
        assert!(problems.is_empty(), "{problems:?}");
        let mention = ping.unwrap().mention(&json!({}), "https://f").unwrap();
        assert_eq!(
            mention.line,
            format!("@everyone @here <@&{ROLE}> <@{USER}>")
        );
        assert_eq!(
            mention.allowed,
            json!({ "parse": ["everyone"], "roles": [ROLE], "users": [USER] })
        );
        let (here, _) = Ping::parse(&json!({ "Here": true }));
        assert_eq!(
            here.unwrap().mention(&json!({}), "https://f").unwrap().line,
            "@here"
        );
    }

    #[test]
    fn several_rules_each_on_its_own() {
        let (ping, problems) = Ping::parse(&json!([
            { "Roles": [ROLE], "Include": ["epic"], "Text": "🎁" },
            { "Roles": [ROLE, "345678901234567890"], "MinDiscount": 90, "Text": "🔥" },
            { "Users": [USER], "Feeds": ["gog.com"], "MaxPrice": 10, "Exclude": ["DLC"] },
        ]));
        assert!(problems.is_empty(), "{problems:?}");
        let ping = ping.unwrap();
        let line = |title: &str, source: &str| {
            let mention = ping.mention(&json!({ "title": title }), source);
            mention.map(|mention| (mention.line, mention.allowed))
        };
        let epic = (format!("🎁 <@&{ROLE}>"), json!({ "roles": [ROLE] }));
        assert_eq!(line("News of Epic", "https://a"), Some(epic.clone()));
        // Two rules fit: what both mention stands there once.
        let both = (
            format!("🎁 <@&{ROLE}> 🔥 <@&345678901234567890>"),
            json!({ "roles": [ROLE, "345678901234567890"] }),
        );
        assert_eq!(line("EPIC sale: 95% off", "https://a"), Some(both));
        // What names no discount, or no price, wakes nobody for one.
        assert_eq!(line("A game, 60% off", "https://a"), None);
        assert_eq!(line("A game", "https://gog.com/feed"), None);
        let cheap = (format!("<@{USER}>"), json!({ "users": [USER] }));
        assert_eq!(
            line("A game for $9.99", "https://gog.com/feed"),
            Some(cheap)
        );
        assert_eq!(line("A DLC for $9.99", "https://gog.com/feed"), None);
        assert_eq!(line("A game for $19.99", "https://gog.com/feed"), None);

        // A digest of two messages: each rule once, and only when it fits.
        let (mut had, url) = (Vec::new(), "https://a");
        let (epic, sale, other) = (
            json!({ "title": "Epic gives" }),
            json!({ "title": "Now 92% off" }),
            json!({ "title": "News" }),
        );
        let first = ping.mention_for(&[(&other, url), (&epic, url)], &mut had);
        assert_eq!(first.unwrap().line, format!("🎁 <@&{ROLE}>"));
        let second = ping.mention_for(&[(&epic, url), (&sale, url)], &mut had);
        assert_eq!(
            second.unwrap().line,
            format!("🔥 <@&{ROLE}> <@&345678901234567890>")
        );
        assert_eq!(
            ping.mention_for(&[(&epic, url), (&sale, url)], &mut had),
            None
        );

        // IDs in the same list are for every post; one wrong rule is told.
        let (ping, problems) = Ping::parse(&json!([USER, { "Include": ["x"] }, { "Here": true }]));
        assert_eq!(problems, ["Ping names no Roles, Users, Everyone or Here"]);
        let line = ping.unwrap().mention(&other, url).unwrap().line;
        assert_eq!(line, format!("<@&{USER}> @here"));
        let (ping, problems) = Ping::parse(&json!({ "Here": true, "Include": ["/(/"] }));
        assert!(ping.is_none() && problems.len() == 1, "{problems:?}");
        let (ping, problems) = Ping::parse(&json!({ "Here": true, "MinDiscount": 120 }));
        assert!(ping.is_none());
        assert_eq!(
            problems,
            ["Ping.MinDiscount must be a number of percent, 1 to 100"]
        );
    }

    #[test]
    fn bad_ids_and_empty_pings_are_reported() {
        let (ping, problems) = Ping::parse(&json!({ "Roles": ["moderators"] }));
        assert!(ping.is_none());
        assert_eq!(problems.len(), 1);
        assert!(problems[0].contains("not a Discord ID"));
        assert!(Ping::parse(&json!({})).0.is_none());
        assert!(Ping::parse(&Value::Null).1.is_empty());
    }
}
