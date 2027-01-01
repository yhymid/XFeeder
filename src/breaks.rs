//! Where the lines of a post break (`Settings.TidyPosts`).
//!
//! A price broke after its thousands ("1 / 005,03 zł"). And Discord on a
//! computer does not part a link: one with many words begins on a line of its
//! own, with a gap in front of it, and what the sentence says next begins on
//! one as well.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// Characters that a link in the middle of a sentence may have, and how many
/// it has when it has more: its first words.
const LONGEST: usize = 45;
const SHORT: usize = 32;

/// `text` with its long links on their first words only, where a sentence goes
/// on over them. All words stay. A line that is only a link keeps it.
pub fn links(text: &str) -> Cow<'_, str> {
    static LINK: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\[((?:\\.|[^\[\]\\\n])+)\]\((https?://[^()\s]+)\)").expect("static")
    });
    if !text.contains("](http") {
        return text.into();
    }
    LINK.replace_all(text, |found: &regex::Captures| {
        let whole = || found[0].to_string();
        let start = found.get(0).map_or(0, |all| all.start());
        let line = text[..start].rsplit('\n').next().unwrap_or("");
        let words = crate::text::without_addresses(line);
        match words.contains(char::is_alphabetic) {
            true => match first_words(&found[1]) {
                Some(end) => {
                    format!("[{}]({}){}", &found[1][..end], &found[2], &found[1][end..])
                }
                None => whole(),
            },
            false => whole(),
        }
    })
}

/// Where the first words of a long link end.
fn first_words(text: &str) -> Option<usize> {
    let seen = |text: &str| text.chars().filter(|c| *c != '\\').count();
    // (Bold text or code would be parted.)
    if seen(text) <= LONGEST || text.contains(['`', '*', '~', '|']) {
        return None;
    }
    let spaces = text.match_indices(' ').map(|(at, _)| at);
    let mut ends: Vec<usize> = spaces
        .take_while(|at| seen(&text[..*at]) <= SHORT)
        .collect();
    // Not "of the" nor "na", and no sign at the end.
    while let Some(end) = ends.pop() {
        let words = text[..end].trim_end_matches([',', ';', ':', '.', '–', '—', '-', ' ', '\\']);
        let last = words.rsplit(' ').next().unwrap_or("");
        if last.chars().count() > 3 && last.chars().all(char::is_alphanumeric) {
            return Some(words.len()).filter(|end| *end >= 8);
        }
    }
    None
}

/// `text` with its numbers on one line: no break between thousands, nor
/// before what is counted.
pub fn numbers(text: &str) -> Cow<'_, str> {
    const COUNTED: [&str; 16] = [
        "zł", "€", "$", "£", "%", "°C", "°F", "Kč", "kr", "PLN", "EUR", "USD", "tys", "mln", "mld",
        "proc",
    ];
    let bytes = text.as_bytes();
    let digit = |at: usize| bytes.get(at).is_some_and(u8::is_ascii_digit);
    let mut out = String::new();
    let (mut last, mut code) = (0, false);
    for (at, byte) in bytes.iter().enumerate() {
        code ^= *byte == b'`';
        if *byte != b' ' || code || at == 0 || !digit(at - 1) {
            continue;
        }
        let after = &text[at + 1..];
        let before = bytes[..at].iter().rev().take_while(|b| b.is_ascii_digit());
        let thousands =
            before.count() <= 3 && (1..=3).all(|next| digit(at + next)) && !digit(at + 4);
        let counted = || {
            COUNTED.iter().any(|unit| {
                after
                    .strip_prefix(unit)
                    .is_some_and(|rest| !rest.starts_with(char::is_alphanumeric))
            })
        };
        if thousands || counted() {
            out.push_str(&text[last..at]);
            out.push('\u{a0}');
            last = at + 1;
        }
    }
    match last {
        0 => text.into(),
        _ => (out + &text[last..]).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_link_in_a_sentence_is_on_its_first_words() {
        let to = "https://a.example/1";
        for (text, shown) in [
            // ppe.pl, android.com.pl, 9to5toys.com on 1 January 2027.
            (
                format!(
                    "sporo pytań. [Nawet w naszym tekście poświęconym nadchodzącym produkcjom zwracaliśmy uwagę]({to}), że firma"
                ),
                format!(
                    "sporo pytań. [Nawet w naszym tekście]({to}) poświęconym nadchodzącym produkcjom zwracaliśmy uwagę, że firma"
                ),
            ),
            (
                format!("do [zakończenia produkcji gier na płytach przez Sony]({to})."),
                format!("do [zakończenia produkcji gier]({to}) na płytach przez Sony."),
            ),
            (
                format!(
                    "• one [To Bless the Space Between Us: A Book of Blessings]({to}) and [two]({to})"
                ),
                format!(
                    "• one [To Bless the Space Between]({to}) Us: A Book of Blessings and [two]({to})"
                ),
            ),
        ] {
            assert_eq!(links(&text), shown);
            assert_eq!(links(&shown), shown);
        }
        let long = "A headline with so many words that it takes more than one line of a post";
        for stays in [
            format!("[{long}]({to})"),
            format!("• [{long}]({to}) – 1 January"),
            format!("**[{long}]({to})**"),
            format!("Before.\n1\\. [{long}]({to}) and after"),
            format!("See [a link of forty characters, not longer]({to}) there."),
            format!("See [**bold** words and many others after them until the end]({to})."),
            format!("See [{}]({to}).", "x".repeat(60)),
        ] {
            assert_eq!(links(&stays), stays);
        }
    }

    #[test]
    fn a_number_stays_on_one_line() {
        for (text, shown) in [
            ("KC3000: 1 005,03 zł", "KC3000: 1~005,03~zł"),
            (
                "1 211 235 osób, 26 proc. i 3,5 mln",
                "1~211~235 osób, 26~proc. i 3,5~mln",
            ),
            ("1 100 Hz za 5 %", "1~100 Hz za 5~%"),
        ] {
            let shown = shown.replace('~', "\u{a0}");
            assert_eq!(numbers(text), shown);
            assert_eq!(numbers(&shown), shown);
        }
        for stays in [
            "W 2026 500 osób",
            "Patch 1 2 3",
            "4 1234",
            "5 złotych",
            "`seq 1 100`",
            "```\nsleep 1 200\n```",
            "GTA 6",
        ] {
            assert_eq!(numbers(stays), stays);
        }
    }
}
