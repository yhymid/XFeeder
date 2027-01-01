//! What authors type where their editor has no button for it: headings in
//! brackets, lists with "- ", stars around bold words, the codes of a site's
//! own smileys (`Settings.TidyPosts`).
use std::sync::LazyLock;

use regex::Regex;

/// Lines that are headings by what stands around them: "[ MAPS ]" in the
/// notes of Counter-Strike 2, "[New Resonators]", "〓Update Schedule〓",
/// "▌Version Update Details". Bold and apart, as all other headings. What a
/// site's program should have replaced ("[contact-form-7]") goes.
pub fn headings(lines: &mut Vec<String>) {
    // (Nearly all texts have none.)
    if !lines.iter().any(|line| line.starts_with(MARKS)) {
        return;
    }
    let mut code = false;
    let mut found = Vec::with_capacity(lines.len());
    lines.retain(|line| {
        code ^= line.starts_with("```");
        let keep = code || !is_code(line);
        if keep {
            let heading = heading(line).filter(|_| !code);
            found.push(heading.map(|words| format!("**{words}**")));
        }
        keep
    });
    // "[Image of a trade company]", "[Final version of the loading screen]"
    if lines.iter().any(|line| is_caption(line)) {
        return;
    }
    let mut out: Vec<String> = Vec::with_capacity(lines.len() + 8);
    let mut at = 0;
    while at < found.len() {
        let run = found[at..].iter().take_while(|found| found.is_some());
        let run = run.count().max(1);
        // Three in a row are a list ("[PC]", "[PS5]", "[Xbox]"), and the last
        // lines have nothing under them.
        let heads = run < 3 && at + run < found.len();
        for at in at..at + run {
            match found[at].take().filter(|_| heads) {
                Some(heading) => {
                    if out.last().is_some_and(|before| !before.is_empty()) {
                        out.push(String::new());
                    }
                    out.push(heading);
                }
                None => out.push(std::mem::take(&mut lines[at])),
            }
        }
        at += run;
    }
    *lines = out;
}

const MARKS: [char; 7] = ['[', '【', '〓', '▌', '▍', '▎', '┃'];

/// What is in brackets, when a line is nothing else.
fn in_brackets(line: &str) -> Option<&str> {
    let line = line.trim();
    let words = match line.strip_prefix('[') {
        Some(rest) => rest.strip_suffix(']')?,
        None => line.strip_prefix('【')?.strip_suffix('】')?,
    };
    (!words.contains(['[', ']', '【', '】'])).then_some(words.trim())
}

/// The words of such a heading. Brackets stay, as authors use them; bars are
/// only drawn there.
fn heading(line: &str) -> Option<&str> {
    const LONGEST: usize = 60;
    let line = line.trim();
    let (shown, words) = match in_brackets(line) {
        Some(words) => (line, words),
        None if line.starts_with(&MARKS[2..]) => {
            let words = line.trim_matches(&MARKS[2..]).trim();
            (words, words)
        }
        None => return None,
    };
    let mut letters = words.chars().filter(|c| c.is_alphabetic());
    let fits = letters.next().is_some_and(|first| !first.is_lowercase())
        && letters.next().is_some()
        && words.chars().count() <= LONGEST
        && !words.contains(['*', '`'])
        && !words.ends_with(['.', '!', '?', '…', ',']);
    fits.then_some(shown)
}

/// Words in brackets that tell what the text cannot show: "[Image of a trade
/// company]", "[Early Medieval republic characters]" under a picture,
/// "[Laughter]". (A heading has its words large.)
fn is_caption(line: &str) -> bool {
    const SHOWN: [&str; 13] = [
        "image",
        "images",
        "picture",
        "pictures",
        "photo",
        "screenshot",
        "video",
        "gif",
        "music",
        "laughter",
        "applause",
        "crosstalk",
        "inaudible",
    ];
    in_brackets(line).is_some_and(|words| {
        let words = words.split(|c: char| !c.is_alphanumeric());
        let small = |word: &str| word.starts_with(char::is_lowercase) && word.chars().count() >= 6;
        let named = |word: &str| SHOWN.iter().any(|shown| word.eq_ignore_ascii_case(shown));
        words.clone().take(3).any(named) || words.clone().any(small)
    })
}

/// "[contact-form-7]", "[SALE-7777]", "[REKLAMA]": a code of the site's
/// program, or the place of an advertisement.
fn is_code(line: &str) -> bool {
    const PLACES: [&str; 5] = [
        "reklama",
        "advertisement",
        "anzeige",
        "werbung",
        "publicité",
    ];
    in_brackets(line).is_some_and(|words| {
        let mut parts = words.rsplit(['-', '_']);
        let number = parts.next().unwrap_or("");
        let named = parts.next().is_some_and(|name| !name.is_empty());
        let digits = !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit());
        let mut name = words[..words.len() - number.len()].bytes();
        digits && named && name.all(|b| b.is_ascii_alphabetic() || b == b'-' || b == b'_')
            || PLACES.contains(&words.to_lowercase().as_str())
    })
}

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
    dashed(lines);
    signed(lines);
}

/// Two lines in a row, and more, that begin with the same sign are a list as
/// well: "· Added", "・Fixed", "● New", "+ More", "\\* Moved", "-[Link](…)",
/// "o Uncommon Weapon" (the second bullet of Word, copied with a text).
/// One alone is a footnote or a heading.
fn signed(lines: &mut [String]) {
    /// The sign and how long it is with the space after it.
    fn sign(line: &str) -> Option<(char, usize)> {
        let first = line.chars().next()?;
        let (after, spaced) = match first {
            '·' | '・' | '●' | '‣' | '∙' => (first.len_utf8(), false),
            '+' => (1, true),
            'o' if line[1..]
                .trim_start()
                .starts_with(|c: char| c.is_uppercase() || c.is_ascii_digit()) =>
            {
                (1, true)
            }
            '\\' if line.starts_with("\\*") => (2, true),
            // (A number under zero is none.)
            '-' if line[1..].starts_with(|c: char| c.is_alphabetic() || c == '[') => (1, false),
            _ => return None,
        };
        let text = &line[after..];
        let words = text.trim_start_matches([' ', '\u{a0}', '\u{3000}']);
        let begins = |c: char| c.is_alphanumeric() || "[*`\"„“'(\\".contains(c);
        (words.starts_with(begins) && !(spaced && words.len() == text.len()))
            .then(|| (first, line.len() - words.len()))
    }
    let mut at = 0;
    while at < lines.len() {
        let Some((first, _)) = sign(&lines[at]) else {
            at += 1;
            continue;
        };
        let same = |line: &&String| sign(line).is_some_and(|(sign, _)| sign == first);
        let run = lines[at..].iter().take_while(same).count();
        if run >= 2 {
            for line in &mut lines[at..at + run] {
                let end = sign(line).map_or(0, |(_, end)| end);
                line.replace_range(..end, "• ");
            }
        }
        at += run;
    }
}

/// Lines that begin with a longer dash are mostly what somebody says ("– To
/// ważne – dodał."). Three in a row, or two under a line that names them, are
/// a list: Valve's notes in Polish, the news of Monster Hunter Wilds.
fn dashed(lines: &mut [String]) {
    let item = |line: &str| {
        let text = line.strip_prefix(['–', '—'])?;
        let text = text.strip_prefix(' ').unwrap_or(text);
        // ("—" alone, "–––––")
        let begins = |c: char| c.is_alphanumeric() || "[*`\"„“'".contains(c);
        text.starts_with(begins).then(|| line.len() - text.len())
    };
    let mut at = 0;
    while at < lines.len() {
        let run = lines[at..].iter().map_while(|line| item(line)).count();
        if run < 2 {
            at += run.max(1);
            continue;
        }
        let above = at.checked_sub(1).map_or("", |at| lines[at].trim_end());
        let named = above.ends_with([':', ']']) || above.len() > 4 && above.ends_with("**");
        let talk = |line: &&String| is_said(line) || line.trim_end().ends_with(['?', '”']);
        let talks = lines[at..at + run].iter().filter(talk).count();
        if (named || run >= 3) && talks * 3 <= run {
            for line in &mut lines[at..at + run] {
                let end = item(line).unwrap_or(0);
                line.replace_range(..end, "• ");
            }
        }
        at += run;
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

/// A text of the Pepper sites with emoji for their smileys, and without the
/// "[Image]" that stands for a copied picture.
pub fn smileys(text: &str) -> Option<String> {
    const PICTURE: &str = "[Image]";
    let plain = text.contains(PICTURE).then(|| text.replace(PICTURE, ""));
    emoji(plain.as_deref().unwrap_or(text)).or(plain)
}

/// The text of a post at Hacker News. There is no button for a list, so its
/// authors type one, a line for each item, and "> " in front of a quote. The
/// site shows all lines of a paragraph as one, and so did a post.
pub fn at_hacker_news(html: &str) -> String {
    let said = |html: &str| -> String {
        // (Its paragraphs have no end tag.)
        let paragraphs = html.split("<p>").map(|paragraph| {
            let quote = paragraph.trim_start().strip_prefix("&gt;");
            let lines = quote.unwrap_or(paragraph).trim_end().split('\n');
            let lines: Vec<&str> = lines
                .map(|line| match quote {
                    Some(_) => line.trim_start_matches("&gt;").trim_start(),
                    None => line,
                })
                .collect();
            let lines = lines.join("<br>");
            match quote {
                Some(_) => format!("<blockquote>{lines}</blockquote>"),
                None => lines,
            }
        });
        paragraphs.collect::<Vec<_>>().join("<p>")
    };
    let mut out = String::with_capacity(html.len() + 64);
    let mut rest = html;
    // Code has its lines in any case.
    while let Some((before, code)) = rest.split_once("<pre") {
        let end = code.find("</pre>").map_or(code.len(), |end| end + 6);
        out.push_str(&said(before));
        out.push_str("<pre");
        out.push_str(&code[..end]);
        rest = &code[end..];
    }
    out.push_str(&said(rest));
    out
}

/// The feeds have the smileys as they are typed. Those that have no emoji
/// ("(nutella)", "(jayvee)") stay.
fn emoji(text: &str) -> Option<String> {
    const KNOWN: [(&str, &str); 30] = [
        ("angel", "😇"),
        ("angry", "😠"),
        ("babyflame", "🔥"),
        ("birthday", "🎂"),
        ("blush", "😊"),
        ("confused", "😕"),
        ("cool", "😎"),
        ("cry", "😢"),
        ("cryflame", "😭"),
        ("devil", "😈"),
        ("embarrassed", "😳"),
        ("excited", "🤩"),
        ("fierce", "😤"),
        ("happyflame", "🔥"),
        ("heart", "❤️"),
        ("heartflame", "❤️‍🔥"),
        ("highfive", "🙌"),
        ("lol", "😂"),
        ("love", "😍"),
        ("n", "👎"),
        ("nerd", "🤓"),
        ("party", "🥳"),
        ("poo", "💩"),
        ("popcorn", "🍿"),
        ("rainbow", "🌈"),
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
    fn typed_headings_look_like_all_others() {
        let made = |text: &str| {
            let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
            headings(&mut lines);
            let once = lines.join("\n");
            headings(&mut lines);
            assert_eq!(lines.join("\n"), once);
            once
        };
        // Counter-Strike 2, Wuthering Waves, Genshin Impact, Honkai: Star Rail.
        assert_eq!(
            made("[ MAPS ]\nInferno\n• Fixed a gap.\n[ MISC ]\n• Fixed a crash."),
            "**[ MAPS ]**\nInferno\n• Fixed a gap.\n\n**[ MISC ]**\n• Fixed a crash."
        );
        assert_eq!(
            made("Dear Traveler,\n〓Update Schedule〓\nAt six.\n▌Version Details\n【NEW】\nMore."),
            "Dear Traveler,\n\n**Update Schedule**\nAt six.\n\n**Version Details**\n\n**【NEW】**\nMore."
        );
        // What a program left: gry-wideo.pl, telepolis.pl, totylkoteoria.pl.
        assert_eq!(
            made("One.\n[REKLAMA]\nTwo.\n[SALE-7777]\n[contact-form-7]\nThree."),
            "One.\nTwo.\nThree."
        );
        let named = made("[CVE-2026-1234]\nA flaw.");
        assert_eq!(named, "**[CVE-2026-1234]**\nA flaw.");
        for text in [
            "[PC]\n[PS5]\n[Xbox]\nOut now.",
            "Text.\n[The End]",
            "[a link](https://a.example)\nText.",
            "[24]\nText.",
            "[…]\nText.",
            "[2026-12-25]\nText.",
            "[deleted]\nText.",
            "```\n[Section]\nkey=1\n[tab-1]\n```",
            "[Image of a trade company]\nText.\n[Early Era Hats]\nMore.",
            "[Early Medieval republic characters]\nText.\n[Early Era Hats]\nMore.",
            "He said so. \n[Laughter]\nAnd more.",
            "[This is a whole sentence in brackets.]\nText.",
        ] {
            assert_eq!(made(text), text);
        }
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
    fn lists_with_longer_dashes() {
        for (typed, shown) in [
            // Deadlock's notes in Polish, Monster Hunter Wilds, Meridian 59.
            (
                "Lista zmian:\n– Skrzydła Serafina: nie zapewniają już redukcji obrażeń.\n– Nawiedzony Strzał: 3 s.",
                "Lista zmian:\n• Skrzydła Serafina: nie zapewniają już redukcji obrażeń.\n• Nawiedzony Strzał: 3 s.",
            ),
            (
                "**Discontinued Items**\n– Voucher: Pack\n– Palico Voucher",
                "**Discontinued Items**\n• Voucher: Pack\n• Palico Voucher",
            ),
            (
                "Write to us:\n—[Reports](https://a.example/1)\n—[Discussions](https://a.example/2)",
                "Write to us:\n• [Reports](https://a.example/1)\n• [Discussions](https://a.example/2)",
            ),
            (
                "Text.\n– One\n– Two\n– Three",
                "Text.\n• One\n• Two\n• Three",
            ),
        ] {
            assert_eq!(after(typed), shown);
            assert_eq!(after(shown), shown);
        }
        for stays in [
            // One after the other says something, or somebody signs.
            "Tekst.\n– Znalezienie się w tym gronie to zaszczyt.\n– Traktuję to jako wyróżnienie.",
            "Rozmowa:\n– Czy to koniec?\n– Nie.\n– A co dalej?",
            "Zeznania:\n– To jest bardzo ważne – mówi Jan.\n– Zgadzam się z tym – dodaje Ewa.",
            "With love:\n– The Ghost Ship crew",
            "——————\n—",
        ] {
            assert_eq!(after(stays), stays);
        }
    }

    #[test]
    fn lists_with_other_signs() {
        for (typed, shown) in [
            // Farlight 84, Hunt: Showdown, Genshin Impact, Half-Life: Alyx.
            (
                "· Added a map.\n· Fixed two.",
                "• Added a map.\n• Fixed two.",
            ),
            ("・Dec. 30\n・Dec. 31", "• Dec. 30\n• Dec. 31"),
            ("●One\n● Two\nText.", "• One\n• Two\nText."),
            (
                "+ Apps ([A](https://a.example))\n+ Heat",
                "• Apps ([A](https://a.example))\n• Heat",
            ),
            (
                "\\* Add a setting\n\\* Fix a glitch",
                "• Add a setting\n• Fix a glitch",
            ),
            (
                "-[One](https://a.example/1)\n-[Two](https://a.example/2)",
                "• [One](https://a.example/1)\n• [Two](https://a.example/2)",
            ),
            // Copied from Word.
            ("o Rare Weapon\no 100% XP", "• Rare Weapon\n• 100% XP"),
        ] {
            assert_eq!(after(typed), shown);
            assert_eq!(after(shown), shown);
        }
        for stays in [
            // One alone, names with stars, numbers, two signs.
            "Out now\\*.\n\\* Not in all regions.",
            "\\*\\*ax67\n\\*\\*Hu2o",
            "\\*As of 2018\n\\*As of 2019",
            "-10 % on all\n-20 % on some",
            "● Event\n· One",
            "+1\n+2",
            "·\n·",
            "o Warsaw\nof Poland",
            "o czym\no tym",
        ] {
            assert_eq!(after(stays), stays);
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
            (
                "• [Image]Aspiration de 20 000 Pa",
                Some("• Aspiration de 20 000 Pa"),
            ),
            ("[Image] (y)", Some(" 👍")),
            (
                "(heartflame) Heiße Deals. (happyflame)",
                Some("❤️‍🔥 Heiße Deals. 🔥"),
            ),
            ("Den lap... (nutella) Fand ich", None),
            ("deal(y) [a](y) (prime) (yes", None),
        ] {
            assert_eq!(smileys(typed).as_deref(), shown, "{typed}");
        }
    }
}
