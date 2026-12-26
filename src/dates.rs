//! Dates as feeds and pages really write them, for what the usual formats
//! (`text::parse_date_str`: RFC 3339, RFC 822, ISO days) do not read:
//!
//! ```text
//! Wed, 6 Dec 2026 9:05:00 GMT        a one-digit hour
//! 16 Dec 2026 14:30:00               no zone (taken as UTC, like ISO without one)
//! Dec 16, 2026 2:30 p.m. EST         12-hour clock
//! Wed Dec 16 14:30:00 +0000 2026     year last (ctime, Twitter's API)
//! 16 grudnia 2026, 14:30             month names in seven languages
//! 16.12.2026 14:30, 16-Dec-2026      day first
//! 12/16/2026                         only when one number cannot be a month
//! 2026-12-16T14:30Z, 20261216T143000Z, 1797431400
//! ```
//!
//! Nothing is guessed: `05/06/2026` (May or June?), a day or a year that is
//! missing, or any word that is no part of a date gives no date. So a wrong
//! reading cannot send an old entry as new, only leave it undated.
use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, TimeZone, Utc, Weekday};

/// Whether the clocks in the United States are ahead on a day: from the
/// second Sunday of March to the first one of November.
pub fn is_american_summer(day: NaiveDate) -> bool {
    let sunday = |month: u32, nth: u8| {
        NaiveDate::from_weekday_of_month_opt(day.year(), month, Weekday::Sun, nth)
    };
    sunday(3, 2).is_some_and(|from| day >= from) && sunday(11, 1).is_some_and(|to| day < to)
}

/// What the clocks in New York show, as a time.
pub fn of_new_york(clock: NaiveDateTime) -> DateTime<Utc> {
    let behind = if is_american_summer(clock.date()) {
        4
    } else {
        5
    };
    clock.and_utc() + Duration::hours(behind)
}

/// Names and usual short forms of each month: English, Polish, German,
/// French, Spanish, Italian, Portuguese.
const MONTHS: [&[&str]; 12] = [
    &[
        "january", "jan", "styczeń", "stycznia", "sty", "januar", "jänner", "janvier", "janv",
        "enero", "ene", "gennaio", "gen", "janeiro",
    ],
    &[
        "february",
        "feb",
        "luty",
        "lutego",
        "lut",
        "februar",
        "février",
        "févr",
        "fév",
        "febrero",
        "febbraio",
        "fevereiro",
        "fev",
    ],
    &[
        "march", "mar", "marzec", "marca", "märz", "mär", "maerz", "mars", "marzo", "março",
    ],
    &[
        "april",
        "apr",
        "kwiecień",
        "kwietnia",
        "kwi",
        "avril",
        "avr",
        "abril",
        "abr",
        "aprile",
    ],
    &["may", "maj", "maja", "mai", "mayo", "maggio", "mag", "maio"],
    &[
        "june", "jun", "czerwiec", "czerwca", "cze", "juni", "juin", "junio", "giugno", "giu",
        "junho",
    ],
    &[
        "july", "jul", "lipiec", "lipca", "lip", "juli", "juillet", "juil", "julio", "luglio",
        "lug", "julho",
    ],
    &[
        "august",
        "aug",
        "sierpień",
        "sierpnia",
        "sie",
        "août",
        "aout",
        "agosto",
        "ago",
    ],
    &[
        "september",
        "sep",
        "sept",
        "wrzesień",
        "września",
        "wrz",
        "septembre",
        "septiembre",
        "setiembre",
        "settembre",
        "set",
        "setembro",
    ],
    &[
        "october",
        "oct",
        "październik",
        "października",
        "paź",
        "oktober",
        "okt",
        "octobre",
        "octubre",
        "ottobre",
        "ott",
        "outubro",
        "out",
    ],
    &[
        "november",
        "nov",
        "listopad",
        "listopada",
        "lis",
        "novembre",
        "noviembre",
        "novembro",
    ],
    &[
        "december",
        "dec",
        "grudzień",
        "grudnia",
        "gru",
        "dezember",
        "dez",
        "décembre",
        "déc",
        "diciembre",
        "dic",
        "dicembre",
        "dezembro",
    ],
];

/// Weekday names in the same languages (a wrong one is ignored, as
/// everywhere), and the small words around a date.
const IGNORED: &[&str] = &[
    // English
    "monday",
    "mon",
    "tuesday",
    "tues",
    "tue",
    "wednesday",
    "weds",
    "wed",
    "thursday",
    "thurs",
    "thur",
    "thu",
    "friday",
    "fri",
    "saturday",
    "sat",
    "sunday",
    "sun",
    "at",
    "on",
    "the",
    "of",
    "published",
    "posted",
    "updated",
    // Polish
    "poniedziałek",
    "pon",
    "wtorek",
    "wto",
    "wt",
    "środa",
    "śro",
    "śr",
    "czwartek",
    "czw",
    "piątek",
    "pią",
    "pt",
    "sobota",
    "sob",
    "niedziela",
    "niedz",
    "ndz",
    "nd",
    "dnia",
    "o",
    "godz",
    "godzina",
    "godzinie",
    "r",
    "roku",
    "dodano",
    "opublikowano",
    "aktualizacja",
    // German
    "montag",
    "mo",
    "dienstag",
    "di",
    "mittwoch",
    "mi",
    "donnerstag",
    "do",
    "freitag",
    "fr",
    "samstag",
    "sonnabend",
    "sa",
    "sonntag",
    "so",
    "den",
    "um",
    "uhr",
    // French
    "lundi",
    "lun",
    "mardi",
    "mercredi",
    "mer",
    "jeudi",
    "jeu",
    "vendredi",
    "ven",
    "samedi",
    "sam",
    "dimanche",
    "dim",
    "le",
    "à",
    // Spanish, Italian, Portuguese
    "lunes",
    "martes",
    "miércoles",
    "mié",
    "jueves",
    "jue",
    "viernes",
    "vie",
    "sábado",
    "sáb",
    "domingo",
    "dom",
    "de",
    "del",
    "a",
    "las",
    "lunedì",
    "martedì",
    "mercoledì",
    "giovedì",
    "gio",
    "venerdì",
    "sabato",
    "sab",
    "domenica",
    "alle",
    "ore",
];

/// Offsets of zone names, in minutes. Names that mean several zones have
/// the reading feeds use most (`CST` is America's, as in RFC 822).
const ZONES: &[(&str, i32)] = &[
    ("z", 0),
    ("ut", 0),
    ("utc", 0),
    ("gmt", 0),
    ("wet", 0),
    ("west", 60),
    ("bst", 60),
    ("cet", 60),
    ("mez", 60),
    ("cest", 120),
    ("mesz", 120),
    ("eet", 120),
    ("sast", 120),
    ("eest", 180),
    ("msk", 180),
    ("trt", 180),
    ("gst", 240),
    ("pkt", 300),
    ("ist", 330),
    ("wib", 420),
    ("hkt", 480),
    ("sgt", 480),
    ("awst", 480),
    ("jst", 540),
    ("kst", 540),
    ("acst", 570),
    ("aest", 600),
    ("acdt", 630),
    ("aedt", 660),
    ("nzst", 720),
    ("nzdt", 780),
    ("brt", -180),
    ("art", -180),
    ("adt", -180),
    ("ast", -240),
    ("edt", -240),
    ("est", -300),
    ("cdt", -300),
    ("cst", -360),
    ("mdt", -360),
    ("mst", -420),
    ("pdt", -420),
    ("pst", -480),
    ("akdt", -480),
    ("akst", -540),
    ("hst", -600),
];

/// The offset of a zone name (any case), in minutes.
pub fn zone_offset(name: &str) -> Option<i32> {
    let name = name.to_ascii_lowercase();
    ZONES
        .iter()
        .find(|(zone, _)| *zone == name)
        .map(|(_, minutes)| *minutes)
}

/// Whether `at` can be a real date. Year 1, 1900 and 1.1.1970 are how
/// programs write "no date" (an empty field, a zero), year 9999 is "never",
/// and "Dec 2026" or a version "26.12.1" is no day of the year 26.
pub fn plausible(at: &DateTime<Utc>) -> bool {
    // 2 January 1970 to the end of 2199.
    (86_400..7_258_118_400).contains(&at.timestamp())
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    /// A run of digits: its value and how many there are.
    Number(u64, usize),
    Word(String),
    Sign(char),
}

/// Lower-cased tokens, each with whether it follows the one before without
/// a space.
fn tokens(text: &str) -> Option<Vec<(Token, bool)>> {
    let mut out: Vec<(Token, bool)> = Vec::new();
    let mut joined = false;
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            joined = false;
            continue;
        }
        let mut run = String::new();
        let token = if c.is_ascii_digit() {
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                run.push(d);
            }
            Token::Number(run.parse().ok()?, run.len())
        } else if c.is_alphabetic() {
            while let Some(l) = chars.next_if(|l| l.is_alphabetic()) {
                run.extend(l.to_lowercase());
            }
            Token::Word(run)
        } else {
            chars.next();
            Token::Sign(c)
        };
        out.push((token, joined));
        joined = true;
        // No date has this many parts.
        if out.len() > 40 {
            return None;
        }
    }
    Some(out)
}

fn is_sign(token: Option<&(Token, bool)>, sign: char) -> bool {
    matches!(token, Some((Token::Sign(s), _)) if *s == sign)
}

fn word(token: Option<&(Token, bool)>) -> Option<&str> {
    match token {
        Some((Token::Word(w), _)) => Some(w),
        _ => None,
    }
}

/// The time of day in `tokens`, taken out of them together with its zone:
/// seconds since midnight and the offset in minutes.
fn take_time(tokens: &mut Vec<(Token, bool)>) -> Option<(i64, i32)> {
    let colon = |i: usize| {
        is_sign(tokens.get(i), ':')
            // French "14h30".
            || (word(tokens.get(i)) == Some("h") && tokens[i].1)
    };
    let start = (0..tokens.len()).find(|&i| {
        matches!(tokens[i].0, Token::Number(_, 1 | 2))
            && colon(i + 1)
            && matches!(tokens.get(i + 2), Some((Token::Number(_, 2), true)))
    })?;
    let number = |i: usize| match tokens.get(i) {
        Some((Token::Number(n, digits), _)) => Some((*n as i64, *digits)),
        _ => None,
    };
    let (mut hour, minute) = (number(start)?.0, number(start + 2)?.0);
    let mut end = start + 3;
    let mut second = 0;
    if is_sign(tokens.get(end), ':')
        && let Some((value, 2)) = number(end + 1)
    {
        second = value;
        end += 2;
        // Fractions of a second.
        if (is_sign(tokens.get(end), '.') || is_sign(tokens.get(end), ','))
            && matches!(tokens.get(end + 1), Some((Token::Number(..), true)))
        {
            end += 2;
        }
    }
    // "pm", "p.m."
    let half = match word(tokens.get(end)) {
        Some(half @ ("am" | "pm")) => Some((half == "pm", end + 1)),
        Some(half @ ("a" | "p"))
            if is_sign(tokens.get(end + 1), '.') && word(tokens.get(end + 2)) == Some("m") =>
        {
            let dot = usize::from(is_sign(tokens.get(end + 3), '.'));
            Some((half == "p", end + 3 + dot))
        }
        _ => None,
    };
    if let Some((afternoon, after)) = half {
        if !(1..=12).contains(&hour) {
            return None;
        }
        hour = hour % 12 + if afternoon { 12 } else { 0 };
        end = after;
    }
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    // The zone: a name, "+0100", "+01:00", "-05", "GMT+1".
    let mut offset = 0;
    if let Some(minutes) = word(tokens.get(end)).and_then(zone_offset) {
        offset = minutes;
        end += 1;
    }
    let sign = match tokens.get(end) {
        Some((Token::Sign('+'), _)) => 1,
        Some((Token::Sign('-' | '−'), _)) => -1,
        _ => 0,
    };
    if sign != 0
        && let Some((Token::Number(value, digits), true)) = tokens.get(end + 1)
    {
        let value = *value as i32;
        let minutes = matches!(tokens.get(end + 2), Some((Token::Sign(':'), true)))
            .then(|| number(end + 3))
            .flatten();
        let found = match (*digits, minutes) {
            (4, _) => Some((value / 100 * 60 + value % 100, end + 2)),
            (1 | 2, Some((m, 2))) => Some((value * 60 + m as i32, end + 4)),
            // "-05" at the end; "14:30 -16 Dec" is no offset.
            (1 | 2, None) if tokens.len() == end + 2 => Some((value * 60, end + 2)),
            _ => None,
        };
        if let Some((minutes, after)) = found.filter(|(m, _)| *m <= 15 * 60) {
            offset += sign * minutes;
            end = after;
        }
    }
    tokens.drain(start..end);
    Some((hour * 3600 + minute * 60 + second.min(59), offset))
}

/// The day in the tokens a time was taken out of.
fn day(tokens: &[(Token, bool)]) -> Option<NaiveDate> {
    // Three numbers with one separator: 2026-12-16, 16.12.2026, 12/16/2026.
    let triple = tokens.windows(5).position(|w| {
        matches!(
            (&w[0].0, &w[1].0, &w[2].0, &w[3].0, &w[4].0),
            (Token::Number(..), Token::Sign(a), Token::Number(..), Token::Sign(b), Token::Number(..))
                if a == b && matches!(a, '-' | '.' | '/')
        )
    });
    if let Some(at) = triple {
        // Nothing else but names of days and small words.
        let rest = tokens[..at].iter().chain(&tokens[at + 5..]);
        for (token, _) in rest {
            match token {
                Token::Word(w) if IGNORED.contains(&w.as_str()) || w == "t" => {}
                Token::Sign(',' | '.' | '-' | '–' | '|' | '•' | '·') => {}
                _ => return None,
            }
        }
        let n = |i: usize| match tokens[at + i].0 {
            Token::Number(value, digits) => (value as u32, digits),
            _ => (0, 0),
        };
        let slash = tokens[at + 1].0 == Token::Sign('/');
        let ((a, a_digits), (b, _), (c, c_digits)) = (n(0), n(2), n(4));
        return if a_digits == 4 {
            NaiveDate::from_ymd_opt(a as i32, b, c)
        } else if c_digits != 4 {
            None
        } else if !slash {
            // Day first, as wherever dots and dashes are written.
            NaiveDate::from_ymd_opt(c as i32, b, a)
        } else if a > 12 || a == b {
            NaiveDate::from_ymd_opt(c as i32, b, a)
        } else if b > 12 {
            NaiveDate::from_ymd_opt(c as i32, a, b)
        } else {
            None
        };
    }
    // A month by name, a day and a year of four digits, in any order.
    let (mut month, mut date, mut year) = (None, None, None);
    let mut previous_number = false;
    for (index, (token, joined)) in tokens.iter().enumerate() {
        let was_number = std::mem::replace(&mut previous_number, false);
        match token {
            Token::Number(value, 4) if year.is_none() => year = Some(*value as i32),
            Token::Number(value, 1 | 2) if date.is_none() && (1..=31).contains(value) => {
                date = Some(*value as u32);
                previous_number = true;
            }
            Token::Word(w) => {
                let named = MONTHS
                    .iter()
                    .position(|names| names.contains(&w.as_str()))
                    .map(|m| m as u32 + 1);
                let ordinal = was_number
                    && *joined
                    && matches!(w.as_str(), "st" | "nd" | "rd" | "th" | "er" | "º" | "ª");
                match named {
                    // "mar" is Tuesday in French, Spanish and Italian.
                    Some(3)
                        if w == "mar"
                            && index == 0
                            && tokens[1..].iter().any(|(t, _)| {
                                matches!(t, Token::Word(w) if MONTHS.iter().any(|m| m.contains(&w.as_str())))
                            }) => {}
                    Some(found) if month.is_none() => month = Some(found),
                    None if ordinal || IGNORED.contains(&w.as_str()) => {}
                    _ => return None,
                }
            }
            Token::Sign(',' | '.' | '-' | '–' | '/' | '|' | '•' | '·') => {}
            _ => return None,
        }
    }
    NaiveDate::from_ymd_opt(year?, month?, date?)
}

/// Read `text` as a date in one of the forms above.
pub fn loose(text: &str) -> Option<DateTime<Utc>> {
    let mut text = text.trim();
    // A sentence is no date; the longest form ("poniedziałek, 16 grudnia
    // 2026, godz. 14:30:00 GMT+01:00") is well below this.
    if text.len() > 120 || !text.contains(|c: char| c.is_ascii_digit()) {
        return None;
    }
    // "… (Central European Standard Time)", "…[Europe/Warsaw]"
    for (open, close) in [('(', ')'), ('[', ']')] {
        if let Some(head) = text
            .strip_suffix(close)
            .and_then(|t| t.rsplit_once(open))
            .map(|(head, _)| head.trim_end())
        {
            text = head;
        }
    }
    // "Published: 16 Dec 2026"
    if let Some((label, rest)) = text.split_once(": ")
        && label.chars().count() <= 40
        && !label.contains(|c: char| c.is_ascii_digit())
    {
        text = rest.trim_start();
    }
    let at = |date: NaiveDate, seconds: i64, offset: i32| {
        let time = date.and_hms_opt(0, 0, 0)? + Duration::seconds(seconds)
            - Duration::minutes(i64::from(offset));
        Some(Utc.from_utc_datetime(&time)).filter(plausible)
    };
    let mut parts = tokens(text)?;
    match parts.as_slice() {
        // Unix time in seconds or milliseconds.
        [(Token::Number(value, digits @ (10 | 13)), _)] => {
            let millis = if *digits == 10 { value * 1000 } else { *value };
            return Utc
                .timestamp_millis_opt(i64::try_from(millis).ok()?)
                .single()
                .filter(plausible);
        }
        // 20261216, 20261216T143000Z
        [(Token::Number(value, 8), _), rest @ ..] => {
            let value = *value as u32;
            let date =
                NaiveDate::from_ymd_opt((value / 10_000) as i32, value / 100 % 100, value % 100)?;
            let time = match rest {
                [] => 0,
                [
                    (Token::Word(t), true),
                    (Token::Number(time, digits @ (4 | 6)), true),
                    zone @ ..,
                ] if t == "t"
                    && matches!(zone, [] | [(Token::Word(_), true)])
                    && zone.iter().all(|(z, _)| *z == Token::Word("z".into())) =>
                {
                    let time = if *digits == 4 { time * 100 } else { *time } as i64;
                    let (h, m, s) = (time / 10_000, time / 100 % 100, time % 100);
                    if h > 23 || m > 59 || s > 59 {
                        return None;
                    }
                    h * 3600 + m * 60 + s
                }
                _ => return None,
            };
            return at(date, time, 0);
        }
        _ => {}
    }
    let (seconds, offset) = take_time(&mut parts).unwrap_or((0, 0));
    at(day(&parts)?, seconds, offset)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_clocks_of_new_york() {
        for (clock, utc) in [
            ("2026-12-25T11:01:00", "2026-12-25T16:01:00.000Z"),
            ("2027-03-13T12:00:00", "2027-03-13T17:00:00.000Z"),
            ("2027-03-14T12:00:00", "2027-03-14T16:00:00.000Z"),
            ("2027-11-06T12:00:00", "2027-11-06T16:00:00.000Z"),
            ("2027-11-07T12:00:00", "2027-11-07T17:00:00.000Z"),
        ] {
            assert_eq!(crate::text::iso(of_new_york(clock.parse().unwrap())), utc);
        }
    }

    #[test]
    fn dates_as_feeds_and_pages_write_them() {
        for (text, expected) in [
            ("Wed, 6 Dec 2026 9:05:00 GMT", "2026-12-06T09:05:00Z"),
            ("16 Dec 2026 14:30:00", "2026-12-16T14:30:00Z"),
            ("Wed, 16 Dec 2026 14:30", "2026-12-16T14:30:00Z"),
            ("Wed, 16 Dec 2026 02:30 PM", "2026-12-16T14:30:00Z"),
            ("Wed, 16 Dec 2026 02:30:00 PM GMT", "2026-12-16T14:30:00Z"),
            ("Dec 16, 2026 2:30 pm", "2026-12-16T14:30:00Z"),
            ("December 16, 2026 2:30 p.m. EST", "2026-12-16T19:30:00Z"),
            ("Dec 16, 2026 12:05 am", "2026-12-16T00:05:00Z"),
            ("Dec 16, 2026 12:05 PM", "2026-12-16T12:05:00Z"),
            ("Wed Dec 16 14:30:00 2026", "2026-12-16T14:30:00Z"),
            ("Wed Dec 16 14:30:00 UTC 2026", "2026-12-16T14:30:00Z"),
            ("Wed Dec 16 14:30:00 +0000 2026", "2026-12-16T14:30:00Z"),
            ("Wed, 16 Sept 2026 14:30:00 GMT", "2026-09-16T14:30:00Z"),
            ("Wed, 16 Dec 2026 14:30:00 GMT+1", "2026-12-16T13:30:00Z"),
            ("Wed, 16 Dec 2026 14:30:00 AEDT", "2026-12-16T03:30:00Z"),
            ("16th December 2026", "2026-12-16T00:00:00Z"),
            ("16-Dec-2026 14:30", "2026-12-16T14:30:00Z"),
            ("16.12.2026", "2026-12-16T00:00:00Z"),
            ("16.12.2026 r., godz. 14:30", "2026-12-16T14:30:00Z"),
            ("5.06.2026 | 8:15", "2026-06-05T08:15:00Z"),
            ("16-12-2026 14:30", "2026-12-16T14:30:00Z"),
            ("16/12/2026", "2026-12-16T00:00:00Z"),
            ("12/16/2026 2:30 PM", "2026-12-16T14:30:00Z"),
            ("2026-12-16 14:30", "2026-12-16T14:30:00Z"),
            ("2026-12-16T14:30Z", "2026-12-16T14:30:00Z"),
            ("2026-12-16T14:30:00-05", "2026-12-16T19:30:00Z"),
            (
                "2026-12-16T14:30:00+01:00[Europe/Warsaw]",
                "2026-12-16T13:30:00Z",
            ),
            ("2026-12-16, 14:30:15.250 +0100", "2026-12-16T13:30:15Z"),
            ("20261216T143000Z", "2026-12-16T14:30:00Z"),
            ("20261216", "2026-12-16T00:00:00Z"),
            ("1797431400", "2026-12-16T14:30:00Z"),
            ("1797431400000", "2026-12-16T14:30:00Z"),
            // Polish, German, French, Spanish, Italian, Portuguese.
            ("16 grudnia 2026", "2026-12-16T00:00:00Z"),
            (
                "środa, 16 grudnia 2026 r. o godz. 14:30",
                "2026-12-16T14:30:00Z",
            ),
            ("śr., 16 gru 2026 14:30:00 +0100", "2026-12-16T13:30:00Z"),
            ("5 PAŹ 2026", "2026-10-05T00:00:00Z"),
            ("Opublikowano: 1 maja 2026, 8:00", "2026-05-01T08:00:00Z"),
            ("16. Dezember 2026, 14:30 Uhr", "2026-12-16T14:30:00Z"),
            ("Mi, 16 Dez 2026 14:30:00 +0100", "2026-12-16T13:30:00Z"),
            ("mer., 16 déc. 2026 14:30:00 +0100", "2026-12-16T13:30:00Z"),
            ("mar. 1er déc. 2026 à 14h30", "2026-12-01T14:30:00Z"),
            ("16 de diciembre de 2026", "2026-12-16T00:00:00Z"),
            ("16 dicembre 2026", "2026-12-16T00:00:00Z"),
            ("3 mar 2026", "2026-03-03T00:00:00Z"),
        ] {
            let expected = DateTime::parse_from_rfc3339(expected).unwrap();
            assert_eq!(loose(text), Some(expected.with_timezone(&Utc)), "{text}");
        }
    }

    #[test]
    fn what_is_not_a_date_stays_undated() {
        for text in [
            "",
            "soon",
            "2 hours ago",
            "yesterday",
            "Dec 2026",
            "2026-12",
            "2026",
            "16 Dec",
            "May 5",
            // May or June?
            "05/06/2026",
            "31.02.2026",
            "12.16.2026",
            "0000-00-00 00:00:00",
            "Mon, 01 Jan 0001 00:00:00 +0000",
            "1900-01-01",
            "Thu, 01 Jan 1970 00:00:00 GMT",
            "0",
            "26.12.1",
            "1.2.3",
            "Update 16 December 2026 notes",
            "Version 2 December 2026",
            "16 Dec 2026 17 Jan 2027",
            "25:00 16 Dec 2026",
            "Dec 16, 2026 14:30 PM",
            "99999999999999999999999999",
            "20261399",
        ] {
            assert_eq!(loose(text), None, "{text}");
        }
        assert_eq!(loose(&"1 ".repeat(100)), None);
    }
}
