//! Runs of very short lines take most of a post and say little: 91 names of
//! banned players, fifteen times "Steam store page", a site's credits with
//! three lines for each person. They share lines here (`Settings.TidyPosts`);
//! lists with bullets do so when a post is made (`text::compact_lists`). An
//! emoji that a page has next to a text (the notes in posts of Ghost blogs)
//! goes back there.

/// Lines in a row that are only names, at least.
const NAMES: usize = 8;
/// Titles with a short line under them, at least.
const PAIRS: usize = 4;

/// Joins such runs in the lines of a post's text.
pub fn join(lines: &mut Vec<String>) {
    // (Nearly all texts have none of the three.)
    if lines.len() < 2 {
        return;
    }
    let mut out: Vec<String> = Vec::with_capacity(lines.len());
    let mut at = 0;
    while at < lines.len() {
        let rest = &lines[at..];
        if repeats(&rest[0], &out) || is_site_of_next(rest) {
            at += 1;
            continue;
        }
        let (joined, taken) = sign_of_next(rest)
            .or_else(|| same_label(rest))
            .or_else(|| names(rest))
            .or_else(|| pairs(rest))
            .unwrap_or_else(|| (vec![std::mem::take(&mut lines[at])], 1));
        out.extend(joined);
        at += taken;
    }
    *lines = out;
}

/// A line that is one link: its text and its address.
fn link(line: &str) -> Option<(&str, &str)> {
    let (label, address) = line
        .strip_prefix('[')?
        .strip_suffix(')')?
        .split_once("](")?;
    (!label.contains(']') && !address.contains([' ', '('])).then_some((label, address))
}

/// Where an address leads, without the ways to write it: Steam has a video as
/// a player and once more as a link to its page.
fn target(address: &str) -> &str {
    let page = address
        .trim_start_matches("https://")
        .trim_start_matches("www.");
    let video = page
        .strip_prefix("youtube.com/watch?v=")
        .or_else(|| page.strip_prefix("youtu.be/"));
    let id = video.and_then(|video| video.split(['&', '?', '#']).next());
    id.unwrap_or(page.trim_end_matches('/'))
}

/// Whether a line is only the card or the button of a link in the line before
/// it: "Watch the [trailer](a).⏎[YouTube video](a)", "[Apply here.](a)⏎[Apply
/// here](a)".
fn repeats(line: &str, before: &[String]) -> bool {
    let Some((label, address)) = link(line) else {
        return false;
    };
    let Some(before) = before.iter().rev().find(|line| !line.is_empty()) else {
        return false;
    };
    let mut links = before.split("](").skip(1);
    let same = |rest: &str| {
        let known = rest.split(')').next().unwrap_or(rest);
        target(known) == target(address)
    };
    let said = || {
        let label = label.trim_matches(|c: char| !c.is_alphanumeric());
        !label.is_empty() && before.to_lowercase().contains(&label.to_lowercase())
    };
    links.any(same)
        && (says_little(label)
            || crate::text::named_url(address).as_deref() == Some(line)
            || said())
}

/// Whether a line is only the site of the page below it: a forum shows a
/// link as a card, "[create.roblox.com](a)⏎⏎**[Version 751](a)**" (Discourse).
fn is_site_of_next(lines: &[String]) -> bool {
    let Some((label, address)) = link(&lines[0]) else {
        return false;
    };
    let host = address.split("://").nth(1).unwrap_or("").split('/').next();
    let site = |name: &str| name.trim_start_matches("www.").to_lowercase();
    let next = lines[1..].iter().find(|line| !line.is_empty());
    host.is_some_and(|host| site(host) == site(label))
        && next.is_some_and(|next| next.contains(&format!("]({address})")))
}

/// "💡⏎Do you work there? Write to me.": the sign is the text's.
fn sign_of_next(lines: &[String]) -> Option<(Vec<String>, usize)> {
    // The longest are flags and people: "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "👩‍💻".
    const LONGEST: usize = 30;
    let emoji = |c: char| {
        matches!(c as u32, 0x1F000..=0x1FAFF | 0x2300..=0x23FF | 0x2600..=0x27BF
            | 0x2B00..=0x2BFF | 0xFE0F | 0x200D | 0xE0020..=0xE007F)
    };
    let sign = lines[0].trim();
    // (Asked for every line: most begin with a letter.)
    if !sign.starts_with(emoji) || sign.len() > LONGEST || !sign.chars().all(emoji) {
        return None;
    }
    let next = lines.get(1).filter(|next| !next.is_empty())?;
    let marks = ['•', '◦', '▪', '>', '`', '\u{2003}'];
    (!next.starts_with(marks) && !next.starts_with(emoji))
        .then(|| (vec![format!("{sign} {next}")], 2))
}

/// Links that say the same, one under the other: `[Steam store page](a) ·
/// [2](b) · [3](c)`. The same one again goes, and so does one that leads where
/// another before it does and only says so.
fn same_label(lines: &[String]) -> Option<(Vec<String>, usize)> {
    let (label, _) = link(&lines[0])?;
    let mut addresses: Vec<&str> = Vec::new();
    let mut count = 0;
    for line in lines {
        let Some((other, address)) = link(line) else {
            break;
        };
        let known = addresses.iter().any(|a| target(a) == target(address));
        if other != label && !(known && says_little(other)) {
            break;
        }
        count += 1;
        if !known {
            addresses.push(address);
        }
    }
    if count < 2 {
        return None;
    }
    let names = std::iter::once(label.to_string()).chain((2..).map(|n: usize| n.to_string()));
    let links = names
        .zip(addresses)
        .map(|(name, address)| format!("[{name}]({address})"));
    Some((vec![links.collect::<Vec<_>>().join(" · ")], count))
}

/// "Steam store page", "Open video on YouTube", "View profile". (A name says
/// what is there: skins that all lead to the shop.)
fn says_little(label: &str) -> bool {
    const FIRST: [&str; 17] = [
        "open", "view", "watch", "visit", "see", "read", "go", "click", "more", "here", "link",
        "video", "otwórz", "zobacz", "obejrzyj", "przejdź", "czytaj",
    ];
    let label = label.to_lowercase();
    let first = label.split(|c: char| !c.is_alphanumeric()).next();
    first.is_some_and(|word| FIRST.contains(&word)) || label.ends_with("store page")
}

/// One or two words, nothing that begins or ends something.
fn is_name(line: &str) -> bool {
    const LONGEST: usize = 40;
    let marks = [
        '•', '◦', '▪', '-', '–', '—', '·', '>', '#', '`', '*', '\u{2003}', '=',
    ];
    // (Asked for every line: most are too long or have a third word.)
    !line.is_empty()
        && line.len() <= LONGEST * 4
        && !line.starts_with(marks)
        && line.split_whitespace().nth(2).is_none()
        && line.chars().count() <= LONGEST
        && !line.starts_with("\\#")
        && !line.starts_with("\\>")
        && !line.ends_with([':', '.', '!', '?', '…', ',', ';'])
        && !line.contains("](")
        && !line.contains(':')
        && !line.contains(" · ")
        // "[Pal Category]"
        && !(line.starts_with('[') && line.ends_with(']'))
        && line.contains(char::is_alphabetic)
}

fn names(lines: &[String]) -> Option<(Vec<String>, usize)> {
    if !is_name(&lines[0]) {
        return None;
    }
    let count = lines.iter().take_while(|line| is_name(line)).count();
    let all: Vec<&str> = lines[..count].iter().map(|line| line.trim()).collect();
    (count >= NAMES).then(|| (vec![all.join(" · ")], count))
}

/// "**Camera**⏎Vitalii Makhnovets⏎⏎**Testing**⏎…": "**Camera**: Vitalii …".
fn pairs(lines: &[String]) -> Option<(Vec<String>, usize)> {
    const TITLE: usize = 50;
    const TEXT: usize = 40;
    let title = |line: &str| -> Option<String> {
        let title = line.strip_prefix("**")?.strip_suffix("**")?;
        let fits = !title.contains("**") && title.chars().count() <= TITLE;
        let ended = title.ends_with(['.', '!', '?', '…']);
        (fits && !ended).then(|| title.trim_end_matches([':', ' ']).to_string())
    };
    let text = |line: &str| {
        let marks = ['•', '◦', '▪', '-', '–', '>', '#', '`', '*', '\u{2003}', '['];
        !line.is_empty()
            && !line.starts_with(marks)
            && !line.ends_with(':')
            && line.chars().count() <= TEXT
    };
    let mut joined = Vec::new();
    let mut taken = 0;
    let mut at = 0;
    while let (Some(first), Some(second)) = (lines.get(at), lines.get(at + 1)) {
        if first.is_empty() && !joined.is_empty() {
            at += 1;
            continue;
        }
        let Some(name) = title(first).filter(|_| text(second)) else {
            break;
        };
        joined.push(format!("**{name}**: {second}"));
        at += 2;
        taken = at;
    }
    (joined.len() >= PAIRS).then_some((joined, taken))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn joined(text: &str) -> String {
        let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
        join(&mut lines);
        let once = lines.join("\n");
        join(&mut lines);
        assert_eq!(lines.join("\n"), once);
        once
    }

    #[test]
    fn a_place_is_linked_once() {
        // Elite Dangerous, Blender, latent.space.
        assert_eq!(
            joined(
                "[The pass is out!](https://a.example/1)\n[Steam store page](https://a.example/1/)\nText."
            ),
            "[The pass is out!](https://a.example/1)\nText."
        );
        assert_eq!(
            joined(
                "[ann](https://i.example/ann)\n[View profile](https://i.example/ann)\n\
                 [Film](https://b.example/f)\n[bob](https://i.example/bob)\n[View profile](https://i.example/bob)"
            ),
            "[ann](https://i.example/ann)\n[Film](https://b.example/f)\n[bob](https://i.example/bob)"
        );
        assert_eq!(
            joined(
                "Watch the [trailer](https://youtu.be/abc) now.\n\n[YouTube video](https://youtu.be/abc)\nMore."
            ),
            "Watch the [trailer](https://youtu.be/abc) now.\n\nMore."
        );
        assert_eq!(
            joined(
                "Hi all.\n[create.a.example](https://create.a.example/751)\n\n**[Version 751](https://create.a.example/751)**\nNotes."
            ),
            "Hi all.\n\n**[Version 751](https://create.a.example/751)**\nNotes."
        );
        let site = "[a.example](https://a.example/1)\n[Other](https://a.example/2)";
        assert_eq!(joined(site), site);
        let two = "[YouTube video](https://youtu.be/abc?si=1)\n[Open on YouTube](https://www.youtube.com/watch?v=abc)";
        assert_eq!(joined(two), "[YouTube video](https://youtu.be/abc?si=1)");
        let other = "[One](https://a.example/1)\n[Two](https://a.example/2)";
        assert_eq!(joined(other), other);
        // Pragmatic Engineer.
        let button = "Most are sold. [Apply to attend.](https://a.example/)";
        let twice = format!("{button}\n[Apply to attend](https://a.example/)\nMore.");
        assert_eq!(joined(&twice), format!("{button}\nMore."));
        let names = "[Bundle](https://a.example/shop)\n[Skins](https://a.example/shop)";
        assert_eq!(joined(names), names);
    }

    #[test]
    fn a_sign_stands_before_its_text() {
        for (text, one) in [
            // 404media.co and theembeddedrustacean.com.
            (
                "Text.\n💡\nDo you work there?\nMore.",
                "Text.\n💡 Do you work there?\nMore.",
            ),
            (
                "🚨\nIssue Highlights\n🎨 Slint 1.19 lands",
                "🚨 Issue Highlights\n🎨 Slint 1.19 lands",
            ),
            ("⚠️\n**Not for work**", "⚠️ **Not for work**"),
            ("🇺🇦\n\nNext.", "🇺🇦\n\nNext."),
            ("🎉\n🎉\nIt is out.", "🎉\n🎉 It is out."),
            ("⭐\n• One", "⭐\n• One"),
            ("—\nJane", "—\nJane"),
            ("Bye\n👋", "Bye\n👋"),
        ] {
            assert_eq!(joined(text), one);
        }
    }

    #[test]
    fn short_lines_share_one() {
        let worlds = "Anima\nChocobo\nHades\nMasamune\nPandaemonium\nTitan\nAsura\nBelias Two";
        assert_eq!(
            joined(&format!("▼Congested:\n{worlds}\nThank you for playing.")),
            "▼Congested:\nAnima · Chocobo · Hades · Masamune · Pandaemonium · Titan · Asura · \
             Belias Two\nThank you for playing."
        );
        assert_eq!(
            joined(
                "For you:\n[Steam store page](https://a.example/1)\n[Steam store page](https://a.example/2)\n[Steam store page](https://a.example/3)\n[Other](https://a.example/4)"
            ),
            "For you:\n[Steam store page](https://a.example/1) · [2](https://a.example/2) · [3](https://a.example/3)\n[Other](https://a.example/4)"
        );
        let same = "[YouTube video](https://youtu.be/sy8GU_19V4E)\n[YouTube video](https://www.youtube.com/watch?v=sy8GU_19V4E&t=1)";
        assert_eq!(
            joined(same),
            "[YouTube video](https://youtu.be/sy8GU_19V4E)"
        );
        assert_eq!(
            joined(
                "**Credits**\n**Host, Writing**\nSteve Burke\n\n**Testing**\nPatrick Lathan\n\n**Camera:**\nTim Phetdara\n\n**Web**\nJimmy Thang\n\n**Overview**\nA text that is long enough to be the beginning of the article."
            ),
            "**Credits**\n**Host, Writing**: Steve Burke\n**Testing**: Patrick Lathan\n**Camera**: Tim Phetdara\n**Web**: Jimmy Thang\n\n**Overview**\nA text that is long enough to be the beginning of the article."
        );
    }

    #[test]
    fn other_short_lines_stay() {
        for text in [
            "",
            "One",
            // Seven names; a verse; a list; questions; code.
            "a\nb\nc\nd\ne\nf\ng",
            "[Pals]\n1st: Sekhmet\n2nd: Solenne\n3rd: Chillet\n[Characters]\n1st: Zoe\n2nd: Auri\n3rd: Saya",
            "Who day and night\nIs searching for a change\nWhatever they can do\nSo it is easier\nWho sometimes finds\nThey have to tweak\nThe rules of old\nAnd sing along",
            "• a\n• b\n• c\n• d\n• e\n• f\n• g\n• h",
            "a?\nb!\nc.\nd:\ne?\nf!\ng.\nh:",
            "```\na\nb\nc\nd\ne\nf\ng\nh\n```",
            "[A](https://a.example/1)\n[B](https://a.example/1)",
            "**One**\nshort\n\n**Two**\nshort\n\n**Three**\nshort",
            "**Why?**\nBecause.\n\n**How?**\nSo.\n\n**When?**\nNow.\n\n**Who?**\nYou.",
        ] {
            let lines: Vec<&str> = match text.starts_with("```") {
                // (A block is one line here.)
                true => vec![text],
                false => text.split('\n').collect(),
            };
            let mut kept: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
            join(&mut kept);
            assert_eq!(kept, lines, "{text}");
        }
    }
}
