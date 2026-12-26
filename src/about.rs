//! What a page says about itself (`description`): with `FullText` the text of
//! an entry that has none and whose page has no article. Many links of Hacker
//! News lead to a program, a game or a map; their posts were a title only.
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

const KEYS: [&str; 3] = ["description", "og:description", "twitter:description"];
/// Fewer letters say no more than the title.
pub const LEAST: usize = 40;
const LONGEST: usize = 1_000;
/// Of these sites, whatever the page.
const SITE: [&str; 3] = [
    "enjoy the videos and music you love",
    "github is where people build software",
    "abstract page for arxiv paper",
];

type Said = HashMap<String, (String, String)>;
/// The last description of each site and the page that had it.
static LAST: LazyLock<Mutex<Said>> = LazyLock::new(Default::default);

/// The description of a page as HTML, unless the site says the same on
/// another page.
pub fn page(html: &str, address: &str) -> Option<String> {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.len() > 2_000 {
        last.clear();
    }
    description(html, address, &mut last)
}

fn description(html: &str, address: &str, last: &mut Said) -> Option<String> {
    let said = crate::og_image::metas(html, &KEYS);
    let text = said
        .iter()
        .map(|text| crate::text::strip_html(&crate::text::decode_entities(text)))
        .max_by_key(|text| text.chars().count())?;
    // GitHub: "What it is. Contribute to a/b development by creating …"
    let text = match text.split_once("Contribute to ") {
        Some((own, rest)) if rest.contains("creating an account on GitHub") => own.trim_end(),
        _ => text.as_str(),
    };
    let length = text.chars().count();
    let known = text.to_lowercase();
    if !(LEAST..=LONGEST).contains(&length) || SITE.iter().any(|said| known.starts_with(said)) {
        return None;
    }
    let site = url::Url::parse(address).ok()?.host_str()?.to_string();
    if last
        .get(&site)
        .is_some_and(|(page, said)| said == text && page != address)
    {
        return None;
    }
    last.insert(site, (address.to_string(), text.to_string()));
    let lines: Vec<_> = text.lines().map(crate::markdown::escaped).collect();
    Some(format!("<p>{}</p>", lines.join("<br>")))
}

/// Whether a description is about an entry: it has a word of the title that
/// is not the name of the site, and one that the title has not. Many sites
/// have one text for all pages ("Path of Exile is a free online-only action
/// RPG …"), or say the title again (a forum: "… - Page 1").
pub fn fits(title: &str, text: &str, link: &str) -> bool {
    let words = |text: &str| -> Vec<String> {
        let words = text.split(|c: char| !c.is_alphanumeric());
        // The beginning is enough: "discounts" and "discount".
        words
            .filter(|word| word.chars().count() >= 4)
            .map(|word| word.to_lowercase().chars().take(5).collect())
            .collect()
    };
    let site: String = url::Url::parse(link)
        .ok()
        .and_then(|url| url.host_str().map(str::to_lowercase))
        .unwrap_or_default()
        .split(['.', '-'])
        .collect();
    let (title, said) = (words(title), words(text));
    let own = |word: &String| !site.contains(word.as_str());
    title.iter().any(|word| own(word) && said.contains(word))
        && said
            .iter()
            .any(|word| own(word) && word != "page" && !title.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pages without an article, 25.12.2026.
    #[test]
    fn only_what_is_about_the_entry() {
        let play = "Slide rows and columns, line up colors and clear the board. Cubicles, a puzzle game by Karim Maassen.";
        let poe = "Path of Exile is a free online-only action RPG under development by Grinding Gear Games in New Zealand.";
        let ships = "Get 50% off bundles with 360 days of Premium Account and massive Credits discounts on upgrades.";
        let job = "The job market in software infrastructure, 2026";
        for (title, text, link, fit) in [
            (
                "Show HN: Cubicles",
                play,
                "https://karimmaassen.com/cubicles/",
                true,
            ),
            (
                "Holiday Discount",
                ships,
                "https://worldofwarships.eu/en/news/1",
                true,
            ),
            (
                "Path of Exile: 3.29.1 Patch Notes",
                poe,
                "https://www.pathofexile.com/forum/1",
                false,
            ),
            (
                "Flamingo - nowy przenośny model",
                poe,
                "https://a.example/1",
                false,
            ),
            (job, job, "http://notes.eatonphil.com/1.html", false),
            (
                "In-browser STM32 bare metal Arduino-like IDE",
                "In-browser STM32 bare metal IDE - Page 1",
                "https://www.eevblog.com/forum/microcontrollers/1/",
                false,
            ),
        ] {
            assert_eq!(fits(title, text, link), fit, "{title}");
        }
    }

    #[test]
    fn what_a_page_says_about_itself() {
        let mut last = Said::new();
        let mut read = |head: &str, page: &str| {
            let html = format!("<html><head>{head}</head><body><canvas></canvas></body></html>");
            description(&html, page, &mut last)
        };
        // mackgrenfell.com, 25.12.2026.
        let wall = "<meta name=\"description\" content=\"Walk along 5.3 km of the Berlin Wall as it was in June 1984. I rebuilt it in 3D &amp; more.\">";
        let page = "https://mackgrenfell.com/berlin-wall";
        let text = "<p>Walk along 5.3 km of the Berlin Wall as it was in June 1984. I rebuilt it in 3D &amp; more.</p>";
        assert_eq!(read(wall, page).unwrap(), text);
        // Asked again, and the same on another page: the site's.
        assert_eq!(read(wall, page).unwrap(), text);
        assert_eq!(read(wall, "https://mackgrenfell.com/about"), None);
        // The longer of two, and GitHub's own sentence.
        let repo = "<meta name=\"description\" content=\"Benchmarks of the functions of libc for strings - a/b\"><meta property=\"og:description\" content=\"Benchmarks of the functions of libc for strings and memory. Contribute to a/b development by creating an account on GitHub.\">";
        assert_eq!(
            read(repo, "https://github.com/a/b").unwrap(),
            "<p>Benchmarks of the functions of libc for strings and memory.</p>"
        );
        for head in [
            "<meta name=\"description\" content=\"Welcome to your gateway to the world\">",
            "<meta name=\"description\" content=\"Enjoy the videos and music you love, upload original content, and share it all.\">",
            "<title>Nothing</title>",
        ] {
            assert_eq!(read(head, "https://c.example/1"), None, "{head}");
        }
    }
}
