//! What a page says for search engines, in the words of schema.org
//! (`<script type="application/ld+json">`): names, versions, prices, days,
//! the same on every site and next to a design that changes.

use serde_json::Value;

use crate::js::{self, get};

/// Where a script ends.
fn end_of(script: &str) -> Option<usize> {
    let ends = script.match_indices("</").map(|(at, _)| at);
    let mut ends = ends.filter(|&at| {
        let tag = script[at + 2..].get(..6);
        tag.is_some_and(|tag| tag.eq_ignore_ascii_case("script"))
    });
    ends.next()
}

/// The scripts of a page that hold such data.
fn scripts(html: &str) -> impl Iterator<Item = &str> {
    const KIND: &str = "application/ld+json";
    let mut from = 0;
    std::iter::from_fn(move || {
        loop {
            let found = html[from..].find(KIND)? + from;
            from = found + KIND.len();
            // Inside the tag of a script, whose text begins after it.
            let tag = html[..found].rfind('<')?;
            let script = html[tag..].get(..7);
            if script.is_none_or(|tag| !tag.eq_ignore_ascii_case("<script")) {
                continue;
            }
            let start = html[found..].find('>')? + found + 1;
            let end = end_of(&html[start..])? + start;
            from = end;
            return Some(&html[start..end]);
        }
    })
}

/// One of them, also with line breaks in its texts, which JSON does not allow.
fn data(script: &str) -> Option<Value> {
    let script = script.trim().trim_start_matches("<![CDATA[");
    let script = script.trim_end_matches("]]>").trim_end_matches(';').trim();
    if let Ok(data) = serde_json::from_str(script) {
        return Some(data);
    }
    let clean = script.replace(|c: char| c.is_control(), " ");
    serde_json::from_str(&clean).ok()
}

pub fn in_page(html: &str) -> impl Iterator<Item = Value> {
    // (A page has a few of them.)
    scripts(html).take(1_000).filter_map(data)
}

/// A kind or a state without the address before it: "InStock" of
/// "https://schema.org/InStock".
pub fn word(value: &Value) -> &str {
    let word = js::trimmed_str(value).unwrap_or("");
    word.rsplit(['/', '#']).next().unwrap_or(word)
}

/// What a thing is ("Product"), often several at once.
pub fn kinds(thing: &Value) -> Vec<&str> {
    match get(thing, "@type") {
        Value::Array(all) => all.iter().map(word).collect(),
        Value::Null => Vec::new(),
        one => vec![word(one)],
    }
}

pub fn is(thing: &Value, kinds: &[&str]) -> bool {
    self::kinds(thing).iter().any(|kind| kinds.contains(kind))
}

/// The first of several, or the only one.
pub fn first(value: &Value) -> &Value {
    match value {
        Value::Array(list) => list.first().unwrap_or(&Value::Null),
        one => one,
    }
}

/// A text or a number on one line, without entities (many sites have
/// "&amp;" where JSON needs none).
pub fn text(value: &Value) -> String {
    let text = match value {
        Value::Number(number) => number.to_string(),
        value => js::trimmed_str(value).unwrap_or("").to_string(),
    };
    let text = match text.contains('&') {
        true => crate::text::decode_entities(&text),
        false => text,
    };
    js::collapse_ws(&crate::text::clean_invisible(&text))
        .trim()
        .to_string()
}

pub fn name(thing: &Value) -> String {
    let name = text(get(thing, "name"));
    match name.is_empty() {
        true => text(get(thing, "headline")),
        false => name,
    }
}

pub fn address(thing: &Value) -> Option<&str> {
    let address = [get(thing, "url"), get(thing, "@id")]
        .into_iter()
        .find_map(js::trimmed_str)?;
    (address.starts_with("http") || address.starts_with('/')).then_some(address)
}

pub fn picture(thing: &Value) -> Option<String> {
    let image = first(get(thing, "image"));
    let image = match image {
        Value::Object(_) => js::or(&[get(image, "contentUrl"), get(image, "url")]),
        image => image,
    };
    // (Of a video, from the smallest to the largest.)
    let still = match get(thing, "thumbnailUrl") {
        Value::Array(stills) => stills.last().unwrap_or(&Value::Null),
        still => still,
    };
    let image = js::trimmed_str(image).or_else(|| js::trimmed_str(still));
    image.map(str::to_string)
}

/// Who wrote, sells or holds it.
pub fn who(thing: &Value, roles: &[&str]) -> Option<String> {
    let names = roles.iter().map(|role| {
        let who = first(get(thing, role));
        text(if who.is_object() {
            get(who, "name")
        } else {
            who
        })
    });
    let mut names = names.filter(|who| !who.is_empty());
    names.next()
}

/// The first object in `value` that `is` is true for, from the outside in.
pub fn find<'a>(value: &'a Value, is: &impl Fn(&Value) -> bool) -> Option<&'a Value> {
    if value.is_object() && is(value) {
        return Some(value);
    }
    match value {
        Value::Array(list) => list.iter().find_map(|value| find(value, is)),
        Value::Object(map) => map.values().find_map(|value| find(value, is)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn data_of_a_page() {
        let page = "<p>application/ld+json is a type.</p>
            <script type=\"application/ld+json\">{\"a\": 1}</script>
            <SCRIPT data-x='1' type='application/ld+json; charset=utf-8'><![CDATA[{\"b\": \"two\nlines\"}]]></SCRIPT>
            <script type=\"application/ld+json\">{broken</script>
            <link type=\"application/ld+json\" href=\"/x\"><script>var x;</script>
            <script type=\"application/ld+json\">[{\"c\": {\"d\": 4}}];</script>
            <script type=\"application/ld+json\">{\"cut\": ";
        let all: Vec<Value> = in_page(page).collect();
        assert_eq!(
            all,
            [
                json!({ "a": 1 }),
                json!({ "b": "two lines" }),
                json!([{ "c": { "d": 4 } }])
            ]
        );
        assert_eq!(
            find(&all[2], &|v| v.get("d").is_some()),
            Some(&json!({ "d": 4 }))
        );
        assert_eq!(find(&all[2], &|v| v.get("e").is_some()), None);
        assert_eq!(
            in_page("").count() + in_page("application/ld+json").count(),
            0
        );
    }
}
