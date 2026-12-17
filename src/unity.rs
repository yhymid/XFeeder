//! Unity editor releases from Unity's release API.
//!
//! `unity.com/releases/editor/archive` needs JavaScript and there is no RSS;
//! the Hub and the archive read one JSON API:
//!
//! ```text
//! https://services.api.unity.com/unity/editor/release/v1/releases?limit=5&order=RELEASE_DATE_DESC&stream=LTS
//! ```
//!
//! `stream` is `LTS`, `SUPPORTED`, `BETA`, `ALPHA` or `TECH`. `results[]`
//! holds `version` ("6000.7.1f1", the id), `releaseDate` (ISO),
//! `releaseNotes.url` (a Markdown file), `stream`, `recommended` and
//! `downloads`, which makes one release about 130 KB: keep `limit` small.
//! The link is the release page: `unity.com/releases/editor/whats-new/<version>`
//! (`/beta/` and `/alpha/` for those streams).
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        u.host_str() == Some("services.api.unity.com")
            && u.path().trim_end_matches('/') == "/unity/editor/release/v1/releases"
    })
}

/// An answer without releases: an empty feed, not an unknown format.
pub fn empty(body: &Body) -> bool {
    body.json
        .as_ref()
        .is_some_and(|json| get(json, "results").as_array().is_some_and(Vec::is_empty))
}

fn stream_of(url: &str) -> Option<String> {
    url::Url::parse(url)
        .ok()?
        .query_pairs()
        .find(|(k, _)| k == "stream")
        .map(|(_, v)| v.to_ascii_uppercase())
}

/// "LTS" → "LTS", "SUPPORTED" → "Supported", "BETA" → "Beta".
fn label(stream: &str) -> String {
    match stream.to_ascii_uppercase().as_str() {
        "LTS" => "LTS".into(),
        "TECH" => "Tech".into(),
        other => {
            let mut chars = other.chars();
            chars.next().map_or_else(String::new, |first| {
                first.to_string() + &chars.as_str().to_ascii_lowercase()
            })
        }
    }
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(json) = &body.json else {
        return Vec::new();
    };
    let asked = stream_of(url);
    get(json, "results")
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|release| {
            let version = js::trimmed_str(get(release, "version"))?;
            let stream = js::trimmed_str(get(release, "stream"))
                .map(str::to_string)
                .or_else(|| asked.clone())
                .unwrap_or_default();
            let page = match stream.to_ascii_uppercase().as_str() {
                "BETA" => "beta",
                "ALPHA" => "alpha",
                _ => "whats-new",
            };
            let link = format!("https://unity.com/releases/editor/{page}/{version}");
            let notes = js::trimmed_str(path(release, &["releaseNotes", "url"]))
                .filter(|u| u.starts_with("https://"));
            let recommended = get(release, "recommended") == &Value::Bool(true);
            let mut html = String::new();
            if !stream.is_empty() {
                html.push_str(&format!("<p>Stream: {}</p>", label(&stream)));
            }
            if let Some(notes) = notes {
                html.push_str(&format!("<p><a href=\"{notes}\">Release notes</a></p>"));
            }
            let mut categories = Vec::new();
            if !stream.is_empty() {
                categories.push(label(&stream));
            }
            if recommended {
                categories.push("Recommended".to_string());
            }
            Some(json!({
                "title": format!("Unity {version}"),
                "link": link,
                "identityKey": format!("unity:{version}"),
                "contentSnippet": crate::parsers::snippet(&html, 500),
                "contentText": crate::parsers::rich(&html),
                "isoDate": get(release, "releaseDate"),
                "author": "Unity",
                "guid": link,
                "categories": categories,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LTS: &str = "https://services.api.unity.com/unity/editor/release/v1/releases?limit=5&order=RELEASE_DATE_DESC&stream=LTS";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // The shape of 17.12.2026 (downloads trimmed).
    fn release(version: &str, date: &str, stream: Option<&str>) -> Value {
        let mut r = json!({ "version": version, "releaseDate": date,
            "releaseNotes": { "url": format!("https://storage.googleapis.com/live-platform-resources-prd/templates/assets/{version}.md"), "type": "MD" },
            "downloads": [{ "url": "https://download.unity3d.com/x.tar.xz", "platform": "LINUX", "modules": [] }] });
        if let Some(stream) = stream {
            r["stream"] = json!(stream);
            r["recommended"] = json!(stream == "LTS");
        }
        r
    }

    #[test]
    fn reads_releases_with_their_pages() {
        let json = json!({ "offset": 0, "limit": 2, "total": 447, "results": [
            release("6000.7.1f1", "2026-12-17T13:32:51.741Z", Some("LTS")),
            release("6000.3.29f1", "2026-12-10T10:00:00.000Z", None),
        ] });
        let items = parse(LTS, &body(json));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0]["title"], "Unity 6000.7.1f1");
        assert_eq!(
            items[0]["link"],
            "https://unity.com/releases/editor/whats-new/6000.7.1f1"
        );
        assert_eq!(items[0]["identityKey"], "unity:6000.7.1f1");
        assert_eq!(items[0]["isoDate"], "2026-12-17T13:32:51.741Z");
        assert_eq!(items[0]["categories"], json!(["LTS", "Recommended"]));
        let text = items[0]["contentText"].as_str().unwrap();
        assert!(
            text.contains("[Release notes](https://storage.googleapis.com/"),
            "{text}"
        );
        // No `stream` in the release: the stream asked for in the URL.
        assert_eq!(items[1]["categories"], json!(["LTS"]));
    }

    #[test]
    fn beta_and_alpha_link_their_own_pages() {
        let url = LTS.replace("stream=LTS", "stream=BETA");
        let json =
            json!({ "results": [release("6000.8.0b3", "2026-12-16T10:00:00.000Z", Some("BETA"))] });
        let items = parse(&url, &body(json));
        assert_eq!(
            items[0]["link"],
            "https://unity.com/releases/editor/beta/6000.8.0b3"
        );
        assert_eq!(items[0]["categories"], json!(["Beta"]));
        let json = json!({ "results": [release("6000.9.0a1", "2026-12-16T10:00:00.000Z", Some("ALPHA"))] });
        assert_eq!(
            parse(&url, &body(json))[0]["link"],
            "https://unity.com/releases/editor/alpha/6000.9.0a1"
        );
    }

    #[test]
    fn an_empty_list_is_an_answer_and_other_urls_are_not_read() {
        let empty_list = super::empty;
        let empty = body(json!({ "offset": 0, "limit": 5, "total": 0, "results": [] }));
        assert!(empty_list(&empty));
        assert!(!empty_list(&body(json!({ "error": "x" }))));
        assert!(parse(LTS, &empty).is_empty());
        assert!(!is_api(
            "https://services.api.unity.com/unity/editor/release/v1/other"
        ));
        assert!(!is_api(
            "https://example.com/unity/editor/release/v1/releases"
        ));
    }
}
