//! osu! changelog (lazer, stable, web) from osu-web's changelog index.
//!
//! ```text
//! https://osu.ppy.sh/home/changelog?stream=lazer
//! ```
//!
//! There is no changelog feed (the news has Atom, the changelog not) and API
//! v2 is behind a login and Cloudflare. The index page carries its data as
//! JSON in `<script id="json-index" type="application/json">`, and answers
//! that same JSON alone to `Accept: application/json` (`Settings.RequestHeaders`),
//! so both are read. The shape is osu-web's `ChangelogController@index`:
//! `builds[]` (the last 21) with `id`, `version`, `display_version`,
//! `created_at`, `update_stream {name, display_name}` and
//! `changelog_entries[]` (`category`, `title`, `type`, `major`, `github_url`).
//! A build's page is `/home/changelog/<stream>/<version>`.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

/// Changes listed in one post (a big lazer build has a hundred).
const MAX_CHANGES: usize = 40;

pub fn is_page(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("osu.ppy.sh") && u.path().trim_end_matches('/') == "/home/changelog"
    })
}

/// The JSON of the index: the whole answer, or the page's `json-index`.
fn index(body: &Body) -> Option<Value> {
    if let Some(json) = &body.json {
        return Some(json.clone());
    }
    let text = &body.text;
    let at = text.find("id=\"json-index\"")?;
    let start = at + text[at..].find('>')? + 1;
    let end = start + text[start..].find("</script>")?;
    serde_json::from_str(text[start..end].trim()).ok()
}

fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// The changes, grouped by category in the order they come.
fn changes(entries: &[Value]) -> (String, bool) {
    let mut groups: Vec<(String, Vec<String>)> = Vec::new();
    let mut major = false;
    for entry in entries.iter().take(MAX_CHANGES) {
        let Some(title) = js::trimmed_str(get(entry, "title")) else {
            continue;
        };
        let is_major = get(entry, "major") == &Value::Bool(true);
        major |= is_major;
        let category = js::trimmed_str(get(entry, "category"))
            .unwrap_or("Misc")
            .to_string();
        let line = if is_major {
            format!("<b>{}</b>", escape(title))
        } else {
            escape(title)
        };
        match groups.iter_mut().find(|(c, _)| *c == category) {
            Some((_, lines)) => lines.push(line),
            None => groups.push((category, vec![line])),
        }
    }
    let mut html = String::new();
    for (category, lines) in &groups {
        html.push_str(&format!("<p><b>{}</b></p><ul>", escape(category)));
        for line in lines {
            html.push_str(&format!("<li>{line}</li>"));
        }
        html.push_str("</ul>");
    }
    if entries.len() > MAX_CHANGES {
        html.push_str(&format!(
            "<p>… and {} more changes.</p>",
            entries.len() - MAX_CHANGES
        ));
    }
    (html, major)
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_page(url) {
        return Vec::new();
    }
    let Some(index) = index(body) else {
        return Vec::new();
    };
    get(&index, "builds")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|build| {
            let id = js::to_string_or_empty(get(build, "id"));
            let version = js::trimmed_str(get(build, "version"))?;
            let stream = js::trimmed_str(path(build, &["update_stream", "name"]))?;
            if id.trim().is_empty() {
                return None;
            }
            let shown = js::trimmed_str(get(build, "display_version")).unwrap_or(version);
            let name =
                js::trimmed_str(path(build, &["update_stream", "display_name"])).unwrap_or(stream);
            let link = format!("https://osu.ppy.sh/home/changelog/{stream}/{version}");
            let entries = get(build, "changelog_entries")
                .as_array()
                .cloned()
                .unwrap_or_default();
            let (html, major) = changes(&entries);
            let mut categories = vec![name.to_string()];
            if major {
                categories.push("Major".to_string());
            }
            Some(json!({
                "title": format!("{name} {shown}"),
                "link": link,
                "identityKey": format!("osu:{stream}:{}", id.trim()),
                "whole": true,
                "contentSnippet": crate::parsers::snippet(&html, 500),
                "contentText": crate::parsers::rich(&html),
                "isoDate": get(build, "created_at"),
                "author": "osu!",
                "guid": link,
                "categories": categories,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAZER: &str = "https://osu.ppy.sh/home/changelog?stream=lazer";

    // osu-web's documented shape (ChangelogController@index).
    fn index_json() -> Value {
        json!({ "streams": [], "search": { "stream": "lazer", "limit": 21 }, "builds": [
            { "id": 8123, "version": "2026.1213.0", "display_version": "2026.1213.0", "users": 0,
              "created_at": "2026-12-13T08:30:45+00:00", "youtube_id": null,
              "update_stream": { "id": 7, "name": "lazer", "display_name": "Lazer", "is_featured": true },
              "changelog_entries": [
                { "id": 1, "repository": "ppy/osu", "github_pull_request_id": 13572,
                  "github_url": "https://github.com/ppy/osu/pull/13572", "url": null, "type": "fix",
                  "category": "Reliability", "title": "Fix game crashes when loading <unsupported> locales",
                  "major": true, "created_at": "2026-12-13T08:09:39+00:00" },
                { "id": 2, "type": "add", "category": "Gameplay", "title": "Add a new mod", "major": false },
                { "id": 3, "type": "fix", "category": "Reliability", "title": "Fix a rare hang", "major": false }
              ] },
            { "id": 8100, "version": "2026.1201.0", "display_version": "2026.1201.0",
              "created_at": "2026-12-01T10:00:00+00:00",
              "update_stream": { "id": 7, "name": "lazer", "display_name": "Lazer" },
              "changelog_entries": [] }
        ] })
    }

    fn json_body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    #[test]
    fn reads_builds_from_the_json_answer() {
        let items = parse(LAZER, &json_body(index_json()));
        assert_eq!(items.len(), 2);
        let item = &items[0];
        assert_eq!(item["title"], "Lazer 2026.1213.0");
        assert_eq!(
            item["link"],
            "https://osu.ppy.sh/home/changelog/lazer/2026.1213.0"
        );
        assert_eq!(item["identityKey"], "osu:lazer:8123");
        assert_eq!(item["isoDate"], "2026-12-13T08:30:45+00:00");
        assert_eq!(item["categories"], json!(["Lazer", "Major"]));
        let text = item["contentText"].as_str().unwrap();
        assert!(text.contains("**Reliability**"), "{text}");
        assert!(text.contains("<unsupported>"), "{text}");
        assert!(text.contains("Fix a rare hang"), "{text}");
        assert!(text.contains("**Gameplay**"), "{text}");
        assert_eq!(items[1]["categories"], json!(["Lazer"]));
    }

    #[test]
    fn reads_the_json_embedded_in_the_page() {
        // `json_encode_safe` writes `<` as \u003c, so `</script>` ends it.
        let embedded = index_json()
            .to_string()
            .replace('<', "\\u003c")
            .replace('>', "\\u003e");
        let html = format!(
            "<!DOCTYPE html><html><head><title>changelog | osu!</title></head><body>\
             <div class=\"js-react--changelog-index\"></div>\
             <script id=\"json-index\" type=\"application/json\">\n        {embedded}\n    </script>\
             <script id=\"json-update-streams\" type=\"application/json\">[]</script></body></html>"
        );
        let body = Body {
            text: html,
            json: None,
            xml: Default::default(),
        };
        let items = parse(LAZER, &body);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["identityKey"], "osu:lazer:8123");
    }

    #[test]
    fn long_builds_are_cut_and_other_urls_are_not_read() {
        let entries: Vec<Value> = (0..55)
            .map(|i| json!({ "category": "Code quality", "title": format!("Change {i}") }))
            .collect();
        let (html, major) = changes(&entries);
        assert!(!major);
        assert!(html.contains("Change 39") && !html.contains("Change 40"));
        assert!(html.contains("and 15 more changes"));
        assert!(is_page("https://osu.ppy.sh/home/changelog"));
        assert!(!is_page(
            "https://osu.ppy.sh/home/changelog/lazer/2026.1213.0"
        ));
        assert!(!is_page("https://osu.ppy.sh/home/news?format=atom"));
        assert!(
            parse(
                "https://example.com/home/changelog",
                &json_body(index_json())
            )
            .is_empty()
        );
    }
}
