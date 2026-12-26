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
/// And at which archives wrap the mails of those who do not.
const ARCHIVE: usize = 125;
/// No word has more letters; an address, a hash or a row of signs does.
const LONG: usize = 40;

/// `text` with its paragraphs on one line each. `None`: it is not wrapped.
pub fn flowing(text: &str) -> Option<String> {
    // Two breaks at least.
    text.split('\n').nth(2)?;
    // (Most texts have a longer paragraph soon: no need to look at the rest.)
    let mut whole = Vec::new();
    for line in lines(text.split('\n')) {
        if line.is_whole(WIDEST) {
            return None;
        }
        whole.push(line);
    }
    let lines = whole;
    let width = width(&lines, WIDEST)?;
    let (mut all, mut goes_on) = (0, false);
    for pair in lines.windows(2) {
        if pair[0].length <= WIDEST && pair[0].full(&pair[1], width) {
            all += 1;
            goes_on |= pair[0].in_a_sentence(&pair[1]);
        }
    }
    if all < 2 || !goes_on {
        return None;
    }
    let joined = |pair: &[Line]| pair[0].goes_on(&pair[1], width);
    Some(join(
        text.split('\n'),
        lines.windows(2).map(joined).collect(),
    ))
}

/// The same for HTML with a line break wherever its author had one: a `<pre>`
/// that is no code. Here the empty lines still tell the paragraphs, which a
/// post has no longer, and each has a width of its own: a mail quotes others
/// that were written in a wider window.
pub fn prose(html: &str) -> Option<String> {
    static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new("<[^<>]*>").expect("static"));
    let mut shown = Vec::new();
    for line in html.split('\n') {
        // (A tag over two lines: not here.)
        if line.matches('<').count() != line.matches('>').count() {
            return None;
        }
        let text = TAG.replace_all(line, "");
        shown.push(crate::text::decode_entities(&text).replace('\n', " "));
    }
    let lines: Vec<Line> = lines(shown.iter().map(String::as_str)).collect();
    let mut paragraphs = Vec::new();
    let mut start = 0;
    for end in 0..=lines.len() {
        if lines.get(end).is_none_or(|line| line.text.is_empty()) {
            let paragraph = &lines[start..end];
            if paragraph.len() > 1 && !code(paragraph) {
                paragraphs.push((start, paragraph, width(paragraph, ARCHIVE)));
            }
            start = end + 1;
        }
    }
    // A sentence that goes on over a full line shows the width.
    let shown_by = |lines: &[Line], width: &usize| {
        lines
            .windows(2)
            .any(|pair| pair[0].full(&pair[1], *width) && pair[0].in_a_sentence(&pair[1]))
    };
    let known: Vec<usize> = paragraphs
        .iter()
        .filter_map(|(_, lines, width)| width.filter(|width| shown_by(lines, width)))
        .collect();
    let mut joins = vec![false; lines.len() - 1];
    for (start, lines, width) in paragraphs {
        // Without one, the narrowest of the others that has room for it.
        let own = width.unwrap_or(0);
        let fits = known.iter().filter(|known| **known + 8 >= own).min();
        let Some(width) = fits.map(|known| own.max(*known)) else {
            continue;
        };
        for (at, pair) in lines.windows(2).enumerate() {
            joins[start + at] = pair[0].goes_on(&pair[1], width);
        }
    }
    let any = joins.contains(&true);
    any.then(|| join(html.split('\n'), joins))
}

fn join<'a>(mut lines: impl Iterator<Item = &'a str>, joins: Vec<bool>) -> String {
    let mut out = String::from(lines.next().unwrap_or("").trim_end());
    for (line, joined) in lines.zip(joins) {
        out.push(if joined { ' ' } else { '\n' });
        let line = line.trim_end();
        out.push_str(if joined { line.trim_start() } else { line });
    }
    out
}

fn lines<'a>(texts: impl Iterator<Item = &'a str>) -> impl Iterator<Item = Line<'a>> {
    let mut code = false;
    texts.map(move |text| {
        let fence = text.starts_with("```");
        code ^= fence;
        Line::new(text, code || fence)
    })
}

/// The longest line of a text that may be wrapped.
fn width(lines: &[Line], widest: usize) -> Option<usize> {
    if lines.iter().any(|line| line.is_whole(widest)) {
        return None;
    }
    let words = |line: &&Line| !line.fixed && !line.address && line.length <= widest;
    let longest = lines.iter().filter(words).map(|line| line.length).max()?;
    (NARROWEST..=widest).contains(&longest).then_some(longest)
}

/// Lines of a program or of a change to one.
fn code(lines: &[Line]) -> bool {
    let ends = |line: &&Line| line.text.ends_with([';', '{', '}']);
    lines.iter().filter(ends).count() > 1 || lines.iter().any(|line| line.text.starts_with("@@ "))
}

fn is_long(word: &str) -> bool {
    word.chars().count() > LONG
}

fn has_long_word(text: &str) -> bool {
    // As many bytes without a space are not there in most lines, and then no
    // word has as many letters.
    let mut run = 0;
    let long = text.bytes().any(|byte| {
        run = if byte == b' ' { 0 } else { run + 1 };
        run > LONG
    });
    long && text.split_whitespace().any(is_long)
}

struct Line<'a> {
    text: &'a str,
    /// Characters of it and of its first word that a reader sees.
    length: usize,
    first: usize,
    /// Begins with a small letter.
    small: bool,
    link: bool,
    /// Has a word that takes the line beyond its width.
    address: bool,
    /// Code, a heading or only a link: neither joined nor measured.
    fixed: bool,
}

impl<'a> Line<'a> {
    /// A paragraph that nobody wrapped. (A break inside a link's tag,
    /// `<a⏎href="…">` at LWN, makes one line of two.)
    fn is_whole(&self, widest: usize) -> bool {
        let widest = if self.link { 2 * widest } else { widest };
        !self.fixed && !self.address && self.length > widest
    }

    /// Whether it starts something new: a list item, a quote, "Name: value".
    fn starts(&self) -> bool {
        static STARTS: LazyLock<Regex> = LazyLock::new(|| {
            Regex::new(
                r"^(?:$|\t|\s{4}|\s*(?:[•◦▪*+>|#=\-–—]|\*\*|[0-9]{1,3}\\?[.)]\s|\\?\[[0-9]+\\?\]|[A-Z][\w-]*(?: [\w-]+)?:(?:\s|$)))",
            )
            .expect("static")
        });
        STARTS.is_match(self.text)
    }

    /// Whether the next word had no room in it.
    fn full(&self, next: &Line, width: usize) -> bool {
        !self.fixed
            && !next.fixed
            && !self.text.is_empty()
            && self.length + 1 + next.first > width
            && !next.starts()
            // (An address has no room in most lines.)
            && !(next.first > LONG && self.text.ends_with(['.', '!', '?', ':', ';']))
    }

    fn in_a_sentence(&self, next: &Line) -> bool {
        next.small && !self.text.ends_with(['.', '!', '?'])
    }

    /// Whether the next line is a part of the same paragraph.
    fn goes_on(&self, next: &Line, width: usize) -> bool {
        // An address does not say whether there was room.
        self.full(next, width) && (!self.address || self.in_a_sentence(next))
            || !self.fixed
                && !next.fixed
                && (self.link || self.length * 5 >= width * 3)
                && (self.in_a_sentence(next) && !self.text.ends_with([':', ';'])
                    || self.text.ends_with(','))
                && !next.starts()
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
            small: first.starts_with(char::is_lowercase) && !first.contains("://"),
            link,
            address: has_long_word(&shown),
            fixed: code
                || bold
                || only_links
                || alone && (first.contains("://") || is_long(first))
                || !text.contains(char::is_alphanumeric),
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
            // Steam, 11.12.2026.
            "We have now released Update 0.2.0. Servers are back online.\nPatch Notes:\n\
             https://store.steampowered.com/news/app/1867240/view/670630562731396445See you on there servers.",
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
