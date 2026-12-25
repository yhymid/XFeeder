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
