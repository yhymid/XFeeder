//! New achievements of a Steam game.
//!
//! ```text
//! https://steamcommunity.com/stats/1245620/achievements?l=polish
//! ```
//!
//! A game gets them with an update or an add-on, now and then some days
//! before one is announced. The page asks
//! `IPlayerService/GetGameAchievements` (no key; 3 KB for 42 of them, 25 KB
//! for 318), which lists what there is, not since when. So the list is
//! compared with the one of the last check: the first gives one entry
//! ("42 achievements", which the first check of a channel marks as seen), a
//! longer one an entry with the new names, what they are for (hidden where
//! the game hides it) and the picture of the first.

use std::collections::HashSet;
use std::fmt::Write as _;

use serde_json::{Map, Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

/// The field with what the list has: by name, or only the names once they
/// were compared.
const FIELD: &str = "achievements";
/// How many of the new ones a post names.
const SHOWN: usize = 20;
/// How many earlier entries stay in the feed's list.
const KEPT: usize = 5;

/// The question for the list of the game `app`, in `language`.
pub fn api(app: u32, language: &str) -> String {
    format!(
        "https://api.steampowered.com/IPlayerService/GetGameAchievements/v1/?appid={app}&language={language}"
    )
}

/// A valid answer: a game without any has an empty one.
pub fn answered(body: &Value) -> bool {
    get(body, "response").is_object()
}

fn text(value: &Value) -> String {
    let text = js::trimmed_str(value).unwrap_or("");
    crate::text::clean_invisible(text).trim().to_string()
}

fn html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// What the game has, as one entry.
pub fn parse(app: u32, body: &Body) -> Vec<Value> {
    let all = body.json.as_ref().and_then(|answer| {
        let all = path(answer, &["response", "achievements"]).as_array()?;
        let mut known = Map::new();
        for one in all {
            let (id, name) = (
                text(get(one, "internal_name")),
                text(get(one, "localized_name")),
            );
            let gone = get(one, "archived").as_bool() == Some(true);
            if id.is_empty() || name.is_empty() || gone {
                continue;
            }
            let hidden = get(one, "hidden").as_bool() == Some(true);
            let details = [
                json!(name),
                json!(text(get(one, "localized_desc"))),
                json!(text(get(one, "icon"))),
                json!(hidden),
            ];
            known.insert(id, json!(details));
        }
        (!known.is_empty()).then_some(known)
    });
    all.map(|all| {
        let names: Vec<&String> = all.keys().collect();
        let title = crate::words::achievements(all.len());
        let mut entry = entry(app, &title, &names, &all);
        entry[FIELD] = Value::Object(all.clone());
        vec![entry]
    })
    .unwrap_or_default()
}

/// An entry that names `these` of `all`.
fn entry(app: u32, title: &str, these: &[&String], all: &Map<String, Value>) -> Value {
    let mut lines = String::new();
    for id in these.iter().take(SHOWN) {
        let one = &all[*id];
        let mut what = html(&text(&one[1]));
        if one[3].as_bool() == Some(true) && !what.is_empty() {
            // As Steam shows it: a click away.
            what = format!("<span class=\"bb_spoiler\">{what}</span>");
        }
        // The title names the only one. (Stars: a `<b>` inside a line is no
        // bold in a post, `text::html_to_rich`.)
        let name = match (these, html(&text(&one[0]))) {
            ([_], _) => String::new(),
            (_, name) if name.contains('*') => name,
            (_, name) => format!("**{name}**"),
        };
        let between = if name.is_empty() || what.is_empty() {
            ""
        } else {
            ": "
        };
        let _ = write!(lines, "<p>{name}{between}{what}</p>");
    }
    if these.len() > SHOWN {
        let more = these.len() - SHOWN;
        let _ = match crate::words::pick("", "pl") {
            "" => write!(lines, "<p>…and {more} more</p>"),
            _ => write!(lines, "<p>…i jeszcze {more}</p>"),
        };
    }
    let icon = these.first().map(|id| text(&all[*id][2]));
    // (The older address, `cdn…/steamcommunity/public/images`, has no new ones.)
    let icon = icon.filter(|file| !file.is_empty()).map(|file| {
        format!("https://shared.fastly.steamstatic.com/community_assets/images/apps/{app}/{file}")
    });
    let names: Vec<&str> = these.iter().map(|id| id.as_str()).collect();
    let key = crate::parsers::fnv(&names.join("\n"));
    let id = format!("steam:achievements:{app}:{key}");
    json!({
        "title": title,
        "link": format!("https://steamcommunity.com/stats/{app}/achievements"),
        "contentSnippet": crate::parsers::snippet(&lines, 500),
        "contentText": crate::parsers::rich(&lines),
        "isoDate": Value::Null,
        "enclosure": icon,
        "author": Value::Null,
        "guid": id,
        // The page is the link of every one.
        "identityKey": id,
        "categories": ["Achievements", "Steam"],
    })
}

/// What is new in `items`, read now, since `before`, the list of the last
/// check: an entry of its own in front of the earlier ones. A name stays
/// known when it is missing once: the game took it back, or Steam did not
/// give the whole list.
pub fn since(before: &[Value], items: Vec<Value>, now: &str) -> Vec<Value> {
    let Some(all) = items.first().and_then(|entry| entry[FIELD].as_object()) else {
        return items;
    };
    let had: Option<Vec<&str>> = before.first().and_then(|entry| {
        let names = entry[FIELD].as_array()?.iter();
        Some(names.filter_map(Value::as_str).collect())
    });
    let Some(mut names) = had else {
        let names = json!(all.keys().collect::<Vec<_>>());
        let mut first = items;
        first[0][FIELD] = names;
        return first;
    };
    let had: HashSet<&str> = names.iter().copied().collect();
    let new: Vec<&String> = all
        .keys()
        .filter(|name| !had.contains(name.as_str()))
        .collect();
    names.extend(new.iter().map(|name| name.as_str()));
    let names = json!(names);
    let mut list: Vec<Value> = before.to_vec();
    if !new.is_empty() {
        let title = match new.as_slice() {
            [one] => format!(
                "{}: {}",
                crate::words::pick("New achievement", "Nowe osiągnięcie"),
                text(&all[*one][0])
            ),
            many => crate::words::new_achievements(many.len(), all.len()),
        };
        let app = get(&items[0], "guid").as_str().unwrap_or("");
        let app = app.split(':').nth(2).and_then(|app| app.parse().ok());
        let mut entry = entry(app.unwrap_or(0), &title, &new, all);
        entry["isoDate"] = json!(now);
        list.insert(0, entry);
    }
    for (at, entry) in list.iter_mut().enumerate() {
        match at {
            0 => entry[FIELD] = names.clone(),
            _ => {
                entry.as_object_mut().map(|entry| entry.remove(FIELD));
            }
        }
    }
    list.truncate(KEPT);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: &str = "2026-12-24T02:00:00.000Z";

    fn answer(names: &[&str]) -> Body {
        let list: Vec<Value> = names
            .iter()
            .map(|name| {
                json!({ "internal_name": name, "localized_name": format!("Name <{name}>"),
                    "localized_desc": format!("Do {name} *once*."), "icon": format!("{name}.jpg"),
                    "hidden": name.starts_with('h'), "archived": name.starts_with('x') })
            })
            .collect();
        let answer = match names {
            [] => json!({ "response": {} }),
            _ => json!({ "response": { "achievements": list } }),
        };
        Body::new(answer.to_string())
    }

    fn check(before: &[Value], names: &[&str]) -> Vec<Value> {
        since(before, parse(1245620, &answer(names)), NOW)
    }

    #[test]
    fn a_game_gets_new_ones() {
        // The first list is one entry.
        let first = check(&[], &["a", "b", "x-gone"]);
        assert_eq!(first.len(), 1);
        assert_eq!(first[0]["title"], "2 achievements");
        assert_eq!(
            first[0]["link"],
            "https://steamcommunity.com/stats/1245620/achievements"
        );
        // Nothing new: as it was.
        assert_eq!(check(&first, &["a", "b"]), first);
        let one = check(&first, &["a", "b", "c"]);
        assert_eq!(one[0]["title"], "New achievement: Name <c>");
        assert_eq!(one[0]["contentText"], "Do c \\*once\\*.");
        assert_eq!(one[0]["isoDate"], NOW);
        assert_eq!(
            one[0]["enclosure"],
            "https://shared.fastly.steamstatic.com/community_assets/images/apps/1245620/c.jpg"
        );
        assert!(crate::text::is_avatar(&one[0]["enclosure"]));
        assert_eq!(one[1]["guid"], first[0]["guid"]);
        assert!(one[1].get(FIELD).is_none());
        // The same list again, also with one less: the same entries.
        assert_eq!(check(&one, &["a", "b", "c"]), one);
        let less = check(&one, &["b", "c"]);
        assert_eq!(less[0]["guid"], one[0]["guid"]);
        assert_eq!(check(&less, &["a", "b", "c"]), one, "it was there before");
        // Two more, one that the game hides.
        let two = check(&less, &["b", "c", "h1", "d"]);
        assert_eq!(two[0]["title"], "2 new achievements (4 in all)");
        assert_eq!(
            two[0]["contentText"],
            "**Name <h1>**: ||Do h1 \\*once\\*.||\n**Name <d>**: Do d \\*once\\*."
        );
        assert_eq!(two.len(), 3);
        let ids: HashSet<&str> = two.iter().filter_map(|e| e["guid"].as_str()).collect();
        assert_eq!(ids.len(), 3);
    }

    #[test]
    fn games_with_many_and_with_none() {
        let many: Vec<String> = (0..50).map(|n| format!("n{n:02}")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let list = check(&check(&[], &["a"]), &many);
        assert_eq!(list[0]["title"], "50 new achievements (50 in all)");
        let shown = list[0]["contentText"].as_str().unwrap();
        assert!(shown.ends_with("…and 30 more"), "{shown}");
        let list = crate::words::in_polish(|| check(&[], &many));
        assert_eq!(list[0]["title"], "50 osiągnięć");
        let shown = list[0]["contentText"].as_str().unwrap();
        assert!(shown.ends_with("…i jeszcze 30"), "{shown}");
        // None yet, and an answer that is no answer.
        assert!(check(&[], &[]).is_empty());
        assert!(answered(answer(&[]).json.as_ref().unwrap()));
        assert!(!answered(&json!({ "error": "busy" })));
        // The list was empty for a moment: nothing is lost.
        assert!(check(&list, &[]).is_empty());
    }
}
