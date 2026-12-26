//! Lines that only say when an article is from, who wrote it or how long it
//! takes to read: "Published on 2026-12-21, 5320 words, 20 minutes to read",
//! "przez Radek Kosarzycki", "22 December 2026 · 2 min". A post shows the
//! date and the author in its last line.
use std::sync::LazyLock;

use chrono::{DateTime, Utc};
use regex::Regex;

use crate::js;

/// What such a line says.
#[derive(Debug, Default, PartialEq)]
pub struct Byline {
    pub dates: Vec<DateTime<Utc>>,
    /// Words that may be somebody's name.
    pub names: Vec<String>,
}

pub fn is_byline(line: &str) -> bool {
    read(line).is_some()
}

/// `line` as plain text.
pub fn read(line: &str) -> Option<Byline> {
    static LENGTH: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)[,·•|]?\s*\b[0-9]{1,3}(?:[., ]?[0-9]{3})*\s?(?:words|słów|min(?:utes?|\.)?(?:\s(?:to\s)?(?:read|listen))?|min(?:ut[ay]?|\.)?(?:\sczytania)?)\b\.?",
        )
        .expect("static")
    });
    static LABEL: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?ix)^(?:
                (?P<who> (?:(?:published|posted|updated|written|edited|words|text|graphics|photos?|photography|pictures?|images?|illustrations?|art(?:work)?|animation|videos?)\s)?by
                    | authors? | przez | autor(?:ka|zy)? )
                | (?:last\s)?(?:published|posted|updated|modified|written|edited|added)(?:\s(?:on|at))?
                | release\sdate | date | opublikowan[oey] | dodan[oey] | zaktualizowan[oey]
                | aktualizacja | data(?:\spublikacji)? | czas\sczytania | reading\stime
            )(?:\s*:\s*|\s+|$)",
        )
        .expect("static")
    });
    let line = js::collapse_ws(line);
    let line = line.trim_matches([' ', '•', '|', '·', '-', '–', '—']);
    if line.is_empty() || line.chars().count() > 120 {
        return None;
    }
    let without = LENGTH.replace_all(line, "");
    let mut rest = without.trim().trim_matches(['·', '•', '|', ',', ' ']);
    let timed = without.len() < line.len();
    // "Jane Doe · 5 min read", not "5 minutes with Jane Doe" or "Updated Jane
    // Doe".
    let mut who = timed && line.contains(['·', '•', '|', ',']);
    let mut labelled = timed;
    while let Some(label) = LABEL.captures(rest) {
        labelled = true;
        who |= label.name("who").is_some();
        rest = rest[label.get(0).map_or(0, |label| label.end())..].trim_start();
    }
    let date = |text: &str| {
        text.contains(|c: char| c.is_ascii_digit())
            .then(|| crate::text::parse_date_str(text.trim_end_matches(" r.")))
            .flatten()
    };
    // Words that end no sentence: names.
    let names = |text: &str, most: usize| {
        !text.ends_with(['.', '!', '?', ':', ',', ';', '…', '"', '”'])
            && !text.contains(|c: char| c.is_ascii_digit())
            && text.starts_with(char::is_uppercase)
            && text.split(' ').count() <= most
    };
    let mut found = Byline::default();
    if rest.is_empty() {
        return labelled.then_some(found);
    }
    if let Some(day) = date(rest) {
        found.dates.push(day);
        return Some(found);
    }
    // The day of the article and of its last change, with nothing between.
    let half = rest.len() / 2;
    if rest.is_char_boundary(half)
        && rest[..half] == rest[half..]
        && let Some(day) = date(&rest[..half])
    {
        found.dates.push(day);
        return Some(found);
    }
    if who && names(rest, 10) {
        found.names.push(rest.to_string());
        return Some(found);
    }
    let parts = rest
        .split(['|', '·', '•', '—', '–'])
        .flat_map(|part| part.split(" by "))
        .flat_map(|part| part.split(" przez "))
        .flat_map(|part| part.split(" on "))
        .map(str::trim)
        .filter(|part| !part.is_empty());
    for part in parts {
        if let Some(day) = date(part) {
            found.dates.push(day);
        } else if names(part, 4) {
            found.names.push(part.to_string());
        } else {
            return None;
        }
    }
    (!found.dates.is_empty() && found.names.len() <= 2).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn when_and_by_whom() {
        let said = |line: &str| {
            read(line).map(|found| {
                let days = found.dates.iter().map(|d| d.format("%Y-%m-%d").to_string());
                (days.collect::<Vec<_>>().join(" "), found.names.join(", "))
            })
        };
        for (line, days, names) in [
            ("3 min read", "", ""),
            ("18 minute listen", "", ""),
            ("Animation by CJ/Aeon", "", "CJ/Aeon"),
            ("3 minuty", "", ""),
            ("Czas czytania: 5 minut", "", ""),
            ("Jane Doe · 5 min read", "", "Jane Doe"),
            ("5 min read | Jane Doe", "", "Jane Doe"),
            (
                "Published on 2026-12-21, 5320 words, 20 minutes to read",
                "2026-12-21",
                "",
            ),
            ("22 December 2026 · 2 min", "2026-12-22", ""),
            ("23 grudnia 202623 grudnia 2026", "2026-12-23", ""),
            ("Release date: Dec. 8, 2026", "2026-12-08", ""),
            (
                "By Parth Sareen and Zain Hasan",
                "",
                "Parth Sareen and Zain Hasan",
            ),
            ("• przez Radek Kosarzycki", "", "Radek Kosarzycki"),
            (
                "Posted by Jane Doe on Dec 22, 2026",
                "2026-12-22",
                "Jane Doe",
            ),
            (
                "Tuesday, 22 December 2026 | Eike Hein",
                "2026-12-22",
                "Eike Hein",
            ),
            (
                "Posted on November 2, 2026 by Bevy Contributors",
                "2026-11-02",
                "Bevy Contributors",
            ),
        ] {
            assert_eq!(
                said(line),
                Some((days.to_string(), names.to_string())),
                "{line}"
            );
        }
        for line in [
            "By 2030 it will be over.",
            "Update 1.2.3",
            "Updated Steamworks & Steamclient",
            "2026",
            "New maps by the community, for the community",
            "Date night: ten ideas for a small budget.",
            "5 minutes of silence for the old servers",
            "5 Minutes With Jane Doe",
            "",
        ] {
            assert_eq!(read(line), None, "{line}");
        }
    }
}
