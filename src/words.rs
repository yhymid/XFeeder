//! The fixed words of posts in Polish (`Settings.Language`: `"pl"`, else
//! English): "Open", "until", "Free now", "12 new posts". What comes from a
//! feed stays as it is, and so do the categories: `Filters` and `Ping` go by
//! them. Builds and changelists keep the words of SteamDB. Steam is asked in
//! this language, too ([`steam`]): its store knows "Wiedźmin 4".
//!
//! `Settings.SteamLanguage` (`"polish"`, `"german"`, …) is for all that comes
//! from Steam, also the news of games by their feeds' addresses
//! ([`steam_news`]).
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use serde_json::Value;

use crate::js::{self, get};

static POLISH: AtomicBool = AtomicBool::new(false);

/// Steam's languages, each at its number (`ELanguage`).
pub const STEAM: [&str; 29] = [
    "english",
    "german",
    "french",
    "italian",
    "koreana",
    "spanish",
    "schinese",
    "tchinese",
    "russian",
    "thai",
    "japanese",
    "portuguese",
    "polish",
    "danish",
    "dutch",
    "finnish",
    "norwegian",
    "swedish",
    "hungarian",
    "czech",
    "romanian",
    "turkish",
    "brazilian",
    "bulgarian",
    "greek",
    "arabic",
    "ukrainian",
    "latam",
    "vietnamese",
];
const NOT_SET: usize = STEAM.len();
/// The number of `Settings.SteamLanguage`.
static OF_STEAM: AtomicUsize = AtomicUsize::new(NOT_SET);

/// Steam's number of a language, as the addresses of pictures have it.
pub fn steam_number(name: &str) -> Option<usize> {
    STEAM.iter().position(|known| *known == name)
}

#[cfg(test)]
thread_local! {
    /// A test in Polish has it for itself: the others run beside it.
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The same for `Settings.SteamLanguage`.
    pub static STEAM_HERE: std::cell::Cell<usize> = const { std::cell::Cell::new(NOT_SET) };
}

pub fn set_language(root: &Value) {
    let setting = |key: &str| js::trimmed_str(get(get(root, "Settings"), key));
    POLISH.store(setting("Language") == Some("pl"), Ordering::Relaxed);
    let steam = setting("SteamLanguage").and_then(steam_number);
    OF_STEAM.store(steam.unwrap_or(NOT_SET), Ordering::Relaxed);
}

/// The number of `Settings.SteamLanguage`.
fn of_steam() -> Option<usize> {
    #[cfg(test)]
    if STEAM_HERE.get() != NOT_SET {
        return Some(STEAM_HERE.get());
    }
    Some(OF_STEAM.load(Ordering::Relaxed)).filter(|number| *number != NOT_SET)
}

fn polish() -> bool {
    #[cfg(test)]
    if HERE.get() {
        return true;
    }
    POLISH.load(Ordering::Relaxed)
}

/// One of the two, by the language of the posts.
pub fn pick<'a>(english: &'a str, polish: &'a str) -> &'a str {
    if self::polish() { polish } else { english }
}

/// What an offer is (`offer.status`), as posts say it.
pub fn status(english: &str) -> Cow<'_, str> {
    if !polish() {
        return english.into();
    }
    if let Some(percent) = english.strip_prefix("Sale ") {
        return format!("Promocja {percent}").into();
    }
    match english {
        "Free now" => "Za darmo",
        "Free weekend" => "Darmowy weekend",
        "Upcoming" => "Już niedługo",
        "Coming soon" => "Zapowiedź",
        "Release date" => "Data premiery",
        "New release date" => "Nowa data premiery",
        "Out now" => "Już dostępne",
        "Early Access" => "Wczesny dostęp",
        "Out of Early Access" => "Koniec wczesnego dostępu",
        "On sale now" => "Trwa promocja",
        "Daily deal" => "Okazja dnia",
        "Midweek deal" => "Okazja w środku tygodnia",
        "Weekend deal" => "Okazja weekendowa",
        "Now available" => "Już dostępne",
        "Play now" => "Można już grać",
        "Pre-purchase now" => "Przedsprzedaż",
        "Pre-load now" => "Można już pobierać",
        "Just updated" => "Nowa aktualizacja",
        "New game" => "Nowa gra",
        "New DLC" => "Nowe DLC",
        "Steam news" => "Wieści ze Steama",
        "Gifts" => "Prezenty",
        "Free" => "Za darmo",
        "Verified" => "zweryfikowana",
        "Playable" => "grywalna",
        "Unsupported" => "nieobsługiwana",
        other => other,
    }
    .into()
}

/// Steam's name for the language of an address that does not say `l=…`:
/// `Settings.SteamLanguage`, or that of the posts.
pub fn steam() -> &'static str {
    match of_steam() {
        Some(number) => STEAM[number],
        None if polish() => "polish",
        None => "english",
    }
}

/// What to ask for the news of a game or a group on Steam with
/// `Settings.SteamLanguage`: studios translate them (49 of 203 games had some
/// in Polish), and what they do not translate comes in English. The entries
/// are the same ones, with the same links and dates, so the source keeps its
/// address and its history. Not Steam's news of all games: those are others in
/// each language.
pub fn steam_news(address: &str) -> Option<String> {
    let number = of_steam().filter(|number| *number > 0)?;
    let mut url = url::Url::parse(address).ok()?;
    if url.host_str() != Some("store.steampowered.com") {
        return None;
    }
    let asked = |url: &url::Url, name: &str| {
        let mut pairs = url.query_pairs();
        pairs
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.into_owned())
    };
    let feed = ["/feeds/news/app/", "/feeds/news/group/"];
    if feed.iter().any(|path| url.path().starts_with(path)) {
        if asked(&url, "l").is_some() {
            return None;
        }
        url.query_pairs_mut().append_pair("l", STEAM[number]);
        return Some(url.to_string());
    }
    // Its list of events has the languages by their numbers; ours has 0.
    if !crate::steam_events::is_api(address)
        || asked(&url, "lang_list").is_some_and(|list| list != "0")
    {
        return None;
    }
    let others: Vec<(String, String)> = url
        .query_pairs()
        .filter(|(key, _)| key != "lang_list")
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    url.query_pairs_mut()
        .clear()
        .extend_pairs(others)
        .append_pair("lang_list", &number.to_string());
    Some(url.to_string())
}

/// 1211235 → "1,211,235", in Polish "1 211 235".
pub fn thousands(number: i64) -> String {
    let digits = number.to_string();
    let mut out = String::with_capacity(digits.len() + 4);
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            out.push_str(pick(",", "\u{a0}"));
        }
        out.push(digit);
    }
    out
}

/// The form of a Polish noun after a number: 1 post, 2 posty, 5 postów.
fn form<'a>(count: usize, one: &'a str, few: &'a str, many: &'a str) -> &'a str {
    match (count, count % 10, count % 100) {
        (1, ..) => one,
        (_, _, 12..=14) => many,
        (_, 2..=4, _) => few,
        _ => many,
    }
}

/// "12 new posts".
pub fn new_posts(count: usize) -> String {
    let what = form(count, "nowy post", "nowe posty", "nowych postów");
    format!("{count} {}", pick("new posts", what))
}

/// "318 achievements".
pub fn achievements(count: usize) -> String {
    let what = form(count, "osiągnięcie", "osiągnięcia", "osiągnięć");
    let english = if count == 1 {
        "achievement"
    } else {
        "achievements"
    };
    format!("{count} {}", pick(english, what))
}

/// "2 new achievements (4 in all)".
pub fn new_achievements(count: usize, all: usize) -> String {
    let what = form(
        count,
        "nowe osiągnięcie",
        "nowe osiągnięcia",
        "nowych osiągnięć",
    );
    match polish() {
        true => format!("{count} {what} (razem {all})"),
        false => format!("{count} new achievements ({all} in all)"),
    }
}

/// A date: chrono's `format`, whose month stands after a day (`%-d %B`) or
/// alone (`%B %Y`).
pub fn date(day: &impl chrono::Datelike, format: impl Fn(&str) -> String, pattern: &str) -> String {
    const ALONE: [&str; 12] = [
        "styczeń",
        "luty",
        "marzec",
        "kwiecień",
        "maj",
        "czerwiec",
        "lipiec",
        "sierpień",
        "wrzesień",
        "październik",
        "listopad",
        "grudzień",
    ];
    const OF_A_DAY: [&str; 12] = [
        "stycznia",
        "lutego",
        "marca",
        "kwietnia",
        "maja",
        "czerwca",
        "lipca",
        "sierpnia",
        "września",
        "października",
        "listopada",
        "grudnia",
    ];
    if !polish() || !pattern.contains("%B") {
        return format(pattern);
    }
    let names = if pattern.contains("d %B") {
        OF_A_DAY
    } else {
        ALONE
    };
    format(&pattern.replace("%B", names[day.month0() as usize]))
}

/// "Q1 2027".
pub fn quarter(quarter: u32, year: &str) -> String {
    let polish = ["I", "II", "III", "IV"].get(quarter.wrapping_sub(1) as usize);
    match polish.filter(|_| self::polish()) {
        Some(number) => format!("{number} kwartał {year}"),
        None => format!("Q{quarter} {year}"),
    }
}

/// Runs a test in Polish.
#[cfg(test)]
pub fn in_polish<T>(test: impl FnOnce() -> T) -> T {
    HERE.set(true);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(test));
    HERE.set(false);
    result.unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_of_steam_in_one_language() {
        let feed = "https://store.steampowered.com/feeds/news/app/730/";
        assert_eq!(steam_news(feed), None, "not set");
        for (language, address, asked) in [
            (
                "polish",
                feed,
                "https://store.steampowered.com/feeds/news/app/730/?l=polish",
            ),
            (
                "german",
                "https://store.steampowered.com/feeds/news/group/27766192",
                "https://store.steampowered.com/feeds/news/group/27766192?l=german",
            ),
            (
                "polish",
                "https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730&count_before=0&count_after=5&lang_list=0",
                "https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730&count_before=0&count_after=5&lang_list=12",
            ),
            // An address that says it, English, other places.
            (
                "polish",
                "https://store.steampowered.com/feeds/news/app/730/?l=english",
                "",
            ),
            (
                "polish",
                "https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730&lang_list=1_0",
                "",
            ),
            ("english", feed, ""),
            ("polish", "https://store.steampowered.com/feeds/news/", ""),
            (
                "polish",
                "https://steamcommunity.com/groups/SteamClientBeta/rss/",
                "",
            ),
            ("polish", "https://a.example/feeds/news/app/730/", ""),
        ] {
            STEAM_HERE.set(steam_number(language).unwrap());
            let made = steam_news(address);
            assert_eq!(steam(), language);
            STEAM_HERE.set(NOT_SET);
            assert_eq!(made.unwrap_or_default(), asked, "{address}");
        }
    }

    #[test]
    fn words_and_numbers() {
        assert_eq!(pick("Open", "Otwórz"), "Open");
        assert_eq!(status("Sale −35%"), "Sale −35%");
        assert_eq!(new_posts(5), "5 new posts");
        in_polish(|| {
            assert_eq!(pick("Open", "Otwórz"), "Otwórz");
            assert_eq!(status("Sale −35%"), "Promocja −35%");
            // Of the page's own words: as they are.
            assert_eq!(status("Coupon"), "Coupon");
            let posts: Vec<String> = [1, 2, 5, 12, 22, 25, 112].map(new_posts).into();
            assert_eq!(
                posts,
                [
                    "1 nowy post",
                    "2 nowe posty",
                    "5 nowych postów",
                    "12 nowych postów",
                    "22 nowe posty",
                    "25 nowych postów",
                    "112 nowych postów",
                ]
            );
            assert_eq!(new_achievements(2, 44), "2 nowe osiągnięcia (razem 44)");
            assert_eq!(quarter(4, "2027"), "IV kwartał 2027");
            let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 5).unwrap();
            let format = |pattern: &str| day.format(pattern).to_string();
            assert_eq!(date(&day, format, "%-d %B %Y"), "5 grudnia 2026");
            assert_eq!(date(&day, format, "%B %Y"), "grudzień 2026");
            assert_eq!(date(&day, format, "%Y"), "2026");
        });
        assert_eq!(quarter(4, "2027"), "Q4 2027");
        assert_eq!(
            [7, 1_000, 1_211_235].map(thousands),
            ["7", "1,000", "1,211,235"]
        );
        assert_eq!(
            [1, 318].map(achievements),
            ["1 achievement", "318 achievements"]
        );
        in_polish(|| {
            assert_eq!(thousands(1_211_235), "1\u{a0}211\u{a0}235");
            let all = [1, 42, 53, 318].map(achievements);
            assert_eq!(
                all,
                [
                    "1 osiągnięcie",
                    "42 osiągnięcia",
                    "53 osiągnięcia",
                    "318 osiągnięć"
                ]
            );
        });
    }
}
