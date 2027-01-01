//! Long posts that unfold (`FoldText` of a channel): the beginning of a text
//! stays in view, and "Read more" shows the rest in the same message, for who
//! presses it. Discord has such a part of a message since December 2026 (the
//! Collapsible), and a webhook may send it.
//!
//! The rest counts for the 4,000 characters of a message like any other text,
//! so nothing gets longer than it could be, but a channel of long posts stays
//! one that can be looked through.

use serde_json::{Value, json};

use crate::js::{self, get, len16};
use crate::text::{only_announces, without_addresses, without_open_marks};

/// What stays in view of a text when the channel names no number.
const IN_VIEW: u64 = 600;

/// The longest text of a post that unfolds: as long as `PostText` can be.
pub const LENGTH: usize = 3500;

/// The entry field that says how much stays in view.
pub const FIELD: &str = "xfeederFold";

/// What a channel says (`FoldText`): `true`, or so many characters.
pub fn wanted(channel_raw: &Value) -> Option<u64> {
    match get(channel_raw, "FoldText") {
        Value::Bool(true) => Some(IN_VIEW),
        said => said.as_u64().filter(|n| *n > 0).map(|n| n.clamp(100, 3000)),
    }
}

/// How much of the text of an entry stays in view, when its channel folds.
pub fn of(entry: &Value) -> Option<usize> {
    get(entry, FIELD).as_u64().map(|shown| shown as usize)
}

/// As a reader counts: the address of a link is not seen.
fn seen(text: &str) -> usize {
    len16(&without_addresses(text))
}

/// A long text in two: what stays in view, about `shown` characters, and what
/// unfolds. It is parted where a paragraph ends, or else a line; a heading goes
/// with what stands under it, and code stays whole. `None`: it is not long
/// enough, as a press for two more lines is a nuisance.
pub fn split(text: &str, shown: usize) -> Option<(&str, &str)> {
    let text = text.trim();
    let least = (shown / 3).max(200);
    if js::fits16(text, shown + least) || seen(text) <= shown + least {
        return None;
    }
    let lines = end_of_lines(text, shown);
    let at = match lines {
        Some(at) if seen(&text[..at]) * 3 >= shown => at,
        // "Hello everyone," and a long paragraph: some of that as well.
        _ => end_of_sentence(text, lines.unwrap_or(0), shown).or(lines)?,
    };
    let (start, rest) = (text[..at].trim_end(), text[at..].trim_start_matches('\n'));
    (!start.is_empty() && seen(rest) >= least).then_some((start, rest))
}

/// Where the last paragraph within `shown` ends, if that leaves half of it in
/// view, or else the last line; the first line of all may take twice as much.
fn end_of_lines(text: &str, shown: usize) -> Option<usize> {
    let (mut at, mut units, mut code) = (0, 0, false);
    let (mut line_end, mut paragraph) = (None, None);
    for line in text.split_inclusive('\n') {
        let start = at;
        at += line.len();
        units += seen(line);
        if units > shown && line_end.is_some() || units > shown * 2 {
            break;
        }
        code ^= line.trim_start().starts_with("```");
        let last = line.trim_end();
        if code || last.is_empty() || only_announces(last, text[..start].trim_end()) {
            continue;
        }
        line_end = Some(at);
        if text[at..].starts_with('\n') {
            paragraph = (units >= shown / 2).then_some(at);
        }
    }
    paragraph.or(line_end)
}

/// Where the last sentence within `shown` ends in the paragraph behind `from`,
/// which is longer than that, outside of links and other marks.
fn end_of_sentence(text: &str, from: usize, shown: usize) -> Option<usize> {
    let left = text[from..].trim_start_matches('\n');
    let from = text.len() - left.len();
    let room = shown.saturating_sub(seen(&text[..from]));
    // (The second half of a quote would be none.)
    let line = left.lines().next();
    let line = line.filter(|line| !line.starts_with("```") && !line.starts_with('>'))?;
    let ends = line.char_indices().filter_map(|(at, sign)| {
        let end = at + sign.len_utf8();
        (".!?…".contains(sign) && line[end..].starts_with(' ')).then_some(end)
    });
    let ends: Vec<usize> = ends.collect();
    let fits = |end: &&usize| {
        seen(&line[..**end]) <= room && without_open_marks(&line[..**end], line).is_none()
    };
    ends.iter().rev().find(fits).map(|end| from + end)
}

/// The headings of what unfolds, for the line under "Read more".
pub fn headings(rest: &str) -> Option<String> {
    const MOST: usize = 100;
    let mut line = String::new();
    let mut named = Vec::new();
    for heading in rest.lines().filter_map(heading) {
        // (Those of a table are there again in each of them.)
        if named.contains(&heading) {
            continue;
        }
        let more = if line.is_empty() { "" } else { " · " };
        if len16(&line) + len16(more) + len16(&heading) + 4 > MOST {
            if !line.is_empty() {
                line.push_str(" · …");
            }
            break;
        }
        line.push_str(more);
        line.push_str(&heading);
        named.push(heading);
    }
    (!line.is_empty()).then_some(line)
}

/// The words of a line that is a heading (`**Maps**`), as plain text.
fn heading(line: &str) -> Option<String> {
    let inner = line.trim().strip_prefix("**")?.strip_suffix("**")?;
    let words = without_addresses(inner);
    let words: String = words.chars().filter(|c| !"*_~`\\".contains(*c)).collect();
    let words = words.trim().trim_end_matches(':').trim();
    (!inner.contains("**") && words.contains(char::is_alphanumeric)).then(|| words.to_string())
}

/// The part of a message that unfolds.
pub fn component(label: &str, rest: &str, text_display: Value) -> Value {
    let mut item = json!({ "label": label, "components": [text_display] });
    if let Some(headings) = headings(rest) {
        item["description"] = json!(headings);
    }
    json!({ "type": 24, "items": [item] })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_channel_says() {
        for (said, shown) in [
            (json!(true), Some(600)),
            (json!(900), Some(900)),
            (json!(5), Some(100)),
            (json!(9_000), Some(3000)),
            (json!(0), None),
            (json!(false), None),
            (json!("yes"), None),
            (Value::Null, None),
        ] {
            assert_eq!(wanted(&json!({ "FoldText": said })), shown);
        }
    }

    #[test]
    fn a_text_is_parted_where_a_paragraph_ends() {
        let paragraph = |sign: &str, count: usize| format!("{}.", sign.repeat(count));
        let (a, b, c) = (
            paragraph("a", 300),
            paragraph("b", 250),
            paragraph("c", 700),
        );
        let text = format!("{a}\n\n{b}\n\n{c}");
        let start = format!("{a}\n\n{b}");
        assert_eq!(split(&text, 600), Some((start.as_str(), c.as_str())));
        // A line of the paragraph after it, when the first is only a few words.
        let text = format!("Short.\n\n{b}\n{a}\n\n{c}");
        let start = format!("Short.\n\n{b}\n{a}");
        assert_eq!(split(&text, 600).unwrap().0, start);
        // Two more lines are no reason for a press.
        assert_eq!(split(&format!("{a}\n\n{b}\n\n{}", &c[..180]), 600), None);
        assert_eq!(split("Short.", 600), None);
        // The addresses of links are not counted.
        let link = format!(
            "[{}](https://a.example/{})",
            "l".repeat(100),
            "x".repeat(900)
        );
        assert_eq!(split(&format!("{link}\n\n{a}\n\n{b}"), 600), None);
    }

    #[test]
    fn a_heading_goes_with_its_text_and_code_stays_whole() {
        let words = "word ".repeat(70).trim_end().to_string() + ".";
        let text = format!("{words}\n\n**Maps**\n{words}\n\n**Sounds**\n{words}");
        let (start, rest) = split(&text, 400).unwrap();
        assert_eq!(start, words);
        assert!(rest.starts_with("**Maps**\n"), "{rest}");
        assert_eq!(headings(rest).as_deref(), Some("Maps · Sounds"));
        let text = format!("{words}\n\nThe changes are:\n\n- {words}\n- {words}");
        assert_eq!(split(&text, 400).unwrap().0, words);
        // Parted inside of code, neither half would be code.
        let code = format!("```\n{}```", "let a = 1;\n".repeat(60));
        let text = format!("{words}\n\n{code}\n\n{words}");
        let (start, rest) = split(&text, 400).unwrap();
        assert_eq!(start, words);
        assert!(rest.starts_with(&code), "{rest}");
        assert_eq!(split(&code, 200), None);
    }

    #[test]
    fn a_long_first_paragraph_is_parted_after_a_sentence() {
        let sentence = "It says [what. it](https://a.example/1) says, **and more. And** goes on. ";
        let text = sentence.repeat(40);
        let (start, rest) = split(&text, 300).unwrap();
        assert!(start.ends_with("goes on."), "{start}");
        assert!(seen(start) <= 300 && seen(start) > 200, "{}", seen(start));
        assert_eq!(format!("{start}{rest}"), text.trim());
        // A greeting alone would say nothing.
        let greeted = format!("Hello everyone,\n\n{text}");
        let (start, rest) = split(&greeted, 300).unwrap();
        assert!(start.starts_with("Hello everyone,\n\nIt says") && seen(start) > 200);
        assert_eq!(format!("{start}{rest}"), greeted.trim());
        let quote = format!("He says:\nYes.\n\n> {text}");
        assert_eq!(split(&quote, 300).unwrap().0, "He says:\nYes.");
        // No place for it: the post stays as it is.
        assert_eq!(split(&"word ".repeat(400), 300), None);
    }

    #[test]
    fn headings_that_do_not_all_fit() {
        let rest = (1..30).map(|n| format!("**Chapter {n}:**\ntext\n"));
        let line = headings(&rest.collect::<String>()).unwrap();
        assert!(line.starts_with("Chapter 1 · Chapter 2 · "), "{line}");
        assert!(line.ends_with(" · …") && len16(&line) <= 100, "{line}");
        assert_eq!(headings("**bold** words **here**\n- item\n****"), None);
        let twice = "**Linker**\n**Time**\n1\n**Linker**\n**Time**\n2";
        assert_eq!(headings(twice).as_deref(), Some("Linker · Time"));
    }
}
