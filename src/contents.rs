//! Tables of contents in the text of an entry: a post has no places to jump
//! to, and the list takes the room of the text (corrode.dev, Redox OS). Where
//! the feed has it in a `<nav>`, only its heading was left (android.com.pl).
use std::sync::LazyLock;

use regex::Regex;

/// What stands above them, and nothing else.
const LABELS: [&str; 20] = [
    "table of contents",
    "contents table",
    "in this article",
    "in this post",
    "in this issue",
    "on this page",
    "spis treści",
    "spis tresci",
    "w tym artykule",
    "w tym wpisie",
    "z tego artykułu dowiesz się",
    "inhaltsverzeichnis",
    "inhaltsübersicht",
    "in diesem artikel",
    "table des matières",
    "sommaire",
    "tabla de contenidos",
    "índice",
    "indice dei contenuti",
    "inhoudsopgave",
];

/// These may also be a heading of the text ("Contents" of a bundle).
const PERHAPS: [&str; 6] = ["contents", "toc", "jump to", "index", "inhalt", "spis"];

/// Takes them out of the lines of a post's text.
pub fn leave_out(lines: &mut Vec<String>) {
    let mut at = 0;
    while at < lines.len() {
        match end(lines, at) {
            Some(end) => {
                lines.drain(at..end);
                // One empty line is enough.
                if lines.get(at).is_some_and(|line| line.is_empty())
                    && (at == 0 || lines[at - 1].is_empty())
                {
                    lines.remove(at);
                }
            }
            None => at += 1,
        }
    }
}

/// The last words of [`LABELS`] and [`PERHAPS`].
const LAST: [&str; 25] = [
    "contents",
    "table",
    "article",
    "post",
    "issue",
    "page",
    "treści",
    "tresci",
    "artykule",
    "wpisie",
    "się",
    "inhaltsverzeichnis",
    "inhaltsübersicht",
    "artikel",
    "matières",
    "sommaire",
    "contenidos",
    "índice",
    "contenuti",
    "inhoudsopgave",
    "toc",
    "to",
    "index",
    "inhalt",
    "spis",
];

/// Whether a line ends like a label: a quick look, for every line of every
/// text.
fn ends_like_a_label(line: &str) -> bool {
    let mark = |c: char| !c.is_alphanumeric();
    let last = line.trim_end_matches(mark).rsplit(mark).next();
    last.is_some_and(|last| last.len() <= 20 && LAST.contains(&last.to_lowercase().as_str()))
}

/// Where the contents that begin in this line end.
fn end(lines: &[String], at: usize) -> Option<usize> {
    if lines[at].len() > 160 || !ends_like_a_label(&lines[at]) {
        return None;
    }
    let label = plain(&lines[at]).to_lowercase();
    // "What to do with old discs? Table of contents"
    let titled = |known: &str| {
        let before = label.strip_suffix(known).map(str::trim_end);
        before
            .is_some_and(|before| before.is_empty() || before.ends_with(['?', '!', ':', '–', '-']))
    };
    let sure = LABELS.iter().any(|known| titled(known));
    if !sure && !PERHAPS.contains(&label.as_str()) {
        return None;
    }
    let after = |at: usize| (at..lines.len()).find(|at| !lines[*at].is_empty());
    let first = after(at + 1)?;
    // "Click here to expand the table of contents.", "• Jump to..."
    let short = !is_heading(&lines[first]) && lines[first].chars().count() <= 60;
    let next = || after(first + 1).filter(|next| is_entry(&lines[*next]));
    let list = match is_entry(&lines[first]) || is_item(&lines[first]) {
        true if short && !is_entry(&lines[first]) => next().unwrap_or(first),
        true => first,
        false if short => next()?,
        // The list itself was left out.
        false => return (sure && is_heading(&lines[first])).then_some(first),
    };
    let links = |line: &&String| is_entry(line) || line.is_empty();
    let linked = lines[list..].iter().take_while(links).count();
    if linked > 0 {
        return Some(list + linked);
    }
    // (What a program puts there: Gamers Nexus.) Others without links tell what
    // is in an update.
    (sure && plain(&lines[list]) == "AutoTOC").then_some(list + 1)
}

fn is_heading(line: &str) -> bool {
    line.len() > 4 && line.starts_with("**") && line.ends_with("**")
}

fn is_item(line: &str) -> bool {
    line.trim_start().starts_with(['•', '◦', '▪'])
}

/// Only a link to a part of a page, in a list or not.
fn is_entry(line: &str) -> bool {
    static ENTRY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"^\s*(?:[•◦▪-]\s*)?(?:[0-9]+(?:\\?\.[0-9]+)*\\?[.)]?\s+)?\*{0,2}\[[^\]]+\]\([^()\s]*#[^()\s]+\)\*{0,2}$",
        )
        .expect("static")
    });
    ENTRY.is_match(line)
}

/// The words of a line without its marks: `**`, a bullet, "1.2 ", ":".
fn plain(line: &str) -> String {
    static NUMBER: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"^[0-9]+(?:\\?\.[0-9]+)*\\?[.)]?\s+").expect("static"));
    let line = line.trim_matches(|c: char| c.is_whitespace() || "*•◦▪".contains(c));
    let line = match line.starts_with(|c: char| c.is_ascii_digit()) {
        true => NUMBER.replace(line, ""),
        false => line.into(),
    };
    let line = line.trim_end_matches(|c: char| c.is_whitespace() || ":.…*".contains(c));
    line.replace('\\', "")
}

#[cfg(test)]
mod tests {
    #[test]
    fn labels_end_with_their_last_words() {
        for label in super::LABELS.iter().chain(&super::PERHAPS) {
            let line = format!("**{}:**", label.to_uppercase());
            assert!(super::ends_like_a_label(&line), "{line}");
        }
        assert!(!super::ends_like_a_label("**The end**"));
        assert!(!super::ends_like_a_label("—"));
    }

    fn without(text: &str) -> String {
        let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
        super::leave_out(&mut lines);
        lines.join("\n")
    }

    #[test]
    fn a_list_of_places_to_jump_to() {
        for (text, shown) in [
            // corrode.dev, Redox OS, Palia.
            (
                "Intro.\n\n**Table of Contents**\nClick here to expand the table of contents.\n• [Panic](https://corrode.dev/a/#panic)\n ◦ [More](https://corrode.dev/a/#more)\n\n**Panic**\nText.",
                "Intro.\n\n**Panic**\nText.",
            ),
            (
                "Table of Contents:\n• [Merged!](https://www.redox-os.org/a/#merged-again)\nText.",
                "Text.",
            ),
            (
                "Hi.\n\n**Table of Contents**\nJump to...\n[Echo](https://palia.com/a#echo)\n[Quests](https://palia.com/a#quests)\n\n**Echo**\nText.",
                "Hi.\n\n**Echo**\nText.",
            ),
            (
                "**Table of Contents**\n• Jump to...\n• **[Echo](https://palia.com/a#echo)**\n\n**Echo**\nText.",
                "**Echo**\nText.",
            ),
            // RuneScape.
            (
                "**Index:**\n• [2026 in Review](https://rs.runescape.com/news/1#review)\n ◦ [A Look Back](https://rs.runescape.com/news/1#back)\n\n**2026 in Review**\nText.",
                "**2026 in Review**\nText.",
            ),
            (
                "**Contents**\n1\\. [One](https://a.example/#one)\n1.1 [Two](https://a.example/#two)\nText.",
                "Text.",
            ),
            // Its list was in a `<nav>`: android.com.pl.
            (
                "Text.\n\n**Spis treści**\n**Walka Chin**\nMore.",
                "Text.\n\n**Walka Chin**\nMore.",
            ),
            (
                "**Co zrobić z płytami? Spis treści**\n**Zgraj muzykę**\nMore.",
                "**Zgraj muzykę**\nMore.",
            ),
            // Gamers Nexus.
            (
                "**Table of Contents**\n• AutoTOC\n\n**Intro**\nText.",
                "**Intro**\nText.",
            ),
        ] {
            assert_eq!(without(text), shown, "{text}");
        }
    }

    #[test]
    fn other_lists_stay() {
        for text in [
            // Steam: what is in a pack.
            "**Reward**\n**Contents**\n**Drop Chance**\nGold\n250 gold",
            "**Contents**\n• Instantly unlocked\n• The pass\n\n**Price**\n5 zł",
            // The Division 2, the wiki of Guild Wars 2: what is new at a glance.
            "**CONTENTS**\n• Polar Light Event\n• Season Pass\n\n**Polar Light Event**\nText.\n\n**Season Pass**",
            "Contents\n• [The pass](https://store.example/pass)\nText.",
            "Price index\n• [The pass](https://store.example/#pass)\nText.",
            // Links to parts of pages without such a heading.
            "See also\n• [One](https://a.example/#one)\n• [Two](https://a.example/#two)",
            "We redesigned the table of contents.\n**Next**\nText.",
            "**Table of contents**\nA paragraph about the table of contents of the book, which is long enough to be one.\nText.",
            "**Table of contents**",
        ] {
            assert_eq!(without(text), text);
        }
    }
}
