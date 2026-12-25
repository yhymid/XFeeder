//! Feeds that give the beginning of each article and "[…]": WordPress sends
//! 55 words when its owner chose "Excerpt". With `FullText` the article of
//! such an entry is read as well, and what the feed gave tells where it begins
//! on its page.
use scraper::{ElementRef, Html, Node};
use serde_json::Value;

use crate::js;

/// Longer texts end so because XFeeder cut them, or by their author's choice.
const LONGEST: usize = 1_000;
/// As many letters in a row are the same place in both texts.
const RUN: usize = 40;
/// Letters of a heading over a whole article.
const LABEL: usize = 20;
/// More than this above the beginning is not a label, a notice or a summary.
const ABOVE: usize = 600;

/// The text of an entry when the feed itself cut it off.
pub fn of(entry: &Value) -> Option<&str> {
    let text = js::get(entry, "contentText").as_str()?.trim();
    let end = text.trim_end_matches(|c: char| c.is_whitespace() || "*_)]".contains(c));
    let cut = end.ends_with('…') || end.ends_with("...");
    (cut && text.chars().count() < LONGEST).then_some(text)
}

/// The article from where its excerpt begins. A first paragraph that the page
/// has elsewhere (in its header) comes from the excerpt. `None`: the page has
/// no more than the excerpt, or something else (a wall, another article).
pub fn continued(excerpt: &str, article: &str) -> Option<String> {
    let (given, found) = (letters(excerpt), letters(article));
    if given.len() < RUN || found.len() <= given.len() {
        return None;
    }
    if let Some(at) = place(&given[..RUN], &found) {
        // Only what stands above it in lines of its own.
        let line = article[..found[at].1].rfind('\n').map_or(0, |at| at + 1);
        let above = at > 0 && at <= ABOVE && at * 2 < found.len() && found[at - 1].1 < line;
        return Some(article[if above { line } else { 0 }..].to_string());
    }
    if let Some(at) = place(&found[..RUN], &given) {
        return Some(format!("{}\n{article}", lead(&excerpt[..given[at].1])));
    }
    // Written once more for the feed, or with words that the page leaves out.
    let mut runs = given.windows(RUN).step_by(RUN / 8);
    let same = runs.any(|run| place(run, &found).is_some());
    same.then(|| article.to_string())
}

/// The article under the summary that its site wrote for lists, unless it says
/// that itself: at its beginning, further down (The Record), or in other words
/// of the same sentences.
pub fn under(summary: &str, article: String) -> String {
    let (given, found) = (letters(summary), letters(&article));
    if given.len() >= RUN && found.len() >= RUN {
        if let Some(at) = place(&given[..RUN], &found) {
            // "Introduction" above it says nothing.
            let line = article[..found[at].1].rfind('\n').map_or(0, |end| end + 1);
            let label = (1..=LABEL).contains(&at) && found[at - 1].1 < line;
            return match label {
                true => article[line..].to_string(),
                false => article,
            };
        }
        // The page has its first paragraph elsewhere.
        if let Some(at) = place(&found[..RUN], &given) {
            return format!("{}\n{article}", lead(&summary[..given[at].1]));
        }
        let mut runs = given.windows(RUN).step_by(RUN / 8);
        if runs.any(|run| place(run, &found).is_some()) {
            return article;
        }
    }
    format!("{summary}\n{article}")
}

/// The paragraph of the page with which the excerpt begins, when the text that
/// was found there (`found`) lacks it: it stands in a `<span>` of the page's
/// header (chip.pl, focus.pl) or in no element of its own (osworld.pl).
pub fn first_paragraph(page: &Html, excerpt: &str, found: &str) -> Option<String> {
    const NO_TEXT: [&str; 6] = ["head", "script", "style", "noscript", "template", "a"];
    let given = letters(excerpt);
    let run = given.get(..RUN)?;
    if place(run, &letters(found)).is_some() {
        return None;
    }
    // The nodes where it may begin, and how much of it has followed.
    let mut open = Vec::new();
    let begin = page.tree.root().descendants().find_map(|node| {
        let Node::Text(text) = node.value() else {
            return None;
        };
        let first = text.chars().find(|c| c.is_alphanumeric())?;
        if first.to_lowercase().eq([run[0].0]) {
            open.push((node, 0));
        } else if open.is_empty() {
            return None;
        }
        let text = letters(text);
        open.retain_mut(|(_, at)| {
            let next = &run[*at..run.len().min(*at + text.len())];
            *at += next.len();
            next.iter().zip(&text).all(|(a, b)| a.0 == b.0)
        });
        let (node, _) = open.iter().find(|(_, at)| *at == RUN)?;
        let mut around = node.ancestors().filter_map(ElementRef::wrap);
        let shown = !around.any(|e| NO_TEXT.contains(&e.value().name()));
        let node = shown.then_some(*node);
        open.retain(|(_, at)| *at < RUN);
        node
    })?;
    let inline = |node: &Node| {
        let tag = node.as_element();
        tag.is_some_and(|tag| crate::full_text::INLINE.contains(&tag.name()))
    };
    let mut first = begin;
    while let Some(around) = first.parent().filter(|around| inline(around.value())) {
        first = around;
    }
    let mut html = String::new();
    let mut breaks = 0;
    for node in std::iter::once(first).chain(first.next_siblings()) {
        match node.value() {
            Node::Text(text) => {
                breaks = if text.trim().is_empty() { breaks } else { 0 };
                html += &crate::markdown::escaped(text);
            }
            value if inline(value) => {
                let element = ElementRef::wrap(node)?;
                let line = element.value().name() == "br";
                breaks = if line { breaks + 1 } else { 0 };
                if breaks == 2 {
                    break;
                }
                html += &element.html();
            }
            Node::Comment(_) => {}
            _ => break,
        }
    }
    let text = html.trim().trim_end_matches("<br>").trim_end();
    // Else it began with a heading, and the article may well have that.
    let whole = letters(&crate::text::strip_html(text)).len() >= RUN;
    whole.then(|| format!("<p>{text}</p>"))
}

/// Without what belongs to the words after it: `**`, `[`, an opening quote.
fn lead(text: &str) -> &str {
    let mut text = text.trim_end();
    while let Some(last) = text.chars().next_back() {
        let before = &text[..text.len() - last.len_utf8()];
        let opens = match last {
            '"' | '\'' | '*' | '_' => before.ends_with(char::is_whitespace),
            _ => "([{„“«‘•>#\\".contains(last),
        };
        if !opens {
            break;
        }
        text = before.trim_end();
    }
    text
}

/// The letters and digits of a post's text with their places: without spaces,
/// marks and the addresses of links.
fn letters(text: &str) -> Vec<(char, usize)> {
    let mut letters = Vec::with_capacity(text.len());
    let mut address = false;
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        address = match c {
            '(' if before == ']' => true,
            ')' => false,
            _ => address,
        };
        before = c;
        if !address && c.is_alphanumeric() {
            letters.extend(c.to_lowercase().map(|c| (c, at)));
        }
    }
    letters
}

fn place(run: &[(char, usize)], letters: &[(char, usize)]) -> Option<usize> {
    letters
        .windows(run.len())
        .position(|window| window.iter().zip(run).all(|(a, b)| a.0 == b.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_article_goes_under_its_summary() {
        let first = "Wcześniej mogliśmy to tylko podejrzewać, twardych dowodów na to nie było.";
        let second = "Odkrył je Polak, Aleksander Wolszczan, przy pracy z radioteleskopem.";
        let article = format!("{first}\n{second}");
        // Words of its own.
        let summary = "To, że istnieją planety poza Układem Słonecznym, jest dziś oczywiste.";
        assert_eq!(
            under(summary, article.clone()),
            format!("{summary}\n{article}")
        );
        // The article has them: at its beginning, further down, a part of them.
        for summary in [first, second, &format!("Nowe: {second}")] {
            assert_eq!(under(summary, article.clone()), article);
        }
        let labelled = format!("**Introduction**\n{article}");
        assert_eq!(under(first, labelled), article);
        // Its first sentence is in the header of the page.
        let summary = format!("Dziś to wiemy. {first} Odkrył");
        assert_eq!(
            under(&summary, article.clone()),
            format!("Dziś to wiemy.\n{article}")
        );
    }

    #[test]
    fn what_the_feed_cut_off() {
        let long = "Słowo ".repeat(60);
        for (text, cut) in [
            (format!("{long}i tak dalej…"), true),
            (format!("{long}and so on [...]"), true),
            (format!("{long}**and so on…**\n"), true),
            ("Krótko…".to_string(), true),
            (long.clone(), false),
            // Cut by XFeeder.
            (format!("{}…", long.repeat(4)), false),
        ] {
            assert_eq!(of(&json!({ "contentText": text })).is_some(), cut, "{text}");
        }
        assert_eq!(of(&json!({ "contentSnippet": "Only this…" })), None);
    }

    /// Pages of 24.12.2026, shortened.
    #[test]
    fn where_the_article_begins() {
        // chip.pl and focus.pl have the first paragraph in the page's header.
        let excerpt = "Niedawno tamtejszy koncern Sinopec znalazł się na tropie rozległych złóż, a teraz jego przedstawiciele poinformowali o ustaleniach. „Nowe zasoby znajdują się na polu naftowym” Fuxing w południowo-zachodnich Chinach. …";
        let article = "„Nowe zasoby znajdują się na polu naftowym” Fuxing w południowo-zachodnich Chinach. Według wspomnianego koncernu zasoby geologiczne ropy naftowej opiewają tam na około 290 milionów ton.\n\n**Co dalej**\nMówimy o terenach Kotliny Syczuańskiej, która od dawna kojarzy się z wydobyciem gazu ziemnego.";
        assert_eq!(
            continued(excerpt, article).unwrap(),
            format!(
                "Niedawno tamtejszy koncern Sinopec znalazł się na tropie rozległych złóż, a teraz jego przedstawiciele poinformowali o ustaleniach.\n{article}"
            )
        );
        // devstyle.pl: a label above the text; its links are of no matter.
        let excerpt = "Bardzo lubię być niezależny. Również od providerów LLM-ów, bo a to jeden ma awarię, a to u drugiego kończą mi się tokeny…";
        let text = "Bardzo [lubię być](https://devstyle.pl/a) niezależny. Również od providerów LLM-ów, bo a to jeden ma awarię, a to u drugiego kończą mi się tokeny, a to u trzeciego pojawia się model, z którego chciałbym skorzystać.\nTylko czy za każdym razem muszę od nowa konfigurować sobie całe środowisko pracy?";
        assert_eq!(
            continued(excerpt, &format!("**Tagi:**\n{text}")).unwrap(),
            text
        );
        // As it is on the page.
        assert_eq!(continued(excerpt, text).unwrap(), text);
        // In the middle of a line, or a long way down: all of it.
        for above in [
            "WARSZAWA. ".to_string(),
            format!("{}\n", "Wstęp redakcji. ".repeat(60)),
        ] {
            let page = format!("{above}{text}");
            assert_eq!(continued(excerpt, &page).unwrap(), page);
        }
    }

    /// The first paragraph is not where the others are.
    #[test]
    fn the_paragraph_that_is_missing() {
        let excerpt = "Smartfon ma wszystko, czego nam na co dzień potrzeba. Jest to jego największa wada, bo wystarczy spojrzeć na ekran, by złapać się na jakieś…";
        let first = "Smartfon ma <em>wszystko</em>, czego nam na co dzień potrzeba. Jest to jego największa wada, bo wystarczy spojrzeć na ekran, by złapać się na jakieś powiadomienie &amp; dźwięk.";
        let rest = format!(
            "<p>Projekt koncepcyjny próbuje uderzyć w problem u samego źródła. {}</p><p>Koniec.</p>",
            "Skoro to smartfon odpowiada za rozproszenie, trzeba nas od niego odciąć. ".repeat(6)
        );
        let read = |body: &str| {
            let html = format!(
                "<html><head><title>Pierścień</title><meta name=\"description\" content=\"Smartfon ma wszystko, czego nam na co dzień potrzeba.\"></head><body><script>var a = \"Smartfon ma wszystko, czego nam na co dzień potrzeba. Jest to\";</script>{body}</body></html>"
            );
            let page = "https://a.example/1";
            crate::full_text::article(&html, page, &mut Vec::new(), Some(excerpt)).unwrap()
        };
        let whole = format!("<p>{first}</p>{rest}");
        // chip.pl: in the header. osworld.pl: in no paragraph. Two line breaks
        // end it as well.
        for body in [
            format!(
                "<header><div><h1>Pierścień</h1><span>12.12.2026</span><span class=\"block\"><span>{first}</span></span></div></header><article>{rest}</article>"
            ),
            format!("<article>{first}{rest}</article>"),
            format!("<div>{first}<br><br>Reklama</div><article>{rest}</article>"),
            // Where it is with the others, nothing changes.
            format!("<article><p>{first}</p>{rest}</article>"),
        ] {
            let article = read(&body).replace("<span>", "").replace("</span>", "");
            let article = article.replace("<span class=\"block\">", "");
            assert_eq!(article, whole, "{body}");
        }
        // A link to it is not the paragraph, nor is a heading above it.
        let heading = "<h2>Smartfon ma wszystko</h2>";
        let others = first.split_once("</em>, ").unwrap().1;
        let headed = format!("<article>{heading}<ul><li>{others}</li></ul>{rest}</article>");
        assert!(read(&headed).starts_with(&format!("{heading}<ul><li>czego")));
        let link = format!("<a href=\"/2\"><span>{first}</span></a><article>{rest}</article>");
        assert_eq!(read(&link), rest);
    }

    #[test]
    fn a_page_without_the_article() {
        let excerpt = "The company behind the most popular tool of its kind has said that it will stop the free plan in January, which came as a surprise…";
        let wall = "Subscribe to read this story in full and to get all others of this month, too. You can end the subscription at any time. We ask for this because good work costs money and we want to go on. ".repeat(2);
        assert_eq!(continued(excerpt, &wall), None);
        // No more than the excerpt.
        assert_eq!(continued(excerpt, &excerpt[..120]), None);
        assert_eq!(continued("Too short…", &wall), None);
        // Another first sentence for the feed.
        let article = "**Free plan ends**\nThe company behind it has said that it will stop the free plan in January, which came as a surprise to all who use it at work or at home, and to those who had just begun with it.";
        assert_eq!(continued(excerpt, article).unwrap(), article);
    }
}
