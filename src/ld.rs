//! What a page says for search engines, in the words of schema.org
//! (`<script type="application/ld+json">`): names, versions, prices, days,
//! the same on every site and next to a design that changes.

use serde_json::Value;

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
    scripts(html).filter_map(data)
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
