//! `ImageProxy` (off by default): a post's image is loaded through a relay,
//! for sites whose images Discord or Telegram cannot load (hotlink
//! protection, a referrer check), as rsstt-img-relay does for
//! RSS-to-Telegram-Bot.
//!
//! The setting is a URL prefix. With `{url}` in it the image URL is put
//! there, percent-encoded (`https://images.weserv.nl/?url={url}`); without,
//! the image URL is appended as it is (`https://relay.example.com/`, the
//! rsstt-img-relay form). `ImageProxyHosts` limits it to images from some
//! hosts (and their subdomains). A channel can set its own `ImageProxy`
//! (`false` = none for that channel) and `ImageProxyHosts`.
//!
//! Only the address in the post changes: the relay is asked by Discord or
//! Telegram, never by XFeeder, and the image check before sending is done
//! on the image itself.
use serde_json::Value;

use crate::js;

#[derive(Clone, Debug, PartialEq)]
pub struct ImageProxy {
    prefix: String,
    hosts: Vec<String>,
}

fn prefix_of(value: &Value) -> Option<String> {
    let prefix = js::trimmed_str(value)?;
    let parsed = url::Url::parse(&prefix.replace("{url}", "x")).ok()?;
    matches!(parsed.scheme(), "http" | "https").then(|| prefix.to_string())
}

fn hosts_of(value: &Value) -> Option<Vec<String>> {
    value.as_array().map(|hosts| {
        hosts
            .iter()
            .filter_map(|h| js::trimmed_str(h))
            .map(|h| h.trim_start_matches('.').to_ascii_lowercase())
            .filter(|h| !h.is_empty())
            .collect()
    })
}

impl ImageProxy {
    /// The proxy for a channel: its own `ImageProxy` (`false` = none), else
    /// `Settings.ImageProxy`; hosts likewise. `None` when unset or not an
    /// http(s) prefix.
    pub fn for_channel(root: &Value, channel_raw: &Value) -> Option<Self> {
        let settings = js::get(root, "Settings");
        let own = js::get(channel_raw, "ImageProxy");
        if own == &Value::Bool(false) {
            return None;
        }
        let prefix = prefix_of(own).or_else(|| prefix_of(js::get(settings, "ImageProxy")))?;
        let hosts = hosts_of(js::get(channel_raw, "ImageProxyHosts"))
            .or_else(|| hosts_of(js::get(settings, "ImageProxyHosts")))
            .unwrap_or_default();
        Some(Self { prefix, hosts })
    }

    /// The image's address through the relay; `None` to leave it as it is
    /// (not http(s), a host not listed, already through the relay).
    pub fn apply(&self, image: &str) -> Option<String> {
        let parsed = url::Url::parse(image).ok()?;
        if !matches!(parsed.scheme(), "http" | "https") {
            return None;
        }
        let bare = self.prefix.split("{url}").next().unwrap_or(&self.prefix);
        if image.starts_with(bare) {
            return None;
        }
        if !self.hosts.is_empty() {
            let host = parsed.host_str()?.to_ascii_lowercase();
            let listed = self
                .hosts
                .iter()
                .any(|h| host == *h || host.ends_with(&format!(".{h}")));
            if !listed {
                return None;
            }
        }
        Some(if self.prefix.contains("{url}") {
            let encoded: String = url::form_urlencoded::byte_serialize(image.as_bytes()).collect();
            self.prefix.replace("{url}", &encoded)
        } else {
            format!("{}{image}", self.prefix)
        })
    }
}

/// The entry with its image through the channel's relay, when one is set
/// and applies.
pub fn with_proxy(root: &Value, channel_raw: &Value, entry: &Value) -> Option<Value> {
    let proxy = ImageProxy::for_channel(root, channel_raw)?;
    let image = js::trimmed_str(js::get(entry, "enclosure"))?;
    let proxied = proxy.apply(image)?;
    let mut entry = entry.clone();
    entry["enclosure"] = Value::String(proxied);
    // The other pictures of the post (`images`) go the same way.
    if let Some(images) = entry.get_mut("images").and_then(Value::as_array_mut) {
        for image in images {
            if let Some(proxied) = image.as_str().and_then(|i| proxy.apply(i)) {
                *image = Value::String(proxied);
            }
        }
    }
    Some(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn appends_or_fills_in_the_image_address() {
        let relay = ImageProxy::for_channel(
            &json!({ "Settings": { "ImageProxy": "https://relay.example.com/" } }),
            &json!({}),
        )
        .unwrap();
        assert_eq!(
            relay
                .apply("https://site.example/img/1.jpg?w=800")
                .as_deref(),
            Some("https://relay.example.com/https://site.example/img/1.jpg?w=800")
        );
        // Already through the relay, or not http(s): left alone.
        assert_eq!(
            relay.apply("https://relay.example.com/https://site.example/1.jpg"),
            None
        );
        assert_eq!(relay.apply("data:image/png;base64,AAAA"), None);
        let weserv = ImageProxy::for_channel(
            &json!({ "Settings": { "ImageProxy": "https://images.weserv.nl/?url={url}&w=1200" } }),
            &json!({}),
        )
        .unwrap();
        assert_eq!(
            weserv
                .apply("https://site.example/a b.jpg?x=1&y=2")
                .as_deref(),
            Some(
                "https://images.weserv.nl/?url=https%3A%2F%2Fsite.example%2Fa+b.jpg%3Fx%3D1%26y%3D2&w=1200"
            )
        );
    }

    #[test]
    fn hosts_and_channels_choose_what_goes_through() {
        let root = json!({ "Settings": {
            "ImageProxy": "https://relay.example.com/",
            "ImageProxyHosts": ["blocked.example", ".cdn.example"]
        } });
        let proxy = ImageProxy::for_channel(&root, &json!({})).unwrap();
        assert!(proxy.apply("https://blocked.example/1.jpg").is_some());
        assert!(proxy.apply("https://img.blocked.example/1.jpg").is_some());
        assert!(proxy.apply("https://a.cdn.example/1.jpg").is_some());
        assert!(proxy.apply("https://notblocked.example/1.jpg").is_none());
        assert!(proxy.apply("https://other.example/1.jpg").is_none());
        // A channel turns it off, or sets its own relay and hosts.
        assert!(ImageProxy::for_channel(&root, &json!({ "ImageProxy": false })).is_none());
        let own = ImageProxy::for_channel(
            &root,
            &json!({ "ImageProxy": "https://mine.example/", "ImageProxyHosts": [] }),
        )
        .unwrap();
        assert_eq!(
            own.apply("https://other.example/1.jpg").as_deref(),
            Some("https://mine.example/https://other.example/1.jpg")
        );
        // Unset or not an http(s) prefix: no proxy.
        assert!(ImageProxy::for_channel(&json!({}), &json!({})).is_none());
        assert!(
            ImageProxy::for_channel(
                &json!({ "Settings": { "ImageProxy": "ftp://x/" } }),
                &json!({})
            )
            .is_none()
        );
        let entry = json!({ "enclosure": "https://blocked.example/1.jpg", "title": "t" });
        assert_eq!(
            with_proxy(&root, &json!({}), &entry).unwrap()["enclosure"],
            "https://relay.example.com/https://blocked.example/1.jpg"
        );
        assert!(with_proxy(&root, &json!({}), &json!({ "enclosure": null })).is_none());
        // The other pictures of a post go through the relay too.
        let entry = json!({ "enclosure": "https://blocked.example/1.jpg",
                            "images": ["https://blocked.example/2.jpg", "https://other.example/3.jpg"] });
        assert_eq!(
            with_proxy(&root, &json!({}), &entry).unwrap()["images"],
            json!([
                "https://relay.example.com/https://blocked.example/2.jpg",
                "https://other.example/3.jpg"
            ])
        );
    }
}
