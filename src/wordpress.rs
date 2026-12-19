//! WordPress sites through their REST API:
//!
//! ```text
//! https://wordpress.org/news/wp-json/wp/v2/posts?per_page=10&_embed
//! https://example.com/?rest_route=/wp/v2/posts&_embed      (no pretty links)
//! ```
//!
//! Most WordPress sites have RSS too, but the API gives the featured image,
//! the author's name and the categories in one answer (with `_embed`), and
//! filters the RSS feed lacks (`categories=12`, `tags=`, `search=`). Before
//! this parser the generic JSON parser read it badly (`[object Object]` as
//! the title). The link stays the entry's identity, as it was.
use serde_json::{Value, json};

use crate::js::{self, get, path};
use crate::parsers::Body;

pub fn is_api(url: &str) -> bool {
    url::Url::parse(url).ok().is_some_and(|u| {
        matches!(u.scheme(), "https" | "http")
            && (u
                .path()
                .trim_end_matches('/')
                .ends_with("/wp-json/wp/v2/posts")
                || u.query_pairs()
                    .any(|(k, v)| k == "rest_route" && v.trim_end_matches('/') == "/wp/v2/posts"))
    })
}

/// The API answered with a list of posts (maybe empty).
pub fn answered(body: &Body) -> bool {
    body.json.as_ref().is_some_and(Value::is_array)
}

fn rendered(value: &Value) -> Option<&str> {
    js::trimmed_str(get(value, "rendered")).or_else(|| js::trimmed_str(value))
}

fn http_url(value: &Value) -> Option<&str> {
    let text = js::trimmed_str(value)?;
    let url = url::Url::parse(text).ok()?;
    matches!(url.scheme(), "http" | "https").then_some(text)
}

/// `date_gmt` is UTC without a zone ("2026-12-17T17:11:19").
fn utc(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .ok()
        .map(|d| d.and_utc().format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string())
}

pub fn parse(url: &str, body: &Body) -> Vec<Value> {
    if !is_api(url) {
        return Vec::new();
    }
    let Some(Value::Array(posts)) = &body.json else {
        return Vec::new();
    };
    posts
        .iter()
        .filter_map(|post| {
            let link = http_url(get(post, "link"))?;
            let title = crate::text::html_to_text(rendered(get(post, "title"))?);
            let title = js::collapse_ws(&title);
            let excerpt = rendered(get(post, "excerpt")).unwrap_or_default();
            let content = rendered(get(post, "content")).unwrap_or(excerpt);
            let embedded = get(post, "_embedded");
            let image = get(embedded, "wp:featuredmedia")
                .as_array()
                .and_then(|m| m.first())
                .and_then(|media| {
                    http_url(path(
                        media,
                        &["media_details", "sizes", "large", "source_url"],
                    ))
                    .or_else(|| http_url(get(media, "source_url")))
                })
                .or_else(|| http_url(get(post, "jetpack_featured_media_url")));
            let author = get(embedded, "author")
                .as_array()
                .and_then(|a| a.first())
                .and_then(|a| js::trimmed_str(get(a, "name")));
            let mut categories: Vec<String> = get(embedded, "wp:term")
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_array)
                .flatten()
                .filter(|term| get(term, "taxonomy").as_str() != Some("post_tag"))
                .filter_map(|term| js::trimmed_str(get(term, "name")))
                .map(crate::text::html_to_text)
                .collect();
            categories.dedup();
            Some(json!({
                "title": title.trim(),
                "link": link,
                "contentSnippet": crate::parsers::snippet(excerpt, 500),
                "contentText": crate::parsers::rich(content),
                "isoDate": utc(get(post, "date_gmt")),
                "enclosure": image,
                "author": author,
                "guid": rendered(get(post, "guid")).unwrap_or(link),
                "categories": categories,
            }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NEWS: &str = "https://wordpress.org/news/wp-json/wp/v2/posts?per_page=3&_embed";

    fn body(json: Value) -> Body {
        Body {
            text: json.to_string(),
            json: Some(json),
            xml: Default::default(),
        }
    }

    // The answer of 19.12.2026 (one post, shortened).
    fn answer() -> Value {
        json!([{
            "id": 22268, "date_gmt": "2026-12-17T17:11:19",
            "guid": { "rendered": "https://wordpress.org/news/?p=22268" },
            "link": "https://wordpress.org/news/2026/12/wp-browser-extension-firefox/",
            "title": { "rendered": "WordPress Browser Extension Now Available for Firefox &#8211; Beta" },
            "excerpt": { "rendered": "<p>The official WordPress Browser Extension is now available for Firefox.</p>\n" },
            "content": { "rendered": "<p>The official <a href=\"https://wordpress.org/ext\">extension</a> is now available.</p>" },
            "_embedded": {
                "author": [{ "name": "Jake Goldman" }],
                "wp:featuredmedia": [{ "source_url": "https://wordpress.org/news/files/2026/12/firefox-newsroom-cropped.png",
                    "media_details": { "sizes": { "large": { "source_url": "https://wordpress.org/news/files/2026/12/firefox-1024.png" } } } }],
                "wp:term": [
                    [{ "name": "Development", "taxonomy": "category" }, { "name": "Features &amp; More", "taxonomy": "category" }],
                    [{ "name": "development", "taxonomy": "post_tag" }]
                ]
            }
        }])
    }

    #[test]
    fn posts_with_their_embedded_parts() {
        let items = parse(NEWS, &body(answer()));
        assert_eq!(items.len(), 1);
        let post = &items[0];
        assert_eq!(
            post["title"],
            "WordPress Browser Extension Now Available for Firefox – Beta"
        );
        assert_eq!(
            post["link"],
            "https://wordpress.org/news/2026/12/wp-browser-extension-firefox/"
        );
        assert!(
            post.get("identityKey").is_none(),
            "the link stays the identity"
        );
        assert_eq!(post["isoDate"], "2026-12-17T17:11:19.000Z");
        assert_eq!(post["author"], "Jake Goldman");
        assert_eq!(
            post["enclosure"],
            "https://wordpress.org/news/files/2026/12/firefox-1024.png"
        );
        assert_eq!(
            post["categories"],
            json!(["Development", "Features & More"])
        );
        assert_eq!(
            post["contentSnippet"],
            "The official WordPress Browser Extension is now available for Firefox."
        );
        assert!(
            post["contentText"]
                .as_str()
                .unwrap()
                .contains("(https://wordpress.org/ext)")
        );
        assert_eq!(post["guid"], "https://wordpress.org/news/?p=22268");
    }

    #[test]
    fn only_the_posts_route() {
        assert!(is_api(NEWS));
        assert!(is_api(
            "https://example.com/?rest_route=/wp/v2/posts&_embed"
        ));
        assert!(is_api("https://example.com/blog/wp-json/wp/v2/posts/"));
        assert!(!is_api("https://example.com/wp-json/wp/v2/pages"));
        assert!(!is_api("https://example.com/feed/"));
        let empty = body(json!([]));
        assert!(answered(&empty));
        assert!(parse(NEWS, &empty).is_empty());
        assert!(!answered(&body(json!({ "code": "rest_no_route" }))));
    }
}
