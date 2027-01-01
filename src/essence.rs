//! What of a feed's answer decides its entries, for `SkipUnchangedBody`.
//!
//! Without news, an answer is rarely the last one byte for byte. Of 293 live
//! feeds asked twice, 200 seconds apart (22.12.2026), 238 had changed: Steam
//! news name the time they were generated and take turns between two image
//! hosts (204 feeds), others say when the feed was built, count comments,
//! views and votes. None of that reaches an entry, so it is left out of the
//! body's key (`feed::body_key`), and the saved entries are used again.
//!
//! Left out is only what no parser reads. Anything else, and every web page
//! but Telegram's channels, counts whole.

use std::sync::OnceLock;

use regex::Regex;

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("static regex"))
}

/// Calls `keep` with every part of `body` that can make a difference.
pub fn parts<'a>(url: &str, body: &'a str, keep: &mut impl FnMut(&'a str)) {
    static STEAM: OnceLock<Regex> = OnceLock::new();
    static YOUTUBE: OnceLock<Regex> = OnceLock::new();
    static COUNTS: OnceLock<Regex> = OnceLock::new();
    static HEAD: OnceLock<Regex> = OnceLock::new();
    static JSON: OnceLock<Regex> = OnceLock::new();
    static TELEGRAM: OnceLock<Regex> = OnceLock::new();
    // `[ -;=-~]` is printable ASCII but `<`: enough for dates, numbers and
    // addresses, and small compiled.
    let start = body.trim_start_matches('\u{feff}').trim_start();
    let host = host(url);
    if start.starts_with('{') || start.starts_with('[') {
        // Votes, comments, followers and views: Steam events, NC boards.
        // And those of the forum of Path of Exile 2.
        if host == "store.steampowered.com"
            || host.ends_with(".plaync.com")
            || host == "pathofexile2.com"
        {
            let counts = re(
                &JSON,
                r#""(?:votes_up|votes_down|voteupcount|votedowncount|commentcount|follower_count|rtime32_last_modified|viewCount|commentCount|voteCount)":[0-9]+"#,
            );
            return without(body, counts, keep);
        }
        return keep(body);
    }
    let Some((head, entries, atom)) = split(start) else {
        if crate::telegram_channel::is_page(url) {
            let volatile = re(&TELEGRAM, crate::telegram_channel::VOLATILE);
            return without(body, volatile, keep);
        }
        return keep(body);
    };
    // An RSS channel's own title, dates and generator reach no entry; an
    // Atom feed's author does.
    let head = match head.find("<channel") {
        Some(channel) if !atom => &head[..channel],
        _ => head,
    };
    without(
        head,
        re(
            &HEAD,
            r"(?s)<!--.*?-->|<updated>[ -;=-~]*</updated>|<lastBuildDate>[ -;=-~]*</lastBuildDate>",
        ),
        keep,
    );
    if host == "store.steampowered.com" || host == "steamcommunity.com" {
        // The image host: one of several with the same files.
        let hosts = re(&STEAM, r"(?:akamai|cloudflare|fastly)\.steamstatic\.com");
        without(entries, hosts, keep);
    } else if host == "youtube.com" || host.ends_with(".youtube.com") {
        // A video's `<updated>` follows its views; `<published>` is read.
        let views = re(
            &YOUTUBE,
            r"<updated>[ -;=-~]*</updated>|<media:(?:statistics|starRating)[ -=?-~]*>",
        );
        without(entries, views, keep);
    } else {
        let counts = re(
            &COUNTS,
            r"<slash:comments>[ -;=-~]*</slash:comments>|<wfw:commentRss>[ -;=-~]*</wfw:commentRss>|<comments>[ -;=-~]*</comments>",
        );
        without(entries, counts, keep);
    }
}

fn without<'a>(text: &'a str, volatile: &Regex, keep: &mut impl FnMut(&'a str)) {
    let mut last = 0;
    for found in volatile.find_iter(text) {
        keep(&text[last..found.start()]);
        last = found.end();
    }
    keep(&text[last..]);
}

/// An XML feed as what comes before its entries, the entries, and whether
/// they are Atom's. `None` for anything else.
fn split(start: &str) -> Option<(&str, &str, bool)> {
    if !crate::parsers::starts_as_feed(start) {
        return None;
    }
    let open = |name: &str| {
        start.match_indices(name).map(|(at, _)| at).find(|at| {
            matches!(
                start.as_bytes().get(at + name.len()),
                Some(b'>' | b'/' | b' ' | b'\t' | b'\r' | b'\n')
            )
        })
    };
    let (first, close, atom) = match open("<item") {
        Some(first) => (first, "</item>", false),
        None => (open("<entry")?, "</entry>", true),
    };
    let last = start.rfind(close).filter(|last| *last > first)? + close.len();
    Some((&start[..first], &start[first..last], atom))
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or("", |(_, rest)| rest);
    rest.split(['/', '?', '#', ':']).next().unwrap_or("")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(url: &str, body: &str) -> String {
        let mut out = String::new();
        parts(url, body, &mut |part| {
            out.push_str(part);
            out.push('|');
        });
        out
    }

    #[test]
    fn a_steam_feed_generated_again_is_the_same() {
        let url = "https://store.steampowered.com/feeds/news/app/730/";
        let feed = |at: &str, title: &str, cdn: &str, post: &str| {
            format!(
                "<?xml version=\"1.0\"?>\n<!-- Generated on {at} -->\n<rss version=\"2.0\"><channel><title>{title}</title><generator>x</generator><item><title>{post}</title><description>&lt;img src=&quot;https://clan.{cdn}.steamstatic.com/images/1/a.jpg&quot;&gt;</description></item></channel></rss>"
            )
        };
        let one = kept(url, &feed("11:59:55", "730 RSS Feed", "fastly", "Update"));
        assert_eq!(
            one,
            kept(
                url,
                &feed("12:04:10", "Flux RSS de 730", "akamai", "Update")
            )
        );
        assert_ne!(
            one,
            kept(url, &feed("11:59:55", "730 RSS Feed", "fastly", "Hotfix"))
        );
        // Another site's image host is part of the entry.
        let other = "https://blog.example/feed";
        assert_ne!(
            kept(other, &feed("1", "a", "fastly", "Update")),
            kept(other, &feed("1", "a", "akamai", "Update"))
        );
    }

    #[test]
    fn a_count_in_a_text_is_text() {
        // FEED-001 of the audit of 31.12.2026: in JSON a quotation mark within
        // a text has a backslash before it, so a text is never taken for a count.
        let url = "https://store.steampowered.com/events/ajaxgetpartnereventspageable/?appid=730";
        let event = |said: u32, votes: u32| {
            serde_json::json!({ "events": [{
                "event_name": format!("He wrote \"votes_up\":{said}"), "votes_up": votes,
            }] })
            .to_string()
        };
        assert_eq!(kept(url, &event(1, 10)), kept(url, &event(1, 999)));
        assert_ne!(kept(url, &event(1, 10)), kept(url, &event(2, 10)));
    }

    #[test]
    fn counts_and_build_dates_do_not_matter() {
        let rss = |built: &str, comments: &str, link: &str| {
            format!(
                "<rss><channel><lastBuildDate>{built}</lastBuildDate><item><link>{link}</link><comments>{link}#c</comments><slash:comments>{comments}</slash:comments></item></channel></rss><!-- cached {built} -->"
            )
        };
        let url = "https://blog.example/feed";
        assert_eq!(
            kept(url, &rss("1", "0", "/a")),
            kept(url, &rss("2", "17", "/a"))
        );
        assert_ne!(
            kept(url, &rss("1", "0", "/a")),
            kept(url, &rss("1", "0", "/b"))
        );
        // Atom: the feed's date, but not its author; an entry's date counts.
        let atom = |feed: &str, author: &str, entry: &str| {
            format!(
                "<feed xmlns=\"http://www.w3.org/2005/Atom\"><updated>{feed}</updated><author><name>{author}</name></author><entry><updated>{entry}</updated></entry></feed>"
            )
        };
        assert_eq!(
            kept(url, &atom("1", "A", "5")),
            kept(url, &atom("2", "A", "5"))
        );
        assert_ne!(
            kept(url, &atom("1", "A", "5")),
            kept(url, &atom("1", "B", "5"))
        );
        assert_ne!(
            kept(url, &atom("1", "A", "5")),
            kept(url, &atom("1", "A", "6"))
        );
        // YouTube dates its entries by `<published>`; `<updated>` and the
        // statistics follow the views.
        let video = |updated: &str, views: &str, published: &str| {
            format!(
                "<feed><entry><published>{published}</published><updated>{updated}</updated><media:starRating count=\"{views}\" average=\"5.00\"/><media:statistics views=\"{views}\"/></entry></feed>"
            )
        };
        let youtube = "https://www.youtube.com/feeds/videos.xml?channel_id=x";
        assert_eq!(
            kept(youtube, &video("1", "10", "0")),
            kept(youtube, &video("2", "999", "0"))
        );
        assert_ne!(
            kept(youtube, &video("1", "10", "0")),
            kept(youtube, &video("1", "10", "3"))
        );
    }

    #[test]
    fn votes_do_not_matter_in_steam_events() {
        let url = "https://store.steampowered.com/events/ajaxgetadjacentpartnerevents/?appid=730";
        let events = |votes: u32, name: &str| {
            format!(
                r#"{{"events":[{{"event_name":"{name}","votes_up":{votes},"rtime32_last_modified":{votes},"announcement_body":{{"voteupcount":{votes},"commentcount":{votes},"body":"text \"votes_up\":1"}}}}]}}"#
            )
        };
        assert_eq!(kept(url, &events(1, "a")), kept(url, &events(20, "a")));
        assert_ne!(kept(url, &events(1, "a")), kept(url, &events(1, "b")));
        let other = "https://api.example/feed.json";
        assert_ne!(kept(other, &events(1, "a")), kept(other, &events(2, "a")));
    }

    #[test]
    fn anything_else_counts_whole() {
        let url = "https://site.example/news";
        for body in [
            // A page is no feed, whatever its tags are called.
            "<!doctype html><html><body><item>a</item><p>1</p></body></html>",
            "<?xml version=\"1.0\"?><html><body><item>a</item><p>1</p></body></html>",
            // Nothing to cut out: no entries, or none that ends.
            "<rss><channel><title>1</title></channel></rss>",
            "<rss><channel><title>1</title><item><title>a</title></channel></rss>",
            "plain text 1",
            "",
        ] {
            assert_eq!(kept(url, body), format!("{body}|"));
        }
        // RSS 1.0 lists its entries in `<items>` first.
        let rdf = "<rdf:RDF><channel><title>1</title><items><rdf:Seq/></items></channel><item rdf:about=\"/a\">a</item></rdf:RDF>";
        assert_eq!(kept(url, rdf), "<rdf:RDF>|<item rdf:about=\"/a\">a</item>|");
    }
}
