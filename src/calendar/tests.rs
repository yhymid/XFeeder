use super::file::{Zones, plain, several};
use super::rule::Rule;
use super::*;
use chrono::NaiveDate;

const URL: &str = "https://ics.example/legia.ics";

fn utc(text: &str) -> DateTime<Utc> {
    let clock = NaiveDateTime::parse_from_str(text, "%Y-%m-%d %H:%M").unwrap();
    clock.and_utc()
}

/// A calendar with these events, each its lines.
fn calendar(events: &[&str]) -> String {
    let events: String = events
        .iter()
        .map(|lines| {
            format!(
                "BEGIN:VEVENT\r\n{}\r\nEND:VEVENT\r\n",
                lines.replace('\n', "\r\n")
            )
        })
        .collect();
    format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nX-WR-CALNAME:Legia\r\n{events}END:VCALENDAR\r\n")
}

/// The titles of the entries at a time, and when the next post is due.
fn at(wishes: &str, text: &str, now: DateTime<Utc>) -> (Vec<String>, Option<String>) {
    let (entries, ahead) = entries(&format!("{URL}{wishes}"), text, now);
    let titles = entries.iter().map(|e| e["title"].as_str().unwrap().into());
    let next = ahead.post;
    let next = next.and_then(|next| DateTime::from_timestamp_millis(next.at));
    let next = next.map(|at| at.format("%Y-%m-%d %H:%M").to_string());
    (titles.collect(), next)
}

const MATCH: &str = "UID:1@ics.example\nDTSTAMP:20270101T000000Z\n\
    DTSTART;TZID=Europe/Warsaw:20270212T203000\nDTEND;TZID=Europe/Warsaw:20270212T223000\n\
    SUMMARY:Legia Warszawa - Lech Poznań\\, 21. kolejka\nLOCATION:Stadion Wojska Polskiego\\, Warszawa\n\
    DESCRIPTION:Bilety: https://bilety.example/legia\\nTransmisja w telewizji.\nCATEGORIES:Ekstraklasa,Piłka\n\
    BEGIN:VALARM\nACTION:DISPLAY\nDESCRIPTION:Przypomnienie\nTRIGGER:-PT15M\nEND:VALARM";

#[test]
fn an_event_is_an_entry_when_it_begins() {
    let text = calendar(&[MATCH]);
    let next = Some("2027-02-12 19:30".to_string());
    assert_eq!(at("", &text, utc("2027-02-12 19:29")), (vec![], next));
    let title = "Legia Warszawa - Lech Poznań, 21. kolejka".to_string();
    assert_eq!(at("", &text, utc("2027-02-12 19:30")), (vec![title], None));
    // XFeeder was off for an hour; the match is over, and a while later
    // nobody has to hear of it.
    for (now, count) in [
        ("2027-02-12 20:30", 1),
        ("2027-02-12 22:00", 1),
        ("2027-02-13 07:29", 1),
        ("2027-02-13 07:30", 0),
    ] {
        assert_eq!(at("", &text, utc(now)).0.len(), count, "{now}");
    }
    let (entries, _) = entries(URL, &text, utc("2027-02-12 19:30"));
    let entry = &entries[0];
    assert_eq!(
        entry["offer"],
        json!({ "status": "When", "starts": "2027-02-12T19:30:00.000Z",
                "until": "2027-02-12T21:30:00.000Z", "day": false })
    );
    assert_eq!(entry["link"], "https://bilety.example/legia");
    assert_eq!(entry["author"], "Legia");
    assert_eq!(entry["categories"], json!(["Ekstraklasa", "Piłka"]));
    assert_eq!(
        entry["guid"],
        "ics.example/28945b2f#2027-02-12T19:30Z legia warszawa lech poznań 21 kolejka"
    );
    let body = entry["contentText"].as_str().unwrap();
    assert!(
        body.starts_with("📍 Stadion Wojska Polskiego, Warszawa\n"),
        "{body}"
    );
    assert!(body.contains("Transmisja w telewizji.") && !body.contains("Przypomnienie"));
}

#[test]
fn a_post_before_an_event() {
    let text = calendar(&[MATCH]);
    let wishes = "#before=1d,1h";
    for (now, count, next) in [
        ("2027-02-11 19:29", 0, Some("2027-02-11 19:30")),
        ("2027-02-11 19:30", 1, Some("2027-02-12 18:30")),
        ("2027-02-12 18:30", 1, None),
        ("2027-02-12 19:29", 1, None),
        // It has begun.
        ("2027-02-12 19:30", 0, None),
    ] {
        let (titles, due) = at(wishes, &text, utc(now));
        assert_eq!((titles.len(), due.as_deref()), (count, next), "{now}");
    }
    let key = |now: &str| {
        let (entries, _) = entries(&format!("{URL}{wishes}"), &text, utc(now));
        entries[0]["guid"].as_str().unwrap().to_string()
    };
    assert!(key("2027-02-11 20:00").contains(" -1440m "));
    assert!(key("2027-02-12 18:40").contains(" -60m "));
    // And when it begins as well.
    assert_eq!(
        at("#before=1h,0", &text, utc("2027-02-12 19:30")).0.len(),
        1
    );
}

#[test]
fn a_day_without_an_hour() {
    let day = |day: &str| NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
    let here = |of: &str, hour: u32, minute: u32| {
        Here::local(day(of).and_hms_opt(hour, minute, 0).unwrap())
    };
    let one = "DTSTART;VALUE=DATE:20270501\nDTEND;VALUE=DATE:20270502\nSUMMARY:Święto Pracy";
    // (events.ccc.de writes days so.)
    let three =
        "DTSTART;TZID=Europe/Berlin:20270601\nDTEND;TZID=Europe/Berlin:20270604\nSUMMARY:Camp";
    let text = calendar(&[one, three]);
    let titles = |wishes: &str, now| at(wishes, &text, now).0;
    assert!(titles("", here("2027-05-01", 7, 59)).is_empty());
    assert_eq!(titles("", here("2027-05-01", 8, 0)), ["Święto Pracy"]);
    assert_eq!(titles("", here("2027-05-01", 23, 59)), ["Święto Pracy"]);
    assert!(titles("", here("2027-05-02", 0, 0)).is_empty());
    assert_eq!(
        titles("#at=00:05", here("2027-05-01", 0, 5)),
        ["Święto Pracy"]
    );
    // The day before, at the same hour.
    assert!(titles("#before=1d&at=18:00", here("2027-04-30", 17, 59)).is_empty());
    assert_eq!(
        titles("#before=1d&at=18:00", here("2027-04-30", 18, 0)),
        ["Święto Pracy"]
    );
    assert_eq!(titles("", here("2027-06-03", 23, 0)), ["Camp"]);
    assert!(titles("", here("2027-06-04", 0, 0)).is_empty());
    let (entries, _) = entries(URL, &text, here("2027-06-01", 9, 0));
    assert_eq!(
        entries[0]["offer"],
        json!({ "status": "When", "starts": "2027-06-01T12:00:00.000Z",
                "until": "2027-06-03T12:00:00.000Z", "day": true })
    );
}

#[test]
fn what_comes_into_a_calendar() {
    let moved = MATCH.replace("20270212", "20270213");
    let off = format!("{MATCH}\nSTATUS:CANCELLED");
    let series = "DTSTART:20270104T180000Z\nRRULE:FREQ=WEEKLY\nSUMMARY:Rust Warsaw";
    let now = utc("2027-01-06 12:00");
    let keys = |events: &[&str], now| {
        let (entries, ahead) = entries(&format!("{URL}#new"), &calendar(events), now);
        assert_eq!(ahead.post, None);
        let keys = entries
            .iter()
            .map(|e| e["guid"].as_str().unwrap().to_string());
        let keys: Vec<_> = keys
            .map(|key| key.split_once('#').unwrap().1.to_string())
            .collect();
        keys
    };
    let own = "new 2027-02-12T19:30Z legia warszawa lech poznań 21 kolejka";
    let all = keys(&[MATCH, series], now);
    assert_eq!(all, [own, "new series 2027-01-04 rust warsaw"]);
    // A week later the series is the same one; an event that is over is none.
    let later = keys(&[MATCH, series], now + TimeDelta::days(7));
    assert_eq!(later, all);
    assert!(keys(&[MATCH], utc("2027-02-12 19:30")).is_empty());
    assert_eq!(keys(&[&moved], now), [own.replace("02-12", "02-13")]);
    assert_eq!(keys(&[&off], now), [own.replace("new ", "cancelled ")]);
    let (entries, _) = entries(&format!("{URL}#new"), &calendar(&[&off]), now);
    let title = entries[0]["title"].as_str().unwrap();
    assert!(
        title.ends_with(": Legia Warszawa - Lech Poznań, 21. kolejka"),
        "{title}"
    );
}

#[test]
fn what_all_events_say_is_about_the_calendar() {
    let event = |n: usize, text: &str| {
        format!("DTSTART:202702{n:02}T193000Z\nSUMMARY:Mecz {n}\nDESCRIPTION:{text}")
    };
    let text = |count: usize, own: &str| {
        let events: Vec<String> = (1..=count)
            .map(|n| event(n, &format!("Sędzia {n}\\n{own}")))
            .collect();
        let events: Vec<&str> = events.iter().map(String::as_str).collect();
        let (entries, _) = entries(URL, &calendar(&events), utc("2027-02-01 20:00"));
        let text = entries[0]["contentText"].as_str().unwrap().to_string();
        (text, entries[0]["link"].clone())
    };
    let own = "Not up to date? Check https://a.example/help";
    assert_eq!(text(10, own), ("Sędzia 1".into(), Value::Null));
    assert_eq!(text(9, own).1, "https://a.example/help");
    // Where all of them take place.
    let (_, link) = text(10, "Join: https://us02web.zoom.us/j/1");
    assert_eq!(link, "https://us02web.zoom.us/j/1");
}

/// "6.8.5" in KDE's calendar; ten lines on the organiser in the ski federation's.
#[test]
fn a_version_says_whose_it_is() {
    let day = |day: &str, rest: &str| format!("UID:{day}\nDTSTART;VALUE=DATE:202701{day}\n{rest}");
    let events = [
        day("05", "SUMMARY:6.8.5"),
        day("06", "SUMMARY:v6.8.80 (feature freeze)"),
        day("07", "SUMMARY:1. FC Köln - Bayern"),
        day(
            "08",
            "SUMMARY:Ljubno\nDESCRIPTION:Gender: Men\\nRound 1 loc: 16:00\\nOrganisation: \\n\
             SSK Ljubno\\nSavina 25\\nPhone: +386 41 759\\nWeb: https://ljubno.example/",
        ),
        day("09", "SUMMARY:Trip\nDESCRIPTION:Contact:\\nask in the chat"),
    ];
    let text = calendar(&events.each_ref().map(String::as_str));
    let now = utc("2027-01-01 12:00");
    let (titles, _) = at("#new", &text, now);
    assert_eq!(
        titles.iter().rev().collect::<Vec<_>>(),
        [
            "Legia: 6.8.5",
            "Legia: v6.8.80 (feature freeze)",
            "1. FC Köln - Bayern",
            "Ljubno",
            "Trip"
        ]
    );
    let (entries, ahead) = entries(&format!("{URL}#new"), &text, now);
    assert_eq!(ahead.events[0].title, "Legia: 6.8.5");
    // (The key goes by the event's own name.)
    let key = entries[4]["guid"].as_str().unwrap();
    assert!(key.ends_with("#new 2027-01-05 6 8 5"), "{key}");
    assert_eq!(entries[1]["contentText"], "Gender: Men\nRound 1 loc: 16:00");
    assert_eq!(entries[0]["contentText"], "Contact:\nask in the chat");
}

#[test]
fn an_event_with_another_name_is_the_same() {
    let read = |lines: &str| {
        let (entries, _) = entries(URL, &calendar(&[lines]), utc("2027-02-12 21:40"));
        entries
    };
    let before = read(MATCH);
    let key = |entries: &[Value]| entries[0]["identityKey"].clone();
    let score = MATCH.replace("21. kolejka", "21. kolejka (2-1)");
    let after = read(&score);
    assert_ne!(key(&after), key(&before));
    let after = since(&before, after, "");
    assert_eq!(key(&after), key(&before));
    assert!(after[0]["title"].as_str().unwrap().ends_with("(2-1)"));
    // Another number for the same event, and another event.
    let number = MATCH.replace("UID:1@", "UID:2@");
    assert_eq!(key(&since(&before, read(&number), "")), key(&before));
    let other = number.replace("Lech", "Wisła");
    assert_ne!(key(&since(&before, read(&other), "")), key(&before));
    // (Of its secret address nothing stands in an entry.)
    let url = "https://calendar.google.com/calendar/ical/a%40b.pl/private-0a1b2c/basic.ics";
    let (entries, _) = entries(url, &calendar(&[MATCH]), utc("2027-02-12 20:00"));
    assert!(!json!(entries).to_string().contains("0a1b2c"));
}

#[test]
fn what_lies_ahead() {
    let off = "DTSTART:20270210T180000Z\nSTATUS:CANCELLED\nSUMMARY:Odwołane";
    let series = "DTSTART:20270104T180000Z\nRRULE:FREQ=WEEKLY\nSUMMARY:Rust Warsaw";
    let text = calendar(&[MATCH, off, series]);
    for wishes in ["", "#new", "#before=1d"] {
        let url = format!("{URL}{wishes}");
        let (_, ahead) = entries(&url, &text, utc("2027-02-09 12:00"));
        let events = ahead.events.iter().map(|event| event.title.as_str());
        let events: Vec<_> = events.collect();
        let own = "Legia Warszawa - Lech Poznań, 21. kolejka";
        assert_eq!(events, [own, "Rust Warsaw", "Rust Warsaw"], "{wishes}");
        assert_eq!(ahead.post.is_some(), wishes != "#new");
    }
}

#[test]
fn addresses_and_bytes_of_calendars() {
    let https = |url: &str| over_https(url);
    assert_eq!(
        https("webcal://a.example/x.ics?a=1#new").as_deref(),
        Some("https://a.example/x.ics?a=1#new")
    );
    assert_eq!(
        https("WEBCAL://a.example/x").as_deref(),
        Some("https://a.example/x")
    );
    assert_eq!(https("https://a.example/webcal://x"), None);
    let ical = "https://calendar.google.com/calendar/ical";
    for (page, file) in [
        (
            "webcal://a.example/x.ics#new",
            "https://a.example/x.ics#new".to_string(),
        ),
        (
            "https://calendar.google.com/calendar/embed?src=abc%40group.calendar.google.com&ctz=Europe%2FWarsaw",
            format!("{ical}/abc%40group.calendar.google.com/public/basic.ics"),
        ),
        (
            "https://calendar.google.com/calendar/u/0/embed?ctz=UTC&src=pl.polish%23holiday@group.v.calendar.google.com#before=1d",
            format!(
                "{ical}/pl.polish%23holiday%40group.v.calendar.google.com/public/basic.ics#before=1d"
            ),
        ),
        // "abc@group.calendar.google.com" in Base64, as the button "Share" has it.
        (
            "https://calendar.google.com/calendar/u/0?cid=YWJjQGdyb3VwLmNhbGVuZGFyLmdvb2dsZS5jb20",
            format!("{ical}/abc%40group.calendar.google.com/public/basic.ics"),
        ),
        (
            "https://calendar.google.com/calendar/render?cid=webcal%3A%2F%2Fics.fixtur.es%2Fv2%2Fleague%2Fekstraklasa.ics",
            "https://ics.fixtur.es/v2/league/ekstraklasa.ics".to_string(),
        ),
        (
            "https://outlook.live.com/owa/calendar/1/2/cid-3/calendar.html",
            "https://outlook.live.com/owa/calendar/1/2/cid-3/calendar.ics".to_string(),
        ),
    ] {
        assert_eq!(address(page), Some(file), "{page}");
        assert_eq!(problem(page), None, "{page}");
    }
    for none in [
        "https://calendar.google.com/calendar/ical/a%40b/public/basic.ics",
        "https://calendar.google.com/calendar/u/0/r",
        "https://calendar.google.com/calendar/u/0?cid=%%%",
        "https://calendar.google.com/calendar/u/0?cid=YWJj",
        "https://www.google.com/search?src=a@b",
        "https://a.example/calendar?src=a@b",
        "https://outlook.live.com/mail/",
        "no address",
    ] {
        assert_eq!(address(none), None, "{none}");
    }
    assert!(problem("webcal://a.example/x#remind").is_some());
    // "ż" is two bytes, and the line ends between them.
    let folded = b"BEGIN:VCALENDAR\r\nSUMMARY:\xc5\r\n \xbcaba\n\tx\r\nEND:VCALENDAR";
    let whole = String::from_utf8(unfolded(folded).unwrap()).unwrap();
    assert_eq!(whole, "BEGIN:VCALENDAR\r\nSUMMARY:żabax\r\nEND:VCALENDAR");
    assert_eq!(unfolded(b"<rss>\n </rss>"), None);
}

#[test]
fn wishes_of_an_address() {
    let (options, unknown) = options("https://a.example/x.ics#before=1d,2h,30m,45,0&at=7:30");
    let minutes: Vec<_> = options.before.iter().map(TimeDelta::num_minutes).collect();
    assert_eq!(minutes, [1440, 120, 45, 30, 0]);
    assert_eq!(options.at, NaiveTime::from_hms_opt(7, 30, 0).unwrap());
    assert!(unknown.is_empty() && !options.new);
    for (url, known) in [
        ("https://a.example/x.ics", true),
        ("https://a.example/x.ics#new", true),
        ("https://a.example/x.ics?team=1#before=1w", true),
        ("https://a.example/x.ics#before=soon", false),
        ("https://a.example/x.ics#before=90d", false),
        ("https://a.example/x.ics#at=25:00", false),
        ("https://a.example/x.ics#remind", false),
        // No calendar by its address.
        ("https://a.example/feed.xml#remind", true),
    ] {
        assert_eq!(problem(url).is_none(), known, "{url}");
    }
}

/// The examples of RFC 5545, 3.8.5.3, and what they give there.
#[test]
fn events_that_come_again() {
    let day = |day: &str| NaiveDate::parse_from_str(day, "%Y-%m-%d").unwrap();
    for (first, rule, expected) in [
        (
            "1997-09-02",
            "FREQ=DAILY;COUNT=4",
            "09-02 09-03 09-04 09-05",
        ),
        (
            "1997-09-02",
            "FREQ=DAILY;INTERVAL=10;COUNT=5",
            "09-02 09-12 09-22 10-02 10-12",
        ),
        (
            "1997-09-02",
            "FREQ=WEEKLY;INTERVAL=2;WKST=SU",
            "09-02 09-16 09-30 10-14 10-28",
        ),
        (
            "1997-09-02",
            "FREQ=WEEKLY;INTERVAL=2;COUNT=8;WKST=SU;BYDAY=TU,TH",
            "09-02 09-04 09-16 09-18 09-30 10-02 10-14 10-16",
        ),
        // The day a week begins on makes a difference.
        (
            "1997-08-05",
            "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
            "08-05 08-10 08-19 08-24",
        ),
        (
            "1997-08-05",
            "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
            "08-05 08-17 08-19 08-31",
        ),
        (
            "1997-09-05",
            "FREQ=MONTHLY;COUNT=4;BYDAY=1FR",
            "09-05 10-03 11-07 12-05",
        ),
        (
            "1997-09-07",
            "FREQ=MONTHLY;INTERVAL=2;COUNT=5;BYDAY=1SU,-1SU",
            "09-07 09-28 11-02 11-30 01-04",
        ),
        (
            "1997-09-22",
            "FREQ=MONTHLY;COUNT=6;BYDAY=-2MO",
            "09-22 10-20 11-17 12-22 01-19 02-16",
        ),
        (
            "1997-09-28",
            "FREQ=MONTHLY;BYMONTHDAY=-3",
            "09-28 10-29 11-28 12-29 01-29 02-26",
        ),
        (
            "1997-09-02",
            "FREQ=MONTHLY;COUNT=5;BYMONTHDAY=2,15",
            "09-02 09-15 10-02 10-15 11-02",
        ),
        (
            "1997-09-30",
            "FREQ=MONTHLY;COUNT=5;BYMONTHDAY=1,-1",
            "09-30 10-01 10-31 11-01 11-30",
        ),
        (
            "1997-09-10",
            "FREQ=MONTHLY;INTERVAL=18;COUNT=8;BYMONTHDAY=10,11,12,13,14,15",
            "09-10 09-11 09-12 09-13 09-14 09-15 03-10 03-11",
        ),
        (
            "2007-01-15",
            "FREQ=MONTHLY;BYMONTHDAY=15,30;COUNT=5",
            "01-15 01-30 02-15 03-15 03-30",
        ),
        (
            "1997-06-10",
            "FREQ=YEARLY;COUNT=4;BYMONTH=6,7",
            "06-10 07-10 06-10 07-10",
        ),
        (
            "1997-01-01",
            "FREQ=YEARLY;INTERVAL=3;COUNT=7;BYYEARDAY=1,100,200",
            "01-01 04-10 07-19 01-01 04-09 07-18 01-01",
        ),
        ("1997-05-19", "FREQ=YEARLY;BYDAY=20MO", "05-19 05-18 05-17"),
        (
            "1997-03-13",
            "FREQ=YEARLY;BYMONTH=3;BYDAY=TH",
            "03-13 03-20 03-27 03-05 03-12 03-19 03-26",
        ),
        // Friday the 13th; the first day counts, too.
        (
            "1997-09-02",
            "FREQ=MONTHLY;BYDAY=FR;BYMONTHDAY=13",
            "09-02 02-13 03-13 11-13 08-13 10-13",
        ),
        (
            "1997-09-13",
            "FREQ=MONTHLY;BYDAY=SA;BYMONTHDAY=7,8,9,10,11,12,13",
            "09-13 10-11 11-08 12-13",
        ),
        (
            "1996-11-05",
            "FREQ=YEARLY;INTERVAL=4;BYMONTH=11;BYDAY=TU;BYMONTHDAY=2,3,4,5,6,7,8",
            "11-05 11-07 11-02",
        ),
        (
            "1997-09-04",
            "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3",
            "09-04 10-07 11-06",
        ),
        (
            "1997-09-29",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2",
            "09-29 10-30 11-27 12-30 01-29",
        ),
        ("2024-02-29", "FREQ=YEARLY", "02-29 02-29"),
        ("2024-01-31", "FREQ=MONTHLY", "01-31 03-31 05-31 07-31"),
    ] {
        let rule = Rule::of(rule, &Zones::new()).unwrap_or_else(|| panic!("{rule}"));
        let first = day(first);
        let days = rule.days(first, first, first + TimeDelta::days(4_000));
        let expected: Vec<&str> = expected.split(' ').collect();
        let found: Vec<String> = days
            .iter()
            .map(|day| day.format("%m-%d").to_string())
            .collect();
        assert_eq!(
            found[..found.len().min(expected.len())],
            expected,
            "{rule:?}"
        );
        if let Some(count) = rule.count {
            assert!(found.len() <= count, "{rule:?}");
        }
        // The same when only the last of them are asked for.
        for from in [200, 1_000, 3_000] {
            let from = first + TimeDelta::days(from);
            let some = rule.days(first, from, first + TimeDelta::days(4_000));
            let all = days.iter().copied().filter(|day| *day >= from);
            assert_eq!(some, all.collect::<Vec<_>>(), "{rule:?} from {from}");
        }
    }
    for unknown in [
        "",
        "FREQ=HOURLY",
        "FREQ=YEARLY;BYWEEKNO=20",
        "COUNT=3",
        "FREQ=WEEKLY;BYDAY=XX",
    ] {
        assert!(Rule::of(unknown, &Zones::new()).is_none(), "{unknown}");
    }
}

#[test]
fn a_series_with_exceptions() {
    let text = calendar(&[
        "UID:s\nDTSTART;TZID=Europe/Warsaw:20270105T180000\nDTEND;TZID=Europe/Warsaw:20270105T190000\n\
         RRULE:FREQ=WEEKLY;UNTIL=20270202T170000Z\nEXDATE;TZID=Europe/Warsaw:20270112T180000\n\
         RDATE;TZID=Europe/Warsaw:20270113T180000\nSUMMARY:Spotkanie",
        "UID:s\nRECURRENCE-ID;TZID=Europe/Warsaw:20270119T180000\n\
         DTSTART;TZID=Europe/Warsaw:20270120T200000\nSUMMARY:Spotkanie (przeniesione)",
        "UID:s\nRECURRENCE-ID;TZID=Europe/Warsaw:20270126T180000\nSTATUS:CANCELLED\n\
         DTSTART;TZID=Europe/Warsaw:20270126T180000\nSUMMARY:Spotkanie",
    ]);
    let mut now = utc("2027-01-01 00:00");
    let mut posts = Vec::new();
    while let Some(next) = entries(URL, &text, now).1.post {
        now = DateTime::from_timestamp_millis(next.at).unwrap();
        posts.push(format!("{} {}", now.format("%m-%d %H:%M"), next.title));
    }
    assert_eq!(
        posts,
        [
            "01-05 17:00 Spotkanie",
            "01-13 17:00 Spotkanie",
            "01-20 19:00 Spotkanie (przeniesione)",
            "02-02 17:00 Spotkanie"
        ]
    );
}

#[test]
fn what_the_clocks_do() {
    // 18:00 in Warsaw stays 18:00 when the clocks change on 28 March.
    let text =
        calendar(&["DTSTART;TZID=Europe/Warsaw:20270326T180000\nRRULE:FREQ=DAILY\nSUMMARY:A"]);
    let next = |now: &str| at("", &text, utc(now)).1.unwrap();
    assert_eq!(next("2027-03-26 20:00"), "2027-03-27 17:00");
    assert_eq!(next("2027-03-27 20:00"), "2027-03-28 16:00");
    // A zone by the rules of the file, also below the event.
    let zone = "BEGIN:VTIMEZONE\nTZID:Nasza strefa\nBEGIN:STANDARD\nDTSTART:16011028T030000\n\
                RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\nTZOFFSETFROM:+0200\nTZOFFSETTO:+0100\n\
                END:STANDARD\nBEGIN:DAYLIGHT\nDTSTART:16010325T020000\n\
                RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\nTZOFFSETFROM:+0100\nTZOFFSETTO:+0200\n\
                END:DAYLIGHT\nEND:VTIMEZONE\n";
    let event =
        "BEGIN:VEVENT\nDTSTART;TZID=\"Nasza strefa\":20270701T180000\nSUMMARY:B\nEND:VEVENT\n";
    let now = utc("2027-06-30 00:00");
    for body in [format!("{zone}{event}"), format!("{event}{zone}")] {
        let text = format!("BEGIN:VCALENDAR\n{body}END:VCALENDAR\n");
        assert_eq!(at("", &text, now).1.unwrap(), "2027-07-01 16:00");
    }
    // One that has no summer any more, and one with the last changes only.
    let old = zone.replace("BYMONTH=3", "BYMONTH=3;UNTIL=20160327T010000Z");
    let once = zone
        .replace("RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=10\n", "")
        .replace("RRULE:FREQ=YEARLY;BYDAY=-1SU;BYMONTH=3\n", "")
        .replace("16011028", "20261025")
        .replace("16010325", "20260329");
    for (zone, due) in [(old, "2027-07-01 17:00"), (once, "2027-07-01 16:00")] {
        let text = format!("BEGIN:VCALENDAR\n{zone}{event}END:VCALENDAR\n");
        assert_eq!(at("", &text, now).1.unwrap(), due, "{text}");
    }
    // Without a zone: the calendar's own.
    let text = "BEGIN:VCALENDAR\nX-WR-TIMEZONE:America/New_York\nBEGIN:VEVENT\n\
                DTSTART:20270701T180000\nSUMMARY:C\nEND:VEVENT\nEND:VCALENDAR\n";
    assert_eq!(at("", text, now).1.unwrap(), "2027-07-01 22:00");
}

#[test]
fn lines_and_texts_as_programs_write_them() {
    let text = "\u{feff}BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nDTSTART:20270212T193000Z\r\nDURATION:P0DT1H30M\r\n\
                SUMMARY;LANGUAGE=pl;X-A=\"b:c;d\":Bardzo długi ty\r\n tuł\\, który ma \r\n\tdrugą linię\r\n\
                ORGANIZER;CN=\"Klub: Sportowy\":mailto:a@b.example\r\n\
                X-ALT-DESC;FMTTYPE=text/html:<html><body>To jest <b>ważne</b>.<br>Druga linia</body></html>\r\n\
                DESCRIPTION:Zwykły tekst\r\nURL;VALUE=URI:https://klub.example/mecz\r\n\
                ATTACH;FMTTYPE=image/jpeg:https://klub.example/mecz.jpg\r\nEND:VEVENT\r\nEND:VCALENDAR";
    assert!(is_calendar(text) && !is_calendar("<rss/>") && !is_calendar("BEGIN:VCARD"));
    let (entries, _) = entries(URL, text, utc("2027-02-12 20:00"));
    let entry = &entries[0];
    assert_eq!(entry["title"], "Bardzo długi tytuł, który ma drugą linię");
    assert_eq!(entry["author"], "Klub: Sportowy");
    assert_eq!(entry["link"], "https://klub.example/mecz");
    assert_eq!(entry["enclosure"], "https://klub.example/mecz.jpg");
    assert_eq!(entry["contentText"], "To jest ważne.\nDruga linia");
    assert_eq!(entry["offer"]["until"], "2027-02-12T21:00:00.000Z");
    assert_eq!(several("a\\,b, c,,d"), ["a,b", "c", "d"]);
    assert_eq!(plain(r"a\nb\;c\\d\x"), "a\nb;c\\d\\x");
}

/// What nobody writes by hand does not take long and does not fall over.
#[test]
fn calendars_that_are_wrong() {
    let now = utc("2027-02-12 20:00");
    for lines in [
        "DTSTART:00010101T000000Z\nRRULE:FREQ=DAILY\nSUMMARY:A",
        "DTSTART:99991231T235959Z\nRRULE:FREQ=YEARLY\nSUMMARY:A",
        "DTSTART:20270212T193000Z\nRRULE:FREQ=DAILY;COUNT=99999999999\nSUMMARY:A",
        "DTSTART:19000101T000000Z\nRRULE:FREQ=DAILY;COUNT=999999999\nSUMMARY:A",
        "DTSTART:20270212T193000Z\nRRULE:FREQ=YEARLY;INTERVAL=999999999\nSUMMARY:A",
        "DTSTART:20270212T193000Z\nDURATION:P999999W\nSUMMARY:A",
        "DTSTART:20270212T193000Z\nDTEND:19990101\nSUMMARY:A",
        "DTSTART:2027021\u{17c}T193000Z\nSUMMARY:A",
        "DTSTART:20270230T193000Z\nSUMMARY:A",
        "DTSTART;TZID=:20270212T193000\nSUMMARY",
        "SUMMARY:A",
        ":::;;;\n;\n\"\n=\nBEGIN:\nEND:\nEND:X",
    ] {
        let text = calendar(&[lines]);
        for wishes in ["", "#new", "#before=60d"] {
            let _ = entries(&format!("{URL}{wishes}"), &text, now);
        }
    }
    let many = vec!["DTSTART:20000101T000000Z\nRRULE:FREQ=DAILY\nSUMMARY:A"; 2_000];
    let begins = std::time::Instant::now();
    let (found, ahead) = entries(URL, &calendar(&many), now);
    assert_eq!((found.len(), ahead.events.len()), (0, 3));
    assert!(begins.elapsed() < std::time::Duration::from_secs(20));
}
