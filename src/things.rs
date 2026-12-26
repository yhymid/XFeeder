//! What the entries of one message that lists many of them are
//! (`DigestFrom`, `QuietHours.Digest`). "15 new posts · yhymid/XFeeder" says
//! neither that they are commits nor on which branch; "15 new commits ·
//! yhymid/XFeeder · Beta" does.
use serde_json::Value;
use url::Url;

use crate::js::{self, get, path};
use crate::words::{form, pick};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Things {
    Posts,
    Commits,
    Releases,
    Videos,
    Episodes,
    Games,
    FreeGames,
    Deals,
    Ads,
    Products,
    Events,
    Jobs,
    Warnings,
    Problems,
}

/// Sites that only have deals. (Not all of them have a price or an end.)
const DEALS: [&str; 9] = [
    "pepper.pl",
    "pepper.com",
    "nl.pepper.com",
    "mydealz.de",
    "preisjaeger.at",
    "dealabs.com",
    "hotukdeals.com",
    "slickdeals.net",
    "gg.deals",
];

/// What a page says about the things on its list (`page_list.rs`).
fn on_a_page(entry: &Value) -> Option<Things> {
    let kinds = get(entry, "categories").as_array()?;
    kinds.iter().filter_map(Value::as_str).find_map(|kind| {
        Some(match kind {
            "Offer" => Things::Ads,
            "JobPosting" => Things::Jobs,
            "Product" => Things::Products,
            "Festival" => Things::Events,
            _ if kind.ends_with("Event") => Things::Events,
            _ => return None,
        })
    })
}

/// The parts of an address that say what it is.
fn parts(link: &str) -> Option<(String, Vec<String>)> {
    let url = Url::parse(link).ok()?;
    let host = url.host_str()?;
    let host = host.strip_prefix("www.").unwrap_or(host).to_string();
    let segments = url.path_segments()?.filter(|part| !part.is_empty());
    Some((host, segments.map(str::to_string).collect()))
}

fn thing(entry: &Value) -> Things {
    if js::truthy(get(entry, "audio")) {
        return Things::Episodes;
    }
    let offer = path(entry, &["offer", "status"]).as_str();
    if offer.is_some_and(crate::deliver::on_sale) {
        return Things::Deals;
    }
    if offer == Some("In force") {
        return Things::Warnings;
    }
    // (`xfeeder://problems`)
    if get(entry, "trouble").is_object() {
        return Things::Problems;
    }
    if crate::page_list::is_of_list(entry)
        && let Some(what) = on_a_page(entry)
    {
        return what;
    }
    let link = get(entry, "link").as_str().unwrap_or("");
    let Some((host, parts)) = parts(link) else {
        return Things::Posts;
    };
    if DEALS.contains(&host.as_str()) {
        return Things::Deals;
    }
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let what = match (host.as_str(), parts.as_slice()) {
        (_, [_, _, .., "commit", _]) => Things::Commits,
        (_, [_, _, .., "releases", "tag", _] | [_, _, .., "-", "releases", _]) => Things::Releases,
        ("youtube.com" | "m.youtube.com", ["watch"] | ["shorts" | "live", _])
        | ("youtu.be", [_]) => Things::Videos,
        ("store.steampowered.com", ["app" | "sub" | "bundle", ..])
        | ("xbox.com", [_, "games", "store", ..])
        | ("store.epicgames.com", [_, "p" | "bundles", _])
        | ("gog.com", [_, "game", _] | ["game", _])
        | ("gamerpower.com", [_]) => Things::Games,
        _ => Things::Posts,
    };
    match (what, offer) {
        (Things::Games, Some("Free now" | "Free weekend")) => Things::FreeGames,
        _ => what,
    }
}

/// "15 new commits", or "15 new posts" when they are not all of one kind.
pub fn counted(entries: &[&Value]) -> String {
    let mut kinds = entries.iter().map(|entry| thing(entry));
    let first = kinds.next().unwrap_or(Things::Posts);
    let what = match kinds.all(|kind| kind == first) {
        true => first,
        false => Things::Posts,
    };
    name(what, entries.len())
}

fn name(what: Things, count: usize) -> String {
    let (english, one, few, many) = match what {
        Things::Posts => ("new posts", "nowy post", "nowe posty", "nowych postów"),
        Things::Commits => (
            "new commits",
            "nowy commit",
            "nowe commity",
            "nowych commitów",
        ),
        Things::Releases => (
            "new releases",
            "nowe wydanie",
            "nowe wydania",
            "nowych wydań",
        ),
        Things::Videos => ("new videos", "nowy film", "nowe filmy", "nowych filmów"),
        Things::Episodes => (
            "new episodes",
            "nowy odcinek",
            "nowe odcinki",
            "nowych odcinków",
        ),
        Things::Games => ("new games", "nowa gra", "nowe gry", "nowych gier"),
        Things::FreeGames => ("free games", "darmowa gra", "darmowe gry", "darmowych gier"),
        Things::Deals => (
            "new deals",
            "nowa promocja",
            "nowe promocje",
            "nowych promocji",
        ),
        Things::Ads => (
            "new ads",
            "nowe ogłoszenie",
            "nowe ogłoszenia",
            "nowych ogłoszeń",
        ),
        Things::Products => (
            "new products",
            "nowy produkt",
            "nowe produkty",
            "nowych produktów",
        ),
        Things::Events => (
            "new events",
            "nowe wydarzenie",
            "nowe wydarzenia",
            "nowych wydarzeń",
        ),
        Things::Jobs => (
            "new jobs",
            "nowa oferta pracy",
            "nowe oferty pracy",
            "nowych ofert pracy",
        ),
        Things::Warnings => (
            "new warnings",
            "nowe ostrzeżenie",
            "nowe ostrzeżenia",
            "nowych ostrzeżeń",
        ),
        Things::Problems => (
            "new problems",
            "nowy problem",
            "nowe problemy",
            "nowych problemów",
        ),
    };
    format!("{count} {}", pick(english, form(count, one, few, many)))
}

/// The site that all entries lead to, by the name people know.
pub fn site(entries: &[&Value]) -> Option<String> {
    let host = |entry: &&Value| parts(get(entry, "link").as_str()?).map(|(host, _)| host);
    let mut hosts = entries.iter().map(host);
    let first = hosts.next()??;
    if !hosts.all(|host| host.as_ref() == Some(&first)) {
        return None;
    }
    Some(match first.as_str() {
        "store.steampowered.com" => "Steam".into(),
        "store.epicgames.com" => "Epic Games".into(),
        "gog.com" => "GOG".into(),
        "gamerpower.com" => "GamerPower".into(),
        "xbox.com" => "Xbox".into(),
        "meteo.imgw.pl" | "hydro.imgw.pl" => "IMGW".into(),
        "komunikaty.tvp.pl" => "RSO".into(),
        _ => first,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_is_in_the_list() {
        let say = |link: &str, more: Value| {
            let mut entry = json!({ "title": "A", "link": link });
            entry
                .as_object_mut()
                .unwrap()
                .extend(more.as_object().unwrap().clone());
            let words = counted(&[&entry, &entry, &entry, &entry, &entry]);
            let polish = crate::words::in_polish(|| counted(&[&entry, &entry]));
            let site = site(&[&entry, &entry]).unwrap_or_default();
            format!("{words} | {polish} | {site}")
        };
        let game = "https://store.steampowered.com/app/4632780/Red_Life/";
        for (link, more, expected) in [
            (
                "https://github.com/yhymid/XFeeder/commit/7855999",
                json!({}),
                "5 new commits | 2 nowe commity | github.com",
            ),
            (
                "https://gitlab.com/a/b/c/-/commit/7855999",
                json!({}),
                "5 new commits | 2 nowe commity | gitlab.com",
            ),
            (
                "https://github.com/yhymid/XFeeder/releases/tag/3.1",
                json!({}),
                "5 new releases | 2 nowe wydania | github.com",
            ),
            (
                "https://www.youtube.com/watch?v=abc",
                json!({}),
                "5 new videos | 2 nowe filmy | youtube.com",
            ),
            (
                "https://a.example/episode-1",
                json!({ "audio": { "url": "https://a.example/1.mp3" } }),
                "5 new episodes | 2 nowe odcinki | a.example",
            ),
            (game, json!({}), "5 new games | 2 nowe gry | Steam"),
            (
                game,
                json!({ "offer": { "status": "Free now" } }),
                "5 free games | 2 darmowe gry | Steam",
            ),
            (
                game,
                json!({ "offer": { "status": "Sale −35%" } }),
                "5 new deals | 2 nowe promocje | Steam",
            ),
            (
                game,
                json!({ "offer": { "status": "Out now" } }),
                "5 new games | 2 nowe gry | Steam",
            ),
            (
                "https://www.gamerpower.com/memoria-gog-giveaway",
                json!({ "offer": { "status": "Free now" } }),
                "5 free games | 2 darmowe gry | GamerPower",
            ),
            (
                "https://www.pepper.pl/promocje/mysz-123",
                json!({}),
                "5 new deals | 2 nowe promocje | pepper.pl",
            ),
            (
                "https://sprzedajemy.pl/iphone-7-nr73615247",
                json!({ "way": "page", "categories": ["Offer"] }),
                "5 new ads | 2 nowe ogłoszenia | sprzedajemy.pl",
            ),
            (
                "https://www.meetup.com/a/events/1/",
                json!({ "way": "page", "categories": ["EducationEvent"] }),
                "5 new events | 2 nowe wydarzenia | meetup.com",
            ),
            (
                "https://a.example/blog/1",
                json!({ "categories": ["Offer"] }),
                "5 new posts | 2 nowe posty | a.example",
            ),
            (
                "https://meteo.imgw.pl/dyn/?osmet=true#Sk2026",
                json!({ "offer": { "status": "In force" } }),
                "5 new warnings | 2 nowe ostrzeżenia | IMGW",
            ),
            (
                "https://store.steampowered.com/news/app/730/view/1",
                json!({}),
                "5 new posts | 2 nowe posty | Steam",
            ),
            (
                "https://www.site.example/commit/",
                json!({}),
                "5 new posts | 2 nowe posty | site.example",
            ),
            ("", json!({}), "5 new posts | 2 nowe posty | "),
        ] {
            assert_eq!(say(link, more), expected, "{link}");
        }
        // Not all of one kind, not all of one site.
        let commit = json!({ "link": "https://github.com/a/b/commit/1" });
        let other = json!({ "link": "https://a.example/b" });
        assert_eq!(counted(&[&commit, &other]), "2 new posts");
        assert_eq!(site(&[&commit, &other]), None);
        assert_eq!(counted(&[]), "0 new posts");
        crate::words::in_polish(|| {
            let commits = [1, 2, 5, 12, 22, 25, 112].map(|count| name(Things::Commits, count));
            assert_eq!(
                commits,
                [
                    "1 nowy commit",
                    "2 nowe commity",
                    "5 nowych commitów",
                    "12 nowych commitów",
                    "22 nowe commity",
                    "25 nowych commitów",
                    "112 nowych commitów",
                ]
            );
        });
    }
}
