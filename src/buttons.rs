//! Lines of a text that are only the buttons and tools of its page
//! (`Settings.TidyPosts`): "[Subscribe now](…)" and "[Share](…)" of a
//! newsletter at Substack, "[History](…) ⋅ [Edit](…) ⋅ [JSON (OSV)](…)" above
//! every advisory of RustSec, the same notice in other languages
//! ("[한국어](…) · [日本語](…) · [Deutsch](…)", Throne and Liberty), the name of
//! a picture that Wikipedia has there ("[Gerald Ford](…/wiki/File:…)"), and
//! the way to another article between two paragraphs ("Przeczytaj także:
//! [Jak wyczyścić historię na YouTube?](…)", android.com.pl).

const BUTTONS: [&str; 11] = [
    "subscribe",
    "subscribe now",
    "share",
    "share this post",
    "leave a comment",
    "upgrade to paid",
    "refer a friend",
    "give a gift subscription",
    "subskrybuj",
    "udostępnij",
    "zostaw komentarz",
];

/// Tools of a page: next to each other. (One alone can be the text of a list:
/// "[History](…)".)
const TOOLS: [&str; 11] = [
    "history",
    "edit",
    "edit this page",
    "edit on github",
    "view source",
    "report an issue",
    "raw",
    "json",
    "json (osv)",
    "permalink",
    "print",
];

const LANGUAGES: [&str; 30] = [
    "english",
    "deutsch",
    "français",
    "español",
    "italiano",
    "polski",
    "português",
    "русский",
    "українська",
    "türkçe",
    "tiếng việt",
    "bahasa indonesia",
    "ไทย",
    "日本語",
    "한국어",
    "中文",
    "简体中文",
    "繁體中文",
    "繁体中文",
    "čeština",
    "magyar",
    "nederlands",
    "svenska",
    "norsk",
    "suomi",
    "dansk",
    "română",
    "ελληνικά",
    "العربية",
    "português (brasil)",
];

/// In front of the link to another article. (Not "see also", under which a
/// change log names its documentation.)
const READ_ALSO: [&str; 14] = [
    "czytaj też",
    "czytaj także",
    "czytaj również",
    "przeczytaj też",
    "przeczytaj także",
    "przeczytaj również",
    "zobacz też",
    "zobacz także",
    "zobacz również",
    "read also",
    "also read",
    "lesen sie auch",
    "lies auch",
    "à lire aussi",
];

/// The page of a picture in a wiki, and the picture itself.
const PICTURES: [&str; 3] = ["/wiki/File:", "/wiki/Plik:", "//upload.wikimedia.org/"];

/// In front of links at the end of a text ("Related Roundup: [CarPlay](…)",
/// "Tag: [CarPlay Ultra](…)", MacRumors).
const AT_THE_END: [&str; 9] = [
    "tag",
    "tags",
    "tagi",
    "filed under",
    "related roundup",
    "related roundups",
    "related forum",
    "related forums",
    "buyer's guide",
];

/// A line at the end of a text that leads to the site's own lists and forum,
/// or only says where the text is from.
fn leads_out(line: &str) -> bool {
    let links = |text: &str| only_links(text.trim()).is_some();
    let named = line.split_once(':').is_some_and(|(name, rest)| {
        let name = name.trim().trim_matches('*').to_lowercase();
        let name = name.replace('’', "'");
        AT_THE_END.contains(&name.as_str()) && links(rest.trim_start_matches('*'))
    });
    named
        || line.starts_with("[Discuss this article](")
        || line.starts_with("This article, ") && line.contains(" first appeared on [")
}

/// Leaves such lines out. A text that has nothing else keeps them.
pub fn leave_out(lines: &mut Vec<String>) {
    let out = lines.iter().rev().take_while(|line| leads_out(line));
    let out = out.count();
    if out > 0 && out < lines.len() {
        lines.truncate(lines.len() - out);
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
    }
    let some = lines.iter().any(|line| is_buttons(line));
    if some
        && lines
            .iter()
            .any(|line| !line.is_empty() && !is_buttons(line))
    {
        lines.retain(|line| !is_buttons(line));
        while lines.first().is_some_and(String::is_empty) {
            lines.remove(0);
        }
        lines.dedup_by(|b, a| a.is_empty() && b.is_empty());
    }
}

fn is_buttons(line: &str) -> bool {
    if !line.trim_end_matches('*').ends_with(')') {
        return false;
    }
    if !line.starts_with('[') {
        return read_also(line).is_some_and(|links| only_links(links).is_some());
    }
    let Some(links) = only_links(line) else {
        return false;
    };
    let labels: Vec<String> = links
        .iter()
        .map(|(label, _)| label.trim().to_lowercase())
        .collect();
    let pictures = links
        .iter()
        .all(|(_, address)| PICTURES.iter().any(|picture| address.contains(picture)));
    // "Check out 9to5Mac on YouTube for more Apple news:", with its button.
    let subscribes = links
        .iter()
        .all(|(_, address)| address.contains("sub_confirmation=1"));
    let known = |names: &[&str], label: &String| names.contains(&label.as_str());
    let all = |known: &dyn Fn(&String) -> bool| labels.iter().all(known);
    match labels.len() {
        _ if pictures || subscribes => true,
        1 => known(&BUTTONS, &labels[0]),
        _ => {
            all(&|label| known(&BUTTONS, label) || known(&TOOLS, label))
                || all(&|label| known(&LANGUAGES, label))
        }
    }
}

/// The texts and addresses of a line of links and nothing else.
fn only_links(line: &str) -> Option<Vec<(&str, &str)>> {
    let mut links = Vec::new();
    let mut rest = line;
    while let Some(link) = rest.strip_prefix('[') {
        let (label, address) = link.split_once("](")?;
        let (address, after) = address.split_once(')')?;
        if label.contains(']') || !address.starts_with("http") {
            return None;
        }
        links.push((label, address));
        rest = after.trim_start_matches([' ', '·', '⋅', '•', '|', '/', '\\', ',']);
    }
    (rest.is_empty() && !links.is_empty()).then_some(links)
}

/// What stands after "Przeczytaj także:".
fn read_also(line: &str) -> Option<&str> {
    let line = line.trim_start_matches(['•', ' ', '*']);
    let words = READ_ALSO.iter().find(|words| {
        let start = line.get(..words.len());
        start.is_some_and(|start| start.to_lowercase() == **words)
    })?;
    let rest = line[words.len()..].trim_start_matches([':', '*', ' ', '–', '-', '»', '→']);
    Some(rest.trim_end_matches('*'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn left(text: &str) -> String {
        let mut lines: Vec<String> = text.split('\n').map(String::from).collect();
        leave_out(&mut lines);
        lines.join("\n")
    }

    #[test]
    fn the_end_of_macrumors() {
        let of = |page: &str| format!("https://www.macrumors.com/{page}/");
        let end = format!(
            "Related Roundup: [CarPlay]({})\nTag: [CarPlay Ultra]({})\nRelated Forum: [HomePod]({})\n\
             This article, \"[CarPlay Ultra's Rollout Stalled]({})\" first appeared on [MacRumors.com]({})\n\
             [Discuss this article]({}) in our forums",
            of("roundup/carplay"),
            of("guide/ultra"),
            of("forums/1"),
            of("2027/01/01/x"),
            of(""),
            of("threads/1")
        );
        assert_eq!(left(&format!("One.\nTwo.\n\n{end}")), "One.\nTwo.");
        // In the middle of a text, and alone.
        let middle = format!("Tag: [CarPlay Ultra]({})\nMore.", of("guide/ultra"));
        assert_eq!(left(&middle), middle);
        let alone = format!("Tag: [CarPlay Ultra]({})", of("guide/ultra"));
        assert_eq!(left(&alone), alone);
    }

    #[test]
    fn the_way_to_another_article_goes() {
        let other = "[Jak wyczyścić historię na YouTube? Wystarczą trzy kliknięcia](https://android.com.pl/porady/1)";
        for line in [
            format!("Przeczytaj także: {other}"),
            format!("• Czytaj także: {other}"),
            format!("**Zobacz też:** {other} · {other}"),
            format!("**CZYTAJ TEŻ: {other}**"),
        ] {
            assert_eq!(left(&format!("One.\n{line}\nTwo.")), "One.\nTwo.", "{line}");
            assert_eq!(left(&line), line, "all there is");
        }
        for stays in [
            format!("Zobacz też {other}, bo warto."),
            format!("See also: {other}"),
            "Przeczytaj także o tym.".to_string(),
        ] {
            let text = format!("One.\n{stays}\nTwo.");
            assert_eq!(left(&text), text);
        }
    }

    #[test]
    fn names_of_pictures_that_are_not_there_go() {
        let ford = "[Gerald Ford](https://commons.wikimedia.org/wiki/File:Gerald_Ford.jpg)";
        let film = "[Film](https://upload.wikimedia.org/wikipedia/commons/d/d7/The_Castle.webm)";
        let year = "• [1606](https://pl.wikipedia.org/wiki/1606) – premiera tragedii";
        let text = format!("Rocznice:\n{film}\n{ford}\n{year}");
        assert_eq!(left(&text), format!("Rocznice:\n{year}"));
        // Nothing else, or a part of a sentence.
        assert_eq!(left(ford), ford);
        let said = format!("{ford} was president.\nText.");
        assert_eq!(left(&said), said);
    }

    #[test]
    fn buttons_and_tools_of_a_page_go() {
        assert_eq!(
            left(
                "[History](https://a.example/h) ⋅ [Edit](https://a.example/e) ⋅ [JSON (OSV)](https://a.example/j)\n**Reported:** December 21"
            ),
            "**Reported:** December 21"
        );
        assert_eq!(
            left(
                "Text one.\n\n[Subscribe now](https://a.example/subscribe?)\n\nText two.\n[Share](https://a.example/p/one?action=share)"
            ),
            "Text one.\n\nText two."
        );
        assert_eq!(
            left(
                "Text.\n[Check out 9to5Mac on YouTube for more Apple news:](https://www.youtube.com/c/9to5mac?sub_confirmation=1)"
            ),
            "Text."
        );
        assert_eq!(
            left(
                "[한국어](https://a.example/ko) · [日本語](https://a.example/ja) · [Deutsch](https://a.example/de)\nHello!"
            ),
            "Hello!"
        );
    }

    #[test]
    fn other_links_stay() {
        for text in [
            // One tool or one language alone, a list, other words.
            "[History](https://a.example/h)\nText.",
            "[Deutsch](https://a.example/de)\nText.",
            "• [Share](https://a.example/s)\nText.",
            "[EU](https://a.example/eu) [NA](https://a.example/na)\nText.",
            "[History](https://a.example/h) · [Physics](https://a.example/p)\nText.",
            "[Share](https://a.example/s) your maps with us\nText.",
            "[Share your maps](https://a.example/s)\nText.",
            // Nothing else.
            "[Subscribe now](https://a.example/subscribe)",
            "[Share",
            "[Share](x)\nText.",
        ] {
            assert_eq!(left(text), text);
        }
    }
}
