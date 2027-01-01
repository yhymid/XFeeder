//! Paragraphs of an article apart by an empty line
//! (`Settings.ParagraphGaps`).
//!
//! A text has one line for each paragraph, and Discord and Telegram put one
//! right under the other: a post of some paragraphs was a wall of text, twenty
//! lines high on a phone. What belongs together stays so: the items of a list,
//! a heading and its text, short lines like the notes of a patch, quotes and
//! code.

use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::js::{self, get};
use crate::text::{list_item, without_addresses};

/// Two lines on a phone, and a bit: as many characters make a paragraph.
const LONG: usize = 100;

static ON: AtomicBool = AtomicBool::new(true);

/// `Settings.ParagraphGaps` (on unless `false`).
fn is_wanted(root: &Value) -> bool {
    get(get(root, "Settings"), "ParagraphGaps") != &json!(false)
}

pub fn set(root: &Value) {
    ON.store(is_wanted(root), Ordering::Relaxed);
}

#[derive(Clone, Copy, PartialEq)]
enum Line {
    /// A line of prose, and whether it is a whole paragraph.
    Prose(bool),
    /// Some words in bold alone on their line.
    Heading,
    Item,
    /// Empty, a quote, code, the "…" of a text that is cut.
    Other,
}

impl Line {
    fn of(line: &str) -> Line {
        let text = line.trim();
        if text.is_empty() || text == "…" || text.starts_with(['>', '`', '#']) {
            return Line::Other;
        }
        let number = text.trim_start_matches(|c: char| c.is_ascii_digit());
        let numbered = number.len() < text.len() && number.starts_with(['.', ')', '\\']);
        if numbered || list_item(line).is_some() {
            return Line::Item;
        }
        let bold = text.strip_prefix("**").and_then(|t| t.strip_suffix("**"));
        match js::len16(&without_addresses(text)) >= LONG {
            true => Line::Prose(true),
            false if bold.is_some_and(|inner| !inner.contains("**")) => Line::Heading,
            false => Line::Prose(false),
        }
    }

    fn is_apart_from(self, above: Line) -> bool {
        match (above, self) {
            (Line::Prose(above), Line::Prose(below)) => above || below,
            (Line::Prose(true), Line::Heading) | (Line::Item, Line::Prose(true)) => true,
            _ => false,
        }
    }
}

/// `text` with an empty line between its paragraphs.
pub fn spaced(text: &str) -> Cow<'_, str> {
    if !ON.load(Ordering::Relaxed) || !text.contains('\n') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len() + 16);
    let (mut above, mut code) = (Line::Other, false);
    for (number, line) in text.split('\n').enumerate() {
        let fence = line.trim_start().starts_with("```");
        let this = match code || fence {
            true => Line::Other,
            false => Line::of(line),
        };
        code ^= fence;
        if number > 0 {
            out.push('\n');
        }
        if this.is_apart_from(above) {
            out.push('\n');
        }
        out.push_str(line);
        above = this;
    }
    out.into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_are_apart_and_what_belongs_together_is_not() {
        let long = "A paragraph that says something about a thing that has happened. ".repeat(3);
        let long = long.trim();
        let apart = |above: &str, below: &str| {
            let text = format!("{above}\n{below}");
            let spaced = spaced(&text).into_owned();
            let twice = super::spaced(&spaced).into_owned();
            assert_eq!(twice, spaced, "once is enough");
            match spaced == text {
                true => false,
                false => {
                    assert_eq!(spaced, format!("{above}\n\n{below}"));
                    true
                }
            }
        };
        assert!(apart(long, long));
        assert!(apart(long, "“That is good to hear,” he said."));
        assert!(apart("Hello everyone,", long));
        // A question in an interview, an introduction that is all bold.
        assert!(apart(long, "**What comes next?**"));
        assert!(apart(&format!("**{long}**"), long));
        assert!(apart("• the last of them", long));
        for (above, below) in [
            ("Fixed the door.", "Fixed the window."),
            ("**Maps**", long),
            ("The changes are:", "• one"),
            (long, "• one"),
            ("• one", "• two"),
            (&format!("• {long}"), &format!("• {long}")),
            (&format!("1. {long}"), &format!("2. {long}")),
            ("• one", "And so on."),
            (&format!("> {long}"), &format!("> {long}")),
            (long, "> a quote"),
            (long, "…"),
            (long, ""),
            (&format!("```\n{long}"), &format!("{long}\n```")),
        ] {
            assert!(!apart(above, below), "{above} / {below}");
        }
        // The address of a link is not read.
        let link = format!("[here](https://a.example/{})", "x".repeat(200));
        assert!(!apart(&link, "Words."));
        assert!(is_wanted(&json!({})));
        assert!(!is_wanted(
            &json!({ "Settings": { "ParagraphGaps": false } })
        ));
    }
}
