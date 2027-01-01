//! The addresses of the links in a text, without what is not part of them
//! (`Settings.TidyPosts`).
//!
//! - A button in a post on Steam is `[url=https://… style=button]`, and the
//!   store's feeds make all of it the address: the link leads nowhere
//!   (`https://discord.gg/riskofrain2%20style=pill`).
//! - What only tells a site where somebody came from: `fbclid`, Steam's `snr`,
//!   a `utm_source` of a newsletter or a chat. The marks of an author stay:
//!   by `tag`, `ref` and `utm_source=swiatczytnikow.pl` a shop knows whom it
//!   owes a commission, and a sponsor whom he pays.
//! - The one that X puts at the end of a post for its picture:
//!   "Merry Christmas from the set. https://t.co/S8VOu2DlJ8".
use std::borrow::Cow;

/// Parts of a query that only count visits.
const COUNTERS: [&str; 18] = [
    "fbclid", "gclid", "gclsrc", "dclid", "yclid", "msclkid", "ttclid", "twclid", "igshid", "igsh",
    "mc_cid", "mc_eid", "mkt_tok", "srsltid", "ref_src", "_gl", "_ga", "snr",
];

/// The address of a link as a reader should follow it.
pub fn clean(address: &str) -> Cow<'_, str> {
    let bare = without_button(address);
    match without_counters(bare) {
        Some(short) => short.into(),
        None => bare.into(),
    }
}

/// Takes the address of a picture off the end of a post from X that stands in
/// an article. One that the text leads to ("Read it here: https://t.co/…")
/// stays, and so does one alone.
pub fn without_picture(line: &mut String) {
    const X: &str = "https://t.co/";
    while let Some(at) = line.rfind(X) {
        let code = line[at + X.len()..].trim_end();
        let before = line[..at].trim_end();
        let words = before
            .split(' ')
            .filter(|word| word.contains(char::is_alphabetic));
        let code = code.split_once('?').map_or(code, |(code, _)| code);
        if !(6..=12).contains(&code.len())
            || !code.bytes().all(|b| b.is_ascii_alphanumeric())
            || before.len() == at
            || words.count() < 3
            || before.ends_with([':', '👉', '👇', '→', '⬇', '➡', '\u{fe0f}', '('])
        {
            return;
        }
        line.truncate(before.len());
    }
}

/// Whether a link is only the name of a file: chats make "lsposed.zip" and
/// "README.md" lead to sites of these names, which anybody may own.
pub fn is_file_name(label: &str, address: &str) -> bool {
    // (Asked for every link: most labels are words.)
    let Some((name, kind)) = label.rsplit_once('.').filter(|_| label.len() <= 80) else {
        return false;
    };
    let host = address.split_once("://").map_or("", |(_, rest)| rest);
    if !host.trim_end_matches('/').eq_ignore_ascii_case(label) {
        return false;
    }
    let kind = kind.to_ascii_lowercase();
    let name = name.to_ascii_lowercase();
    match kind.as_str() {
        "zip" | "mov" => true,
        "md" => matches!(
            name.as_str(),
            "readme" | "changelog" | "contributing" | "license"
        ),
        "sh" | "py" | "rs" => {
            matches!(
                name.as_str(),
                "install" | "setup" | "build" | "main" | "lib" | "test"
            )
        }
        _ => false,
    }
}

/// An address up to the look of the button that has it.
fn without_button(address: &str) -> &str {
    let look = |at: &usize| {
        let rest = &address[*at..];
        let rest = rest.strip_prefix("%20").or_else(|| rest.strip_prefix(' '));
        rest.is_some_and(|rest| rest.starts_with("style=") || rest.starts_with("buttoncolor="))
    };
    let mut spaces = address.match_indices([' ', '%']).map(|(at, _)| at);
    spaces.find(look).map_or(address, |at| &address[..at])
}

/// Whether the `utm_…` of a query are nobody's but the site's own: links of a
/// game to its page, of a newsletter to its articles, copied from a chat or
/// a button for sharing. Others can be an author's.
fn utm_is_nobodys(query: &str) -> bool {
    const SOURCES: [&str; 14] = [
        "chatgpt.com",
        "copilot.com",
        "embedv2",
        "facebook",
        "feed",
        "ig_embed",
        "newsletter",
        "perplexity",
        "rss",
        "share",
        "social_share_send",
        "steam",
        "substack",
        "twitter",
    ];
    const MEDIA: [&str; 3] = ["email", "feed", "rss"];
    query.split('&').any(|part| match part.split_once('=') {
        Some(("utm_source", source)) => {
            SOURCES.contains(&source)
                || source.starts_with("steam-news")
                || source.starts_with("steam-platform")
        }
        Some(("utm_medium", medium)) => MEDIA.contains(&medium),
        _ => false,
    })
}

fn without_counters(address: &str) -> Option<String> {
    let (page, place) = match address.split_once('#') {
        Some((page, place)) => (page, Some(place)),
        None => (address, None),
    };
    let host = page.split("://").nth(1)?.split(['/', '?']).next()?;
    let host = host.trim_start_matches("www.");
    let shares = matches!(host, "youtu.be" | "youtube.com" | "open.spotify.com");
    let utm = page.split_once('?');
    let utm = utm.is_some_and(|(_, query)| utm_is_nobodys(query));
    let counts = |part: &str| {
        let name = part.split('=').next().unwrap_or(part);
        utm && name.starts_with("utm_") || COUNTERS.contains(&name) || shares && name == "si"
    };
    let (path, query) = match page.split_once('?') {
        Some((path, query)) if query.split('&').any(counts) => (path, query),
        Some(_) => return None,
        // Steam adds it where there is no query, too: `/&snr=2___`.
        None => (page.split_once("&snr=")?.0, ""),
    };
    let mut out = path.to_string();
    let kept = query
        .split('&')
        .filter(|part| !part.is_empty() && !counts(part));
    for (n, part) in kept.enumerate() {
        out.push(if n == 0 { '?' } else { '&' });
        out.push_str(part);
    }
    if let Some(place) = place {
        out.push('#');
        out.push_str(place);
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Posts from X in articles of ppe.pl, instalki.pl and others.
    #[test]
    fn the_picture_of_a_post_from_x_is_no_link() {
        for (line, shown) in [
            (
                "> Merry Christmas from the set of Pluribus. https://t.co/S8VOu2DlJ8",
                "> Merry Christmas from the set of Pluribus.",
            ),
            (
                "We will show it today. https://t.co/RyCtUgghfE https://t.co/BdmnB8KlFd",
                "We will show it today.",
            ),
            (
                "What should we build next? 👇 https://t.co/ttxMGgsLzE https://t.co/oFOlfPlpth",
                "What should we build next? 👇 https://t.co/ttxMGgsLzE",
            ),
            (
                "all of them... https://t.co/3jL6PqLlLv?ref=404media.co",
                "all of them...",
            ),
        ] {
            let mut line = line.to_string();
            without_picture(&mut line);
            assert_eq!(line, shown);
        }
        for stays in [
            "Read all about it here: https://t.co/S8VOu2DlJ8",
            "Later https://t.co/2jjRpqfpPk",
            "https://t.co/2jjRpqfpPk",
            "Studios are LIVE on https://t.co/Bg6Nf0uxh5 🔥",
            "See [the post of today](https://t.co/Bg6Nf0uxh5)",
        ] {
            let mut line = stays.to_string();
            without_picture(&mut line);
            assert_eq!(line, stays);
        }
    }

    #[test]
    fn a_file_is_no_site() {
        for (label, address, file) in [
            // LSPosed's channel on Telegram.
            ("lsposed.zip", "http://lsposed.zip/", true),
            ("README.md", "http://readme.md", true),
            ("install.sh", "https://install.sh", true),
            // Sites, and files that are where they say.
            ("docs.rs", "https://docs.rs", false),
            ("moje.cert.pl", "https://moje.cert.pl", false),
            ("mod.zip", "https://files.example/mod.zip", false),
            ("the file", "http://lsposed.zip/", false),
        ] {
            assert_eq!(is_file_name(label, address), file, "{label}");
        }
        let link = "<p>Get <a href=\"http://lsposed.zip/\">lsposed.zip</a> or <a href=\"https://docs.rs/\">docs.rs</a></p>";
        assert_eq!(
            crate::text::html_to_rich(link),
            "Get lsposed.zip or [docs.rs](https://docs.rs/)"
        );
    }

    #[test]
    fn the_look_of_a_button_is_no_address() {
        for (address, expected) in [
            // Risk of Rain 2, Arma Reforger, Black Desert, World of Tanks.
            (
                "https://discord.gg/riskofrain2 style=pill",
                "https://discord.gg/riskofrain2",
            ),
            (
                "https://reforger.example/news/comrad-30%20style=button%20buttoncolor=#ffae00",
                "https://reforger.example/news/comrad-30",
            ),
            (
                "https://a.example/Detail?groupContentNo=5119 style=button",
                "https://a.example/Detail?groupContentNo=5119",
            ),
            (
                "https://a.example/gift/ buttoncolor=#000000 style=button",
                "https://a.example/gift/",
            ),
            (
                "https://a.example/gift/%20buttoncolor=#000000",
                "https://a.example/gift/",
            ),
        ] {
            assert_eq!(clean(address), expected);
        }
        for address in [
            "https://a.example/?style=button",
            "https://a.example/map?type=1&style=dark",
            "https://a.example/a%20file.pdf",
        ] {
            assert_eq!(clean(address), address);
        }
    }

    #[test]
    fn what_only_counts_visits_goes() {
        for (address, expected) in [
            (
                "https://store.example/app/359550?utm_source=steam&utm_medium=crm&utm_term=r6s",
                "https://store.example/app/359550",
            ),
            (
                "https://a.example/a?id=7&utm_source=rss&page=2#top",
                "https://a.example/a?id=7&page=2#top",
            ),
            (
                "https://a.example/b?utm_source=the_download&utm_medium=email",
                "https://a.example/b",
            ),
            (
                "https://github.com/a/b?utm_source=chatgpt.com",
                "https://github.com/a/b",
            ),
            (
                "https://steamcommunity.com/games/553850/announcements/detail/7?snr=2___",
                "https://steamcommunity.com/games/553850/announcements/detail/7",
            ),
            (
                "https://help.scum.game/&snr=1_2108_9__2107",
                "https://help.scum.game/",
            ),
            (
                "https://youtu.be/LneBg0-KVfk?si=AkqZMHPfPnKQTISJ&t=30",
                "https://youtu.be/LneBg0-KVfk?t=30",
            ),
            (
                "https://twitter.com/StZaryn/status/1?ref_src=twsrc%5Etfw",
                "https://twitter.com/StZaryn/status/1",
            ),
            ("https://a.example/?&fbclid=x", "https://a.example/"),
        ] {
            assert_eq!(clean(address), expected);
        }
        for address in [
            // With it the author earns, or it says which page.
            "https://www.amazon.pl/dp/B099K4Q618?tag=imagpl-21",
            "https://shop.example/game/?ref=somebody",
            // Świat Czytników, latent.space and a sponsor, fly4free.
            "https://publio.example/x?utm_source=swiatczytnikow.pl&utm_medium=art&utm_campaign=promo",
            "https://sponsor.example/?utm_source=latent-space&utm_medium=sponsored-podcast",
            "https://hotels.example/?a=1&utm_source=fly4freewidget&utm_medium=affiliate",
            "https://shop.example/?utm_campaign=x",
            "https://www.youtube.com/watch?v=8kVyBYBcc34",
            "https://a.example/search?si=units",
            "https://a.example/?",
            "https://a.example/a&b",
            "https://a.example/?q=a%26utm_source%3Db#utm_source=x",
            "not an address?utm_source=x",
            "",
        ] {
            assert_eq!(clean(address), address);
        }
    }
}
