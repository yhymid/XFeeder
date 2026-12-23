//! What the posts of a site begin or end with every time is left out
//! (`Settings.TidyPosts`): "Welcome to Import AI, a newsletter about AI
//! research. …", "Ten tekst pojawił się na Gry-Wideo.pl i został napisany
//! przez …", a line of links to the author's accounts.
//!
//! It is known by comparing the entries of the feed, not by its words: a
//! first or last line that three of them have, and a third of all. Only
//! sentences and lines of links: a heading, an item of a list or a short
//! greeting that comes again is part of what the author says. So are words
//! about advertising. An entry that says nothing else keeps it.
use std::collections::{BTreeSet, HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use crate::js;

/// Lines at each end of a text that are compared.
const EDGE: usize = 3;
/// How many entries have a line that is left out, at least.
const TIMES: usize = 3;
/// Characters of a sentence, and of what must be left.
const SENTENCE: usize = 60;
const LEFT: usize = 40;

/// Links of a text for Discord.
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\[\]]*)\]\(https?://[^()\s]*\)").expect("static regex"));

/// Whether a sentence says who pays for the text.
pub fn on_advertising(text: &str) -> bool {
    let text = text.to_lowercase();
    ["affili", "afili", "sponsor", "reklam", "werbung", "anzeige"]
        .iter()
        .any(|word| text.contains(word))
}

/// Whether a line that comes again may be left out.
fn may_go(line: &str) -> bool {
    let line = line.trim();
    let bold = line.len() > 4 && line.starts_with("**") && line.ends_with("**");
    if bold || line.starts_with(['•', '◦', '▪', '-', '*', '>', '#', '`', '\u{2003}']) {
        return false;
    }
    let numbered = line.trim_start_matches(|c: char| c.is_ascii_digit());
    if numbered.len() < line.len() && numbered.starts_with(['.', ')', '\\']) {
        return false;
    }
    let shown = LINK.replace_all(line, "$1");
    let words = LINK.replace_all(line, "");
    let links_only = words.len() < line.len()
        && words.chars().filter(|c| c.is_alphanumeric()).count() <= SENTENCE / 5;
    (links_only || shown.chars().count() >= SENTENCE) && !on_advertising(&shown)
}

/// Leaves out of every entry's text the lines at its ends that many of the
/// others have there, too. Returns which texts changed.
pub fn leave_out(items: &mut [Value]) -> BTreeSet<usize> {
    let mut changed = BTreeSet::new();
    // What is left out uncovers the next line.
    for _ in 0..EDGE * 2 {
        let now = once(items);
        if now.is_empty() {
            break;
        }
        changed.extend(now);
    }
    changed
}

fn once(items: &mut [Value]) -> Vec<usize> {
    /// Where a line is in its text, and its hash without the post's own link.
    type Line = (std::ops::Range<usize>, u64);
    fn edges(entry: &Value) -> Option<(&str, Vec<Line>, Vec<Line>)> {
        let text = js::get(entry, "contentText").as_str()?;
        let own = js::get(entry, "link").as_str().unwrap_or("");
        let own = format!("]({own})");
        let read = |line: &str| {
            let start = line.as_ptr() as usize - text.as_ptr() as usize;
            let mut hash = DefaultHasher::new();
            for part in line.trim().split(own.as_str()) {
                part.hash(&mut hash);
            }
            (start..start + line.len(), hash.finish())
        };
        let says = |line: &&str| !line.trim().is_empty();
        let first = text.split('\n').filter(says).take(EDGE).map(read);
        let last = text.rsplit('\n').filter(says).take(EDGE).map(read);
        Some((text, first.collect(), last.collect()))
    }
    let found: Vec<_> = items.iter().map(edges).collect();
    let texts = found
        .iter()
        .flatten()
        .filter(|(_, first, _)| !first.is_empty());
    let (mut count, mut times) = (0, HashMap::new());
    for (text, first, last) in texts {
        count += 1;
        let mut seen = HashSet::new();
        for (range, hash) in first.iter().chain(last) {
            if seen.insert(*hash) {
                times
                    .entry(*hash)
                    .or_insert((0usize, &text[range.clone()]))
                    .0 += 1;
            }
        }
    }
    let refrains: HashSet<u64> = times
        .into_iter()
        .filter(|(_, (times, line))| *times >= TIMES && times * 3 >= count && may_go(line))
        .map(|(hash, _)| hash)
        .collect();
    if refrains.is_empty() {
        return Vec::new();
    }
    let often = |line: &&Line| refrains.contains(&line.1);
    let mut changed = Vec::new();
    for (index, found) in found.iter().enumerate() {
        let Some((text, first, last)) = found else {
            continue;
        };
        let start = first.iter().take_while(often).last();
        let end = last.iter().take_while(often).last();
        let start = start.map_or(0, |(range, _)| range.end);
        let end = end.map_or(text.len(), |(range, _)| range.start);
        if (start == 0 && end == text.len()) || start >= end {
            continue;
        }
        let kept = js::trim(&text[start..end]);
        let says = LINK.replace_all(kept, "$1");
        if says.chars().filter(|c| c.is_alphanumeric()).count() >= LEFT {
            changed.push((index, kept.to_string()));
        }
    }
    let indexes = changed.iter().map(|(index, _)| *index).collect();
    for (index, kept) in changed {
        items[index]["contentText"] = json!(kept);
    }
    indexes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(texts: &[&str]) -> Vec<String> {
        let entry = |(n, text): (usize, &&str)| {
            let link = format!("https://a.example/{n}");
            json!({ "link": link, "contentText": text.replace("OWN", &link) })
        };
        let mut items: Vec<Value> = texts.iter().enumerate().map(entry).collect();
        leave_out(&mut items);
        let once = items.clone();
        leave_out(&mut items);
        assert_eq!(items, once, "the second time changes nothing");
        items
            .iter()
            .map(|item| item["contentText"].as_str().unwrap().to_string())
            .collect()
    }

    const NEWS: [&str; 4] = [
        "The first one has some news about the compiler and its speed.",
        "The second one tells what happened to the old garbage collector.",
        "The third one is about a bug that nobody could explain for years.",
        "The fourth one says goodbye to the year that is about to end.",
    ];

    fn framed(before: &str, after: &str) -> Vec<String> {
        let texts: Vec<String> = NEWS
            .iter()
            .map(|news| format!("{before}{news}{after}"))
            .collect();
        left(&texts.iter().map(String::as_str).collect::<Vec<_>>())
    }

    #[test]
    fn what_every_post_says() {
        let welcome =
            "Welcome to the newsletter about compilers. It runs on coffee and on your letters.\n";
        let accounts = "\n[Website](https://a.example) | [X](https://x.com/a) | [Mastodon](https://m.example/@a)";
        assert_eq!(framed(welcome, accounts), NEWS);
        // One after another, and with the post's own address in it.
        let more = "\n\nThis text was first shown on the site of its author, who is Kelly.\nRead it [there with all of its pictures](OWN), or listen to it on the way to work.";
        assert_eq!(framed(welcome, more), NEWS);
    }

    #[test]
    fn what_stays() {
        for (before, after) in [
            // Short, a heading, an item, a quote.
            ("Hello, survivors!\n", ""),
            (
                "**A heading that is as long as a sentence and stands above the text**\n",
                "",
            ),
            (
                "",
                "\n• An item that every list has: compensation of 300 primogems by mail",
            ),
            (
                "",
                "\n3\\. Scroll down and click the button that adds the game to your library",
            ),
            (
                "",
                "\n> A quote that every post ends with, as long as any other sentence here",
            ),
            // Who pays for it.
            (
                "",
                "\nArtykuł zawiera linki afiliacyjne. Jeśli kupisz przez nie, dostaniemy prowizję.",
            ),
            // A link that leads elsewhere in each.
        ] {
            let same: Vec<String> = NEWS.iter().map(|n| format!("{before}{n}{after}")).collect();
            assert_eq!(framed(before, after), same, "{before}{after}");
        }
        let downloads: Vec<String> = (0..4)
            .map(|n| format!("{}\n[Download](https://a.example/{n}.zip)", NEWS[n]))
            .collect();
        let texts: Vec<&str> = downloads.iter().map(String::as_str).collect();
        assert_eq!(left(&texts), downloads);
        // Two of many, and entries that say nothing else.
        let twice = "This sentence is in two entries only, which may well be a coincidence.";
        let some = [
            &format!("{}\n{twice}", NEWS[0]),
            &format!("{}\n{twice}", NEWS[1]),
            NEWS[2],
            NEWS[3],
        ];
        assert_eq!(left(&some), some);
        let nothing_else =
            ["A new update has been released, you can view the changes on our blog post."; 4];
        assert_eq!(left(&nothing_else), nothing_else);
    }
}
