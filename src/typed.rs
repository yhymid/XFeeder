//! What authors type where their editor has no button for it: lists with
//! "- ", stars around bold words, the codes of a site's own smileys
//! (`Settings.TidyPosts`).
use std::sync::LazyLock;

use regex::Regex;

/// Lines of a post that begin with "- ". Discord makes a list of its own of
/// them, which looks unlike all others ("• ") in the same text, and also of
/// what is no list: who signs it ("- The Ghost Ship crew"), what somebody
/// says ("- To ważne - dodał.").
pub fn lists(lines: &mut [String]) {
    let mut at = 0;
    while at < lines.len() {
        let typed = |line: &&String| line.starts_with("- ") && line.trim_end().len() > 2;
        let run = lines[at..].iter().take_while(typed).count();
        if run == 0 {
            at += 1;
            continue;
        }
        let (above, below) = (at.checked_sub(1), at + run);
        let line = |at: Option<usize>| at.and_then(|at| lines.get(at)).map_or("", |l| l.trim_end());
        let marker = marker(line(above), &lines[at..below], line(Some(below)));
        for line in &mut lines[at..below] {
            line.replace_range(..2, marker);
        }
        at = below;
    }
}

/// What the lines of such a run begin with in a post.
fn marker(above: &str, run: &[String], below: &str) -> &'static str {
    /// Characters of a name under a text.
    const SIGNATURE: usize = 60;
    let said = run.iter().filter(|line| is_said(&line[2..])).count();
    if said * 2 > run.len() {
        return "– ";
    }
    // ("**The Imperium is counting on you!**" is no heading.)
    let bold = above.strip_suffix("**");
    let titled = above.ends_with([':', ']']) || bold.is_some_and(|b| !b.ends_with(['!', '.']));
    if let [line] = run
        && !titled
        && !above.is_empty()
        && line.chars().count() <= SIGNATURE + 2
        && !line.ends_with(['.', ':', ';', '!', '?', '…'])
        && (below.is_empty() || below.starts_with(['[', '…']) || below.starts_with("http"))
    {
        return "– ";
    }
    // Under an item of a list: a list of its own.
    match above.starts_with("• ") && above.ends_with(':') {
        true => "\u{2003}◦ ",
        false => "• ",
    }
}

/// "To ważne - dodał." (A longer part after the dash is no speaker.)
fn is_said(words: &str) -> bool {
    const SPEAKER: usize = 120;
    [" - ", " – ", " — "].iter().any(|dash| {
        let mut parts = words.match_indices(dash);
        parts.any(|(at, _)| {
            let who = &words[at + dash.len()..];
            let end = who.find(['.', ':', '!', '?']).unwrap_or(who.len());
            at > 10 && who.starts_with(char::is_lowercase) && end <= SPEAKER
        })
    })
}

/// Bold text with a star too many or too few on one side, "**Same price at
/// Amazon***" or "*Contenu**", and a heading between single ones, "*Product
/// details:*": as `**…**`, which is known. `None`: there is none.
pub fn stars(line: &str) -> Option<String> {
    static UNEVEN: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(^|[^\w*\\])(\*{1,3})([^*\s](?:[^*\n]*[^*\s])?)(\*{1,3})($|[^\w*])")
            .expect("static regex")
    });
    let trimmed = line.trim();
    if let Some(title) = trimmed.strip_prefix('*') {
        let title = title.trim_end_matches(['…', '.']);
        if let Some(title) = title.strip_suffix(":*")
            && !title.is_empty()
            && !title.contains('*')
            && !title.starts_with(' ')
            && title.chars().count() <= 80
        {
            return Some(format!("**{title}:**"));
        }
    }
    // Four of them, two and two, are what bold text has.
    let stars = line.bytes().filter(|byte| *byte == b'*').count();
    if stars < 3 || stars == 4 && !line.contains("***") || !line.contains("**") {
        return None;
    }
    // (With a third run somewhere, "**40% off* boots**", it is not clear
    // which belong together.)
    let texts = line.split('*').filter(|text| !text.is_empty()).count();
    let edges = usize::from(!line.starts_with('*')) + usize::from(!line.ends_with('*'));
    if texts != 1 + edges {
        return None;
    }
    let even = UNEVEN.replace_all(line, |found: &regex::Captures| {
        // (Single ones on both sides stay as they are: *sigh*.)
        match found[2].len() + found[4].len() {
            2 => found[0].to_string(),
            _ => format!("{}**{}**{}", &found[1], &found[3], &found[5]),
        }
    });
    (even != line).then(|| even.into_owned())
}

/// Smileys of the Pepper sites, which their feeds have as they are typed.
/// Those that have no emoji ("(nutella)", "(cryflame)") stay.
pub fn smileys(text: &str) -> Option<String> {
    const KNOWN: [(&str, &str); 25] = [
        ("angel", "😇"),
        ("angry", "😠"),
        ("birthday", "🎂"),
        ("blush", "😊"),
        ("confused", "😕"),
        ("cool", "😎"),
        ("cry", "😢"),
        ("devil", "😈"),
        ("embarrassed", "😳"),
        ("excited", "🤩"),
        ("fierce", "😤"),
        ("heart", "❤️"),
        ("highfive", "🙌"),
        ("lol", "😂"),
        ("love", "😍"),
        ("n", "👎"),
        ("nerd", "🤓"),
        ("party", "🥳"),
        ("poo", "💩"),
        ("popcorn", "🍿"),
        ("shock", "😱"),
        ("skeptical", "🤨"),
        ("sleeping", "😴"),
        ("thinking", "🤔"),
        ("y", "👍"),
    ];
    let mut out = String::new();
    let mut last = 0;
    for (at, _) in text.match_indices('(') {
        // Not the address of a link, nor the plural of a word: "deal(y)".
        let before = text[..at].chars().next_back();
        if before.is_some_and(|c| c == ']' || c.is_alphanumeric()) {
            continue;
        }
        let Some(end) = text[at..].find(')').filter(|end| *end <= 12) else {
            continue;
        };
        let code = &text[at + 1..at + end];
        if let Some((_, emoji)) = KNOWN.iter().find(|(known, _)| *known == code) {
            out.push_str(&text[last..at]);
            out.push_str(emoji);
            last = at + end + 1;
        }
    }
    (last > 0).then(|| out + &text[last..])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn after(text: &str) -> String {
        let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
        lists(&mut lines);
        lines.join("\n")
    }

    #[test]
    fn typed_lists_look_like_all_others() {
        for (typed, shown) in [
            ("Fixed:\n- A bug\n- Two more", "Fixed:\n• A bug\n• Two more"),
            // One item.
            (
                "An update has been released.\n- Player names are no longer sent to others.",
                "An update has been released.\n• Player names are no longer sent to others.",
            ),
            (
                "**Patch Date**\n- PST 12.17.2026",
                "**Patch Date**\n• PST 12.17.2026",
            ),
            (
                "[Affected Service]\n- Online Store",
                "[Affected Service]\n• Online Store",
            ),
            // Of an item.
            (
                "• Three types:\n- One\n- Two\n• More",
                "• Three types:\n\u{2003}◦ One\n\u{2003}◦ Two\n• More",
            ),
            // Who signs.
            (
                "With love,\n- The Ghost Ship crew",
                "With love,\n– The Ghost Ship crew",
            ),
            (
                "See you soon!\n- The Risk of Rain Team\n[Steam](https://a.example)",
                "See you soon!\n– The Risk of Rain Team\n[Steam](https://a.example)",
            ),
            (
                "**The Imperium is counting on you!**\n- The Space Marine 2 Team",
                "**The Imperium is counting on you!**\n– The Space Marine 2 Team",
            ),
            // Who says something.
            (
                "Śledztwo trwa.\n- Łącznie wyłudzono 16,5 mln zł - dodał.\nWięcej wkrótce.",
                "Śledztwo trwa.\n– Łącznie wyłudzono 16,5 mln zł - dodał.\nWięcej wkrótce.",
            ),
            (
                "- To jest bardzo ważne – mówi Jan.\n- Zgadzam się z tym - dodaje Ewa.",
                "– To jest bardzo ważne – mówi Jan.\n– Zgadzam się z tym - dodaje Ewa.",
            ),
        ] {
            assert_eq!(after(typed), shown);
            assert_eq!(after(shown), shown);
        }
        // A list with dashes in its items.
        let long = "- Paweł poprowadzi ją sam – sytuacja jest o tyle szczęśliwa, że jest \
                    świetnym prelegentem i ma masę swojego materiału, a sala i godzina zostają te same";
        assert_eq!(after(long), long.replacen('-', "•", 1));
        for same in [
            "",
            "- ",
            "-5 degrees\n-6 degrees",
            "– Tak.\n– Nie.",
            "a - b\n--- c",
        ] {
            assert_eq!(after(same), same);
        }
    }

    #[test]
    fn stars_that_do_not_match() {
        for (typed, shown) in [
            (
                "**Same price at Amazon***",
                Some("**Same price at Amazon**"),
            ),
            ("***Update*** of the day", Some("**Update** of the day")),
            (
                "*product specifications:*…",
                Some("**product specifications:**"),
            ),
            ("*Details:*", Some("**Details:**")),
            ("• *Contenu** : le jeu", Some("• **Contenu** : le jeu")),
            ("a *new* and **big** one", None),
            ("**up to 40% off* boots**", None),
            ("*** Update: again", None),
            ("**Bold** and more", None),
            ("f***ing and C***t", None),
            ("5* hotel, 4* hotel:*", None),
            ("*sigh*", None),
        ] {
            assert_eq!(stars(typed).as_deref(), shown, "{typed}");
        }
    }

    #[test]
    fn the_smileys_of_pepper() {
        for (typed, shown) in [
            (
                "U mnie już się pobiera (y)",
                Some("U mnie już się pobiera 👍"),
            ),
            (
                "Hallo MyDealzer. (highfive)\n(party)",
                Some("Hallo MyDealzer. 🙌\n🥳"),
            ),
            ("Den lap... (nutella) Fand ich", None),
            ("deal(y) [a](y) (prime) (yes", None),
        ] {
            assert_eq!(smileys(typed).as_deref(), shown, "{typed}");
        }
    }
}
