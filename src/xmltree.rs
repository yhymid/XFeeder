//! Strict XML → JSON conversion with the shape xml2js produced for XFeeder
//! (`explicitArray: false`, attributes under `ATTR`, text under `VALUE`,
//! text kept as strings), so parser field access is unchanged.
//!
//! Hardened for untrusted feeds: nesting is capped (a deep document would
//! overflow the stack and abort the whole process), anything after the root
//! element is ignored (Cloudflare appends a `<script>` to some feeds), and
//! HTML entities such as `&nbsp;` are resolved instead of failing the whole
//! document; unknown ones stay as written.
//!
//! A text may hold its markup as elements instead of escaped: Atom's
//! `type="xhtml"` (GitLab's activity, planets), or a description that its
//! author did not escape. It becomes the same HTML that the others have.

use std::sync::LazyLock;

use quick_xml::events::Event;
use quick_xml::name::QName;
use quick_xml::reader::Reader;
use regex::Regex;
use serde_json::{Map, Value};

struct Frame {
    name: String,
    attrs: Map<String, Value>,
    children: Map<String, Value>,
    text: String,
    cdata: bool,
    /// Of an element whose markup is text ([`holds_markup`]): where its
    /// content begins and its name as written.
    source: Option<(usize, String)>,
}

/// Whether elements in this one are the markup of its text.
fn holds_markup(name: &str) -> bool {
    matches!(
        name,
        "title" | "description" | "summary" | "content" | "content:encoded" | "xhtml:body"
    )
}

/// Markup from an XML document as HTML: `<html:p>` is `<p>`, `<a id="x"/>`
/// has an end, and a CDATA section is text.
fn as_html(source: &str) -> String {
    static PARTS: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?s)<!\[CDATA\[(.*?)\]\]>|<(/?)(?:[\w.-]+:)?([\w.-]+)((?:[^<>\x22']|\x22[^\x22]*\x22|'[^']*')*?)(/?)>")
            .expect("static")
    });
    const VOID: [&str; 9] = [
        "br", "img", "hr", "wbr", "source", "input", "col", "embed", "track",
    ];
    let html = PARTS.replace_all(source, |part: &regex::Captures| {
        if let Some(text) = part.get(1) {
            let text = text.as_str().replace('&', "&amp;").replace('<', "&lt;");
            return text.replace('>', "&gt;");
        }
        let (name, attrs) = (&part[3], &part[4]);
        match part[5].is_empty() || VOID.contains(&name) {
            true => format!("<{}{name}{attrs}{}>", &part[2], &part[5]),
            false => format!("<{name}{attrs}></{name}>"),
        }
    });
    html.into_owned()
}

/// Deeper documents are rejected; real feeds nest fewer than 20 levels.
const MAX_DEPTH: usize = 256;

/// Text stays text: xml2js-style number conversion turned "1.10" into
/// "1.1" and changed the digits of 20-digit ids. (Moved, not copied: the
/// text of an item is most of a feed.)
fn convert_text(text: String) -> Value {
    Value::String(text)
}

/// `&name;` / `&#NN;` with XML and HTML5 names; unknown names stay literal.
fn entity(name: &str, out: &mut String) {
    // The five XML entities are nearly every reference in a feed (HTML
    // escaped into RSS: `&lt;p&gt;`); they need no lookup or copy.
    let known = match name {
        "lt" => "<",
        "gt" => ">",
        "amp" => "&",
        "quot" => "\"",
        "apos" => "'",
        _ => {
            let written = format!("&{name};");
            match quick_xml::escape::unescape_with(&written, crate::text::html_entity) {
                Ok(text) => out.push_str(&text),
                Err(_) => out.push_str(&written),
            }
            return;
        }
    };
    out.push_str(known);
}

fn finish(frame: Frame) -> Value {
    let Frame {
        attrs,
        mut children,
        text,
        cdata,
        ..
    } = frame;
    let whitespace = text.chars().all(char::is_whitespace);
    if !attrs.is_empty() {
        children.insert("ATTR".into(), Value::Object(attrs));
    }
    if whitespace && !cdata {
        if children.is_empty() {
            return Value::String(text);
        }
    } else {
        children.insert("VALUE".into(), convert_text(text));
    }
    if children.len() == 1 && children.contains_key("VALUE") {
        return children.remove("VALUE").expect("present");
    }
    Value::Object(children)
}

fn attach(parent: &mut Map<String, Value>, name: String, value: Value) {
    // One lookup (entry) instead of a lookup and then an insert.
    match parent.entry(name) {
        serde_json::map::Entry::Vacant(slot) => {
            slot.insert(value);
        }
        serde_json::map::Entry::Occupied(mut slot) => match slot.get_mut() {
            Value::Array(items) => items.push(value),
            existing => {
                let previous = existing.take();
                *existing = Value::Array(vec![previous, value]);
            }
        },
    }
}

/// Namespaces by URI, not by the prefix a feed happens to use: sbox writes
/// Atom's `author` as `a10:author`, Debian's Dublin Core has no trailing
/// slash. Known URIs get one fixed prefix.
fn canonical_prefix(uri: &str) -> Option<&'static str> {
    match uri.trim().trim_end_matches('/') {
        "http://www.w3.org/2005/Atom" => Some("atom"),
        "http://purl.org/dc/elements/1.1" => Some("dc"),
        "http://search.yahoo.com/mrss" => Some("media"),
        "http://purl.org/rss/1.0/modules/content" => Some("content"),
        "http://www.youtube.com/xml/schemas/2015" => Some("yt"),
        "http://www.w3.org/1999/xhtml" => Some("xhtml"),
        _ => None,
    }
}

/// Declarations of one element: prefix → its canonical prefix.
fn declarations(attrs: &Map<String, Value>) -> Vec<(String, &'static str)> {
    attrs
        .iter()
        .filter_map(|(k, v)| {
            let prefix = k.strip_prefix("xmlns:")?;
            Some((prefix.to_string(), canonical_prefix(v.as_str()?)?))
        })
        .collect()
}

fn canonical_name(name: &str, scopes: &[Vec<(String, &'static str)>]) -> Option<String> {
    let (prefix, local) = name.split_once(':')?;
    let canon = scopes
        .iter()
        .rev()
        .flat_map(|s| s.iter())
        .find(|(p, _)| p == prefix)
        .map(|(_, c)| *c)?;
    (canon != prefix).then(|| format!("{canon}:{local}"))
}

/// A piece of the document, which is text already. (`from_utf8_lossy` looks at
/// its bytes one by one.)
fn decoded(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    match std::str::from_utf8(bytes) {
        Ok(text) => text.into(),
        Err(_) => String::from_utf8_lossy(bytes),
    }
}

pub fn parse(xml: &str) -> Result<Value, String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().check_end_names = true;
    let mut stack: Vec<Frame> = Vec::new();
    let mut scopes: Vec<Vec<(String, &'static str)>> = Vec::new();
    let mut root: Option<Value> = None;
    let most = crate::parsers::most_parts();
    let mut parts = 0;
    // `<ns0:feed xmlns:ns0="…/Atom">`, as Python's ElementTree writes it:
    // the names that Atom has without a prefix elsewhere.
    let mut prefixed_atom = false;
    let mut open = |frame: &mut Frame, scopes: &mut Vec<Vec<(String, &'static str)>>| {
        let first = scopes.is_empty();
        scopes.push(declarations(&frame.attrs));
        let written = canonical_name(&frame.name, scopes);
        if first {
            prefixed_atom = written.as_deref().unwrap_or(&frame.name) == "atom:feed";
        }
        let name = written.as_deref().unwrap_or(&frame.name);
        match name.strip_prefix("atom:").filter(|_| prefixed_atom) {
            Some(plain) => frame.name = plain.to_string(),
            None => {
                if let Some(name) = written {
                    frame.name = name;
                }
            }
        }
    };
    let start = |e: &quick_xml::events::BytesStart| -> Result<Frame, String> {
        let name = decoded(e.name().as_ref()).into_owned();
        let mut attrs = Map::new();
        for attr in e.attributes() {
            let attr = attr.map_err(|err| err.to_string())?;
            let key = decoded(attr.key.as_ref()).into_owned();
            let raw = decoded(&attr.value);
            // A value without references is kept as read (one copy, not two).
            let value = match quick_xml::escape::unescape_with(&raw, crate::text::html_entity) {
                Ok(std::borrow::Cow::Owned(unescaped)) => unescaped,
                Ok(std::borrow::Cow::Borrowed(_)) | Err(_) => raw.into_owned(),
            };
            attrs.insert(key, Value::String(value));
        }
        Ok(Frame {
            name,
            attrs,
            children: Map::new(),
            text: String::new(),
            cdata: false,
            source: None,
        })
    };
    loop {
        let event = reader.read_event().map_err(|e| e.to_string())?;
        if let (Some(most), Event::Start(tag) | Event::Empty(tag)) = (most, &event) {
            // (Counted by their sign: reading the attributes twice costs more.)
            parts += 1 + tag.iter().filter(|byte| **byte == b'=').count();
            if parts > most {
                return Err(format!("XML with more than {most} parts"));
            }
        }
        if matches!(event, Event::Start(_) | Event::Empty(_))
            && let Some(frame) = stack.last_mut()
            && let Some((from, name)) = frame.source.take()
        {
            // The first element in a text: all of it is markup.
            let name = QName(name.as_bytes());
            let rest = reader.read_to_end(name).map_err(|e| e.to_string())?;
            let markup = xml.get(from..rest.end as usize).unwrap_or_default();
            frame.text = as_html(markup);
            frame.attrs.insert("type".into(), "xhtml".into());
            let frame = stack.pop().ok_or("Unexpected end tag")?;
            scopes.pop();
            let name = frame.name.clone();
            if let Some(parent) = stack.last_mut() {
                attach(&mut parent.children, name, finish(frame));
            }
            continue;
        }
        match event {
            Event::Start(e) => {
                if root.is_some() {
                    break;
                }
                if stack.len() >= MAX_DEPTH {
                    return Err(format!("XML nested deeper than {MAX_DEPTH} levels"));
                }
                let mut frame = start(&e)?;
                open(&mut frame, &mut scopes);
                if !stack.is_empty() && holds_markup(&frame.name) {
                    let name = decoded(e.name().as_ref()).into_owned();
                    frame.source = Some((reader.buffer_position() as usize, name));
                }
                stack.push(frame);
            }
            Event::Empty(e) => {
                if root.is_some() {
                    break;
                }
                let mut frame = start(&e)?;
                open(&mut frame, &mut scopes);
                scopes.pop();
                let name = frame.name.clone();
                let value = finish(frame);
                match stack.last_mut() {
                    Some(parent) => attach(&mut parent.children, name, value),
                    None => root = Some(Value::Object(Map::from_iter([(name, value)]))),
                }
            }
            Event::End(_) => {
                let frame = stack.pop().ok_or("Unexpected end tag")?;
                scopes.pop();
                let name = frame.name.clone();
                let value = finish(frame);
                match stack.last_mut() {
                    Some(parent) => attach(&mut parent.children, name, value),
                    None => root = Some(Value::Object(Map::from_iter([(name, value)]))),
                }
            }
            Event::Text(t) => {
                if let Some(frame) = stack.last_mut() {
                    let raw = t.decode().map_err(|e| e.to_string())?;
                    frame.text.push_str(&raw);
                } else if root.is_some() {
                    break;
                }
            }
            Event::GeneralRef(r) => {
                if let Some(frame) = stack.last_mut() {
                    let name = r.decode().map_err(|e| e.to_string())?;
                    entity(&name, &mut frame.text);
                }
            }
            Event::CData(c) => {
                if let Some(frame) = stack.last_mut() {
                    frame.text.push_str(&decoded(&c));
                    frame.cdata = true;
                }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    if !stack.is_empty() {
        return Err("Unclosed root tag".into());
    }
    root.ok_or_else(|| "Non-whitespace before first tag.".into())
}

/// `Array.isArray(x) ? x : [x]` for an optional child.
pub fn as_list(value: &Value) -> Vec<&Value> {
    match value {
        Value::Null => Vec::new(),
        Value::Array(items) => items.iter().collect(),
        other => vec![other],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn xml2js_shape() {
        let doc = parse(r#"<?xml version="1.0"?><rss version="2.0"><channel><item><title><![CDATA[A & <b>B</b>]]></title><link>https://a</link><enclosure url="https://i.png"/><n>42</n></item><item><title>Two</title><empty></empty></item></channel></rss>"#).unwrap();
        let items = &doc["rss"]["channel"]["item"];
        assert!(items.is_array());
        assert_eq!(items[0]["title"], json!("A & <b>B</b>"));
        assert_eq!(items[0]["enclosure"]["ATTR"]["url"], json!("https://i.png"));
        assert_eq!(items[0]["n"], json!("42"));
        assert_eq!(items[1]["empty"], json!(""));
        assert_eq!(doc["rss"]["ATTR"]["version"], json!("2.0"));
    }

    #[test]
    fn hostile_and_sloppy_documents() {
        // Deep nesting is refused instead of overflowing the stack.
        let deep = "<a>".repeat(100_000);
        assert!(parse(&deep).unwrap_err().contains("deeper"));
        // Cloudflare's script after the root does not break the feed.
        let doc = parse("<feed><title>T &amp; U</title></feed>\n<script>if (a && b) {}</script>")
            .unwrap();
        assert_eq!(doc["feed"]["title"], json!("T & U"));
        // HTML entities resolve; unknown ones stay as written.
        let doc = parse(r#"<rss><t a="x&nbsp;y">caf&eacute;&nbsp;&rarr; &bogus; &#233;</t></rss>"#)
            .unwrap();
        assert_eq!(
            doc["rss"]["t"]["VALUE"],
            json!("caf\u{e9}\u{a0}\u{2192} &bogus; \u{e9}")
        );
        assert_eq!(doc["rss"]["t"]["ATTR"]["a"], json!("x\u{a0}y"));
        // Numbers stay text.
        let doc = parse("<r><v>1.10</v><id>12345678901234567890</id><b>true</b></r>").unwrap();
        assert_eq!(doc["r"]["v"], json!("1.10"));
        assert_eq!(doc["r"]["id"], json!("12345678901234567890"));
        assert_eq!(doc["r"]["b"], json!("true"));
    }

    #[test]
    fn entities_resolve_as_quick_xml_resolves_them() {
        for name in [
            "lt", "gt", "amp", "quot", "apos", "LT", "nbsp", "eacute", "#60", "#x3C", "#X3c", "#0",
            "#xD800", "#1114112", "bogus", "", "#", "#x",
        ] {
            let written = format!("&{name};");
            let expected = quick_xml::escape::unescape_with(&written, crate::text::html_entity)
                .map_or(written.clone(), |s| s.into_owned());
            let mut out = String::new();
            entity(name, &mut out);
            assert_eq!(out, expected, "{name}");
        }
    }

    #[test]
    fn atom_with_a_prefix_everywhere() {
        // Python's ElementTree without registered names.
        let doc = parse(
            r#"<ns0:feed xmlns:ns0="http://www.w3.org/2005/Atom" xmlns:ns1="http://search.yahoo.com/mrss/"><ns0:title>Site</ns0:title><ns0:entry><ns0:id>1</ns0:id><ns0:title>One</ns0:title><ns0:link href="https://a.example/1"/><ns1:thumbnail url="https://a.example/1.png"/></ns0:entry></ns0:feed>"#,
        )
        .unwrap();
        let entry = &doc["feed"]["entry"];
        assert_eq!(entry["title"], "One");
        assert_eq!(entry["link"]["ATTR"]["href"], "https://a.example/1");
        assert_eq!(
            entry["media:thumbnail"]["ATTR"]["url"],
            "https://a.example/1.png"
        );
        // Atom's elements in an RSS feed keep theirs.
        let doc = parse(
            r#"<rss xmlns:a10="http://www.w3.org/2005/Atom"><channel><item><title>T</title><a10:updated>2026</a10:updated></item></channel></rss>"#,
        )
        .unwrap();
        assert_eq!(doc["rss"]["channel"]["item"]["atom:updated"], "2026");
    }

    #[test]
    fn markup_as_elements_is_html() {
        let doc = parse(
            r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry><title type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml">Less: <em> &lt; </em></div></title><summary type="xhtml">
<div xmlns="http://www.w3.org/1999/xhtml"><p dir="auto">Hi &amp; bye!</p>&#x000A;<p>A <a id="x"/><code>b&lt;c</code><br/><![CDATA[1 < 2]]></p></div>
  </summary><id>1</id></entry><entry xmlns:h="http://www.w3.org/1999/xhtml"><content type="xhtml"><h:div><h:p title="a > b">Two</h:p></h:div></content><id>2</id></entry></feed>"#,
        )
        .unwrap();
        let entries = &doc["feed"]["entry"];
        assert_eq!(
            entries[0]["title"]["VALUE"],
            r#"<div xmlns="http://www.w3.org/1999/xhtml">Less: <em> &lt; </em></div>"#
        );
        let text = entries[0]["summary"]["VALUE"].as_str().unwrap();
        assert_eq!(
            text.trim(),
            r#"<div xmlns="http://www.w3.org/1999/xhtml"><p dir="auto">Hi &amp; bye!</p>&#x000A;<p>A <a id="x"></a><code>b&lt;c</code><br/>1 &lt; 2</p></div>"#
        );
        assert_eq!(entries[0]["id"], "1");
        assert_eq!(
            entries[1]["content"]["VALUE"],
            r#"<div><p title="a > b">Two</p></div>"#
        );
        assert_eq!(entries[1]["id"], "2");
        // An author who did not escape the description.
        let doc = parse("<rss><channel><item><description>One<br/>two <b>three</b></description><link>x</link></item></channel></rss>").unwrap();
        let item = &doc["rss"]["channel"]["item"];
        assert_eq!(item["description"]["VALUE"], "One<br/>two <b>three</b>");
        assert_eq!(item["link"], "x");
        // The markup has to be well-formed, too.
        assert!(parse("<rss><description><p>a</b></description></rss>").is_err());
        let deep = format!(
            "<rss><description>{}</description></rss>",
            "<p>".repeat(1000)
        );
        assert!(parse(&deep).is_err());
    }

    #[test]
    fn rejects_malformed() {
        assert!(parse("<a><b></a>").is_err());
        assert!(parse("not xml").is_err());
    }
}
