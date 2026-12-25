//! Some sites lose the line breaks of their texts on the way to the feed, and
//! one sentence runs into the next: "…za 5 529 PLN za osobę.Czekają na Was
//! 31°C" (Wakacyjni Piraci, 20 of 31 entries on 2026-12-25). A new line
//! begins there again (`Settings.TidyPosts`).
//!
//! One text does not tell: `http.Client` in an article on Go is a name. The
//! feed does: a fifth of its entries have such places, and after many
//! different words.
use std::collections::BTreeSet;

use serde_json::{Value, json};

use crate::js;

/// Entries with such a place, at least; and one in how many of all has one.
const ENTRIES: usize = 3;
const SHARE: usize = 5;

/// A sentence that begins right after another one.
#[derive(Debug, PartialEq)]
struct Place<'t> {
    at: usize,
    /// The last word of the sentence before.
    word: &'t str,
    /// It can hardly be anything else.
    clear: bool,
}

/// Puts the sentences of a feed's texts apart where it runs them together.
pub fn apart(items: &mut [Value]) {
    let (mut texts, mut entries, mut places) = (0, 0, 0);
    let mut words = BTreeSet::new();
    for item in items.iter() {
        let Some(text) = js::get(item, "contentText").as_str() else {
            continue;
        };
        texts += 1;
        let before = places;
        for place in found(text).into_iter().filter(|place| place.clear) {
            places += 1;
            words.insert(place.word);
        }
        entries += usize::from(places > before);
    }
    if entries < ENTRIES || entries * SHARE < texts || words.len() * 5 < places * 3 {
        return;
    }
    for item in items {
        let Some(text) = js::get(item, "contentText").as_str() else {
            continue;
        };
        let mut out = String::with_capacity(text.len() + 16);
        let mut last = 0;
        for place in found(text) {
            out.push_str(text[last..place.at].trim_end());
            out.push('\n');
            last = place.at;
        }
        if last > 0 {
            out.push_str(&text[last..]);
            item["contentText"] = json!(out);
        }
    }
}

fn ends_sentence(c: char) -> bool {
    matches!(c, '.' | '!' | '?' | '…')
}

fn is_emoji(c: char) -> bool {
    matches!(c, '\u{1f000}'..='\u{1faff}' | '\u{2600}'..='\u{27bf}' | '\u{2b00}'..='\u{2bff}'
        | '\u{fe0f}' | '\u{200d}')
}

/// Every place in `text` where a sentence begins right after another one.
fn found(text: &str) -> Vec<Place<'_>> {
    let mut found = Vec::new();
    // Nearly all texts have none: one look at the bytes says so.
    let may = |pair: &[u8]| match pair[0] {
        b'.' | b'!' | b'?' | b')' | b'"' | b'*' => {
            pair[1].is_ascii_uppercase() || pair[1] == b'[' || !pair[1].is_ascii()
        }
        // (The end of "…" or of an emoji.)
        byte => !byte.is_ascii() && pair[1].is_ascii_uppercase(),
    };
    if !text.as_bytes().windows(2).any(may) {
        return found;
    }
    let mut code = false;
    for line in text.split('\n') {
        if line.starts_with("```") {
            code = !code;
        }
        if code {
            continue;
        }
        for token in line.split(' ') {
            // An address, code, somebody's name on a site.
            if token.contains("://") && !token.contains("](") || token.contains(['`', '@', '_']) {
                continue;
            }
            // (Not in the address of a link.)
            let token = token.split_once("](").map_or(token, |(shown, _)| shown);
            let start = token.as_ptr() as usize - text.as_ptr() as usize;
            for (at, c) in token.char_indices().skip(1) {
                let begins =
                    c.is_uppercase() || c == '[' && token[at + 1..].starts_with(char::is_uppercase);
                if begins && let Some(place) = place(text, start, token, at) {
                    found.push(place);
                }
            }
        }
    }
    found
}

/// Whether a sentence begins at `at` in the `token` that is at `start`.
fn place<'t>(text: &'t str, start: usize, token: &'t str, at: usize) -> Option<Place<'t>> {
    /// A name follows these.
    const SHORT: [&str; 20] = [
        "al", "dr", "gen", "hl", "im", "inż", "jr", "ks", "mgr", "mr", "mrs", "ms", "np", "nr",
        "pl", "prof", "st", "ul", "vs", "św",
    ];
    let place = |word, clear| Place {
        at: start + at,
        word,
        clear,
    };
    let before = &token[..at];
    if before.ends_with(is_emoji) {
        let said = text[..start + at].trim_end_matches(|c| is_emoji(c) || c == ' ');
        return said.ends_with(ends_sentence).then(|| place("", false));
    }
    let said = before.trim_end_matches(['"', '”', '’', '»', ')', '*']);
    let sentence = said.trim_end_matches(ends_sentence);
    if sentence.len() == said.len() {
        return None;
    }
    let word = sentence
        .rsplit(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("");
    let letters = word.chars().count();
    let next = token[at..].trim_start_matches('[');
    let mut after = next.chars().skip(1).take_while(|c| c.is_alphanumeric());
    let digits = word.chars().filter(char::is_ascii_digit).count();
    // "J.Kowalski", "U.S.A", "v2.X", "ASP.NET"
    if letters == 1 && digits == 0
        || digits > 0 && digits < letters
        || word.is_empty() && !sentence.ends_with([')', '%', '”', '"', '»'])
        || SHORT.contains(&word.to_lowercase().as_str())
        || !after.all(char::is_lowercase)
    {
        return None;
    }
    let alone = |rest: &str| rest.trim_matches(['(', '"', '„', '“', '*']) == word;
    let rest = next.trim_start_matches(char::is_alphanumeric);
    let clear = letters >= 3
        && word.chars().all(char::is_lowercase)
        && alone(sentence)
        && rest.chars().all(|c| ",;:!?)".contains(c));
    Some(place(word, clear))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(list: &[&str]) -> Vec<String> {
        let mut items: Vec<Value> = list
            .iter()
            .map(|text| json!({ "contentText": text }))
            .collect();
        apart(&mut items);
        let text = |item: &Value| item["contentText"].as_str().unwrap_or("").to_string();
        let texts: Vec<String> = items.iter().map(text).collect();
        // A second time changes nothing.
        apart(&mut items);
        assert_eq!(texts, items.iter().map(text).collect::<Vec<_>>());
        texts
    }

    #[test]
    fn sentences_that_ran_into_each_other_are_lines_again() {
        let said = texts(&[
            "Tydzień w Kolumbii za 5 529 PLN za osobę.Czekają na Was 31°C w dzień.",
            "Kryje aż 141 pokoi w cenie.Mamy tu basen! 🌴☀️Przenieście się nad morze.",
            "Plaże jak w raju!Loty z 1999 zł.Dodatkowo hotel (3 noce).W cenie śniadania.",
            "Miejsce pod Hollywood.Cabo San Lucas to raj…[Sprawdź ofertę](https://a.example/B.C)",
            "Bez zmian. Nic tu nie ma, np.Warszawa, ul.Długa 4, J.Kowalski, v2.X, ASP.NET.",
        ]);
        assert_eq!(
            said,
            [
                "Tydzień w Kolumbii za 5 529 PLN za osobę.\nCzekają na Was 31°C w dzień.",
                "Kryje aż 141 pokoi w cenie.\nMamy tu basen! 🌴☀️\nPrzenieście się nad morze.",
                "Plaże jak w raju!\nLoty z 1999 zł.\nDodatkowo hotel (3 noce).\nW cenie śniadania.",
                "Miejsce pod Hollywood.\nCabo San Lucas to raj…\n[Sprawdź ofertę](https://a.example/B.C)",
                "Bez zmian. Nic tu nie ma, np.Warszawa, ul.Długa 4, J.Kowalski, v2.X, ASP.NET.",
            ]
        );
    }

    #[test]
    fn names_in_programs_stay_whole() {
        // An article on Go in each entry: few words, and always the same.
        let go: Vec<String> = ["Client", "Server", "Request", "Handler", "Header"]
            .iter()
            .map(|name| {
                format!("The http.{name} type has a json.Marshal and an http.{name} in it.")
            })
            .collect();
        let go: Vec<&str> = go.iter().map(String::as_str).collect();
        assert_eq!(texts(&go), go);
        // One author forgot a space.
        let once = [
            "I like it very much.But not today.",
            "Second.",
            "Third.",
            "Fourth.",
        ];
        assert_eq!(texts(&once), once);
        // Three of twenty.
        let mut rare = vec!["Text."; 17];
        rare.extend([
            "First here.And on.",
            "Second there.Then gone.",
            "Third one more.Even so.",
        ]);
        assert_eq!(texts(&rare), rare);
    }

    #[test]
    fn what_can_be_such_a_place() {
        let clear = |text| -> Vec<(String, bool)> {
            let places = found(text).into_iter();
            places
                .map(|p| (text[p.at..].chars().take(3).collect(), p.clear))
                .collect()
        };
        assert_eq!(clear("za osobę.Czekają na"), [("Cze".to_string(), true)]);
        assert_eq!(
            clear("(to jest cena!)Czekają na"),
            [("Cze".to_string(), true)]
        );
        assert_eq!(clear("Stare.Nowe"), [("Now".to_string(), false)]);
        assert_eq!(clear("wait...What is"), [("Wha".to_string(), true)]);
        for text in [
            "",
            "A.B.C",
            "see https://a.example/some.Page and mail me@some.Where",
            "the `http.Client` type",
            "```\nsome.Name here\n```",
            "[a link](https://a.example/some.Page)",
            "v2.X and v10.Final",
            "node.js and Vue.js",
            "the end.\nNew line",
            "łódź i Łódź",
        ] {
            assert_eq!(clear(text), [], "{text}");
        }
    }
}
