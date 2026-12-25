//! The fixed words of posts in Polish (`Settings.Language`: `"pl"`, else
//! English): "Open", "until", "Free now", "12 new posts". What comes from a
//! feed stays as it is, and so do the categories: `Filters` and `Ping` go by
//! them. Builds and changelists keep the words of SteamDB. Steam is asked in
//! this language, too ([`steam`]): its store knows "Wiedźmin 4".
use std::borrow::Cow;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::Value;

use crate::js::{self, get};

static POLISH: AtomicBool = AtomicBool::new(false);

#[cfg(test)]
thread_local! {
    /// A test in Polish has it for itself: the others run beside it.
    static HERE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn set_language(root: &Value) {
    let language = js::trimmed_str(get(get(root, "Settings"), "Language"));
    POLISH.store(language == Some("pl"), Ordering::Relaxed);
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

/// Steam's name for this language, for an address that does not say `l=…`.
pub fn steam() -> &'static str {
    if polish() { "polish" } else { "english" }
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
