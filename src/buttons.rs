//! Lines of a text that are only the buttons and tools of its page
//! (`Settings.TidyPosts`): "[Subscribe now](…)" and "[Share](…)" of a
//! newsletter at Substack, "[History](…) ⋅ [Edit](…) ⋅ [JSON (OSV)](…)" above
//! every advisory of RustSec, the same notice in other languages
//! ("[한국어](…) · [日本語](…) · [Deutsch](…)", Throne and Liberty).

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

/// Leaves such lines out. A text that has nothing else keeps them.
pub fn leave_out(lines: &mut Vec<String>) {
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
    if !line.starts_with('[') || !line.ends_with(')') {
        return false;
    }
    let mut labels = Vec::new();
    let mut rest = line;
    while let Some(link) = rest.strip_prefix('[') {
        let Some((label, address)) = link.split_once("](") else {
            return false;
        };
        let Some((address, after)) = address.split_once(')') else {
            return false;
        };
        if label.contains(']') || !address.starts_with("http") {
            return false;
        }
        labels.push(label.trim().to_lowercase());
        rest = after.trim_start_matches([' ', '·', '⋅', '•', '|', '/', '\\', ',']);
    }
    let known = |names: &[&str], label: &String| names.contains(&label.as_str());
    let all = |known: &dyn Fn(&String) -> bool| labels.iter().all(known);
    rest.is_empty()
        && match labels.len() {
            1 => known(&BUTTONS, &labels[0]),
            _ => {
                all(&|label| known(&BUTTONS, label) || known(&TOOLS, label))
                    || all(&|label| known(&LANGUAGES, label))
            }
        }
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
