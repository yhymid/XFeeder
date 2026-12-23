//! `rsshub://<route>` feed URLs (as RSSHub Radar and Follow write them): the
//! route on your RSSHub instance, `Settings.RssHub`.
//!
//! `rsshub://github/issue/DIYgod/RSSHub` with `"RssHub":
//! "https://rsshub.example.com"` is fetched from
//! `https://rsshub.example.com/github/issue/DIYgod/RSSHub`. The feed keeps
//! its `rsshub://` address everywhere else (history, snapshot, dashboard), so
//! moving to another instance posts nothing again. There is no default
//! instance: the public rsshub.app answers with a Cloudflare challenge
//! (checked 18.12.2026) and asks people to host their own.
use serde_json::Value;

use crate::js;

const SCHEME: &str = "rsshub://";

pub fn is_url(url: &str) -> bool {
    url.get(..SCHEME.len())
        .is_some_and(|p| p.eq_ignore_ascii_case(SCHEME))
}

/// The address of a server in the config without its trailing slashes, when
/// it is an http(s) address without a query.
pub fn server(value: &Value) -> Option<String> {
    let text = js::trimmed_str(value)?;
    let parsed = url::Url::parse(text).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some()
        && parsed.query().is_none()
        && parsed.fragment().is_none())
    .then(|| text.trim_end_matches('/').to_string())
}

/// The address an `rsshub://` URL is fetched from: `None` for any other URL,
/// an error when no instance is set or the route is empty.
pub fn expand(root: &Value, url: &str) -> Option<Result<String, String>> {
    if !is_url(url) {
        return None;
    }
    let route = url[SCHEME.len()..].trim_start_matches('/');
    if route.is_empty() {
        return Some(Err(
            "rsshub:// needs a route, e.g. rsshub://github/issue/DIYgod/RSSHub".into(),
        ));
    }
    let instance = js::get(js::get(root, "Settings"), "RssHub");
    Some(match server(instance) {
        Some(instance) => Ok(format!("{instance}/{route}")),
        None => {
            Err("rsshub:// feeds need Settings.RssHub, the address of your RSSHub instance".into())
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn routes_go_to_the_instance() {
        let root = json!({ "Settings": { "RssHub": "https://rsshub.example.com/" } });
        assert_eq!(
            expand(&root, "rsshub://github/issue/DIYgod/RSSHub?limit=5"),
            Some(Ok(
                "https://rsshub.example.com/github/issue/DIYgod/RSSHub?limit=5".into()
            ))
        );
        assert_eq!(
            expand(&root, "RSSHub:///telegram/channel/awesomeRSSHub"),
            Some(Ok(
                "https://rsshub.example.com/telegram/channel/awesomeRSSHub".into()
            ))
        );
        // An instance under a path.
        let sub = json!({ "Settings": { "RssHub": "http://192.168.1.5:1200/rss" } });
        assert_eq!(
            expand(&sub, "rsshub://bilibili/user/video/2267573"),
            Some(Ok(
                "http://192.168.1.5:1200/rss/bilibili/user/video/2267573".into()
            ))
        );
        assert_eq!(expand(&root, "https://example.com/feed"), None);
        assert!(is_url("rsshub://x") && !is_url("rss://x") && !is_url("rsshub:/x"));
    }

    #[test]
    fn no_instance_or_no_route_is_an_error() {
        for root in [
            json!({}),
            json!({ "Settings": { "RssHub": "" } }),
            json!({ "Settings": { "RssHub": "ftp://rsshub.example.com" } }),
            json!({ "Settings": { "RssHub": "https://rsshub.example.com/?key=1" } }),
        ] {
            assert!(
                matches!(expand(&root, "rsshub://github/trending"), Some(Err(_))),
                "{root}"
            );
        }
        let root = json!({ "Settings": { "RssHub": "https://rsshub.example.com" } });
        assert!(matches!(expand(&root, "rsshub://"), Some(Err(_))));
    }
}
