//! What an aggregator says about a link instead of a text. hnrss.org ends
//! each text with four lines (the article's address, the comments' address,
//! "Points: 205", "# Comments: 125"), and a post for a link has nothing else;
//! Hacker News' own feed has the one word "Comments". A post shows the four
//! as a line before the text, `▲ 205 · [💬 125](…)`, and with `FullText` the
//! article comes after it.
use std::sync::LazyLock;

use regex::Regex;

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
