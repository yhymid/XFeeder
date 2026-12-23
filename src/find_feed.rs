//! Reading a web page that stands where a feed was expected.
use std::sync::LazyLock;

use regex::Regex;
use url::Url;

use crate::text::decode_entities;

static TAG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<(base)\s((?:[^>"']|"[^"]*"|'[^']*')*)>"#).expect("static regex")
});
static ATTRIBUTE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)([a-z][a-z0-9:_-]*)\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'>]+))"#)
        .expect("static regex")
});

fn attribute(attributes: &str, name: &str) -> String {
    ATTRIBUTE
        .captures_iter(attributes)
        .find(|c| c[1].eq_ignore_ascii_case(name))
        .and_then(|c| c.get(2).or(c.get(3)).or(c.get(4)))
        .map(|value| decode_entities(value.as_str()).trim().to_string())
        .unwrap_or_default()
}

/// The address relative links of the page start from: `<base href>`, or
/// the page's own (after its redirects).
pub fn base_of(page: &str, html: &str) -> Option<Url> {
    let page = Url::parse(page).ok()?;
    // Only a page's head holds it, long before any limit here.
    let mut end = html.len().min(64 * 1024);
    while !html.is_char_boundary(end) {
        end -= 1;
    }
    let named = TAG
        .captures_iter(&html[..end])
        .find(|c| c[1].eq_ignore_ascii_case("base"))
        .map(|c| attribute(&c[2], "href"))
        .filter(|href| !href.is_empty())
        .and_then(|href| page.join(&href).ok())
        .filter(|base| matches!(base.scheme(), "http" | "https"));
    Some(named.unwrap_or(page))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_start_from_the_page_or_its_own_base() {
        let base = |page: &str, html: &str| base_of(page, html).unwrap().to_string();
        let page = "https://example.com/blog/post";
        assert_eq!(base(page, "<head><title>T</title></head>"), page);
        assert_eq!(
            base(page, r#"<head><base href="/7/"/></head>"#),
            "https://example.com/7/"
        );
        assert_eq!(
            base(
                page,
                "<BASE target=_blank href='https://cdn.example.com/x/'>"
            ),
            "https://cdn.example.com/x/"
        );
        for nothing in [
            r#"<base href="">"#,
            r#"<base href="javascript:x">"#,
            "<base>",
        ] {
            assert_eq!(base(page, nothing), page, "{nothing}");
        }
    }
}
