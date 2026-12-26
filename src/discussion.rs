//! What an aggregator says about a link instead of a text. hnrss.org ends
//! each text with four lines (the article's address, the comments' address,
//! "Points: 205", "# Comments: 125"), and a post for a link has nothing else;
//! Hacker News' own feed has the one word "Comments". A post shows the four
//! as a line before the text, `▲ 205 · [💬 125](…)`, and with `FullText` the
//! article comes after it. The one word is a button of the post ([`button`]).
use std::sync::LazyLock;

use regex::Regex;

use crate::words::pick;

/// The four lines at the end of `text`.
pub struct Score<'a> {
    /// The text before them.
    pub text: &'a str,
    points: &'a str,
    comments: &'a str,
    page: &'a str,
}

pub fn score(text: &str) -> Option<Score<'_>> {
    static LINES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?:^|\n)\s*(?:Article URL: [^\n]*\n\s*)?Comments URL: [^\n]*?(https://news\.ycombinator\.com/item\?id=[0-9]+)[^\n]*\n\s*Points: ([0-9]+)\n\s*\\?# Comments: ([0-9]+)\s*$",
        )
        .expect("static")
    });
    // Most texts have no such lines: their last says so at once.
    text.trim_end()
        .rsplit('\n')
        .next()
        .filter(|last| last.contains("# Comments: "))?;
    let found = LINES.captures(text)?;
    let part = |n: usize| found.get(n).map_or("", |part| part.as_str());
    Some(Score {
        text: &text[..found.get(0)?.start()],
        page: part(1),
        points: part(2),
        comments: part(3),
    })
}

impl Score<'_> {
    /// For a post of `link`, which the title leads to.
    pub fn markdown(&self, link: &str) -> String {
        let Score {
            points,
            comments,
            page,
            ..
        } = self;
        match *page == link {
            true => format!("▲ {points} · 💬 {comments}"),
            false => format!("▲ {points} · [💬 {comments}]({page})"),
        }
    }
}

/// The same line without markdown: `▲ 205 · 💬 125 https://…`.
pub fn plain(line: &str) -> String {
    static LINK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"\[([^\[\]]*)\]\(([^()\s]+)\)").expect("static"));
    LINK.replace_all(line, "$1 $2").into_owned()
}

/// The first line of a post's text when it is only about the discussion, and
/// the text after it.
pub fn lead(text: &str) -> Option<(&str, &str)> {
    static SCORE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^▲ [0-9]+ · (?:💬 [0-9]+|\[💬 [0-9]+\]\([^()\s]+\))(?:\n+|$)").expect("static")
    });
    static WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^\[(?:Comments?|Discuss(?:ion)?|Komentarze|Dyskusja)\]\(https?://[^()\s]+\)$")
            .expect("static")
    });
    let text = text.trim();
    if let Some(found) = SCORE.find(text) {
        return Some((found.as_str().trim_end(), &text[found.end()..]));
    }
    WORD.is_match(text).then_some((text, ""))
}

/// A link to the discussion that has a line of its own, at the start or the
/// end of a post's text, as a button.
pub struct Button<'a> {
    /// The text without it.
    pub text: &'a str,
    pub label: String,
    pub page: &'a str,
    /// What the line says.
    said: &'a str,
}

impl Button<'_> {
    /// The same text without markdown, and without the line.
    pub fn out_of<'a>(&self, plain: &'a str) -> &'a str {
        let is_it = |line: &str| {
            let after = line.trim().strip_prefix(self.said);
            after.is_some_and(|after| ["", self.page].contains(&after.trim()))
        };
        let plain = plain.trim();
        let (first, rest) = plain.split_once('\n').unwrap_or((plain, ""));
        match plain.rsplit_once('\n') {
            _ if is_it(first) => rest.trim(),
            Some((rest, last)) if is_it(last) => rest.trim(),
            _ => plain,
        }
    }
}

pub fn button(text: &str) -> Option<Button<'_>> {
    static WORD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\[((Comments?|Discuss(?:ion)?|Komentarze|Dyskusja)(?: \(([0-9]+)\))?)\]\((https?://[^()\s]+)\)$",
        )
        .expect("static")
    });
    let text = text.trim();
    let first = text.split_once('\n').unwrap_or((text, ""));
    let last = text.rsplit_once('\n').map(|(rest, line)| (line, rest));
    let (found, rest) = std::iter::once(first)
        .chain(last)
        .find_map(|(line, rest)| Some((WORD.captures(line.trim())?, rest)))?;
    let part = |n: usize| found.get(n).map_or("", |part| part.as_str());
    let word = match part(2) {
        said if said.starts_with('C') => pick(said, "Komentarze"),
        said if said.starts_with("Discuss") => pick(said, "Dyskusja"),
        said => said,
    };
    let label = match part(3) {
        "" | "0" => word.to_string(),
        many => format!("{word} ({many})"),
    };
    Some(Button {
        text: rest.trim(),
        label,
        page: part(4),
        said: part(1),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://news.ycombinator.com/item?id=51013474";

    #[test]
    fn four_lines_are_one() {
        let link = format!(
            "Article URL: https://a.example/1\nComments URL: {PAGE}\nPoints: 205\n\\# Comments: 125"
        );
        let found = score(&link).unwrap();
        assert_eq!(found.text, "");
        assert_eq!(
            found.markdown("https://a.example/1"),
            format!("▲ 205 · [💬 125]({PAGE})")
        );
        assert_eq!(
            plain(&found.markdown("https://a.example/1")),
            format!("▲ 205 · 💬 125 {PAGE}")
        );
        // A question: its page is what the title leads to.
        let question =
            format!("How do you do it?\nThanks.\n\nComments URL: {PAGE}\nPoints: 7\n# Comments: 0");
        let found = score(&question).unwrap();
        assert_eq!(found.text, "How do you do it?\nThanks.");
        assert_eq!(found.markdown(PAGE), "▲ 7 · 💬 0");
        for other in [
            "Points: 205\n# Comments: 125",
            "Comments URL: https://b.example/1\nPoints: 205\n# Comments: 125",
            "# Comments: 125 today\nMore.",
            "",
        ] {
            assert!(score(other).is_none(), "{other}");
        }
    }

    #[test]
    fn a_line_of_its_own_is_a_button() {
        let found = |text: &str| {
            let found = button(text)?;
            Some((found.text.to_string(), found.label, found.page.to_string()))
        };
        let is = |text: &str, label: &str| Some((text.into(), label.into(), PAGE.into()));
        let line = format!("[Comments]({PAGE})");
        assert_eq!(found(&line), is("", "Comments"));
        assert_eq!(
            found(&format!("{line}\nText.\n\nMore.")),
            is("Text.\n\nMore.", "Comments")
        );
        let last = |many: u32| format!("Text.\n[Komentarze ({many})]({PAGE})");
        assert_eq!(found(&last(12)), is("Text.", "Komentarze (12)"));
        assert_eq!(found(&last(0)), is("Text.", "Komentarze"));
        // The short text of the same entry.
        for (text, plain, left) in [
            (line.clone(), "Comments", ""),
            (format!("{line}\nText."), "Comments\nText.", "Text."),
            (
                format!("{line}\nText."),
                &format!("Comments {PAGE}\nText."),
                "Text.",
            ),
            (last(12), "Text.\nKomentarze (12)", "Text."),
            (last(12), "Text, cut…", "Text, cut…"),
            (line.clone(), "Comments are open.", "Comments are open."),
        ] {
            assert_eq!(button(&text).unwrap().out_of(plain), left, "{plain}");
        }
        for other in [
            &format!("Text.\n{line}\nMore."),
            &format!("{line} and more"),
            "[A post](https://a.example/1)",
            "",
        ] {
            assert_eq!(found(other), None, "{other}");
        }
    }

    #[test]
    fn the_button_in_polish() {
        crate::words::in_polish(|| {
            for (said, label) in [
                ("Comments", "Komentarze"),
                ("Comment (1)", "Komentarze (1)"),
                ("Discuss", "Dyskusja"),
                ("Dyskusja (12)", "Dyskusja (12)"),
            ] {
                let text = format!("[{said}](https://a.example/1)");
                assert_eq!(button(&text).unwrap().label, label);
            }
        });
    }

    #[test]
    fn the_line_before_an_article() {
        let line = format!("▲ 205 · [💬 125]({PAGE})");
        assert_eq!(lead(&line), Some((line.as_str(), "")));
        let text = format!("{line}\nText.\nMore.");
        assert_eq!(lead(&text), Some((line.as_str(), "Text.\nMore.")));
        assert_eq!(lead("▲ 7 · 💬 0\nText."), Some(("▲ 7 · 💬 0", "Text.")));
        let word = format!("[Comments]({PAGE})");
        assert_eq!(lead(&word), Some((word.as_str(), "")));
        assert_eq!(lead(&format!("{word}\nText.")), None);
        assert_eq!(lead("▲ 7 more"), None);
        assert_eq!(lead("[A post](https://a.example/1)"), None);
    }
}
