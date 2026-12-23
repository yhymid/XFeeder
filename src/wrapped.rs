//! Texts with a line break every 72 characters: commit messages and mails.
//! On a phone each such line takes a full row and a bit of the next one, so
//! their paragraphs are made one line again, as a mail program does.
//!
//! A break belongs to the wrapping when the next word had no room before it.
//! Shorter lines were ended by the author and stay, as do lists, quotes and
//! code. A text counts as wrapped when none of its lines is longer than that,
//! it has two such breaks and a sentence goes on over one; then a sentence
//! that goes on after a line a bit shorter (a link in it took more room) is
//! joined as well.
use std::sync::LazyLock;

use regex::Regex;

/// The widths at which texts are wrapped.
const NARROWEST: usize = 58;
const WIDEST: usize = 100;

/// `text` with its paragraphs on one line each. `None`: it is not wrapped.
pub fn flowing(text: &str) -> Option<String> {
    // Two breaks at least.
    text.split('\n').nth(2)?;
    let mut lines = Vec::new();
    let mut code = false;
    for line in text.split('\n') {
        let fence = line.starts_with("```");
        code ^= fence;
        let line = Line::new(line, code || fence);
        // Most texts: their paragraphs are longer than that. (A break inside
        // a link's tag, `<a⏎href="…">` at LWN, makes one line of two.)
        let widest = if line.link { 2 * WIDEST } else { WIDEST };
        if !line.fixed && line.length > widest {
            return None;
        }
        lines.push(line);
    }
    let words = |line: &&Line| !line.fixed && line.length <= WIDEST;
    let longest = lines.iter().filter(words).map(|line| line.length).max()?;
    if !(NARROWEST..=WIDEST).contains(&longest) {
        return None;
    }
    let wrapped = |line: &Line, next: &Line| {
        !line.fixed
            && !next.fixed
            && !line.text.is_empty()
            && line.length + 1 + next.first > longest
            && !next.starts()
    };
    let ended = |line: &Line| line.text.ends_with(['.', '!', '?']);
    let (mut all, mut goes_on) = (0, false);
    for pair in lines.windows(2) {
        if pair[0].length <= WIDEST && wrapped(&pair[0], &pair[1]) {
            all += 1;
            goes_on |= pair[1].small && !ended(&pair[0]);
        }
    }
    if all < 2 || !goes_on {
        return None;
    }
    let sentence = |line: &Line, next: &Line| {
        !line.fixed
            && !next.fixed
            && (line.link || line.length * 5 >= longest * 3)
            && (next.small && !ended(line) && !line.text.ends_with([':', ';'])
                || line.text.ends_with(','))
            && !next.starts()
    };
    let mut out = String::with_capacity(text.len());
    out.push_str(lines[0].text);
    for pair in lines.windows(2) {
        if wrapped(&pair[0], &pair[1]) || sentence(&pair[0], &pair[1]) {
            out.push(' ');
            out.push_str(pair[1].text.trim_start());
        } else {
            out.push('\n');
            out.push_str(pair[1].text);
        }
    }
    Some(out)
}

struct Line<'a> {
    text: &'a str,
    /// Characters of it and of its first word that a reader sees.
    length: usize,
    first: usize,
    /// Begins with a small letter.
    small: bool,
    link: bool,
    /// Code, a heading or only a link: neither joined nor measured.
    fixed: bool,
}

impl<'a> Line<'a> {
    /// Whether it starts something new: a list item, a quote, "Name: value".
    fn starts(&self) -> bool {
        static STARTS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^(?:$|\s{4}|\s*(?:[•◦▪*+>|#=\-–—]|\*\*|\d{1,3}\\?[.)]\s|\\?\[\d+\\?\]|[A-Z][\w-]*(?: [\w-]+)?:\s))",
            )
            .expect("static")
        });
        STARTS.is_match(self.text)
    }

    fn new(text: &'a str, code: bool) -> Self {
        static LINK: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r"\[([^\[\]]*)\]\([^()\s]*\)").expect("static"));
        let text = text.trim_end();
        let mut shown = std::borrow::Cow::Borrowed(text);
        if text.contains(['[', '\\', '*']) {
            let plain = LINK.replace_all(text, "$1").replace('\\', "");
            shown = plain.replace("**", "").into();
        }
        let mut words = shown.split_whitespace();
        let first = words.next().unwrap_or("");
        let alone = words.next().is_none();
        let bold = text.trim_start().starts_with("**") && text.ends_with("**");
        let link = text.contains("](");
        let only_links = link && !LINK.replace_all(text, "").contains(char::is_alphanumeric);
        Self {
            text,
            length: shown.chars().count(),
            first: first.chars().count(),
            small: first.starts_with(char::is_lowercase),
            link,
            fixed: code
                || bold
                || only_links
                || alone && (first.contains("://") || first.chars().count() > WIDEST),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_message() {
        let message = "\
Since pages lead to their feeds, the report had two rows for such an address:
the page with its downloads, the feed with the age of its entries. And each of
Epic's announced games counted as an entry from the future at every check.
Only the diagnostics report changes.

- a page and its feed are one row, with the downloads of the one and the age
  of the other
- see [#12](https://github.com/a/b/issues/12)

```
one line of code that is long enough to be wrapped at some other column here
and another
```
Fixes: 9122dd0";
        assert_eq!(
            flowing(message).unwrap(),
            "\
Since pages lead to their feeds, the report had two rows for such an address: the page with its downloads, the feed with the age of its entries. And each of Epic's announced games counted as an entry from the future at every check. Only the diagnostics report changes.

- a page and its feed are one row, with the downloads of the one and the age of the other
- see [#12](https://github.com/a/b/issues/12)

```
one line of code that is long enough to be wrapped at some other column here
and another
```
Fixes: 9122dd0"
        );
    }

    #[test]
    fn a_mail_without_empty_lines() {
        let mail = "\
Posted by Jane Doe on Dec 22
Hello,
hashcat 8.1.0 fixes two issues that I reported through GitHub private
vulnerability reporting. The maintainers published both advisories on
2026-11-30 with the release. No CVE IDs have been assigned yet; I will
reply to this message when they are.
1\\. The --restore paste line can break out of its quoting in fish and
PowerShell (GHSA-26fr-2x73-c3wr)
Affected: hashcat 8.0.0.
https://github.com/hashcat/hashcat/security/advisories/GHSA-26fr-2x73-c3wr-and-more
Regards";
        assert_eq!(
            flowing(mail).unwrap(),
            "\
Posted by Jane Doe on Dec 22
Hello,
hashcat 8.1.0 fixes two issues that I reported through GitHub private vulnerability reporting. The maintainers published both advisories on 2026-11-30 with the release. No CVE IDs have been assigned yet; I will reply to this message when they are.
1\\. The --restore paste line can break out of its quoting in fish and PowerShell (GHSA-26fr-2x73-c3wr)
Affected: hashcat 8.0.0.
https://github.com/hashcat/hashcat/security/advisories/GHSA-26fr-2x73-c3wr-and-more
Regards"
        );
    }

    #[test]
    fn a_break_inside_the_tag_of_a_link() {
        let text = "\
It is nearing the end of December and, despite everything, we would appear
to have survived another year.  So it must be time to return to [the predictions we made](https://lwn.example/1) at the beginning of
the year and laugh at just how bad they were.  It has been an interesting
year in general, with a number of significant developments to look back on.";
        assert_eq!(
            flowing(text).unwrap(),
            text.replace('\n', " "),
            "one paragraph"
        );
        // Paragraphs of that length are none of it.
        let deal = "\
If you liked the game on its free weekend and think of buying it, at [Shop](https://a.example/) there is a key for 162.
Use the code GTA6 in the cart (it still works, for other games as well, as you see).
and pay with your card.";
        assert_eq!(flowing(deal), None);
        let long = "[a link](https://a.example/) and words. ".repeat(12);
        let long = format!("{text}\n{long}");
        assert_eq!(flowing(&long), None);
    }

    #[test]
    fn a_sentence_with_a_link() {
        let text = "\
The 7.4 kernel was [released](https://lwn.net/ml/all/CAHk-=wjv+K2fdecBN=0Sv4dVO2ycdBzM@mail.gmail.com/)
on December 20, as expected. This was by far the busiest development cycle
in the kernel project's long history; by the time it concluded,
23,816 non-merge changesets has been pulled into the mainline,
adding a net 755,000 lines of code to the kernel. That is a rate of
nearly 16 patches per hour for every hour of this 63-day development
cycle.";
        let joined = flowing(text).unwrap();
        assert_eq!(joined, text.replace('\n', " "));
    }

    #[test]
    fn other_texts_stay() {
        for text in [
            "",
            "One line.",
            // Lines the author ended.
            "Fixed a crash when the menu was opened twice in a row on the start screen\n\
             Added new maps\nRemoved old files",
            "there are two new game modes king of the ring and hot potato\n\
             in king of the ring there's a ring\nin hot potato you swap teams",
            // Links and headings.
            "Hey all, Studio 744 has landed! Here’s the release notes for this week…\n\
             [create.roblox.com](https://create.roblox.com/docs/release-notes)\n\
             **[Introduced in version 744](https://create.roblox.com/docs/release-notes)**\n\
             Release Notes for Roblox Studio Version 744",
            // A paragraph on one line shows that nothing is wrapped.
            "A paragraph of a web page is one line however long it is, and what follows are\n\
             lines that the author wanted as they are, which go on for a while and\n\
             further. A paragraph of a web page is one line however long it is, and what follows are more of the same.",
        ] {
            assert_eq!(flowing(text), None, "{text}");
        }
    }
}
