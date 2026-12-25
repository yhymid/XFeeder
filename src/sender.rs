//! Under which name and picture a Discord webhook posts (`Username` and
//! `AvatarUrl` of a channel). Without them it is the name the webhook has on
//! Discord, the same for all channels that write through it.
//!
//! `{site}`, `{author}` and `{subject}` stand for those of the entry, so a
//! post can come from the site it is about:
//!
//! ```json
//! "Username": "{site}",
//! "AvatarUrl": "https://www.google.com/s2/favicons?domain={site}&sz=128"
//! ```
//!
//! Discord refuses the whole post for a name it does not like (HTTP 400 with
//! `{"username": ["Username cannot contain \"discord\""]}`, 25.12.2026). Such
//! a post goes out again without it, and later ones do not have it any more.
use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

use serde_json::{Value, json};

use crate::js::{self, get};

/// Discord's limits.
const NAME: usize = 80;
const NEVER: [&str; 2] = ["discord", "clyde"];
const FIELDS: [&str; 2] = ["username", "avatar_url"];

/// Names and pictures that Discord refused.
static REFUSED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sender {
    name: Option<String>,
    picture: Option<String>,
}

/// The sender of a post on these entries: one, or those of a digest. What
/// they do not have in common has no name.
pub fn of<'a>(channel: &Value, entries: impl Iterator<Item = &'a Value> + Clone) -> Sender {
    let text = |name: &str| js::trimmed_str(get(channel, name));
    let common = |of: &dyn Fn(&Value) -> String| {
        let mut all = entries.clone().map(of);
        let first = all.next().unwrap_or_default();
        if all.all(|other| other == first) {
            first
        } else {
            String::new()
        }
    };
    let fill =
        |template: &str, name: &str, of: &dyn Fn(&Value) -> String| match template.contains(name) {
            true => template.replace(name, &common(of)),
            false => template.to_string(),
        };
    let field = |name: &'static str| {
        move |entry: &Value| js::trimmed_str(get(entry, name)).unwrap_or("").to_string()
    };
    let name = text("Username").map(|template| {
        let name = fill(template, "{site}", &site);
        let name = fill(&name, "{author}", &field("author"));
        let name = fill(&name, "{subject}", &field("subject"));
        let name = js::collapse_ws(&crate::text::clean_invisible(&name));
        name.trim().chars().take(NAME).collect::<String>()
    });
    let picture = text("AvatarUrl").and_then(|template| {
        let site = common(&site);
        if site.is_empty() && template.contains("{site}") {
            return None;
        }
        let address = url::Url::parse(&template.replace("{site}", &site)).ok()?;
        matches!(address.scheme(), "http" | "https").then(|| address.to_string())
    });
    let allowed = |name: &String| {
        let name = name.to_lowercase();
        !name.is_empty() && !NEVER.iter().any(|never| name.contains(never))
    };
    Sender {
        name: name.filter(allowed),
        picture,
    }
}

/// The host of an entry's article, without `www.`.
pub fn site(entry: &Value) -> String {
    let link = js::trimmed_str(get(entry, "link")).unwrap_or("");
    let host = url::Url::parse(link).ok();
    let host = host.as_ref().and_then(url::Url::host_str).unwrap_or("");
    host.trim_start_matches("www.").to_string()
}

impl Sender {
    pub fn sign(&self, mut payload: Value) -> Value {
        for (field, value) in FIELDS.iter().zip([&self.name, &self.picture]) {
            if let Some(value) = value {
                payload[*field] = json!(value);
            }
        }
        payload
    }
}

/// A payload without what Discord refused before.
pub fn outgoing(payload: Cow<'_, Value>) -> Cow<'_, Value> {
    let known = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    let bad = |field: &&&str| {
        let value = payload[**field].as_str();
        value.is_some_and(|value| known.contains(value))
    };
    let bad: Vec<&str> = FIELDS.iter().filter(bad).copied().collect();
    if bad.is_empty() {
        return payload;
    }
    let mut payload = payload.into_owned();
    if let Some(fields) = payload.as_object_mut() {
        bad.iter().for_each(|field| {
            fields.shift_remove(*field);
        });
    }
    Cow::Owned(payload)
}

/// Whether a post was refused for its sender: it goes out without it then.
pub fn is_refused(payload: &Value, status: u16, body: &str) -> bool {
    if status != 400 {
        return false;
    }
    let body: Value = serde_json::from_str(body).unwrap_or(Value::Null);
    let mut known = REFUSED.lock().unwrap_or_else(|e| e.into_inner());
    let mut refused = false;
    for field in FIELDS {
        // (Its errors stand alone or under "errors".)
        let named = !body[field].is_null() || !body["errors"][field].is_null();
        if let Some(value) = payload[field].as_str().filter(|_| named) {
            refused |= known.insert(value.to_string());
        }
    }
    refused
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(link: &str, author: &str) -> Value {
        json!({ "link": link, "author": author, "subject": "ARC Raiders" })
    }

    #[test]
    fn the_sender_of_a_post() {
        let chip = entry("https://www.chip.pl/2026/12/a", "Ann  B");
        let one = |channel: Value| of(&channel, std::iter::once(&chip));
        let sender = |name: &str, picture: &str| {
            let some = |text: &str| (!text.is_empty()).then(|| text.to_string());
            Sender {
                name: some(name),
                picture: some(picture),
            }
        };
        assert_eq!(one(json!({})), Sender::default());
        assert_eq!(one(json!({ "Username": " Okazje " })), sender("Okazje", ""));
        assert_eq!(
            one(json!({ "Username": "{site}: {author} ({subject})" })),
            sender("chip.pl: Ann B (ARC Raiders)", "")
        );
        let icons = "https://icons.example/?domain={site}&sz=128";
        assert_eq!(
            one(json!({ "AvatarUrl": icons })),
            sender("", "https://icons.example/?domain=chip.pl&sz=128")
        );
        // What Discord would refuse, and no address.
        for channel in [
            json!({ "Username": "Discord news" }),
            json!({ "Username": "My CLYDE" }),
            json!({ "AvatarUrl": "icon.png" }),
            json!({ "AvatarUrl": "file:///etc/passwd" }),
        ] {
            assert_eq!(one(channel), Sender::default());
        }
        let long = one(json!({ "Username": "ż".repeat(200) }));
        assert_eq!(long.name.unwrap().chars().count(), NAME);
        // A digest has the name of its site, when it is one.
        let more = [chip.clone(), entry("https://chip.pl/b", "Bo")];
        let digest = |entries: &[Value]| {
            let channel = json!({ "Username": "{site} {author}", "AvatarUrl": icons });
            of(&channel, entries.iter())
        };
        assert_eq!(
            digest(&more),
            sender("chip.pl", "https://icons.example/?domain=chip.pl&sz=128")
        );
        let other = [chip.clone(), entry("https://b.example/b", "Ann  B")];
        assert_eq!(digest(&other), sender("Ann B", ""));
    }

    #[test]
    fn a_name_that_is_refused_goes() {
        let sender = Sender {
            name: Some("Refused name".into()),
            picture: Some("https://a.example/refused.png".into()),
        };
        let payload = sender.sign(json!({ "flags": 1 }));
        assert_eq!(payload["username"], "Refused name");
        assert_eq!(*outgoing(Cow::Borrowed(&payload)), payload);
        // As Discord answered on 25.12.2026.
        let why = r#"{"username": ["Username cannot contain \"discord\""]}"#;
        assert!(!is_refused(&payload, 500, why));
        assert!(!is_refused(
            &payload,
            400,
            r#"{"message": "x", "code": 220001}"#
        ));
        assert!(!is_refused(&json!({ "flags": 1 }), 400, why));
        assert!(is_refused(&payload, 400, why));
        // (Only once, so no post goes round in circles.)
        assert!(!is_refused(&payload, 400, why));
        let without = json!({ "flags": 1, "avatar_url": "https://a.example/refused.png" });
        assert_eq!(*outgoing(Cow::Borrowed(&payload)), without);
        let why = r#"{"code": 50035, "errors": {"avatar_url": {"_errors": []}}}"#;
        assert!(is_refused(&payload, 400, why));
        assert_eq!(*outgoing(Cow::Borrowed(&payload)), json!({ "flags": 1 }));
    }
}
